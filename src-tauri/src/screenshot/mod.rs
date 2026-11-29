//! Screenshots einer Instanz: auflisten, als Vorschau laden, loeschen.
//!
//! Minecraft legt F2-Bilder in `screenshots/` ab. Der Launcher zeigt sie als
//! Galerie; Vorschauen gehen als Data-URL ans Frontend (kein Asset-Protokoll noetig).

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

/// Groesser als das wird nicht als Vorschau geladen (Speicher im Webview).
const MAX_PREVIEW_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Screenshot {
    /// Dateiname in `screenshots/` (zugleich die ID).
    pub file: String,
    pub size_bytes: u64,
    /// Aufnahmezeit (Unix-Sekunden), 0 wenn unbekannt.
    pub modified: u64,
}

fn dir(instance_id: &str) -> Result<std::path::PathBuf> {
    Ok(paths::instance_game_dir(instance_id)?.join("screenshots"))
}

fn mime(file: &str) -> Option<&'static str> {
    let l = file.to_ascii_lowercase();
    if l.ends_with(".png") {
        Some("image/png")
    } else if l.ends_with(".jpg") || l.ends_with(".jpeg") {
        Some("image/jpeg")
    } else {
        None
    }
}

/// Neueste zuerst.
pub fn list(instance_id: &str) -> Result<Vec<Screenshot>> {
    let d = dir(instance_id)?;
    let Ok(rd) = std::fs::read_dir(&d) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if !ft.is_file() {
            continue; // Ordner und Symlinks ignorieren
        }
        let file = e.file_name().to_string_lossy().into_owned();
        if mime(&file).is_none() {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        out.push(Screenshot { file, size_bytes: meta.len(), modified });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| b.file.cmp(&a.file)));
    Ok(out)
}

/// Ein Screenshot samt Instanz, für die Galerie über alle Instanzen.
#[derive(Debug, Clone, Serialize)]
pub struct Shot {
    pub instance_id: String,
    #[serde(flatten)]
    pub shot: Screenshot,
}

/// Alle Screenshots aller Java-Instanzen, neueste zuerst.
pub fn list_all() -> Result<Vec<Shot>> {
    let mut out: Vec<Shot> = Vec::new();
    for inst in crate::instance::list()? {
        for shot in list(&inst.id).unwrap_or_default() {
            out.push(Shot { instance_id: inst.id.clone(), shot });
        }
    }
    out.sort_by(|a, b| b.shot.modified.cmp(&a.shot.modified).then_with(|| b.shot.file.cmp(&a.shot.file)));
    Ok(out)
}

fn file_path(instance_id: &str, file: &str) -> Result<std::path::PathBuf> {
    if mime(file).is_none() {
        return Err(Error::other("Das ist kein Bild"));
    }
    let p = paths::safe_join(&dir(instance_id)?, file)?;
    let meta = std::fs::symlink_metadata(&p).map_err(|_| Error::not_found("Diesen Screenshot gibt es nicht"))?;
    if !meta.is_file() {
        return Err(Error::not_found("Diesen Screenshot gibt es nicht"));
    }
    Ok(p)
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

/// Das Bild als `data:`-URL.
pub fn preview(instance_id: &str, file: &str) -> Result<String> {
    let p = file_path(instance_id, file)?;
    let size = std::fs::metadata(&p)?.len();
    if size > MAX_PREVIEW_BYTES {
        return Err(Error::other("Der Screenshot ist zu gross für die Vorschau"));
    }
    let data = std::fs::read(&p)?;
    Ok(format!("data:{};base64,{}", mime(file).unwrap_or("image/png"), base64(&data)))
}

pub fn delete(instance_id: &str, file: &str) -> Result<()> {
    std::fs::remove_file(file_path(instance_id, file)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("shot-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&dir(&id).unwrap()).unwrap();
        id
    }

    #[test]
    fn base64_stimmt_mit_bekannten_werten() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn liste_zeigt_nur_bilder_neueste_zuerst() {
        let id = temp("liste");
        let d = dir(&id).unwrap();
        std::fs::write(d.join("a.png"), [1u8; 10]).unwrap();
        std::fs::write(d.join("b.JPG"), [1u8; 20]).unwrap();
        std::fs::write(d.join("notiz.txt"), b"x").unwrap();
        std::fs::create_dir(d.join("ordner.png")).unwrap();
        let l = list(&id).unwrap();
        let mut namen: Vec<_> = l.iter().map(|s| s.file.as_str()).collect();
        namen.sort();
        assert_eq!(namen, ["a.png", "b.JPG"]);
        assert_eq!(list("shot-gibt-es-nicht").unwrap().len(), 0);
    }

    #[test]
    fn vorschau_und_loeschen_lehnen_pfadtricks_ab() {
        let id = temp("pfad");
        std::fs::write(dir(&id).unwrap().join("x.png"), b"abc").unwrap();
        assert_eq!(preview(&id, "x.png").unwrap(), "data:image/png;base64,YWJj");
        assert!(preview(&id, "../x.png").is_err());
        assert!(preview(&id, "..\\x.png").is_err());
        assert!(delete(&id, "notiz.txt").is_err());
        delete(&id, "x.png").unwrap();
        assert!(delete(&id, "x.png").is_err());
    }
}
