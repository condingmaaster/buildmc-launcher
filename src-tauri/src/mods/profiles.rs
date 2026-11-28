//! Mod-Profile: benannte Zustaende des Mod-Ordners (welche Mods an, welche aus).
//! Ein Profil merkt sich Dateinamen ohne `.disabled`; Anwenden schaltet nur um
//! (umbenennen), nichts wird geloescht oder geladen. Mods, die das Profil nicht
//! kennt, bleiben unveraendert.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

const FILE: &str = "buildmc-modprofile.json";
const MAX_PROFILES: usize = 32;
const MAX_NAME: usize = 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModProfile {
    pub name: String,
    pub on: Vec<String>,
    pub off: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    profiles: Vec<ModProfile>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ApplyResult {
    pub enabled: usize,
    pub disabled: usize,
    /// Dateien des Profils, die im Ordner nicht mehr liegen.
    pub missing: usize,
    /// Mods im Ordner, die das Profil nicht kennt (unveraendert gelassen).
    pub unknown: usize,
}

fn file(instance_id: &str) -> Result<std::path::PathBuf> {
    Ok(paths::instance_dir(instance_id)?.join(FILE))
}

fn load(instance_id: &str) -> Result<Store> {
    let p = file(instance_id)?;
    if let Ok(m) = std::fs::symlink_metadata(&p) {
        if m.file_type().is_symlink() {
            return Err(Error::other("Die Profildatei ist eine Verknuepfung"));
        }
    }
    // Eine vorhandene, aber unlesbare Datei darf nicht als leer gelten: das naechste
    // Speichern wuerde sonst alle Profile still ueberschreiben.
    match std::fs::read(&p) {
        Ok(raw) => serde_json::from_slice(&raw)
            .map_err(|_| Error::other("Die Profildatei ist beschaedigt (buildmc-modprofile.json)")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
        Err(e) => Err(e.into()),
    }
}

/// Serialisiert load-modify-save der Profildatei (parallele Befehle verlieren sonst Eintraege).
fn schreibsperre() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

fn base(filename: &str) -> &str {
    filename.strip_suffix(".disabled").unwrap_or(filename)
}

pub fn list(instance_id: &str) -> Result<Vec<ModProfile>> {
    let mut v = load(instance_id)?.profiles;
    v.sort_by_key(|p| p.name.to_lowercase());
    Ok(v)
}

/// Speichert den aktuellen Zustand unter `name` (ersetzt ein gleichnamiges Profil).
pub fn save_current(instance_id: &str, name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(|c| c.is_control()) {
        return Err(Error::other("Der Profilname ist leer, zu lang oder enthaelt Steuerzeichen"));
    }
    let mods = super::list(instance_id)?;
    let mut prof = ModProfile { name: name.to_string(), ..Default::default() };
    for m in &mods {
        let b = base(&m.filename).to_string();
        if m.enabled { prof.on.push(b) } else { prof.off.push(b) }
    }
    prof.on.sort();
    prof.off.sort();
    let _g = schreibsperre();
    let mut st = load(instance_id)?;
    st.profiles.retain(|p| !p.name.eq_ignore_ascii_case(name) && p.name != name);
    if st.profiles.len() >= MAX_PROFILES {
        return Err(Error::other("Es sind hoechstens 32 Profile moeglich"));
    }
    st.profiles.push(prof);
    crate::store::write(&file(instance_id)?, &st)
}

pub fn delete(instance_id: &str, name: &str) -> Result<()> {
    let _g = schreibsperre();
    let mut st = load(instance_id)?;
    let before = st.profiles.len();
    st.profiles.retain(|p| p.name != name);
    if st.profiles.len() == before {
        return Err(Error::not_found("Profil nicht gefunden"));
    }
    crate::store::write(&file(instance_id)?, &st)
}

pub fn apply(instance_id: &str, name: &str) -> Result<ApplyResult> {
    let st = load(instance_id)?;
    let prof = st.profiles.iter().find(|p| p.name == name).ok_or_else(|| Error::not_found("Profil nicht gefunden"))?;
    let on: HashSet<&str> = prof.on.iter().map(String::as_str).collect();
    let off: HashSet<&str> = prof.off.iter().map(String::as_str).collect();
    let mods = super::list(instance_id)?;
    let present: HashSet<String> = mods.iter().map(|m| base(&m.filename).to_string()).collect();
    let mut res = ApplyResult { enabled: 0, disabled: 0, missing: 0, unknown: 0 };
    res.missing = on.iter().chain(off.iter()).filter(|f| !present.contains(**f)).count();
    // Bereits umgeschaltete Dateien (neuer Name), damit ein Fehler mitten drin alles zuruecksetzt.
    let mut done: Vec<String> = Vec::new();
    for m in &mods {
        let b = base(&m.filename);
        let want_toggle = (on.contains(b) && !m.enabled) || (off.contains(b) && m.enabled);
        if want_toggle {
            match super::toggle(instance_id, &m.filename) {
                Ok(new_name) => done.push(new_name),
                Err(e) => {
                    for n in done.iter().rev() {
                        let _ = super::toggle(instance_id, n);
                    }
                    return Err(e);
                }
            }
            if on.contains(b) { res.enabled += 1 } else { res.disabled += 1 }
        } else if !on.contains(b) && !off.contains(b) {
            res.unknown += 1;
        }
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("prof-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&paths::instance_dir(&id).unwrap()).unwrap();
        id
    }

    fn put(id: &str, name: &str) {
        let d = super::super::mods_dir(id).unwrap();
        std::fs::write(d.join(name), b"x").unwrap();
    }

    fn state(id: &str) -> Vec<(String, bool)> {
        let mut v: Vec<_> = super::super::list(id).unwrap().into_iter().map(|m| (m.filename, m.enabled)).collect();
        v.sort();
        v
    }

    #[test]
    fn speichern_wechseln_und_unbekannte_bleiben() {
        let id = temp("a");
        put(&id, "a.jar");
        put(&id, "b.jar.disabled");
        save_current(&id, "Leicht").unwrap();
        // Zustand aendern + neue Mod dazu
        super::super::toggle(&id, "a.jar").unwrap();
        super::super::toggle(&id, "b.jar.disabled").unwrap();
        put(&id, "neu.jar");
        let r = apply(&id, "Leicht").unwrap();
        assert_eq!(r, ApplyResult { enabled: 1, disabled: 1, missing: 0, unknown: 1 });
        assert_eq!(state(&id), vec![
            ("a.jar".to_string(), true), ("b.jar.disabled".to_string(), false), ("neu.jar".to_string(), true),
        ]);
    }

    #[test]
    fn fehler_mitten_im_anwenden_setzt_zurueck() {
        let id = temp("rb");
        put(&id, "x.jar");
        put(&id, "y.jar.disabled");
        put(&id, "z.jar.disabled");
        save_current(&id, "P").unwrap();
        super::super::toggle(&id, "x.jar").unwrap();
        super::super::toggle(&id, "y.jar.disabled").unwrap();
        super::super::toggle(&id, "z.jar.disabled").unwrap();
        // z liegt jetzt doppelt vor -> Umschalten von z.jar muss scheitern
        put(&id, "z.jar.disabled");
        let vorher = state(&id);
        assert!(apply(&id, "P").is_err());
        assert_eq!(state(&id), vorher);
    }

    #[test]
    fn fehlende_zaehlen_namen_geprueft_loeschen() {
        let id = temp("b");
        put(&id, "a.jar");
        save_current(&id, "P").unwrap();
        std::fs::remove_file(super::super::mods_dir(&id).unwrap().join("a.jar")).unwrap();
        assert_eq!(apply(&id, "P").unwrap().missing, 1);
        assert!(save_current(&id, "  ").is_err());
        assert!(save_current(&id, "a\nb").is_err());
        save_current(&id, "p").unwrap(); // ersetzt "P" (gleichnamig, ohne Gross/Klein)
        assert_eq!(list(&id).unwrap().len(), 1);
        assert!(apply(&id, "nix").is_err());
        delete(&id, "p").unwrap();
        assert!(delete(&id, "p").is_err());
    }
}
