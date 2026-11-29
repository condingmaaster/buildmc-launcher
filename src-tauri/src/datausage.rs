//! Wo der Speicher bleibt: Größe der Bereiche im Datenordner des Launchers.
//!
//! Für die Einstellungen -- dort sieht man auf einen Blick, was Instanzen,
//! gemeinsame Spieldateien, Java und Sicherungen belegen, und kann den Teil
//! leeren, der sich ohne Verlust neu erzeugt (Cache, Protokolle, alte
//! Update- und Installer-Downloads).

use std::path::Path;

use serde::Serialize;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Serialize)]
pub struct Part {
    pub key: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    pub bytes: u64,
    /// Lässt sich ohne Datenverlust leeren.
    pub cleanable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub root: String,
    pub total: u64,
    pub parts: Vec<Part>,
}

/// (Schlüssel, Ordner, Beschriftung, Erklärung, leerbar)
const PARTS: &[(&str, &str, &str, &str, bool)] = &[
    ("instances", "instances", "Instanzen", "Welten, Mods, Einstellungen deiner Java-Instanzen", false),
    ("bedrock", "bedrock-instances", "Bedrock-Instanzen", "Daten der Bedrock-Instanzen", false),
    ("game", "", "Spieldateien", "Versionen, Bibliotheken und Ressourcen -- werden bei Bedarf neu geladen", false),
    ("java", "jdks", "Java", "Vom Launcher geladene Java-Laufzeiten", false),
    ("snapshots", "snapshots", "Sicherungen", "Automatische und eigene Sicherungen", false),
    ("trash", "trash", "Papierkorb", "Gelöschte Instanzen, wiederherstellbar in der Bibliothek", false),
    ("rust", "rust-edition", "Horizon", "Dateien der Rust-Edition", false),
    ("cache", "cache", "Cache", "Zwischengespeicherte Suchergebnisse und Bilder", true),
    ("logs", "logs", "Protokolle", "Protokolle des Launchers und Installer-Logs", true),
    ("downloads", "updates", "Alte Downloads", "Heruntergeladene Updates und Installer", true),
];

/// Ordner, die zu „Spieldateien“ zusammengefasst werden.
const GAME_DIRS: &[&str] = &["versions", "libraries", "assets", "natives"];
/// Weitere Ordner, die zu „Alte Downloads“ zählen.
const DOWNLOAD_DIRS: &[&str] = &["updates", "installer"];

fn size_of(p: &Path) -> u64 {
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

/// Lose `.log`-Dateien direkt im Datenordner (Installer-Ausgaben).
fn loose_logs(root: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(root)
        .map(|rd| rd.flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "log"))
            .collect())
        .unwrap_or_default()
}

pub fn overview() -> Result<Overview> {
    let root = crate::paths::root()?;
    let parts: Vec<Part> = PARTS.iter().map(|&(key, dir, label, detail, cleanable)| {
        let bytes = match key {
            "game" => GAME_DIRS.iter().map(|d| size_of(&root.join(d))).sum(),
            "downloads" => DOWNLOAD_DIRS.iter().map(|d| size_of(&root.join(d))).sum(),
            "logs" => size_of(&root.join(dir)) + loose_logs(&root).iter().map(|p| size_of(p)).sum::<u64>(),
            _ => size_of(&root.join(dir)),
        };
        Part { key, label, detail, bytes, cleanable }
    }).filter(|p| p.bytes > 0 || p.cleanable).collect();
    Ok(Overview {
        root: root.to_string_lossy().into_owned(),
        total: size_of(&root),
        parts,
    })
}

/// Leert einen leerbaren Bereich und meldet die freigegebenen Bytes.
pub fn clean(key: &str) -> Result<u64> {
    let root = crate::paths::root()?;
    let targets: Vec<std::path::PathBuf> = match key {
        "cache" => vec![root.join("cache")],
        "logs" => {
            let mut v = vec![root.join("logs")];
            v.extend(loose_logs(&root));
            v
        }
        "downloads" => DOWNLOAD_DIRS.iter().map(|d| root.join(d)).collect(),
        _ => return Err(Error::other("Dieser Bereich lässt sich nicht leeren")),
    };
    let mut freed = 0;
    for t in targets {
        // Links nie folgen: zeigt `cache` auf einen Ordner woanders, wird dort
        // nichts gelöscht.
        let Ok(meta) = std::fs::symlink_metadata(&t) else { continue };
        if meta.is_file() {
            let before = meta.len();
            if std::fs::remove_file(&t).is_ok() { freed += before; }
        } else if meta.is_dir() {
            // Den Ordner selbst behalten; was gerade benutzt wird, bleibt liegen.
            let Ok(read) = std::fs::read_dir(&t) else { continue };
            for e in read.flatten() {
                let p = e.path();
                let s = size_of(&p);
                let is_dir = e.file_type().is_ok_and(|ft| ft.is_dir());
                let ok = if is_dir { std::fs::remove_dir_all(&p).is_ok() } else { std::fs::remove_file(&p).is_ok() };
                if ok { freed += s; }
            }
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groesse_zaehlt_rekursiv() {
        let dir = std::env::temp_dir().join(format!("buildmc-du-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("x"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("a/b/y"), [0u8; 32]).unwrap();
        assert_eq!(size_of(&dir), 42);
        assert_eq!(size_of(&dir.join("fehlt")), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nur_leerbares_wird_geleert() {
        assert!(clean("instances").is_err());
        assert!(clean("trash").is_err());
    }
}
