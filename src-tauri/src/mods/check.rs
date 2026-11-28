//! Mod-Pruefung: fehlende Abhaengigkeiten, doppelte Mods, falscher Loader.
//!
//! Gelesen wird aus den Jar-Dateien selbst (`fabric.mod.json`,
//! `quilt.mod.json`, `mods.toml`), auch aus eingebetteten Jars (Jar-in-Jar --
//! die Module der Fabric API liegen so in einer einzigen Datei). Versionsbereiche
//! werden nicht ausgewertet, nur das Vorhandensein; das vermeidet Fehlalarme.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::error::Result;

/// Dinge, die der Lader selbst mitbringt.
const BUILT_IN: &[&str] = &[
    "minecraft", "java", "fabricloader", "fabric-loader", "quilt_loader", "quilt-loader",
    "forge", "neoforge", "fml", "javafml", "lowcodefml", "mcp",
];

const MAX_NESTED_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModDeps {
    pub filename: String,
    pub name: String,
    /// "fabric", "quilt" oder "forge".
    pub origin: &'static str,
    pub ids: Vec<String>,
    pub provides: Vec<String>,
    pub required: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ModProblem {
    /// "missing_dependency", "duplicate", "wrong_loader" oder "unreadable".
    pub kind: String,
    pub filename: String,
    pub name: String,
    pub message: String,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|e| e.as_str().map(str::to_string).or_else(|| e.get("id").and_then(|i| i.as_str()).map(str::to_string)))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_fabric(raw: &str) -> Option<ModDeps> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let id = v.get("id")?.as_str()?.to_string();
    let required = v
        .get("depends")
        .and_then(|d| d.as_object())
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    Some(ModDeps {
        name: v.get("name").and_then(|n| n.as_str()).unwrap_or(&id).to_string(),
        ids: vec![id],
        provides: strings(v.get("provides")),
        required,
        origin: "fabric",
        ..Default::default()
    })
}

fn parse_quilt(raw: &str) -> Option<ModDeps> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let q = v.get("quilt_loader")?;
    let id = q.get("id")?.as_str()?.to_string();
    // Abhaengigkeiten: Text oder Objekt; "optional": true wird ausgelassen.
    let required = q
        .get("depends")
        .and_then(|d| d.as_array())
        .map(|a| {
            a.iter()
                .filter(|d| d.get("optional").and_then(|o| o.as_bool()) != Some(true))
                .filter_map(|d| d.as_str().map(str::to_string).or_else(|| d.get("id").and_then(|i| i.as_str()).map(str::to_string)))
                .collect()
        })
        .unwrap_or_default();
    let name = q
        .get("metadata")
        .and_then(|m| m.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or(&id)
        .to_string();
    Some(ModDeps { name, ids: vec![id], provides: strings(q.get("provides")), required, origin: "quilt", ..Default::default() })
}

fn toml_value(line: &str, key: &str) -> Option<String> {
    let (k, v) = line.split_once('=')?;
    (k.trim() == key).then(|| v.split('#').next().unwrap_or("").trim().trim_matches('"').trim_matches('\'').to_string())
}

