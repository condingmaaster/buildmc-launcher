//! Ressourcen- und Shaderpakete einer Instanz: auflisten, Aktiv-Status, loeschen.
//!
//! Minecraft haelt die aktiven Ressourcenpakete in `options.txt`
//! (`resourcePacks:["vanilla","file/Name.zip"]`), Iris die Shader in
//! `config/iris.properties` (`shaderPack=Name.zip`). Beides wird nur gelesen.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackFile {
    /// Datei- oder Ordnername (zugleich die ID).
    pub file: String,
    /// "resource" oder "shader".
    pub kind: String,
    pub size_bytes: u64,
    pub modified: u64,
    /// In den Spieleinstellungen aktiviert (soweit lesbar).
    pub active: bool,
}

fn folder(kind: &str) -> Result<&'static str> {
    match kind {
        "resource" => Ok("resourcepacks"),
        "shader" => Ok("shaderpacks"),
        _ => Err(Error::other("Unbekannte Paketart")),
    }
}

/// Namen der aktivierten Ressourcenpakete aus dem Inhalt der `options.txt`.
pub fn active_resource_packs(options: &str) -> Vec<String> {
    let Some(line) = options.lines().find_map(|l| l.strip_prefix("resourcePacks:")) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(line.trim())
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.strip_prefix("file/").unwrap_or(&p).to_string())
        .collect()
}

/// Name des aktiven Shaderpakets aus `iris.properties`.
pub fn active_shader(props: &str) -> Option<String> {
    props
        .lines()
        .find_map(|l| l.trim().strip_prefix("shaderPack="))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v != "(internal)" && v != "(off)")
}

fn size_of(p: &std::path::Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(p) else { return 0 };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            total += size_of(&e.path());
        }
    }
    total
}

pub fn list(instance_id: &str, kind: &str) -> Result<Vec<PackFile>> {
    let game = paths::instance_game_dir(instance_id)?;
    let dir = game.join(folder(kind)?);
    let active: Vec<String> = if kind == "resource" {
        active_resource_packs(&std::fs::read_to_string(game.join("options.txt")).unwrap_or_default())
    } else {
        active_shader(&std::fs::read_to_string(game.join("config").join("iris.properties")).unwrap_or_default())
            .into_iter()
            .collect()
    };
    let Ok(rd) = std::fs::read_dir(&dir) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let file = e.file_name().to_string_lossy().into_owned();
        // Ordner sind erlaubt (entpackte Pakete), Versteckdateien nicht.
        if file.starts_with('.') || (ft.is_file() && !file.to_ascii_lowercase().ends_with(".zip")) {
            continue;
        }
        let modified = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        out.push(PackFile {
            active: active.iter().any(|a| a == &file),
            size_bytes: size_of(&e.path()),
            kind: kind.to_string(),
            file,
            modified,
        });
    }
    out.sort_by_key(|p| p.file.to_ascii_lowercase());
    Ok(out)
}

pub fn delete(instance_id: &str, kind: &str, file: &str) -> Result<()> {
    let dir = paths::instance_game_dir(instance_id)?.join(folder(kind)?);
    let p = paths::safe_join(&dir, file)?;
    let meta = std::fs::symlink_metadata(&p).map_err(|_| Error::not_found("Dieses Paket gibt es nicht"))?;
    if meta.is_dir() {
        std::fs::remove_dir_all(&p)?;
    } else {
        std::fs::remove_file(&p)?;
    }
    // Die Liste der installierten Shader im Instanzprofil nachfuehren.
    if kind == "shader" {
        if let Ok(mut inst) = crate::instance::load(instance_id) {
            if inst.shader_packs.iter().any(|s| s == file) {
                inst.shader_packs.retain(|s| s != file);
                // Datei ist schon weg: ein Fehlschlag beim Nachfuehren der Liste meldet kein Scheitern.
                let _ = crate::instance::save(&inst);
            }
        }
    }
    Ok(())
}

const MAX_PAKET: u64 = 2 * 1024 * 1024 * 1024;

