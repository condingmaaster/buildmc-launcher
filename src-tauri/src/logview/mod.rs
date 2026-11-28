//! Protokoll-Betrachter: `logs/` und `crash-reports/` einer Instanz auflisten und
//! lesen (nur lesend). `.log.gz` wird entpackt, gelesen wird hoechstens das Ende
//! einer Datei, damit riesige Logs die Oberflaeche nicht lahmlegen.

use std::io::Read;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

const MAX_LESEN: u64 = 1024 * 1024;
const MAX_GZ_ROH: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogFile {
    /// "logs" oder "crash-reports".
    pub folder: String,
    pub file: String,
    pub size_bytes: u64,
    pub modified: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogContent {
    pub text: String,
    /// true, wenn nur das Ende der Datei gezeigt wird.
    pub truncated: bool,
}

fn folder_dir(instance_id: &str, folder: &str) -> Result<std::path::PathBuf> {
    match folder {
        "logs" | "crash-reports" => Ok(paths::instance_game_dir(instance_id)?.join(folder)),
        _ => Err(Error::other("Unbekannter Protokollordner")),
    }
}

fn gueltig(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    !name.starts_with('.') && (l.ends_with(".log") || l.ends_with(".log.gz") || l.ends_with(".txt"))
}

pub fn list(instance_id: &str) -> Result<Vec<LogFile>> {
    let mut out = Vec::new();
    for folder in ["logs", "crash-reports"] {
        let Ok(rd) = std::fs::read_dir(folder_dir(instance_id, folder)?) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let file = e.file_name().to_string_lossy().into_owned();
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
            out.push(LogFile { folder: folder.into(), file, size_bytes: meta.len(), modified });
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.file.cmp(&b.file)));
    Ok(out)
}

fn tail(mut bytes: Vec<u8>, gekuerzt: bool) -> LogContent {
    let mut truncated = gekuerzt;
    if bytes.len() as u64 > MAX_LESEN {
        bytes.drain(..bytes.len() - MAX_LESEN as usize);
        truncated = true;
    }
    let mut text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
    if truncated {
        // Angeschnittene erste Zeile weglassen.
        if let Some(i) = text.find('\n') {
            text.drain(..=i);
        }
    }
    LogContent { text, truncated }
}

pub fn read(instance_id: &str, folder: &str, file: &str) -> Result<LogContent> {
    if file.contains(['/', '\\']) || file.contains("..") || !gueltig(file) {
        return Err(Error::other("Ungueltiger Dateiname"));
    }
    let p = folder_dir(instance_id, folder)?.join(file);
    let meta = std::fs::symlink_metadata(&p)?;
    if !meta.is_file() {
        return Err(Error::other("Das ist keine Protokolldatei"));
    }
    let gz = file.to_ascii_lowercase().ends_with(".gz");
    let mut f = std::fs::File::open(&p)?;
    if gz {
        // Das ENDE zaehlt (dort steht der Absturz): streamen, nur den letzten Teil behalten;
        // gesamt begrenzt (Zip-Bombe).
        let mut d = flate2::read::GzDecoder::new(f).take(MAX_GZ_ROH);
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 65536];
        let mut gesamt = 0u64;
        loop {
            let n = d.read(&mut chunk).map_err(|_| Error::other("Die Datei laesst sich nicht entpacken"))?;
            if n == 0 {
                break;
            }
            gesamt += n as u64;
            buf.extend_from_slice(&chunk[..n]);
            if buf.len() as u64 > MAX_LESEN * 2 {
                buf.drain(..buf.len() - MAX_LESEN as usize);
            }
        }
        return Ok(tail(buf, gesamt > MAX_LESEN));
    }
    use std::io::{Seek, SeekFrom};
    let len = meta.len();
    let gekuerzt = len > MAX_LESEN;
    if gekuerzt {
        f.seek(SeekFrom::Start(len - MAX_LESEN))?;
    }
    let mut buf = Vec::new();
    f.take(MAX_LESEN).read_to_end(&mut buf)?;
    Ok(tail(buf, gekuerzt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("logv-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap().join("logs")).unwrap();
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap().join("crash-reports")).unwrap();
        id
    }

    #[test]
    fn liste_und_lesen_inklusive_gz() {
        let id = temp("gz");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("logs/latest.log"), "zeile1\nzeile2\n").unwrap();
        std::fs::write(g.join("logs/andere.dat"), "x").unwrap();
        std::fs::write(g.join("crash-reports/crash-1.txt"), "Absturz").unwrap();
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(b"alt\n").unwrap();
        std::fs::write(g.join("logs/2025-01-01-1.log.gz"), enc.finish().unwrap()).unwrap();
        let l = list(&id).unwrap();
        assert_eq!(l.len(), 3);
        assert_eq!(read(&id, "logs", "latest.log").unwrap().text, "zeile1\nzeile2\n");
        assert_eq!(read(&id, "logs", "2025-01-01-1.log.gz").unwrap().text, "alt\n");
        assert_eq!(read(&id, "crash-reports", "crash-1.txt").unwrap().text, "Absturz");
    }

    #[test]
    fn grosse_datei_zeigt_nur_das_ende_und_pfadtricks_scheitern() {
        let id = temp("gross");
        let g = paths::instance_game_dir(&id).unwrap();
        let mut s = String::new();
        for i in 0..200_000 {
            s.push_str(&format!("zeile {i}\n"));
        }
        std::fs::write(g.join("logs/latest.log"), &s).unwrap();
        let c = read(&id, "logs", "latest.log").unwrap();
        assert!(c.truncated);
        assert!(c.text.len() as u64 <= MAX_LESEN);
        assert!(c.text.ends_with("zeile 199999\n"));
        assert!(c.text.starts_with("zeile "));
        assert!(read(&id, "logs", "../x.log").is_err());
        assert!(read(&id, "mods", "latest.log").is_err());
        assert!(read(&id, "logs", "latest.dat").is_err());
    }
}
