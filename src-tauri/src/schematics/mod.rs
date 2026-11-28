//! Bauvorlagen (Schematics) einer Instanz: auflisten und loeschen.
//!
//! Litematica legt sie in `schematics/`, WorldEdit in
//! `config/worldedit/schematics/`. Gelesen wird nur die Dateiliste.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

const ENDUNGEN: [&str; 5] = [".litematic", ".schem", ".schematic", ".nbt", ".bp"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schematic {
    /// "litematica" oder "worldedit".
    pub source: String,
    pub file: String,
    pub size_bytes: u64,
    pub modified: u64,
}

fn dir_for(instance_id: &str, source: &str) -> Result<std::path::PathBuf> {
    let root = paths::instance_game_dir(instance_id)?;
    match source {
        "litematica" => Ok(root.join("schematics")),
        "worldedit" => Ok(root.join("config").join("worldedit").join("schematics")),
        _ => Err(Error::other("Unbekannte Quelle für Bauvorlagen")),
    }
}

fn gueltig(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    !name.starts_with('.') && ENDUNGEN.iter().any(|e| l.ends_with(e))
}

pub fn list(instance_id: &str) -> Result<Vec<Schematic>> {
    let mut out = Vec::new();
    for source in ["litematica", "worldedit"] {
        let Ok(rd) = std::fs::read_dir(dir_for(instance_id, source)?) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let file = e.file_name().to_string_lossy().into_owned();
            // Symlinks nie folgen, nur bekannte Dateiendungen.
            if !ft.is_file() || ft.is_symlink() || !gueltig(&file) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push(Schematic { source: source.into(), file, size_bytes: meta.len(), modified });
        }
    }
    out.sort_by_key(|s| (s.source.clone(), s.file.to_ascii_lowercase()));
    Ok(out)
}

pub fn delete(instance_id: &str, source: &str, file: &str) -> Result<()> {
    let p = paths::safe_join(&dir_for(instance_id, source)?, file)?;
    if !gueltig(file) {
        return Err(Error::other("Das ist keine Bauvorlage"));
    }
    let meta = std::fs::symlink_metadata(&p).map_err(|_| Error::not_found("Diese Bauvorlage gibt es nicht"))?;
    if !meta.is_file() {
        return Err(Error::other("Das ist keine Bauvorlage"));
    }
    std::fs::remove_file(&p)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("schem-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap()).unwrap();
        id
    }

    #[test]
    fn liste_findet_beide_ordner_und_filtert() {
        let id = temp("liste");
        let r = paths::instance_game_dir(&id).unwrap();
        paths::ensure_dir(&r.join("schematics")).unwrap();
        paths::ensure_dir(&r.join("config/worldedit/schematics")).unwrap();
        std::fs::write(r.join("schematics/Haus.litematic"), [1u8; 7]).unwrap();
        std::fs::write(r.join("schematics/notiz.txt"), b"x").unwrap();
        std::fs::write(r.join("config/worldedit/schematics/Turm.SCHEM"), [1u8; 3]).unwrap();
        let l = list(&id).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l.iter().find(|s| s.source == "litematica").unwrap().size_bytes, 7);
        assert!(l.iter().any(|s| s.source == "worldedit" && s.file == "Turm.SCHEM"));
    }

    #[test]
    fn loeschen_lehnt_pfadtricks_ab() {
        let id = temp("loeschen");
        let r = paths::instance_game_dir(&id).unwrap();
        paths::ensure_dir(&r.join("schematics")).unwrap();
        std::fs::write(r.join("schematics/a.litematic"), b"z").unwrap();
        std::fs::write(r.join("options.txt"), b"wichtig").unwrap();
        assert!(delete(&id, "litematica", "../options.txt").is_err());
        assert!(delete(&id, "sonstwas", "a.litematic").is_err());
        assert!(r.join("options.txt").exists());
        delete(&id, "litematica", "a.litematic").unwrap();
        assert!(!r.join("schematics/a.litematic").exists());
        assert!(delete(&id, "litematica", "a.litematic").is_err());
    }
}
