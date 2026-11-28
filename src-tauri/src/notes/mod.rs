//! Notizen je Instanz (`buildmc-notizen.md` im Instanzordner): Gedaechtnisstuetze
//! fuer Koordinaten, Rezepte, Mod-Ideen. Speichern ist atomar, Verknuepfungen werden abgelehnt.

use crate::error::{Error, Result};
use crate::paths;

const FILE: &str = "buildmc-notizen.md";
const MAX_BYTES: usize = 256 * 1024;

fn file(instance_id: &str) -> Result<std::path::PathBuf> {
    Ok(paths::instance_dir(instance_id)?.join(FILE))
}

pub fn get(instance_id: &str) -> Result<String> {
    let p = file(instance_id)?;
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.file_type().is_symlink() => Err(Error::other("Die Notizdatei ist eine Verknuepfung")),
        Ok(m) if m.len() as usize > MAX_BYTES * 2 => Err(Error::other("Die Notizdatei ist zu gross")),
        Ok(_) => Ok(String::from_utf8_lossy(&std::fs::read(&p)?).trim_start_matches('\u{feff}').to_string()),
        Err(_) => Ok(String::new()),
    }
}

pub fn save(instance_id: &str, text: &str) -> Result<()> {
    if text.len() > MAX_BYTES {
        return Err(Error::other("Die Notizen sind zu lang (hoechstens 256 KB)"));
    }
    let p = file(instance_id)?;
    if let Ok(m) = std::fs::symlink_metadata(&p) {
        if m.file_type().is_symlink() {
            return Err(Error::other("Die Notizdatei ist eine Verknuepfung"));
        }
    }
    if text.is_empty() {
        let _ = std::fs::remove_file(&p);
        return Ok(());
    }
    let dir = paths::instance_dir(instance_id)?;
    paths::ensure_dir(&dir)?;
    let tmp = dir.join(format!("{FILE}.{}.part", std::process::id()));
    std::fs::write(&tmp, text)?;
    if let Err(e) = std::fs::rename(&tmp, &p) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("note-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&paths::instance_dir(&id).unwrap()).unwrap();
        id
    }

    #[test]
    fn speichern_und_lesen() {
        let id = temp("rt");
        assert_eq!(get(&id).unwrap(), "");
        save(&id, "Basis: 100 64 -200 \u{1F3E0}").unwrap();
        assert_eq!(get(&id).unwrap(), "Basis: 100 64 -200 \u{1F3E0}");
        save(&id, "").unwrap();
        assert_eq!(get(&id).unwrap(), "");
        assert!(!file(&id).unwrap().exists());
    }

    #[test]
    fn zu_lang_wird_abgelehnt_und_nichts_ueberschrieben() {
        let id = temp("big");
        save(&id, "alt").unwrap();
        assert!(save(&id, &"x".repeat(MAX_BYTES + 1)).is_err());
        assert_eq!(get(&id).unwrap(), "alt");
    }
}