fn parse_forge(raw: &str) -> Option<ModDeps> {
    let mut ids = Vec::new();
    let mut name = None;
    let mut required = Vec::new();
    // Aktueller Abschnitt: "mods", "dep" oder sonst.
    let mut section = "";
    let mut dep_id: Option<String> = None;
    let mut dep_required = false;

    let flush = |dep_id: &mut Option<String>, dep_required: &mut bool, required: &mut Vec<String>| {
        if let Some(id) = dep_id.take() {
            if *dep_required {
                required.push(id);
            }
        }
        *dep_required = false;
    };

    for line in raw.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            flush(&mut dep_id, &mut dep_required, &mut required);
            section = if line.starts_with("[[mods]]") {
                "mods"
            } else if line.starts_with("[[dependencies.") {
                "dep"
            } else {
                ""
            };
            continue;
        }
        match section {
            "mods" => {
                if let Some(v) = toml_value(line, "modId") {
                    ids.push(v);
                } else if let Some(v) = toml_value(line, "displayName") {
                    name.get_or_insert(v);
                }
            }
            "dep" => {
                if let Some(v) = toml_value(line, "modId") {
                    dep_id = Some(v);
                } else if let Some(v) = toml_value(line, "mandatory") {
                    dep_required = v == "true";
                } else if let Some(v) = toml_value(line, "type") {
                    dep_required = v == "required";
                }
            }
            _ => {}
        }
    }
    flush(&mut dep_id, &mut dep_required, &mut required);

    if ids.is_empty() {
        return None;
    }
    Some(ModDeps { name: name.unwrap_or_else(|| ids[0].clone()), ids, required, origin: "forge", ..Default::default() })
}

fn read_entry<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Option<String> {
    let mut f = zip.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    // Ein UTF-8-BOM (Windows-Editoren) bringt serde_json und die TOML-Abschnittssuche aus dem Tritt.
    Some(s.trim_start_matches('\u{feff}').to_string())
}

/// Lesen aus einem geoeffneten Archiv; `nested` sammelt IDs eingebetteter Jars.
fn read_zip<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, depth: u8, nested: &mut Vec<String>) -> Option<ModDeps> {
    let own = read_entry(zip, "fabric.mod.json")
        .and_then(|r| parse_fabric(&r))
        .or_else(|| read_entry(zip, "quilt.mod.json").and_then(|r| parse_quilt(&r)))
        .or_else(|| read_entry(zip, "META-INF/neoforge.mods.toml").and_then(|r| parse_forge(&r)))
        .or_else(|| read_entry(zip, "META-INF/mods.toml").and_then(|r| parse_forge(&r)));

    if depth < 2 {
        let names: Vec<String> = zip
            .file_names()
            .filter(|n| {
                (n.starts_with("META-INF/jars/") || n.starts_with("META-INF/jarjar/")) && n.to_ascii_lowercase().ends_with(".jar")
            })
            .map(str::to_string)
            .collect();
        for n in names {
            let Ok(mut f) = zip.by_name(&n) else { continue };
            if f.size() > MAX_NESTED_BYTES {
                continue;
            }
            let mut buf = Vec::new();
            if f.read_to_end(&mut buf).is_err() {
                continue;
            }
            let Ok(mut inner) = zip::ZipArchive::new(std::io::Cursor::new(buf)) else { continue };
            let mut deeper = Vec::new();
            if let Some(d) = read_zip(&mut inner, depth + 1, &mut deeper) {
                nested.extend(d.ids);
                nested.extend(d.provides);
            }
            nested.extend(deeper);
        }
    }
    own
}

pub fn read_jar(path: &Path) -> Option<ModDeps> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut nested = Vec::new();
    let mut d = read_zip(&mut zip, 0, &mut nested)?;
    d.provides.extend(nested);
    d.filename = path.file_name()?.to_string_lossy().into_owned();
    Some(d)
}

