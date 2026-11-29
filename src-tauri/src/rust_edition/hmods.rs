//! Horizon: eigene Mods einer Instanz (`.hmod`, `.hnmod`).
//!
//! Horizon liest Inhalts-Mods aus `horizon-mods/` im Spielordner (neben
//! `options.txt`) -- als `.hmod`-Zip oder als Ordner mit `horizon-mod.toml`.
//! Native Mods (`.hnmod`) liegen in `horizon-native-mods/` und werden vom
//! offiziellen Launcher ins Spiel gebaut. Ob eine Inhalts-Mod an ist, steht in
//! `horizon-mods.txt` (`mod.<id>:true`) -- dieselbe Datei, die das Spiel unter
//! Optionen > Mods schreibt. Mods sind von Haus aus aus.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::Variant;
use crate::error::{Error, Result};

const CONTENT_DIR: &str = "horizon-mods";
const NATIVE_DIR: &str = "horizon-native-mods";
const SETTINGS: &str = "horizon-mods.txt";
const MANIFEST: &str = "horizon-mod.toml";
const NATIVE_MANIFEST: &str = "horizon-native.json";
/// Grenze aus `docs/api/mod-files.md` für ein Manifest.
const MAX_MANIFEST: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct HorizonMod {
    /// Datei- oder Ordnername (zugleich die Kennung zum Entfernen).
    pub file: String,
    /// "content" (.hmod / Ordner) oder "native" (.hnmod).
    pub kind: &'static str,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    /// Was die Mod laut Manifest darf (`capabilities`).
    pub capabilities: Vec<String>,
    /// Nur Inhalts-Mods: in `horizon-mods.txt` eingeschaltet.
    pub enabled: bool,
    pub size_bytes: u64,
    /// Warum die Datei nicht lesbar ist (leer = in Ordnung).
    pub problem: String,
}

fn game_dir(instance_id: &str) -> Result<PathBuf> {
    super::load(Variant::Horizon, instance_id)?.game_dir()
}

/* ---- horizon-mods.txt ------------------------------------------------- */

/// Liest `mod.<id>:true|false`; andere Zeilen (Tastenbelegungen) bleiben
/// beim Schreiben unverändert stehen.
fn read_settings(dir: &Path) -> (BTreeMap<String, bool>, Vec<String>) {
    let text = std::fs::read_to_string(dir.join(SETTINGS)).unwrap_or_default();
    parse_settings(&text)
}

