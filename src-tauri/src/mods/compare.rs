//! Mod-Vergleich zweier Instanzen: was nur links, nur rechts oder in
//! unterschiedlichen Fassungen vorkommt, dazu Uebernehmen einer Mod.

use serde::Serialize;

use super::{meta, InstalledMod};
use crate::error::{Error, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DiffEntry {
    pub name: String,
    pub filename_a: Option<String>,
    pub filename_b: Option<String>,
    pub version_a: Option<String>,
    pub version_b: Option<String>,
    pub enabled_a: bool,
    pub enabled_b: bool,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct ModDiff {
    pub only_a: Vec<DiffEntry>,
    pub only_b: Vec<DiffEntry>,
    pub different: Vec<DiffEntry>,
    pub same: usize,
}

/// Schluessel einer Mod: Portal-Projekt, sonst der Name ohne Sonderzeichen.
fn key(m: &InstalledMod) -> String {
    if let (Some(p), Some(id)) = (&m.provider, &m.project_id) {
        return format!("{p}:{id}");
    }
    let n: String = m
        .name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if n.is_empty() { format!("file:{}", m.filename) } else { format!("name:{n}") }
}

pub fn diff(a: &[InstalledMod], b: &[InstalledMod]) -> ModDiff {
    use std::collections::HashMap;
    let mut by_b: HashMap<String, &InstalledMod> = HashMap::new();
    for m in b {
        by_b.entry(key(m)).or_insert(m);
    }
    let mut out = ModDiff::default();
    let mut seen = std::collections::HashSet::new();

    for m in a {
        let k = key(m);
        if !seen.insert(k.clone()) {
            continue;
        }
        match by_b.get(&k) {
            None => out.only_a.push(entry(Some(m), None)),
            Some(o) => {
                if m.version == o.version && m.enabled == o.enabled {
                    out.same += 1;
                } else {
                    out.different.push(entry(Some(m), Some(o)));
                }
            }
        }
    }
    let keys_a: std::collections::HashSet<String> = a.iter().map(key).collect();
    let mut seen_b = std::collections::HashSet::new();
    for m in b {
        let k = key(m);
        if !keys_a.contains(&k) && seen_b.insert(k) {
            out.only_b.push(entry(None, Some(m)));
        }
    }
    out
}

fn entry(a: Option<&InstalledMod>, b: Option<&InstalledMod>) -> DiffEntry {
    DiffEntry {
        name: a.or(b).map(|m| m.name.clone()).unwrap_or_default(),
        filename_a: a.map(|m| m.filename.clone()),
        filename_b: b.map(|m| m.filename.clone()),
        version_a: a.map(|m| m.version.clone()),
        version_b: b.map(|m| m.version.clone()),
        enabled_a: a.map(|m| m.enabled).unwrap_or(false),
        enabled_b: b.map(|m| m.enabled).unwrap_or(false),
    }
}

pub fn compare(instance_a: &str, instance_b: &str) -> Result<ModDiff> {
    if instance_a == instance_b {
        return Err(Error::other("Wähle zwei verschiedene Instanzen"));
    }
    Ok(diff(&super::list(instance_a)?, &super::list(instance_b)?))
}

/// Kopiert eine Mod-Datei samt Portal-Eintrag von einer Instanz in die andere.
/// Eine vorhandene gleichnamige Datei wird ersetzt (atomar ueber `.part`).
pub fn copy_mod(from_instance: &str, to_instance: &str, filename: &str) -> Result<()> {
    if from_instance == to_instance {
        return Err(Error::other("Quelle und Ziel sind dieselbe Instanz"));
    }
    let src = paths::safe_join(&super::mods_dir(from_instance)?, filename)?;
    if !src.is_file() {
        return Err(Error::not_found(format!("{filename} liegt nicht im Mod-Ordner")));
    }
    let dst_dir = super::mods_dir(to_instance)?;
    let dst = paths::safe_join(&dst_dir, filename)?;
    let tmp = crate::store::tmp_name(&dst);
    if let Err(e) = std::fs::copy(&src, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Err(e) = std::fs::rename(&tmp, &dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    // Erst jetzt den Gegenpart im anderen Zustand entfernen (sonst laege die Mod doppelt).
    let alt = dst_dir.join(meta::toggled_name(filename));
    if alt.exists() {
        std::fs::remove_file(&alt)?;
        meta::remove(to_instance, &meta::toggled_name(filename))?;
    }
    let known = meta::load(from_instance);
    if let Some(m) = known.get(filename) {
        meta::set(to_instance, filename, m.clone())?;
    } else {
        // Quelle ohne Portal-Eintrag: veraltete Angaben des ersetzten Ziels nicht behalten.
        meta::remove(to_instance, filename)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(name: &str, ver: &str, file: &str, enabled: bool, pid: Option<&str>) -> InstalledMod {
        InstalledMod {
            filename: file.into(),
            name: name.into(),
            version: ver.into(),
            enabled,
            provider: pid.map(|_| "modrinth".into()),
            project_id: pid.map(String::from),
            version_id: None,
            icon_url: None,
            update_available: None,
            depends_on: vec![],
            size_bytes: 1,
        }
    }

    #[test]
    fn sorts_into_buckets() {
        let a = vec![
            m("Sodium", "0.5", "sodium-0.5.jar", true, Some("AANobbMI")),
            m("Lithium", "0.11", "lithium.jar", true, None),
            m("Iris", "1.7", "iris.jar", true, None),
        ];
        let b = vec![
            m("Sodium", "0.6", "sodium-0.6.jar", true, Some("AANobbMI")),
            m("lithium", "0.11", "lithium-x.jar", true, None),
            m("Ferrite Core", "7", "ferrite.jar", true, None),
        ];
        let d = diff(&a, &b);
        assert_eq!(d.same, 1);
        assert_eq!(d.only_a.len(), 1);
        assert_eq!(d.only_a[0].name, "Iris");
        assert_eq!(d.only_b[0].name, "Ferrite Core");
        assert_eq!(d.different.len(), 1);
        assert_eq!(d.different[0].version_a.as_deref(), Some("0.5"));
        assert_eq!(d.different[0].version_b.as_deref(), Some("0.6"));
    }

    #[test]
    fn disabled_state_counts_as_difference() {
        let d = diff(
            &[m("A", "1", "a.jar", true, None)],
            &[m("A", "1", "a.jar.disabled", false, None)],
        );
        assert_eq!(d.same, 0);
        assert_eq!(d.different.len(), 1);
    }

    #[test]
    fn duplicates_are_not_double_counted() {
        let a = vec![m("A", "1", "a1.jar", true, None), m("A", "1", "a2.jar", true, None)];
        let d = diff(&a, &[]);
        assert_eq!(d.only_a.len(), 1);
    }

    #[test]
    fn same_instance_is_rejected() {
        assert!(compare("x", "x").is_err());
        assert!(copy_mod("x", "x", "a.jar").is_err());
    }

    #[test]
    fn copy_rejects_path_traversal() {
        assert!(copy_mod("a", "b", "../evil.jar").is_err());
    }
}
