//! Eigene Gruppen fuer Mods ("Performance", "Karten", "Nur Optik" ...).
//!
//! Der meistgewuenschte Punkt bei anderen Launchern: grosse Mod-Listen sind
//! eine flache Wurst. Gruppen liegen je Instanz in `modgroups.json`, damit
//! sie Updates ueberleben -- der Schluessel ist die Projektkennung, nur fuer
//! Mods ohne Herkunft der Dateiname (ohne ".disabled", sonst verloere ein
//! ausgeschalteter Mod seine Gruppe).

use std::collections::BTreeMap;

use crate::error::{Error, Result};

const FILE: &str = "modgroups.json";
const MAX_LEN: usize = 32;

/// Schluessel -> Gruppenname. Eine Gruppe je Mod reicht: sie ordnet die
/// Liste, und "Gruppe ein/aus" bleibt eindeutig.
pub type Groups = BTreeMap<String, String>;

fn path(instance_id: &str) -> Result<std::path::PathBuf> {
    Ok(crate::paths::instance_dir(instance_id)?.join(FILE))
}

pub fn load(instance_id: &str) -> Groups {
    path(instance_id)
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn key_for(project_id: Option<&str>, filename: &str) -> String {
    match project_id {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => filename.trim_end_matches(".disabled").to_string(),
    }
}

/// Setzt (oder mit leerem Namen: entfernt) die Gruppe eines Mods.
pub fn set(instance_id: &str, key: &str, group: &str) -> Result<Groups> {
    let group = group.trim();
    if key.is_empty() {
        return Err(Error::other("Kein Mod angegeben"));
    }
    if group.chars().count() > MAX_LEN {
        return Err(Error::other(format!("Gruppennamen bitte kürzer als {MAX_LEN} Zeichen")));
    }
    let mut groups = load(instance_id);
    if group.is_empty() {
        groups.remove(key);
    } else {
        groups.insert(key.to_string(), group.to_string());
    }
    crate::store::write(&path(instance_id)?, &groups)?;
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schluessel_ueberlebt_update_und_ausschalten() {
        assert_eq!(key_for(Some("AANobbMI"), "sodium-0.6.jar"), "AANobbMI");
        assert_eq!(key_for(None, "eigene.jar.disabled"), "eigene.jar");
        assert_eq!(key_for(Some(""), "eigene.jar"), "eigene.jar");
    }
}
