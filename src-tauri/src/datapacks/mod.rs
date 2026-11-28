//! Datenpakete der Welten einer Instanz: auflisten und loeschen.
//!
//! Liegen in `saves/<Welt>/datapacks/` als Zip oder entpackter Ordner.
//! Ob ein Paket in der Welt aktiviert ist, steht in `level.dat` (NBT) und
//! wird hier bewusst nicht gelesen.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataPack {
    pub world: String,
    /// Datei- oder Ordnername.
    pub file: String,
    pub size_bytes: u64,
    pub modified: u64,
}

fn size_of(p: &std::path::Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(p) else { return 0 };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| size_of(&e.path())).sum())
        .unwrap_or(0)
}

pub fn list(instance_id: &str) -> Result<Vec<DataPack>> {
    let saves = paths::instance_game_dir(instance_id)?.join("saves");
    let Ok(worlds) = std::fs::read_dir(&saves) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for w in worlds.flatten() {
        let Ok(wt) = w.file_type() else { continue };
        let world = w.file_name().to_string_lossy().into_owned();
        // Symlinks nie folgen; Zwischenordner der Wiederherstellung auslassen.
        if !wt.is_dir() || wt.is_symlink() || world.starts_with('.') {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(w.path().join("datapacks")) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let file = e.file_name().to_string_lossy().into_owned();
            if ft.is_symlink() || file.starts_with('.') || (ft.is_file() && !file.to_ascii_lowercase().ends_with(".zip")) {
                continue;
            }
            let modified = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push(DataPack { world: world.clone(), size_bytes: size_of(&e.path()), file, modified });
        }
    }
    out.sort_by_key(|d| (d.world.to_ascii_lowercase(), d.file.to_ascii_lowercase()));
    Ok(out)
}

pub fn delete(instance_id: &str, world: &str, file: &str) -> Result<()> {
    let saves = paths::instance_game_dir(instance_id)?.join("saves");
    let dir = paths::safe_join(&saves, world)?.join("datapacks");
    let p = paths::safe_join(&dir, file)?;
    let meta = std::fs::symlink_metadata(&p).map_err(|_| Error::not_found("Dieses Datenpaket gibt es nicht"))?;
    if meta.is_dir() {
        std::fs::remove_dir_all(&p)?;
    } else {
        std::fs::remove_file(&p)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("dpack-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap().join("saves")).unwrap();
        id
    }

    #[test]
    fn liste_findet_zips_und_ordner_je_welt() {
        let id = temp("liste");
        let s = paths::instance_game_dir(&id).unwrap().join("saves");
        paths::ensure_dir(&s.join("Welt1/datapacks/Entpackt")).unwrap();
        std::fs::write(s.join("Welt1/datapacks/a.zip"), [1u8; 10]).unwrap();
        std::fs::write(s.join("Welt1/datapacks/notiz.txt"), b"x").unwrap();
        std::fs::write(s.join("Welt1/datapacks/Entpackt/pack.mcmeta"), [1u8; 5]).unwrap();
        paths::ensure_dir(&s.join("Welt2")).unwrap();
        paths::ensure_dir(&s.join(".restore-x/datapacks")).unwrap();
        std::fs::write(s.join(".restore-x/datapacks/b.zip"), b"z").unwrap();
        let l = list(&id).unwrap();
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|d| d.world == "Welt1"));
        assert_eq!(l.iter().find(|d| d.file == "a.zip").unwrap().size_bytes, 10);
        assert_eq!(l.iter().find(|d| d.file == "Entpackt").unwrap().size_bytes, 5);
    }

    #[test]
    fn loeschen_lehnt_pfadtricks_ab() {
        let id = temp("loeschen");
        let s = paths::instance_game_dir(&id).unwrap().join("saves");
        paths::ensure_dir(&s.join("W/datapacks")).unwrap();
        std::fs::write(s.join("W/datapacks/a.zip"), b"z").unwrap();
        std::fs::write(s.join("W/level.dat"), b"wichtig").unwrap();
        assert!(delete(&id, "..", "x").is_err());
        assert!(delete(&id, "W", "../level.dat").is_err());
        assert!(s.join("W/level.dat").exists());
        delete(&id, "W", "a.zip").unwrap();
        assert!(!s.join("W/datapacks/a.zip").exists());
        assert!(delete(&id, "W", "a.zip").is_err());
    }
}
