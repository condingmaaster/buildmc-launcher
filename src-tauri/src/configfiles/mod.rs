//! Konfigurationsdateien einer Instanz ansehen und bearbeiten (`config/` und
//! `options.txt`). Vor jedem Speichern wird die alte Fassung als
//! `<Datei>.buildmc-bak` aufgehoben und laesst sich wiederherstellen.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigFile {
    /// Pfad relativ zum Spielverzeichnis, mit `/` getrennt (zugleich die ID).
    pub path: String,
    pub size_bytes: u64,
    pub modified: u64,
    /// Es gibt eine Sicherung der Fassung vor dem letzten Speichern.
    pub has_backup: bool,
}

const EXT: &[&str] = &["toml", "json", "json5", "properties", "cfg", "txt", "yaml", "yml", "conf", "ini"];
const BACKUP_EXT: &str = "buildmc-bak";
const MAX_BYTES: u64 = 512 * 1024;
const MAX_FILES: usize = 1000;
const MAX_DEPTH: usize = 6;

fn editable_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    !l.starts_with('.') && l.rsplit_once('.').is_some_and(|(_, e)| EXT.contains(&e))
}

fn backup_path(p: &std::path::Path) -> std::path::PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(".");
    s.push(BACKUP_EXT);
    s.into()
}

/// Loest einen relativen Pfad auf; erlaubt sind nur `options.txt` und Dateien
/// unter `config/`. Verknuepfungen entlang des Pfads werden abgelehnt.
fn resolve(instance_id: &str, rel: &str) -> Result<std::path::PathBuf> {
    let game = paths::instance_game_dir(instance_id)?;
    let parts: Vec<&str> = rel.split('/').collect();
    if !parts.iter().all(|p| paths::is_bare_name(p)) || !editable_name(parts[parts.len() - 1]) {
        return Err(Error::other("Diese Datei darf hier nicht bearbeitet werden"));
    }
    if !(rel == "options.txt" || (parts[0] == "config" && parts.len() > 1)) {
        return Err(Error::other("Nur options.txt und der config-Ordner sind erlaubt"));
    }
    let mut p = game;
    for (i, part) in parts.iter().enumerate() {
        p.push(part);
        let meta = std::fs::symlink_metadata(&p).map_err(|_| Error::not_found("Diese Datei gibt es nicht"))?;
        if meta.file_type().is_symlink() || (i + 1 < parts.len() && !meta.is_dir()) {
            return Err(Error::other("Diese Datei darf hier nicht bearbeitet werden"));
        }
    }
    Ok(p)
}

fn mtime(m: &std::fs::Metadata) -> u64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn walk(dir: &std::path::Path, rel: &str, depth: usize, out: &mut Vec<ConfigFile>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let sub = format!("{rel}/{name}");
        if ft.is_dir() {
            walk(&e.path(), &sub, depth + 1, out);
        } else if ft.is_file() && editable_name(&name) {
            let Ok(m) = e.metadata() else { continue };
            if m.len() > MAX_BYTES || out.len() >= MAX_FILES {
                continue;
            }
            out.push(ConfigFile {
                has_backup: backup_path(&e.path()).is_file(),
                path: sub,
                size_bytes: m.len(),
                modified: mtime(&m),
            });
        }
    }
}

pub fn list(instance_id: &str) -> Result<Vec<ConfigFile>> {
    let game = paths::instance_game_dir(instance_id)?;
    let mut out = Vec::new();
    if let Ok(m) = std::fs::symlink_metadata(game.join("options.txt")) {
        if m.is_file() {
            out.push(ConfigFile {
                path: "options.txt".into(),
                size_bytes: m.len(),
                modified: mtime(&m),
                has_backup: game.join(format!("options.txt.{BACKUP_EXT}")).is_file(),
            });
        }
    }
    walk(&game.join("config"), "config", 0, &mut out);
    out.sort_by_key(|f| f.path.to_ascii_lowercase());
    Ok(out)
}

