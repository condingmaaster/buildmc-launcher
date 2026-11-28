//! Speicherverbrauch einer Instanz: Ordnergroessen anzeigen, Logs und
//! Absturzberichte aufraeumen. Weltdaten, Mods und Einstellungen bleiben unangetastet.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageEntry {
    /// Ordnername im Spielverzeichnis (zugleich die ID).
    pub folder: String,
    pub size_bytes: u64,
    pub files: u64,
    /// Gefahrlos aufraeumbar (Logs, Absturzberichte, Cache).
    pub cleanable: bool,
}

/// Ordner, die ohne Datenverlust geleert werden duerfen.
const CLEANABLE: &[&str] = &["logs", "crash-reports", ".mixin.out"];

fn measure(p: &std::path::Path) -> (u64, u64) {
    let Ok(meta) = std::fs::symlink_metadata(p) else { return (0, 0) };
    if meta.is_file() {
        return (meta.len(), 1);
    }
    if !meta.is_dir() {
        return (0, 0);
    }
    let (mut size, mut files) = (0, 0);
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let (s, f) = measure(&e.path());
            size += s;
            files += f;
        }
    }
    (size, files)
}

pub fn usage(instance_id: &str) -> Result<Vec<StorageEntry>> {
    let game = paths::instance_game_dir(instance_id)?;
    let Ok(rd) = std::fs::read_dir(&game) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    let mut loose = (0u64, 0u64);
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let (size, files) = measure(&e.path());
        if ft.is_dir() {
            out.push(StorageEntry {
                cleanable: CLEANABLE.contains(&name.as_str()),
                folder: name,
                size_bytes: size,
                files,
            });
        } else {
            loose.0 += size;
            loose.1 += files;
        }
    }
    if loose.1 > 0 {
        out.push(StorageEntry { folder: String::new(), size_bytes: loose.0, files: loose.1, cleanable: false });
    }
    out.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.folder.cmp(&b.folder)));
    Ok(out)
}

/// Leert einen aufraeumbaren Ordner (der Ordner selbst bleibt). Gibt die freigegebenen Bytes zurueck.
pub fn clean(instance_id: &str, folder: &str) -> Result<u64> {
    if !CLEANABLE.contains(&folder) {
        return Err(Error::other("Dieser Ordner darf nicht aufgeraeumt werden"));
    }
    let dir = paths::instance_game_dir(instance_id)?.join(folder);
    // Ein Link statt eines Ordners koennte auf fremde Daten zeigen.
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.file_type().is_symlink() => {
            return Err(Error::other("Dieser Ordner ist eine Verknuepfung und wird nicht aufgeraeumt"));
        }
        _ => {}
    }
    let Ok(rd) = std::fs::read_dir(&dir) else { return Ok(0) };
    let mut freed = 0;
    for e in rd.flatten() {
        let p = e.path();
        // Die laufende latest.log wird nie angefasst (nur bei gestoppter Instanz aufgerufen,
        // trotzdem lieber behalten, damit die Konsole nicht ins Leere zeigt).
        if folder == "logs" && e.file_name() == "latest.log" {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        let (size, _) = measure(&p);
        let ok = if ft.is_dir() && !ft.is_symlink() { std::fs::remove_dir_all(&p).is_ok() } else { std::fs::remove_file(&p).is_ok() };
        if ok {
            freed += size;
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("stor-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap()).unwrap();
        id
    }

    #[test]
    fn verbrauch_summiert_und_sortiert() {
        let id = temp("use");
        let g = paths::instance_game_dir(&id).unwrap();
        paths::ensure_dir(&g.join("mods")).unwrap();
        paths::ensure_dir(&g.join("logs")).unwrap();
        std::fs::write(g.join("mods").join("a.jar"), vec![0u8; 500]).unwrap();
        std::fs::write(g.join("logs").join("x.log"), b"abc").unwrap();
        std::fs::write(g.join("options.txt"), b"12").unwrap();
        let u = usage(&id).unwrap();
        assert_eq!(u[0].folder, "mods");
        assert_eq!(u[0].size_bytes, 500);
        assert!(u.iter().find(|e| e.folder == "logs").unwrap().cleanable);
        assert!(!u[0].cleanable);
        let lose = u.iter().find(|e| e.folder.is_empty()).unwrap();
        assert_eq!((lose.size_bytes, lose.files), (2, 1));
    }

    #[test]
    fn aufraeumen_leert_nur_erlaubte_ordner() {
        let id = temp("clean");
        let g = paths::instance_game_dir(&id).unwrap();
        paths::ensure_dir(&g.join("logs")).unwrap();
        paths::ensure_dir(&g.join("saves")).unwrap();
        std::fs::write(g.join("logs").join("old.log.gz"), vec![0u8; 100]).unwrap();
        std::fs::write(g.join("logs").join("latest.log"), b"live").unwrap();
        std::fs::write(g.join("saves").join("w.dat"), b"x").unwrap();
        assert_eq!(clean(&id, "logs").unwrap(), 100);
        assert!(g.join("logs").join("latest.log").exists());
        assert!(!g.join("logs").join("old.log.gz").exists());
        assert!(clean(&id, "saves").is_err());
        assert!(clean(&id, "../saves").is_err());
        assert!(g.join("saves").join("w.dat").exists());
    }
}