/// Reine Auswertung -- ohne Dateizugriff, damit sie sich testen laesst.
pub fn analyze(mods: &[ModDeps], loader: &str) -> Vec<ModProblem> {
    let mut problems = Vec::new();
    let mut known: HashSet<&str> = BUILT_IN.iter().copied().collect();
    let mut owners: HashMap<&str, Vec<&ModDeps>> = HashMap::new();
    for m in mods {
        for id in &m.ids {
            known.insert(id);
            owners.entry(id).or_default().push(m);
        }
        for p in &m.provides {
            known.insert(p);
        }
    }

    for m in mods {
        // Falscher Loader: Fabric-Mod auf Forge-Instanz und umgekehrt (Quilt liest Fabric-Mods).
        let fabric_family = matches!(loader, "fabric" | "quilt");
        let forge_family = matches!(loader, "forge" | "neoforge");
        let wrong = match m.origin {
            "fabric" => forge_family,
            "quilt" => forge_family || loader == "fabric",
            "forge" => fabric_family,
            _ => false,
        };
        if wrong {
            problems.push(ModProblem {
                kind: "wrong_loader".into(),
                filename: m.filename.clone(),
                name: m.name.clone(),
                message: format!("Gehört zu {}, die Instanz nutzt {loader}", match m.origin { "forge" => "Forge/NeoForge", "quilt" => "Quilt", _ => "Fabric" }),
            });
            continue; // Abhaengigkeiten einer unpassenden Mod sind zweitrangig.
        }
        for d in &m.required {
            if !known.contains(d.as_str()) {
                problems.push(ModProblem {
                    kind: "missing_dependency".into(),
                    filename: m.filename.clone(),
                    name: m.name.clone(),
                    message: format!("Braucht „{d}“, das nicht installiert ist"),
                });
            }
        }
    }

    for (id, list) in &owners {
        if list.len() > 1 {
            let files: Vec<&str> = list.iter().map(|m| m.filename.as_str()).collect();
            for m in list {
                problems.push(ModProblem {
                    kind: "duplicate".into(),
                    filename: m.filename.clone(),
                    name: m.name.clone(),
                    message: format!("Die Mod-ID „{id}“ gibt es mehrfach: {}", files.join(", ")),
                });
            }
        }
    }
    problems.sort_by(|a, b| a.filename.cmp(&b.filename).then_with(|| a.kind.cmp(&b.kind)).then_with(|| a.message.cmp(&b.message)));
    problems
}