/// Zum Schreiben: eine vorhandene, aber unlesbare Datei (fremde Kodierung)
/// ist ein Fehler -- sonst gingen beim Neuschreiben die Tastenbelegungen verloren.
fn read_settings_strict(dir: &Path) -> Result<(BTreeMap<String, bool>, Vec<String>)> {
    match std::fs::read_to_string(dir.join(SETTINGS)) {
        Ok(text) => Ok(parse_settings(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((BTreeMap::new(), Vec::new())),
        Err(_) => Err(Error::other("horizon-mods.txt lässt sich nicht lesen – im Spiel unter Optionen > Mods umschalten")),
    }
}

fn parse_settings(text: &str) -> (BTreeMap<String, bool>, Vec<String>) {
    let mut mods = BTreeMap::new();
    let mut other = Vec::new();
    for line in text.lines() {
        let parsed = line.split_once(':').and_then(|(k, v)| {
            let id = k.trim().strip_prefix("mod.")?;
            match v.trim() { "true" => Some((id, true)), "false" => Some((id, false)), _ => None }
        });
        match parsed {
            Some((id, on)) => { mods.insert(id.to_string(), on); }
            None if !line.trim().is_empty() => other.push(line.to_string()),
            None => {}
        }
    }
    (mods, other)
}

fn write_settings(dir: &Path, mods: &BTreeMap<String, bool>, other: &[String]) -> Result<()> {
    let mut text = String::new();
    for (id, on) in mods {
        text.push_str(&format!("mod.{id}:{on}\n"));
    }
    for l in other {
        text.push_str(l);
        text.push('\n');
    }
    crate::paths::ensure_dir(dir)?;
    std::fs::write(dir.join(SETTINGS), text)?;
    Ok(())
}

/* ---- Manifest ----------------------------------------------------------- */

#[derive(Default)]
struct Manifest {
    id: String,
    name: String,
    version: String,
    description: String,
    authors: Vec<String>,
    capabilities: Vec<String>,
}

/// Die oberste Ebene von `horizon-mod.toml`: `key = "text"` und
/// `key = ["a", "b"]`. Mehr braucht die Liste nicht; Tabellen werden übergangen.
fn parse_manifest(text: &str) -> Manifest {
    fn unquote(s: &str) -> String {
        let s = s.trim();
        s.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
            .map(|s| s.replace("\\\"", "\"").replace("\\\\", "\\"))
            .unwrap_or_else(|| s.to_string())
    }
    fn list(s: &str) -> Vec<String> {
        s.trim().trim_start_matches('[').trim_end_matches(']')
            .split(',').map(unquote).filter(|x| !x.is_empty()).collect()
    }
    let mut m = Manifest::default();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break; // ab der ersten Tabelle ist die oberste Ebene vorbei
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        // Kommentar am Zeilenende abschneiden, aber nicht in Anführungszeichen.
        let v = match v.find(" #") { Some(i) if v[..i].matches('"').count() % 2 == 0 => &v[..i], _ => v };
        match k.trim() {
            "id" => m.id = unquote(v),
            "name" => m.name = unquote(v),
            "version" => m.version = unquote(v),
            "description" => m.description = unquote(v),
            "authors" => m.authors = list(v),
            "capabilities" => m.capabilities = list(v),
            _ => {}
        }
    }
    m
}

fn zip_entry(path: &Path, name: &str) -> Result<String> {
    let f = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| Error::other("Kein gültiges Zip-Archiv"))?;
    let entry = zip.by_name(name).map_err(|_| Error::other(format!("{name} fehlt")))?;
    if entry.size() > MAX_MANIFEST {
        return Err(Error::other(format!("{name} ist zu groß")));
    }
    let mut s = String::new();
    entry.take(MAX_MANIFEST).read_to_string(&mut s).map_err(|_| Error::other(format!("{name} ist kein Text")))?;
    Ok(s)
}

fn size_of(p: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(p) else { return 0 };
    if meta.is_dir() {
        std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| size_of(&e.path())).sum()).unwrap_or(0)
    } else {
        meta.len()
    }
}

fn read_content(path: &Path, file: String, enabled: &BTreeMap<String, bool>) -> HorizonMod {
    let text = if path.is_dir() {
        std::fs::read_to_string(path.join(MANIFEST)).map_err(|_| Error::other(format!("{MANIFEST} fehlt")))
    } else {
        zip_entry(path, MANIFEST)
    };
    let (m, problem) = match text {
        Ok(t) => {
            let m = parse_manifest(&t);
            let bad = m.id.is_empty() || m.id.len() > 64
                || !m.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            let problem = if bad { "Das Manifest nennt keine gültige Mod-ID".to_string() } else { String::new() };
            (m, problem)
        }
        Err(e) => (Manifest::default(), e.to_string()),
    };
    HorizonMod {
        enabled: !m.id.is_empty() && enabled.get(&m.id).copied().unwrap_or(false),
        name: if m.name.is_empty() { file.trim_end_matches(".hmod").to_string() } else { m.name },
        id: m.id, version: m.version, description: m.description, authors: m.authors,
        capabilities: m.capabilities, size_bytes: size_of(path), kind: "content", file, problem,
    }
}

fn read_native(path: &Path, file: String) -> HorizonMod {
    let parsed = zip_entry(path, NATIVE_MANIFEST)
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|_| Error::other("horizon-native.json ist kein JSON")));
    let (id, version, problem) = match parsed {
        Ok(v) => (
            v["id"].as_str().unwrap_or_default().to_string(),
            v["version"].as_str().unwrap_or_default().to_string(),
            String::new(),
        ),
        Err(e) => (String::new(), String::new(), e.to_string()),
    };
    HorizonMod {
        name: if id.is_empty() { file.trim_end_matches(".hnmod").to_string() } else { id.clone() },
        id, version, description: String::new(), authors: Vec::new(), capabilities: Vec::new(),
        enabled: true, size_bytes: size_of(path), kind: "native", file, problem,
    }
}

