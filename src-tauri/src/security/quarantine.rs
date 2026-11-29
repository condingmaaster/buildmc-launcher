//! Quarantäne: verdächtige Mods aus dem Spiel nehmen, ohne sie zu löschen.
//!
//! Die Datei wandert aus dem Mod-Ordner nach `quarantine/<id>/` im
//! Datenordner des Launchers -- dort lädt sie kein Spiel mehr. Daneben
//! liegt, woher sie kam, damit sie sich mit einem Klick zurücklegen lässt
//! (ein Fehlalarm soll nichts kosten) oder endgültig löschen.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub instance_id: String,
    pub instance_name: String,
    pub filename: String,
    pub sha1: String,
    pub reason: String,
    pub moved_at: String,
}

fn root() -> Result<PathBuf> {
    Ok(crate::paths::root()?.join("quarantine"))
}

fn meta_path(id: &str) -> Result<PathBuf> {
    Ok(crate::paths::safe_join(&root()?, id)?.join("eintrag.json"))
}

pub fn list() -> Vec<Entry> {
    let Ok(dir) = root() else { return Vec::new() };
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Entry> = read.flatten()
        .filter_map(|e| std::fs::read(e.path().join("eintrag.json")).ok())
        .filter_map(|raw| serde_json::from_slice(&raw).ok())
        .collect();
    out.sort_by(|a, b| b.moved_at.cmp(&a.moved_at));
    out
}

fn load(id: &str) -> Result<Entry> {
    let raw = std::fs::read(meta_path(id)?).map_err(|_| Error::not_found("Nicht in der Quarantäne"))?;
    Ok(serde_json::from_slice(&raw)?)
}

/// Verschiebt eine Mod in die Quarantäne. Nur bei gestopptem Spiel -- eine
/// geladene Jar lässt sich unter Windows nicht verschieben, und unter Linux
/// liefe sie weiter.
pub fn add(instance_id: &str, filename: &str, reason: &str) -> Result<Entry> {
    if crate::launch::process::is_running(instance_id) {
        return Err(Error::other("Erst das Spiel beenden, dann in die Quarantäne verschieben"));
    }
    let src = crate::paths::safe_join(&crate::mods::mods_dir(instance_id)?, filename)?;
    if !src.is_file() {
        return Err(Error::not_found("Datei nicht gefunden"));
    }
    let sha1 = super::sha1_of(&src)?;
    let id = uuid::Uuid::new_v4().to_string();
    let dir = root()?.join(&id);
    std::fs::create_dir_all(&dir)?;
    let entry = Entry {
        id: id.clone(),
        instance_id: instance_id.to_string(),
        instance_name: crate::instance::load(instance_id).map(|i| i.name).unwrap_or_default(),
        filename: filename.to_string(),
        sha1,
        reason: reason.to_string(),
        moved_at: crate::instance::now(),
    };
    // Erst der Eintrag, dann die Datei: scheitert das Verschieben, wird der
    // leere Eintrag wieder entfernt; scheitert danach nichts mehr, findet
    // man die Datei immer über ihren Eintrag.
    crate::store::write(&dir.join("eintrag.json"), &entry)?;
    // Endung neutralisieren, damit nichts die Datei versehentlich als Mod lädt.
    let dst = dir.join(format!("{filename}.quarantaene"));
    if let Err(e) = move_file(&src, &dst) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(entry)
}

/// `rename`, über Laufwerksgrenzen hinweg als Kopieren + Löschen. Lässt
/// sich das Original danach nicht löschen (unter Windows etwa gesperrt),
/// wird die Kopie wieder entfernt -- die Datei liegt nie an beiden Orten.
fn move_file(src: &std::path::Path, dst: &std::path::Path) -> Result<()> {
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    std::fs::copy(src, dst)?;
    if let Err(e) = std::fs::remove_file(src) {
        let _ = std::fs::remove_file(dst);
        return Err(e.into());
    }
    Ok(())
}

/// Legt die Datei zurück in ihren Mod-Ordner. Überschreibt nie.
pub fn restore(id: &str) -> Result<Entry> {
    let e = load(id)?;
    let dir = crate::paths::safe_join(&root()?, id)?;
    let src = dir.join(format!("{}.quarantaene", e.filename));
    let dst = crate::paths::safe_join(&crate::mods::mods_dir(&e.instance_id)?, &e.filename)?;
    if dst.exists() {
        return Err(Error::other(format!("Im Mod-Ordner liegt schon eine Datei „{}“", e.filename)));
    }
    move_file(&src, &dst)?;
    std::fs::remove_dir_all(&dir)?;
    Ok(e)
}

/// Löscht die Datei endgültig.
pub fn delete(id: &str) -> Result<()> {
    load(id)?;
    std::fs::remove_dir_all(crate::paths::safe_join(&root()?, id)?)?;
    Ok(())
}