/// Kopiert ein gewaehltes .zip als Ressourcen-/Shaderpaket in die Instanz. Bestehende
/// Pakete werden nie ueberschrieben (Name bekommt " (2)" usw.); gibt den Zielnamen zurueck.
pub fn add(instance_id: &str, kind: &str, source: &str) -> Result<String> {
    let dir = paths::instance_game_dir(instance_id)?.join(folder(kind)?);
    let src = std::path::Path::new(source);
    let meta = std::fs::symlink_metadata(src).map_err(|_| Error::not_found("Die Datei gibt es nicht"))?;
    if !meta.is_file() {
        return Err(Error::other("Bitte eine .zip-Datei waehlen"));
    }
    if meta.len() > MAX_PAKET {
        return Err(Error::other("Die Datei ist zu gross (hoechstens 2 GB)"));
    }
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !name.to_ascii_lowercase().ends_with(".zip") || name.starts_with('.') || !paths::is_bare_name(&name) {
        return Err(Error::other("Bitte eine .zip-Datei waehlen"));
    }
    let mut magic = [0u8; 2];
    {
        use std::io::Read;
        let mut f = std::fs::File::open(src)?;
        if f.read_exact(&mut magic).is_err() || &magic != b"PK" {
            return Err(Error::other("Das ist keine gueltige Zip-Datei"));
        }
    }
    paths::ensure_dir(&dir)?;
    let stem = &name[..name.len() - 4];
    let mut ziel = name.clone();
    let mut n = 2;
    while dir.join(&ziel).exists() || std::fs::symlink_metadata(dir.join(&ziel)).is_ok() {
        ziel = format!("{stem} ({n}).zip");
        n += 1;
    }
    let teil = crate::store::tmp_name(&dir.join(format!(".{ziel}")));
    let res = std::fs::copy(src, &teil).and_then(|_| std::fs::rename(&teil, dir.join(&ziel)));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&teil);
        return Err(e.into());
    }
    Ok(ziel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("pack-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        let g = paths::instance_game_dir(&id).unwrap();
        paths::ensure_dir(&g.join("resourcepacks")).unwrap();
        paths::ensure_dir(&g.join("shaderpacks")).unwrap();
        id
    }

    #[test]
    fn aktive_pakete_werden_gelesen() {
        let o = "version:3\nresourcePacks:[\"vanilla\",\"file/Faithful.zip\"]\nlang:de_de\n";
        assert_eq!(active_resource_packs(o), ["vanilla", "Faithful.zip"]);
        assert!(active_resource_packs("lang:de").is_empty());
        assert!(active_resource_packs("resourcePacks:kaputt").is_empty());
        assert_eq!(active_shader("a=b\nshaderPack=BSL.zip\n").as_deref(), Some("BSL.zip"));
        assert_eq!(active_shader("shaderPack=(internal)"), None);
        assert_eq!(active_shader("x=1"), None);
    }

    #[test]
    fn liste_zeigt_zips_und_ordner_mit_aktivstatus() {
        let id = temp("liste");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("resourcepacks/Faithful.zip"), [1u8; 100]).unwrap();
        std::fs::write(g.join("resourcepacks/readme.txt"), b"x").unwrap();
        paths::ensure_dir(&g.join("resourcepacks/Entpackt")).unwrap();
        std::fs::write(g.join("resourcepacks/Entpackt/pack.mcmeta"), [1u8; 50]).unwrap();
        std::fs::write(g.join("options.txt"), "resourcePacks:[\"vanilla\",\"file/Faithful.zip\"]\n").unwrap();
        let l = list(&id, "resource").unwrap();
        assert_eq!(l.len(), 2);
        let f = l.iter().find(|p| p.file == "Faithful.zip").unwrap();
        assert!(f.active && f.size_bytes == 100);
        let e = l.iter().find(|p| p.file == "Entpackt").unwrap();
        assert!(!e.active && e.size_bytes == 50);
        assert!(list(&id, "unsinn").is_err());
    }

    #[test]
    fn loeschen_lehnt_pfadtricks_ab_und_entfernt_pakete() {
        let id = temp("loeschen");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("shaderpacks/BSL.zip"), b"z").unwrap();
        std::fs::write(g.join("options.txt"), b"wichtig").unwrap();
        assert!(delete(&id, "shader", "../options.txt").is_err());
        assert!(g.join("options.txt").exists());
        delete(&id, "shader", "BSL.zip").unwrap();
        assert!(!g.join("shaderpacks/BSL.zip").exists());
        assert!(delete(&id, "shader", "BSL.zip").is_err());
    }

    #[test]
    fn hinzufuegen_kopiert_ohne_zu_ueberschreiben_und_prueft_zip() {
        let id = temp("add");
        let g = paths::instance_game_dir(&id).unwrap();
        let q = g.join("quelle");
        paths::ensure_dir(&q).unwrap();
        std::fs::write(q.join("Faithful.zip"), b"PKxyz").unwrap();
        std::fs::write(q.join("falsch.zip"), b"nix").unwrap();
        std::fs::write(q.join("a.txt"), b"PK").unwrap();
        let src = q.join("Faithful.zip").to_string_lossy().into_owned();
        assert_eq!(add(&id, "resource", &src).unwrap(), "Faithful.zip");
        assert_eq!(add(&id, "resource", &src).unwrap(), "Faithful (2).zip");
        assert_eq!(std::fs::read(g.join("resourcepacks/Faithful.zip")).unwrap(), b"PKxyz");
        assert!(add(&id, "resource", &q.join("falsch.zip").to_string_lossy()).is_err());
        assert!(add(&id, "resource", &q.join("a.txt").to_string_lossy()).is_err());
        assert!(add(&id, "resource", &q.to_string_lossy()).is_err());
        assert!(add(&id, "unsinn", &src).is_err());
        assert!(!std::fs::read_dir(g.join("resourcepacks")).unwrap().flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".part")));
    }
}
