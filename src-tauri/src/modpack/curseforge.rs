//! Modpacks im CurseForge-Format (`.zip` mit `manifest.json`).
//!
//! Anders als beim `.mrpack` nennt das Manifest keine Adressen, nur Projekt-
//! und Dateinummern. Die Adresse liefert erst die CurseForge-Schnittstelle,
//! und die verlangt einen Schluessel. Manche Autoren sperren den Download
//! ueber Drittprogramme -- solche Dateien werden uebersprungen und gemeldet.

use std::io::Read;
use std::path::Path;

use futures::stream::{self, StreamExt};
use serde::Deserialize;

use crate::error::{Error, Result};

pub const MANIFEST_NAME: &str = "manifest.json";

#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub minecraft: McPart,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub files: Vec<FileRef>,
    #[serde(default = "default_overrides")]
    pub overrides: String,
}

fn default_overrides() -> String {
    "overrides".into()
}

#[derive(Debug, Deserialize)]
pub struct McPart {
    pub version: String,
    #[serde(default, rename = "modLoaders")]
    pub mod_loaders: Vec<ModLoader>,
}

#[derive(Debug, Deserialize)]
pub struct ModLoader {
    pub id: String,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Debug, Deserialize)]
pub struct FileRef {
    #[serde(rename = "projectID")]
    pub project_id: u64,
    #[serde(rename = "fileID")]
    pub file_id: u64,
    #[serde(default = "ja")]
    pub required: bool,
}

fn ja() -> bool {
    true
}

/// Ist das Archiv ein CurseForge-Paket?
pub fn is_curseforge(path: &Path) -> bool {
    read_manifest(path).is_ok()
}

pub fn read_manifest(path: &Path) -> Result<Manifest> {
    let file = std::fs::File::open(path)
        .map_err(|_| Error::not_found(format!("{} lässt sich nicht öffnen", path.display())))?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut entry = zip
        .by_name(MANIFEST_NAME)
        .map_err(|_| Error::other("Das ist kein CurseForge-Modpack — manifest.json fehlt."))?;
    let mut raw = String::new();
    entry.read_to_string(&mut raw)?;
    Ok(serde_json::from_str(&raw)?)
}

/// `forge-47.2.0` -> (`forge`, `47.2.0`). Der primaere Loader gewinnt.
pub fn loader_of(manifest: &Manifest) -> (String, Option<String>) {
    let eintrag = manifest
        .minecraft
        .mod_loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| manifest.minecraft.mod_loaders.first());
    let Some(eintrag) = eintrag else {
        return ("vanilla".into(), None);
    };
    for name in ["neoforge", "forge", "fabric", "quilt"] {
        if let Some(v) = eintrag.id.strip_prefix(&format!("{name}-")) {
            return (name.into(), Some(v.to_string()));
        }
    }
    ("vanilla".into(), None)
}

/// Wohin eine Datei gehoert. Das Manifest sagt es nicht; Mods sind Jars,
/// Resourcepacks Zips -- das trifft fuer nahezu alle Pakete zu.
fn folder_for(filename: &str) -> &'static str {
    if filename.to_ascii_lowercase().ends_with(".zip") { "resourcepacks" } else { "mods" }
}

