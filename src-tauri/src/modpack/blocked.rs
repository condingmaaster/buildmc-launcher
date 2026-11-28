//! Gesperrte CurseForge-Dateien: von Hand holen, automatisch einsortieren.
//!
//! Manche Autoren erlauben den Download nur ueber die CurseForge-Seite. Der
//! Launcher merkt sich diese Dateien je Instanz, zeigt sie mit Link an und
//! sucht danach im Downloads-Ordner nach ihnen -- erkannt am Dateinamen
//! oder, wenn der Browser umbenannt hat ("x (1).jar"), an Groesse und
//! SHA-1. Gefundene Dateien werden *kopiert*, nie verschoben: was im
//! Downloads-Ordner liegt, gehoert dem Nutzer.

use std::path::{Path, PathBuf};

use serde::Serialize;
use sha1::{Digest, Sha1};

use crate::curseforge::BlockedFile;
use crate::error::Result;

const FILE: &str = "blocked.json";

fn path(instance_id: &str) -> Result<PathBuf> {
    Ok(crate::paths::instance_dir(instance_id)?.join(FILE))
}

pub fn load(instance_id: &str) -> Vec<BlockedFile> {
    path(instance_id)
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(instance_id: &str, list: &[BlockedFile]) -> Result<()> {
    let p = path(instance_id)?;
    if list.is_empty() {
        let _ = std::fs::remove_file(p);
        return Ok(());
    }
    crate::store::write(&p, &list.to_vec())
}

/// Wo die Datei in der Instanz hingehoert.
pub fn folder_for(filename: &str) -> &'static str {
    if filename.to_ascii_lowercase().ends_with(".zip") { "resourcepacks" } else { "mods" }
}

#[derive(Debug, Serialize)]
pub struct Collected {
    /// Titel der gerade einsortierten Dateien.
    pub added: Vec<String>,
    pub remaining: Vec<BlockedFile>,
}

fn sha1_of(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(format!("{:x}", Sha1::digest(&bytes)))
}

/// Passt `candidate` zu `want`? Eine bekannte Pruefsumme muss stimmen --
/// ein gleichnamiger, aber anderer Stand (aeltere Fassung) zaehlt nicht.
fn matches(want: &BlockedFile, candidate: &Path) -> bool {
    let Ok(meta) = candidate.metadata() else { return false };
    if !meta.is_file() {
        return false;
    }
    let name = candidate.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let same_name = name == want.filename;
    let same_size = want.size > 0 && meta.len() == want.size;
    if !same_name && !same_size {
        return false;
    }
    match &want.sha1 {
        Some(h) => sha1_of(candidate).is_some_and(|c| c.eq_ignore_ascii_case(h)),
        None => same_name,
    }
}

/// Sucht in `dirs` nach den gesperrten Dateien und kopiert Treffer nach
/// `game_dir`. Gibt zurueck, was neu dazukam und was noch fehlt.
pub fn collect_from(list: &[BlockedFile], dirs: &[PathBuf], game_dir: &Path) -> (Vec<String>, Vec<BlockedFile>) {
    let candidates: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .collect();

    let mut added = Vec::new();
    let mut remaining = Vec::new();
    for want in list {
        if !crate::paths::is_bare_name(&want.filename) {
            remaining.push(want.clone());
            continue;
        }
        let target = game_dir.join(folder_for(&want.filename)).join(&want.filename);
        // Schon von Hand an die richtige Stelle gelegt? Dann ist es erledigt.
        if matches(want, &target) {
            added.push(want.title.clone());
            continue;
        }
        let found = candidates.iter().find(|c| matches(want, c));
        let copied = found.is_some_and(|src| {
            target.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok())
                && std::fs::copy(src, &target).is_ok()
        });
        if copied { added.push(want.title.clone()) } else { remaining.push(want.clone()) }
    }
    (added, remaining)
}

fn download_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = dirs::download_dir().into_iter().collect();
    if let Some(h) = dirs::home_dir() {
        for n in ["Downloads", "Download"] {
            let p = h.join(n);
            if p.is_dir() && !v.contains(&p) {
                v.push(p);
            }
        }
    }
    v
}

pub fn collect(instance_id: &str) -> Result<Collected> {
    let list = load(instance_id);
    if list.is_empty() {
        return Ok(Collected { added: Vec::new(), remaining: Vec::new() });
    }
    let game_dir = crate::instance::load(instance_id)?.game_dir()?;
    let (added, remaining) = collect_from(&list, &download_dirs(), &game_dir);
    if !added.is_empty() {
        save(instance_id, &remaining)?;
    }
    Ok(Collected { added, remaining })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("buildmc-blocked-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn want(filename: &str, bytes: &[u8]) -> BlockedFile {
        BlockedFile {
            title: filename.trim_end_matches(".jar").into(),
            filename: filename.into(),
            sha1: Some(format!("{:x}", Sha1::digest(bytes))),
            size: bytes.len() as u64,
            page_url: "https://www.curseforge.com/minecraft/mc-mods/x/download/1".into(),
        }
    }

    #[test]
    fn findet_auch_umbenannte_dateien_und_kopiert_nur() {
        let dl = tmp("dl");
        let game = tmp("game");
        std::fs::write(dl.join("optifine (1).jar"), b"echt").unwrap();
        std::fs::write(dl.join("jei.jar"), b"falscher stand").unwrap();
        let list = vec![want("optifine.jar", b"echt"), want("jei.jar", b"richtiger stand")];

        let (added, remaining) = collect_from(&list, &[dl.clone()], &game);
        assert_eq!(added, vec!["optifine"]);
        assert_eq!(remaining.len(), 1, "gleicher Name, falsche Pruefsumme zaehlt nicht");
        assert_eq!(std::fs::read(game.join("mods/optifine.jar")).unwrap(), b"echt");
        assert!(dl.join("optifine (1).jar").exists(), "Downloads bleiben unangetastet");
    }

    #[test]
    fn von_hand_eingelegt_gilt_als_erledigt() {
        let game = tmp("hand");
        std::fs::create_dir_all(game.join("resourcepacks")).unwrap();
        std::fs::write(game.join("resourcepacks/pack.zip"), b"zip").unwrap();
        let (added, remaining) = collect_from(&[want("pack.zip", b"zip")], &[], &game);
        assert_eq!(added.len(), 1);
        assert!(remaining.is_empty());
    }
}