/* ---- Öffentlich ---------------------------------------------------------- */

pub fn list(instance_id: &str) -> Result<Vec<HorizonMod>> {
    let game = game_dir(instance_id)?;
    list_in(&game)
}

fn list_in(game: &Path) -> Result<Vec<HorizonMod>> {
    let (enabled, _) = read_settings(game);
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(game.join(CONTENT_DIR)) {
        for e in rd.flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            if file.starts_with('.') {
                continue; // .horizon-mod-data u. ä.
            }
            if (p.is_file() && file.ends_with(".hmod")) || p.join(MANIFEST).is_file() {
                out.push(read_content(&p, file, &enabled));
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(game.join(NATIVE_DIR)) {
        for e in rd.flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if e.path().is_file() && file.ends_with(".hnmod") {
                out.push(read_native(&e.path(), file));
            }
        }
    }
    out.sort_by(|a, b| a.kind.cmp(b.kind).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

/// Schaltet eine Inhalts-Mod in `horizon-mods.txt` an oder aus.
pub fn set_enabled(instance_id: &str, mod_id: &str, on: bool) -> Result<()> {
    if mod_id.is_empty() || !mod_id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(Error::other("Ungültige Mod-ID"));
    }
    if super::launch::is_running(instance_id) {
        return Err(Error::other("Im laufenden Spiel unter Optionen > Mods umschalten"));
    }
    let game = game_dir(instance_id)?;
    // Zwei schnelle Klicks dürfen sich nicht gegenseitig überschreiben.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut mods, other) = read_settings_strict(&game)?;
    mods.insert(mod_id.to_string(), on);
    write_settings(&game, &mods, &other)
}

/// Kopiert eine `.hmod`/`.hnmod` in den passenden Ordner. Überschreibt nie.
pub fn add(instance_id: &str, source: &Path) -> Result<HorizonMod> {
    let game = game_dir(instance_id)?;
    add_in(&game, source)
}

fn add_in(game: &Path, source: &Path) -> Result<HorizonMod> {
    let file = source.file_name().map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| Error::other("Kein Dateiname"))?;
    let dir = if file.ends_with(".hmod") {
        game.join(CONTENT_DIR)
    } else if file.ends_with(".hnmod") {
        game.join(NATIVE_DIR)
    } else {
        return Err(Error::other("Nur .hmod- und .hnmod-Dateien – Java-Mods laufen in Horizon nicht"));
    };
    crate::paths::ensure_dir(&dir)?;
    let target = crate::paths::safe_join(&dir, &file)?;
    let mut out = match std::fs::OpenOptions::new().write(true).create_new(true).open(&target) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(Error::other(format!("„{file}“ ist schon installiert")));
        }
        Err(e) => return Err(e.into()),
    };
    let copied = std::fs::File::open(source).and_then(|mut src| std::io::copy(&mut src, &mut out));
    drop(out);
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&target);
        return Err(e.into());
    }
    let (enabled, _) = read_settings(game);
    Ok(if file.ends_with(".hmod") { read_content(&target, file, &enabled) } else { read_native(&target, file) })
}

/// Entfernt eine Mod-Datei oder einen Mod-Ordner. Der Schalter in
/// `horizon-mods.txt` bleibt stehen -- legt man die Mod wieder hinein, ist
/// sie wie vorher an oder aus.
pub fn remove(instance_id: &str, file: &str) -> Result<()> {
    if super::launch::is_running(instance_id) {
        return Err(Error::other("Erst das Spiel beenden"));
    }
    let game = game_dir(instance_id)?;
    remove_in(&game, file)
}

fn remove_in(game: &Path, file: &str) -> Result<()> {
    if !crate::paths::is_bare_name(file) || file.starts_with('.') {
        return Err(Error::other("Ungültiger Dateiname"));
    }
    let dir = if file.ends_with(".hnmod") { game.join(NATIVE_DIR) } else { game.join(CONTENT_DIR) };
    let p = crate::paths::safe_join(&dir, file)?;
    let meta = std::fs::symlink_metadata(&p).map_err(|_| Error::not_found("Diese Mod gibt es nicht"))?;
    if meta.is_dir() { std::fs::remove_dir_all(&p)?; } else { std::fs::remove_file(&p)?; }
    Ok(())
}