/// Legt die Instanz an und loest die Dateien auf.
///
/// Gibt Instanz, die zu ladenden Dateien und die gesperrten Dateien zurueck,
/// die der Nutzer selbst holen muss.
pub async fn import(
    path: &Path,
) -> Result<(crate::instance::InstanceConfig, Vec<crate::download::Item>, Vec<crate::curseforge::BlockedFile>)> {
    if crate::ai::keys::curseforge_api_key().is_none() {
        return Err(Error::other(
            "Für CurseForge-Modpacks wird ein CurseForge-Schlüssel gebraucht (Einstellungen).",
        ));
    }
    let manifest = read_manifest(path)?;
    let (loader, loader_version) = loader_of(&manifest);

    // Erst aufloesen, dann anlegen -- schlaegt die Schnittstelle fehl,
    // bleibt keine leere Instanz zurueck.
    let ids: Vec<String> = manifest
        .files
        .iter()
        .filter(|f| f.required)
        .map(|f| format!("{}:{}", f.project_id, f.file_id))
        .collect();
    let aufgeloest: Vec<(String, Result<crate::modrinth::ModVersion>)> = stream::iter(ids)
        .map(|id| async move {
            let r = crate::curseforge::version(&id).await;
            (id, r)
        })
        .buffer_unordered(8)
        .collect()
        .await;

    let name = if manifest.name.is_empty() { "CurseForge-Modpack".to_string() } else { manifest.name.clone() };
    let mut instance = crate::instance::create(&name, &manifest.minecraft.version, &loader, false)?;
    instance.fabric_version = loader_version;
    super::discard_on_err(&instance.id, crate::instance::save(&instance))?;
    let game_dir = super::discard_on_err(&instance.id, instance.game_dir())?;

    let mut items = Vec::new();
    let mut skipped = Vec::new();
    for (id, r) in aufgeloest {
        match r {
            Ok(v) if !v.url.is_empty() && crate::paths::is_bare_name(&v.filename) => {
                items.push(crate::download::Item {
                    url: v.url,
                    target: game_dir.join(folder_for(&v.filename)).join(&v.filename),
                    sha1: v.sha1,
                    size: v.size_bytes,
                });
            }
            _ => skipped.push(id),
        }
    }
    // Fuer die gesperrten Dateien Name, Pruefsumme und Download-Seite holen --
    // damit der Nutzer sie gezielt laden und der Launcher sie danach selbst
    // einsortieren kann. Scheitert das, bleibt wenigstens die Kennung.
    let skipped: Vec<crate::curseforge::BlockedFile> = stream::iter(skipped)
        .map(|id| async move {
            crate::curseforge::blocked_file(&id).await.unwrap_or_else(|_| {
                let (m, f) = id.split_once(':').unwrap_or((id.as_str(), ""));
                crate::curseforge::BlockedFile {
                    title: format!("CurseForge-Projekt {m}"),
                    filename: String::new(),
                    sha1: None,
                    size: 0,
                    page_url: format!("https://www.curseforge.com/projects/{m}{}", if f.is_empty() { String::new() } else { format!("?file={f}") }),
                }
            })
        })
        .buffer_unordered(4)
        .collect()
        .await;

    let prefix = format!("{}/", manifest.overrides.trim_matches('/'));
    super::discard_on_err(&instance.id, super::extract_overrides(path, &game_dir, &[prefix.as_str()]))?;
    Ok((instance, items, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(json: &str) -> Manifest {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn loader_wird_aus_der_kennung_gelesen() {
        let m = manifest(r#"{"minecraft":{"version":"1.20.1","modLoaders":[
            {"id":"fabric-0.15.0","primary":false},{"id":"forge-47.2.0","primary":true}]},
            "files":[{"projectID":1,"fileID":2}]}"#);
        assert_eq!(loader_of(&m), ("forge".into(), Some("47.2.0".into())));
        assert_eq!(m.overrides, "overrides");
        assert!(m.files[0].required);

        let n = manifest(r#"{"minecraft":{"version":"1.21.1","modLoaders":[{"id":"neoforge-21.1.77"}]}}"#);
        assert_eq!(loader_of(&n), ("neoforge".into(), Some("21.1.77".into())));
        let v = manifest(r#"{"minecraft":{"version":"1.21.1"}}"#);
        assert_eq!(loader_of(&v).0, "vanilla");
    }

    #[test]
    fn dateien_landen_im_passenden_ordner() {
        assert_eq!(folder_for("sodium.jar"), "mods");
        assert_eq!(folder_for("Faithful.ZIP"), "resourcepacks");
    }
}