/// Prueft alle aktivierten Mods einer Instanz.
pub fn check(instance_id: &str) -> Result<Vec<ModProblem>> {
    let loader = crate::instance::load(instance_id)?.loader;
    let dir = super::mods_dir(instance_id)?;
    let mut mods = Vec::new();
    let mut unreadable = Vec::new();
    for e in std::fs::read_dir(&dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".jar") || !e.path().is_file() {
            continue; // abgeschaltete Mods zaehlen nicht
        }
        if let Some(d) = read_jar(&e.path()) {
            mods.push(d);
        } else if std::fs::File::open(e.path()).ok().and_then(|f| zip::ZipArchive::new(f).ok()).is_none() {
            // Nicht lesbar (unvollstaendig, gesperrt, kein Archiv): sonst fehlten ihre IDs
            // still und Mods, die davon abhaengen, meldeten Fehlalarme.
            unreadable.push(ModProblem {
                kind: "unreadable".into(),
                filename: name.clone(),
                name,
                message: "Die Datei lässt sich nicht lesen – ihre Abhängigkeiten wurden nicht geprüft".into(),
            });
        }
    }
    let mut problems = analyze(&mods, &loader);
    if !unreadable.is_empty() {
        // Fehlalarme vermeiden: ohne die unlesbaren Jars ist "fehlt" nicht verlaesslich.
        problems.retain(|p| p.kind != "missing_dependency");
        problems.extend(unreadable);
    }
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(file: &str, origin: &'static str, ids: &[&str], required: &[&str]) -> ModDeps {
        ModDeps {
            filename: file.into(),
            name: file.into(),
            origin,
            ids: ids.iter().map(|s| s.to_string()).collect(),
            required: required.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn fabric_json_depends_und_provides() {
        let d = parse_fabric(r#"{"id":"sodium-extra","name":"Sodium Extra","depends":{"fabricloader":">=0.15","sodium":"*","minecraft":"1.21"},"provides":["alias"]}"#).unwrap();
        assert_eq!(d.ids, ["sodium-extra"]);
        assert_eq!(d.provides, ["alias"]);
        assert!(d.required.contains(&"sodium".to_string()));
    }

    #[test]
    fn quilt_json_ohne_optionale() {
        let d = parse_quilt(r#"{"quilt_loader":{"id":"q","depends":["a",{"id":"b","optional":true},{"id":"c"}],"metadata":{"name":"Q"}}}"#).unwrap();
        assert_eq!(d.required, ["a", "c"]);
        assert_eq!(d.name, "Q");
    }

    #[test]
    fn forge_toml_pflicht_und_optional() {
        let t = "modLoader=\"javafml\"\n[[mods]]\nmodId=\"meinmod\"\ndisplayName=\"Mein Mod\"\n\
                 [[dependencies.meinmod]]\nmodId=\"forge\"\nmandatory=true\n\
                 [[dependencies.meinmod]]\nmodId=\"geckolib\"\nmandatory=true # nötig\n\
                 [[dependencies.meinmod]]\nmodId=\"jei\"\nmandatory=false\n\
                 [[dependencies.meinmod]]\nmodId=\"neu\"\ntype=\"required\"\n\
                 [[dependencies.meinmod]]\nmodId=\"auch\"\ntype=\"optional\"\n";
        let d = parse_forge(t).unwrap();
        assert_eq!(d.ids, ["meinmod"]);
        assert_eq!(d.required, ["forge", "geckolib", "neu"]);
    }

    #[test]
    fn fehlende_abhaengigkeit_wird_gemeldet_vorhandene_und_eingebaute_nicht() {
        let mods = [m("a.jar", "fabric", &["a"], &["b", "fabricloader", "minecraft", "c"]), m("b.jar", "fabric", &["b"], &[])];
        let mut with_alias = m("c.jar", "fabric", &["cc"], &[]);
        with_alias.provides = vec!["c".into()];
        let mut all = mods.to_vec();
        all.push(with_alias);
        assert!(analyze(&all, "fabric").is_empty());
        let p = analyze(&mods, "fabric");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, "missing_dependency");
        assert!(p[0].message.contains("„c“"));
    }

    #[test]
    fn doppelte_mod_ids_und_falscher_loader() {
        let mods = [m("x1.jar", "fabric", &["x"], &[]), m("x2.jar", "fabric", &["x"], &[]), m("f.jar", "forge", &["f"], &["fehlt"])];
        let p = analyze(&mods, "fabric");
        assert_eq!(p.iter().filter(|p| p.kind == "duplicate").count(), 2);
        let w: Vec<_> = p.iter().filter(|p| p.kind == "wrong_loader").collect();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].filename, "f.jar");
        // Dessen Abhaengigkeit "fehlt" wird nicht zusaetzlich gemeldet.
        assert!(!p.iter().any(|p| p.kind == "missing_dependency"));
        // Quilt akzeptiert Fabric-Mods.
        assert!(analyze(&[m("a.jar", "fabric", &["a"], &[])], "quilt").is_empty());
    }

    #[test]
    fn jar_in_jar_liefert_ids() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("bmc-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut inner_buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut inner_buf));
            z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(br#"{"id":"fabric-api-base"}"#).unwrap();
            z.finish().unwrap();
        }
        let path = dir.join("fabric-api.jar");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("fabric.mod.json", o).unwrap();
            z.write_all(br#"{"id":"fabric-api","depends":{"fabricloader":"*"}}"#).unwrap();
            z.start_file("META-INF/jars/base.jar", o).unwrap();
            z.write_all(&inner_buf).unwrap();
            z.finish().unwrap();
        }
        let d = read_jar(&path).unwrap();
        assert_eq!(d.ids, ["fabric-api"]);
        assert!(d.provides.contains(&"fabric-api-base".to_string()));
        assert_eq!(d.filename, "fabric-api.jar");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bom_vor_json_und_toml_stoert_nicht() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("bmc-bom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.jar");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all("\u{feff}{\"id\":\"bom\"}".as_bytes()).unwrap();
            z.finish().unwrap();
        }
        assert_eq!(read_jar(&path).unwrap().ids, ["bom"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