pub fn folder(instance_id: &str) -> Result<PathBuf> {
    let d = game_dir(instance_id)?.join(CONTENT_DIR);
    crate::paths::ensure_dir(&d)?;
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("buildmc-hmod-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn hmod(path: &Path, manifest: &str) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file(MANIFEST, o).unwrap();
        z.write_all(manifest.as_bytes()).unwrap();
        z.start_file("data/my_mod/recipe/x.json", o).unwrap();
        z.write_all(b"{}").unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn manifest_wird_gelesen() {
        let m = parse_manifest(r#"
id = "my_mod"                # Kennung
name = "My mod"
version = "0.1.0"
description = "Ein # im Text"
authors = ["Ana", "Bo"]
capabilities = ["registries"]
[extra]
id = "falsch"
"#);
        assert_eq!(m.id, "my_mod");
        assert_eq!(m.name, "My mod");
        assert_eq!(m.description, "Ein # im Text");
        assert_eq!(m.authors, ["Ana", "Bo"]);
        assert_eq!(m.capabilities, ["registries"]);
    }

    #[test]
    fn schalter_behalten_andere_zeilen() {
        let d = temp();
        std::fs::write(d.join(SETTINGS), "mod.a:true\nkey.a.zoom:key.keyboard.z\nmod.b:false\n").unwrap();
        let (mut mods, other) = read_settings(&d);
        assert_eq!(mods.get("a"), Some(&true));
        assert_eq!(mods.get("b"), Some(&false));
        mods.insert("b".into(), true);
        write_settings(&d, &mods, &other).unwrap();
        let t = std::fs::read_to_string(d.join(SETTINGS)).unwrap();
        assert_eq!(t, "mod.a:true\nmod.b:true\nkey.a.zoom:key.keyboard.z\n");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn unlesbare_einstellungen_werden_nicht_ueberschrieben() {
        let d = temp();
        std::fs::write(d.join(SETTINGS), [0xff, 0xfe, b'm', 0]).unwrap();
        assert!(read_settings_strict(&d).is_err());
        std::fs::remove_file(d.join(SETTINGS)).unwrap();
        assert!(read_settings_strict(&d).unwrap().0.is_empty(), "fehlende Datei ist leer, kein Fehler");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn liste_hinzufuegen_entfernen() {
        let game = temp();
        let src = temp();
        hmod(&src.join("zoom.hmod"), "id = \"zoom\"\nname = \"Zoom\"\nversion = \"1.0\"\n");
        std::fs::write(src.join("kaputt.hmod"), b"kein zip").unwrap();
        std::fs::write(src.join("x.jar"), b"").unwrap();

        assert!(add_in(&game, &src.join("x.jar")).is_err(), "Java-Mods werden abgelehnt");
        let m = add_in(&game, &src.join("zoom.hmod")).unwrap();
        assert_eq!((m.id.as_str(), m.enabled, m.problem.as_str()), ("zoom", false, ""));
        assert!(add_in(&game, &src.join("zoom.hmod")).is_err(), "nie überschreiben");
        add_in(&game, &src.join("kaputt.hmod")).unwrap();

        std::fs::write(game.join(SETTINGS), "mod.zoom:true\n").unwrap();
        let l = list_in(&game).unwrap();
        assert_eq!(l.len(), 2);
        let zoom = l.iter().find(|m| m.id == "zoom").unwrap();
        assert!(zoom.enabled);
        assert!(!l.iter().find(|m| m.file == "kaputt.hmod").unwrap().problem.is_empty());

        assert!(remove_in(&game, "../zoom.hmod").is_err());
        remove_in(&game, "zoom.hmod").unwrap();
        assert_eq!(list_in(&game).unwrap().len(), 1);
        std::fs::remove_dir_all(&game).unwrap();
        std::fs::remove_dir_all(&src).unwrap();
    }
}