pub fn read(instance_id: &str, rel: &str) -> Result<String> {
    let p = resolve(instance_id, rel)?;
    let meta = std::fs::metadata(&p)?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(Error::other("Die Datei ist zu gross zum Bearbeiten"));
    }
    let bytes = std::fs::read(&p)?;
    let text = String::from_utf8(bytes).map_err(|_| Error::other("Die Datei ist kein UTF-8-Text"))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

pub fn write(instance_id: &str, rel: &str, content: &str) -> Result<()> {
    if content.len() as u64 > MAX_BYTES {
        return Err(Error::other("Der Text ist zu gross"));
    }
    let p = resolve(instance_id, rel)?;
    if !std::fs::metadata(&p)?.is_file() {
        return Err(Error::other("Das ist keine Datei"));
    }
    let bak = backup_path(&p);
    if std::fs::read(&p).ok().as_deref() != Some(content.as_bytes()) {
        std::fs::copy(&p, &bak)?;
    }
    crate::loader::write_atomic(&p, content.as_bytes())
}

/// Stellt die Fassung vor dem letzten Speichern wieder her (die jetzige wird
/// dabei zur neuen Sicherung, das Zuruecknehmen laesst sich also umkehren).
pub fn restore(instance_id: &str, rel: &str) -> Result<()> {
    let p = resolve(instance_id, rel)?;
    let bak = backup_path(&p);
    let old = std::fs::read(&bak).map_err(|_| Error::not_found("Es gibt keine Sicherung"))?;
    let current = std::fs::read(&p)?;
    // Erst die jetzige Fassung sichern: scheitert ein Schritt, ist sie nie verloren.
    crate::loader::write_atomic(&bak, &current)?;
    crate::loader::write_atomic(&p, &old)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("cfg-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap().join("config").join("sub")).unwrap();
        id
    }

    #[test]
    fn listet_nur_textdateien_in_config_und_options() {
        let id = temp("list");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("options.txt"), b"a:1").unwrap();
        std::fs::write(g.join("level.dat"), b"x").unwrap();
        std::fs::write(g.join("config").join("sodium.json"), b"{}").unwrap();
        std::fs::write(g.join("config").join("sub").join("x.toml"), b"a=1").unwrap();
        std::fs::write(g.join("config").join("bild.png"), b"x").unwrap();
        std::fs::write(g.join("config").join("sodium.json.buildmc-bak"), b"{}").unwrap();
        let l: Vec<_> = list(&id).unwrap().into_iter().map(|f| f.path).collect();
        assert_eq!(l, ["config/sodium.json", "config/sub/x.toml", "options.txt"]);
    }

    #[test]
    fn speichern_sichert_und_stellt_wieder_her() {
        let id = temp("save");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("config").join("a.toml"), "alt=1").unwrap();
        assert_eq!(read(&id, "config/a.toml").unwrap(), "alt=1");
        write(&id, "config/a.toml", "neu=2").unwrap();
        assert_eq!(read(&id, "config/a.toml").unwrap(), "neu=2");
        assert!(list(&id).unwrap()[0].has_backup);
        restore(&id, "config/a.toml").unwrap();
        assert_eq!(read(&id, "config/a.toml").unwrap(), "alt=1");
        restore(&id, "config/a.toml").unwrap();
        assert_eq!(read(&id, "config/a.toml").unwrap(), "neu=2");
    }

    #[test]
    fn lehnt_fremde_pfade_ab() {
        let id = temp("pfad");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("servers.txt"), b"x").unwrap();
        std::fs::write(g.join("config").join("a.png"), b"x").unwrap();
        for bad in ["servers.txt", "../x.txt", "config/../servers.txt", "/etc/passwd", "config/a.png", "config", "config/nix.toml", ""] {
            assert!(read(&id, bad).is_err(), "{bad}");
            assert!(write(&id, bad, "x").is_err(), "{bad}");
        }
        assert_eq!(std::fs::read(g.join("servers.txt")).unwrap(), b"x");
    }

    #[test]
    fn binaer_und_zu_gross_werden_abgelehnt() {
        let id = temp("bin");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("config").join("b.json"), [0xff, 0xfe, 0x00]).unwrap();
        assert!(read(&id, "config/b.json").is_err());
        assert!(write(&id, "config/b.json", &"x".repeat(MAX_BYTES as usize + 1)).is_err());
    }
}
