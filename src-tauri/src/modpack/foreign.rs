//! Instanzen aus anderen Launchern übernehmen.
//!
//! Jeder Launcher legt seine Instanzen anders ab:
//!
//! * **Prism, PolyMC, MultiMC**: je Instanz `instance.cfg` (`Schlüssel=Wert`)
//!   und `mmc-pack.json` mit Minecraft und Loader als Bestandteile. Das
//!   Spielverzeichnis heisst `.minecraft` (seltener `minecraft`).
//! * **Modrinth-App**: Spielverzeichnis `profiles/<pfad>/`. Name, Fassung
//!   und Loader stehen seit 0.8 nur noch in der SQLite-Datei `app.db`
//!   daneben -- in neueren Fassungen in `instances` und
//!   `instance_content_sets`, in älteren in `profiles`. Ganz alte legten
//!   noch `profile.json` in den Ordner.
//! * **CurseForge**: `minecraftinstance.json` im Spielverzeichnis, der
//!   Loader als `baseModLoader.name` wie `forge-47.2.0`.
//! * **ATLauncher**: `instance.json` mit `id` (Minecraft) und
//!   `launcher.loaderVersion`.
//! * **GDLauncher Carbon**: `instance.json` mit `game_configuration`, das
//!   Spiel selbst im Unterordner `instance/`.
//! * **Offizieller Launcher**: `launcher_profiles.json` mit `gameDir` und
//!   `lastVersionId` wie `fabric-loader-0.16.9-1.20.1`.
//! * **Dawn und alle anderen**: kein bekanntes Format. Dann zählt der
//!   Ordner selbst -- Loader und Minecraft-Fassung verraten die Mods.
//!
//! Übernommen wird **kopiert, nicht verschoben**: der andere Launcher soll
//! danach unverändert weiterlaufen.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Serialize)]
pub struct ForeignLauncher {
    pub launcher: String,
    pub path: String,
    pub count: usize,
    pub instances: Vec<ForeignInstance>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForeignInstance {
    pub launcher: String,
    pub name: String,
    /// Der Instanzordner; über ihn wird später übernommen.
    pub path: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub mod_count: usize,
    /// Fassung oder Loader stammen aus den Mods, nicht vom Launcher.
    #[serde(default)]
    pub guessed: bool,
}

/// Was der Nutzer vor dem Übernehmen festgelegt oder bestätigt hat.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ImportHints {
    pub name: Option<String>,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// Jeder Unterordner ist eine Instanz in einem bekannten Format.
    Folders,
    /// Unbekanntes Format: nach Spielordnern suchen.
    Scan,
    /// `launcher_profiles.json` des offiziellen Launchers.
    Official,
}

/// Wo andere Launcher üblicherweise liegen -- Windows, Linux (auch Flatpak)
/// und macOS. `dirs::data_dir()` ist unter Windows `%APPDATA%`.
fn candidates() -> Vec<(&'static str, PathBuf, Kind)> {
    let home = dirs::home_dir().unwrap_or_default();
    let data = dirs::data_dir().unwrap_or_else(|| home.join(".local/share"));
    let flat = home.join(".var/app");
    use Kind::*;

    vec![
        ("Prism Launcher", data.join("PrismLauncher/instances"), Folders),
        ("Prism Launcher", flat.join("org.prismlauncher.PrismLauncher/data/PrismLauncher/instances"), Folders),
        ("PolyMC", data.join("PolyMC/instances"), Folders),
        ("MultiMC", data.join("multimc/instances"), Folders),
        ("Modrinth App", data.join("ModrinthApp/profiles"), Folders),
        ("Modrinth App", data.join("com.modrinth.theseus/profiles"), Folders),
        ("Modrinth App", flat.join("com.modrinth.ModrinthApp/data/ModrinthApp/profiles"), Folders),
        ("CurseForge", home.join("curseforge/minecraft/Instances"), Folders),
        ("CurseForge", home.join("Documents/curseforge/minecraft/Instances"), Folders),
        ("ATLauncher", data.join("ATLauncher/instances"), Folders),
        ("ATLauncher", flat.join("com.atlauncher.ATLauncher/data/instances"), Folders),
        ("GDLauncher", data.join("gdlauncher_carbon/data/instances"), Folders),
        ("GDLauncher", data.join("gdlauncher_next/instances"), Folders),
        ("Dawn", data.join("Dawn"), Scan),
        ("Dawn", data.join("dawn"), Scan),
        ("Dawn", data.join(".dawn"), Scan),
        ("Dawn", data.join("gg.dawn.Launcher"), Scan),
        ("Dawn", home.join(".dawn"), Scan),
        ("Dawn", flat.join("gg.dawn.Launcher"), Scan),
        ("Feather", data.join(".feather"), Scan),
        ("Feather", home.join(".feather"), Scan),
        ("Technic", data.join(".technic/modpacks"), Folders),
        ("Technic", home.join(".technic/modpacks"), Folders),
        ("Minecraft Launcher", data.join(".minecraft"), Official),
        ("Minecraft Launcher", home.join(".minecraft"), Official),
        ("Minecraft Launcher", data.join("minecraft"), Official),
    ]
}

/// Sucht vorhandene Installationen samt ihren Instanzen.
pub fn detect() -> Vec<ForeignLauncher> {
    let mut seen = Vec::<PathBuf>::new();
    let mut out: Vec<ForeignLauncher> = Vec::new();

    for (name, dir, kind) in candidates() {
        let Ok(real) = dir.canonicalize() else { continue };
        if !real.is_dir() || seen.contains(&real) {
            continue;
        }
        seen.push(real);

        let mut instances = match kind {
            Kind::Folders => list_folders(&dir, name),
            Kind::Scan => scan(&dir, name),
            Kind::Official => official(&dir),
        };
        instances.retain(|i| !is_ours(Path::new(&i.path)));
        if instances.is_empty() {
            continue;
        }
        instances.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        // Flatpak und normale Installation desselben Launchers zusammen zeigen.
        if let Some(prev) = out.iter_mut().find(|l| l.launcher == name) {
            prev.count += instances.len();
            prev.instances.extend(instances);
            continue;
        }
        out.push(ForeignLauncher {
            launcher: name.to_string(),
            path: dir.display().to_string(),
            count: instances.len(),
            instances,
        });
    }
    out
}

/// Eigene Instanzen nicht als fremde anbieten -- der offizielle Launcher
/// führt sie, wenn sie dorthin geteilt wurden.
fn is_ours(path: &Path) -> bool {
    let Ok(ours) = crate::paths::root() else { return false };
    let ours = ours.canonicalize().unwrap_or(ours);
    path.canonicalize().map(|p| p.starts_with(&ours)).unwrap_or(false)
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn list_folders(dir: &Path, launcher: &str) -> Vec<ForeignInstance> {
    let db = modrinth_db(dir);
    subdirs(dir)
        .into_iter()
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .filter_map(|p| inspect_with(&p, db.as_ref()).ok())
        .map(|mut i| {
            if i.launcher.is_empty() {
                i.launcher = launcher.to_string();
            }
            i
        })
        .collect()
}

/* ---- Suche in unbekannten Ordnern ---------------------------------------- */

/// Ordner, in denen nie eine Instanz liegt, aber viel Inhalt.
const NOT_INSTANCES: [&str; 14] = [
    "assets", "libraries", "versions", "runtime", "cache", "caches", "logs", "meta",
    "node_modules", "jre", "java", "CacheStorage", "WebKitCache", "crash-reports",
];

/// Durchsucht einen Ordner bis in vier Ebenen nach Spielordnern.
fn scan(root: &Path, launcher: &str) -> Vec<ForeignInstance> {
    let mut out = Vec::new();
    scan_into(root, 0, launcher, &mut out);
    out
}

fn scan_into(dir: &Path, depth: usize, launcher: &str, out: &mut Vec<ForeignInstance>) {
    if depth > 4 || out.len() >= 100 {
        return;
    }
    if looks_like_game_dir(dir) {
        // `…/Profil/.minecraft` heisst nach dem Profil, nicht `.minecraft`.
        let root = match dir.file_name().and_then(|n| n.to_str()) {
            Some(".minecraft" | "minecraft" | "instance" | "game") => dir.parent().unwrap_or(dir),
            _ => dir,
        };
        if let Ok(mut i) = inspect(root) {
            i.launcher = launcher.to_string();
            out.push(i);
        }
        return;
    }
    for sub in subdirs(dir) {
        let name = sub.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if NOT_INSTANCES.contains(&name.as_str()) || is_symlink(&sub) {
            continue;
        }
        scan_into(&sub, depth + 1, launcher, out);
    }
}

fn is_symlink(p: &Path) -> bool {
    p.symlink_metadata().map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

/// Ein Spielordner hat Mods oder wenigstens Einstellungen und Welten.
fn looks_like_game_dir(dir: &Path) -> bool {
    jar_count(&dir.join("mods")) > 0 || (dir.join("options.txt").is_file() && dir.join("saves").is_dir())
}

fn jar_count(mods: &Path) -> usize {
    std::fs::read_dir(mods)
        .map(|it| {
            it.filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_string_lossy().ends_with(".jar"))
                .count()
        })
        .unwrap_or(0)
}

/* ---- Prism und MultiMC --------------------------------------------------- */

#[derive(Debug, Deserialize)]
pub struct MmcPack {
    #[serde(default)]
    pub components: Vec<MmcComponent>,
}

#[derive(Debug, Deserialize)]
pub struct MmcComponent {
    pub uid: String,
    #[serde(default)]
    pub version: String,
}

/// Liest `Schlüssel=Wert`-Dateien. Zeilen ohne Gleichheitszeichen und
/// Kommentare werden übergangen.
pub fn parse_cfg(raw: &str) -> HashMap<String, String> {
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('['))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// Ordnet die Bestandteilskennungen einem Loader zu.
pub fn loader_from_components(pack: &MmcPack) -> (String, Option<String>, String) {
    let mut mc_version = String::new();
    let mut loader = "vanilla".to_string();
    let mut loader_version = None;

    for c in &pack.components {
        match c.uid.as_str() {
            "net.minecraft" => mc_version = c.version.clone(),
            "net.fabricmc.fabric-loader" => {
                loader = "fabric".into();
                loader_version = Some(c.version.clone());
            }
            "org.quiltmc.quilt-loader" => {
                loader = "quilt".into();
                loader_version = Some(c.version.clone());
            }
            "net.neoforged" => {
                loader = "neoforge".into();
                loader_version = Some(c.version.clone());
            }
            "net.minecraftforge" => {
                loader = "forge".into();
                loader_version = Some(c.version.clone());
            }
            _ => {}
        }
    }

    (loader, loader_version, mc_version)
}

/* ---- Lesen einer einzelnen Instanz --------------------------------------- */

/// Was ein Format über eine Instanz weiss. Leere Felder füllt später
/// die Auswertung der Mods.
#[derive(Debug, Default)]
struct Meta {
    launcher: &'static str,
    name: Option<String>,
    mc_version: Option<String>,
    loader: Option<String>,
    loader_version: Option<String>,
}

/// Liest eine fremde Instanz, ohne etwas zu schreiben.
pub fn inspect(dir: &Path) -> Result<ForeignInstance> {
    let db = dir.parent().and_then(modrinth_db);
    inspect_with(dir, db.as_ref())
}

fn inspect_with(dir: &Path, db: Option<&HashMap<String, ModrinthRow>>) -> Result<ForeignInstance> {
    if !dir.is_dir() {
        return Err(Error::not_found(format!("{} ist kein Ordner", dir.display())));
    }

    let folder = dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = read_mmc(dir)
        .or_else(|| db.and_then(|db| db.get(&folder)).map(ModrinthRow::meta))
        .or_else(|| read_modrinth_legacy(dir))
        .or_else(|| read_curseforge(dir))
        .or_else(|| read_atlauncher(dir))
        .or_else(|| read_gdlauncher(dir));

    let game_dir = game_dir_of(dir);
    let mod_count = jar_count(&game_dir.join("mods"));
    if meta.is_none() && !looks_like_game_dir(&game_dir) {
        return Err(Error::other(
            "In diesem Ordner liegt keine Minecraft-Instanz (weder Mods noch Welten).",
        ));
    }
    let meta = meta.unwrap_or_default();

    let mut guessed = false;
    let mut mc_version = meta.mc_version.filter(|v| !v.is_empty()).unwrap_or_default();
    let mut loader = meta.loader.filter(|v| !v.is_empty()).map(|l| l.to_lowercase());
    if mc_version.is_empty() || loader.is_none() {
        let guess = guess_from_mods(&game_dir.join("mods"));
        if mc_version.is_empty() {
            if let Some(v) = guess.mc_version {
                mc_version = v;
                guessed = true;
            }
        }
        if loader.is_none() {
            guessed |= guess.loader.is_some();
            loader = Some(guess.loader.unwrap_or("vanilla").to_string());
        }
    }

    Ok(ForeignInstance {
        launcher: meta.launcher.to_string(),
        name: meta.name.filter(|n| !n.trim().is_empty()).unwrap_or(folder),
        path: dir.display().to_string(),
        mc_version,
        loader: loader.unwrap_or_else(|| "vanilla".into()),
        loader_version: meta.loader_version.filter(|v| !v.is_empty()),
        mod_count,
        guessed,
    })
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn str_of(v: &serde_json::Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn read_mmc(dir: &Path) -> Option<Meta> {
    let cfg = parse_cfg(&std::fs::read_to_string(dir.join("instance.cfg")).ok()?);
    let pack: MmcPack = serde_json::from_slice(&std::fs::read(dir.join("mmc-pack.json")).ok()?).ok()?;
    let (loader, loader_version, mc_version) = loader_from_components(&pack);
    Some(Meta {
        launcher: "Prism / MultiMC",
        name: cfg.get("name").cloned(),
        mc_version: Some(mc_version),
        loader: Some(loader),
        loader_version,
    })
}

/// Modrinth-App vor 0.8: `profile.json` im Ordner.
fn read_modrinth_legacy(dir: &Path) -> Option<Meta> {
    let v = read_json(&dir.join("profile.json"))?;
    let m = &v["metadata"];
    Some(Meta {
        launcher: "Modrinth App",
        name: str_of(&m["name"]),
        mc_version: str_of(&m["game_version"]),
        loader: str_of(&m["loader"]),
        loader_version: str_of(&m["loader_version"]["id"]).or_else(|| str_of(&m["loader_version"])),
    })
}

fn read_curseforge(dir: &Path) -> Option<Meta> {
    let v = read_json(&dir.join("minecraftinstance.json"))?;
    let mc = str_of(&v["gameVersion"]).or_else(|| str_of(&v["baseModLoader"]["minecraftVersion"]));
    let (loader, loader_version) = str_of(&v["baseModLoader"]["name"])
        .map(|n| split_loader_name(&n, mc.as_deref()))
        .unwrap_or((None, None));
    Some(Meta {
        launcher: "CurseForge",
        name: str_of(&v["name"]),
        mc_version: mc,
        loader: loader.or(Some("vanilla".into())),
        loader_version,
    })
}

/// `forge-47.2.0`, `neoforge-21.1.80`, `fabric-0.15.7-1.20.1`.
fn split_loader_name(name: &str, mc: Option<&str>) -> (Option<String>, Option<String>) {
    let Some((loader, rest)) = name.split_once('-') else { return (None, None) };
    let loader = loader.to_lowercase();
    if crate::loader::LoaderKind::parse(&loader).is_none() {
        return (None, None);
    }
    let rest = match mc {
        Some(mc) => rest.strip_suffix(&format!("-{mc}")).unwrap_or(rest),
        None => rest,
    };
    (Some(loader), Some(rest.to_string()))
}

fn read_atlauncher(dir: &Path) -> Option<Meta> {
    let v = read_json(&dir.join("instance.json"))?;
    let l = v.get("launcher")?;
    let lv = &l["loaderVersion"];
    Some(Meta {
        launcher: "ATLauncher",
        name: str_of(&l["name"]),
        mc_version: str_of(&v["id"]),
        loader: str_of(&lv["type"]).map(|t| t.to_lowercase()).or(Some("vanilla".into())),
        loader_version: str_of(&lv["version"]),
    })
}

/// GDLauncher Carbon. Die Schlüssel sind nicht dokumentiert; gelesen wird
/// darum nachsichtig, beide Schreibweisen und beide Formen der Fassung.
fn read_gdlauncher(dir: &Path) -> Option<Meta> {
    let v = read_json(&dir.join("instance.json"))?;
    let gc = v.get("game_configuration").or_else(|| v.get("gameConfiguration"))?;
    let ver = &gc["version"];
    let std = ver.get("Standard").unwrap_or(ver);
    let first = std["modloaders"].as_array().and_then(|a| a.first()).cloned();
    let loader = first.as_ref().and_then(|m| str_of(&m["type_"]).or_else(|| str_of(&m["type"])));
    Some(Meta {
        launcher: "GDLauncher",
        name: str_of(&v["name"]),
        mc_version: str_of(&std["release"]),
        loader: loader.map(|l| l.to_lowercase()).or(Some("vanilla".into())),
        loader_version: first.and_then(|m| str_of(&m["version"])),
    })
}

/* ---- Modrinth-App: app.db ------------------------------------------------ */

#[derive(Debug, Clone)]
struct ModrinthRow {
    name: String,
    game_version: String,
    loader: String,
    loader_version: Option<String>,
}

impl ModrinthRow {
    fn meta(&self) -> Meta {
        Meta {
            launcher: "Modrinth App",
            name: Some(self.name.clone()),
            mc_version: Some(self.game_version.clone()),
            loader: Some(self.loader.clone()),
            loader_version: self.loader_version.clone(),
        }
    }
}

/// Liest die Instanzliste aus `app.db` neben `profiles/`.
///
/// Die App hält die Datei offen und schreibt über ein WAL-Journal. Darum
/// wird eine Kopie samt Journal gelesen: so bleibt die Datei der App
/// unberührt, und auch frisch angelegte Instanzen sind dabei.
fn modrinth_db(profiles: &Path) -> Option<HashMap<String, ModrinthRow>> {
    if profiles.file_name()? != "profiles" {
        return None;
    }
    let db = profiles.parent()?.join("app.db");
    if !db.is_file() {
        return None;
    }
    let tmp = std::env::temp_dir().join(format!("buildmc-modrinth-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).ok()?;
    let rows = (|| {
        for ext in ["", "-wal", "-shm"] {
            let from = PathBuf::from(format!("{}{ext}", db.display()));
            if from.is_file() {
                std::fs::copy(&from, tmp.join(format!("app.db{ext}"))).ok()?;
            }
        }
        read_modrinth_rows(&tmp.join("app.db"))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    rows
}

fn read_modrinth_rows(db: &Path) -> Option<HashMap<String, ModrinthRow>> {
    let conn = rusqlite::Connection::open(db).ok()?;
    let queries = [
        // Seit Mitte 2026: Fassung und Loader je Inhaltsstand.
        "SELECT i.path, i.name, s.game_version, s.loader, s.loader_version
           FROM instances i LEFT JOIN instance_content_sets s ON s.id = i.applied_content_set_id",
        "SELECT path, name, game_version, mod_loader, mod_loader_version FROM profiles",
    ];
    for q in queries {
        let Ok(mut stmt) = conn.prepare(q) else { continue };
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    ModrinthRow {
                        name: r.get(1)?,
                        game_version: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        loader: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        loader_version: r.get(4)?,
                    },
                ))
            })
            .ok()?;
        return Some(rows.filter_map(|r| r.ok()).collect());
    }
    None
}

/* ---- Offizieller Launcher ------------------------------------------------ */

/// Profile mit eigenem Spielordner, dazu `.minecraft` selbst, wenn dort
/// Mods liegen.
fn official(mc_dir: &Path) -> Vec<ForeignInstance> {
    let Some(v) = read_json(&mc_dir.join("launcher_profiles.json")) else { return Vec::new() };
    let Some(profiles) = v["profiles"].as_object() else { return Vec::new() };

    let mut out: Vec<ForeignInstance> = Vec::new();
    let mut default_dir: Option<(String, String)> = None;
    for p in profiles.values() {
        let last_version = str_of(&p["lastVersionId"]).unwrap_or_default();
        let last_used = str_of(&p["lastUsed"]).unwrap_or_default();
        let Some(game_dir) = str_of(&p["gameDir"]).filter(|d| !d.is_empty()) else {
            if default_dir.as_ref().is_none_or(|(used, _)| last_used > *used) {
                default_dir = Some((last_used, last_version));
            }
            continue;
        };
        let dir = PathBuf::from(&game_dir);
        if !dir.is_dir() || out.iter().any(|i| i.path == game_dir) {
            continue;
        }
        let name = str_of(&p["name"]).filter(|n| !n.is_empty()).unwrap_or_else(|| game_dir.clone());
        out.push(official_instance(&dir, name, &last_version));
    }
    if let Some((_, last_version)) = default_dir {
        let path = mc_dir.display().to_string();
        if jar_count(&mc_dir.join("mods")) > 0 && !out.iter().any(|i| i.path == path) {
            out.push(official_instance(mc_dir, "Minecraft (.minecraft)".into(), &last_version));
        }
    }
    out
}

fn official_instance(dir: &Path, name: String, version_id: &str) -> ForeignInstance {
    let (loader, loader_version, mc) = parse_version_id(version_id);
    let guess = if mc.is_none() || loader.is_none() { guess_from_mods(&dir.join("mods")) } else { Guess::default() };
    let guessed = (mc.is_none() && guess.mc_version.is_some()) || (loader.is_none() && guess.loader.is_some());
    ForeignInstance {
        launcher: "Minecraft Launcher".into(),
        name,
        path: dir.display().to_string(),
        mc_version: mc.or(guess.mc_version).unwrap_or_default(),
        loader: loader.or(guess.loader.map(String::from)).unwrap_or_else(|| "vanilla".into()),
        loader_version,
        mod_count: jar_count(&dir.join("mods")),
        guessed,
    }
}

/// Zerlegt Versions-Ids des offiziellen Launchers in Loader, Loader-Fassung
/// und Minecraft-Fassung.
fn parse_version_id(id: &str) -> (Option<String>, Option<String>, Option<String>) {
    let id = id.trim();
    for (prefix, loader) in [("fabric-loader-", "fabric"), ("quilt-loader-", "quilt")] {
        if let Some(rest) = id.strip_prefix(prefix) {
            // `0.16.9-1.20.1`: Loader zuerst, Minecraft zuletzt.
            if let Some((lv, mc)) = rest.split_once('-') {
                return (Some(loader.into()), Some(lv.into()), Some(mc.into()));
            }
        }
    }
    if let Some(lv) = id.strip_prefix("neoforge-") {
        return (Some("neoforge".into()), Some(lv.into()), neoforge_minecraft(lv));
    }
    if let Some((mc, lv)) = id.split_once("-forge-") {
        return (Some("forge".into()), Some(lv.into()), Some(mc.into()));
    }
    if let Some((mc, _)) = id.split_once("-forge") {
        return (Some("forge".into()), None, Some(mc.into()));
    }
    if id.starts_with("latest-") || id.is_empty() {
        return (None, None, None);
    }
    // Reine Fassung (`1.21.4`) oder mit Zusatz (`1.20.1-OptiFine_HD_U_I6`).
    let mc = id.split(['-', ' ']).next().unwrap_or(id);
    if mc.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return (Some("vanilla".into()), None, Some(mc.into()));
    }
    (None, None, None)
}

/// NeoForge `21.1.80` gehört zu Minecraft 1.21.1, `21.0.x` zu 1.21.
/// Ab Minecraft 26 tragen beide dieselbe Zählung, das bleibt der Mod-Auswertung.
fn neoforge_minecraft(lv: &str) -> Option<String> {
    let mut it = lv.split('.');
    let major: u32 = it.next()?.parse().ok()?;
    let minor: u32 = it.next()?.parse().ok()?;
    if !(20..=25).contains(&major) {
        return None;
    }
    Some(if minor == 0 { format!("1.{major}") } else { format!("1.{major}.{minor}") })
}

/* ---- Aus den Mods schliessen --------------------------------------------- */

#[derive(Debug, Default, PartialEq)]
pub struct Guess {
    pub loader: Option<&'static str>,
    pub mc_version: Option<String>,
}

/// Bestimmt Loader und Minecraft-Fassung nach Mehrheit der Mods. Mehr als
/// 80 Dateien zu öffnen ändert an der Mehrheit nichts mehr.
pub fn guess_from_mods(mods: &Path) -> Guess {
    let mut jars: Vec<PathBuf> = std::fs::read_dir(mods)
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default();
    jars.retain(|p| p.extension().is_some_and(|e| e == "jar"));
    jars.sort();
    jars.truncate(80);

    let mut loaders: HashMap<&'static str, usize> = HashMap::new();
    let mut versions: HashMap<String, usize> = HashMap::new();
    for jar in &jars {
        if let Some(p) = crate::mods::jar::platform(jar) {
            *loaders.entry(p.loader).or_default() += 1;
            for c in &p.minecraft {
                if let Some((v, w)) = version_from_constraint(c) {
                    *versions.entry(v).or_default() += w;
                }
            }
        }
        let name = jar.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(v) = version_from_filename(&name) {
            *versions.entry(v).or_default() += 1;
        }
    }

    let mc_version = versions
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| cmp_version(&a.0, &b.0)))
        .map(|(v, _)| v);

    // Dateien mit beiden Beschreibungen laufen auf beiden; sie entscheiden
    // nur, wenn sonst nichts dafür oder dagegen spricht.
    let both = loaders.remove("forge+neoforge").unwrap_or(0);
    let mut loader = loaders
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)))
        .map(|(l, _)| l);
    if loader.is_none() && both > 0 {
        let modern = mc_version.as_deref().is_some_and(|v| cmp_version(v, "1.20.4").is_ge());
        loader = Some(if modern { "neoforge" } else { "forge" });
    }
    Guess { loader, mc_version }
}

/// Erste Fassung in einer Angabe wie `~1.20.1`, `>=1.21`, `[1.20.1,1.21)`
/// oder `1.21.x`, mit Gewicht: eine genaue Angabe zählt dreifach, eine
/// Untergrenze oder ein Bereich einfach.
fn version_from_constraint(c: &str) -> Option<(String, usize)> {
    let c = c.trim();
    let token = first_version(c)?;
    let bare = c.trim_start_matches(['~', '^', '=']).trim_start_matches('[').trim_end_matches(']');
    let weight = if bare == token { 3 } else { 1 };
    is_minecraft_version(&token).then_some((token, weight))
}

/// `sodium-fabric-0.6.0+mc1.21.4.jar`, `jei-1.20.1-forge-15.2.0.jar`,
/// `fabric-api-0.130.0+26.3.jar`.
fn version_from_filename(name: &str) -> Option<String> {
    let stem = name.trim_end_matches(".jar");
    if let Some(pos) = stem.find("mc") {
        if let Some(v) = first_version(&stem[pos + 2..]).filter(|v| is_minecraft_version(v)) {
            if stem[pos + 2..].starts_with(&v) {
                return Some(v);
            }
        }
    }
    if let Some((_, after)) = stem.rsplit_once('+') {
        if let Some(v) = first_version(after).filter(|v| is_minecraft_version(v)) {
            return Some(v);
        }
    }
    // Eigener Abschnitt `-1.20.1-`; nur alte Zählung, sonst wären
    // Mod-Fassungen wie `21.4.0` nicht zu unterscheiden.
    stem.split(['-', '_'])
        .find(|p| p.starts_with("1.") && first_version(p).as_deref() == Some(*p))
        .filter(|p| is_minecraft_version(p))
        .map(String::from)
}

/// Die erste Folge `Zahl.Zahl[.Zahl]` in einem Text.
fn first_version(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() || (i > 0 && b[i - 1].is_ascii_digit()) {
            i += 1;
            continue;
        }
        let start = i;
        let mut parts = 0;
        let mut j = i;
        loop {
            let num = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j == num {
                break;
            }
            parts += 1;
            if parts < 3 && j + 1 < b.len() && b[j] == b'.' && b[j + 1].is_ascii_digit() {
                j += 1;
            } else {
                break;
            }
        }
        if parts >= 2 {
            return Some(s[start..j].to_string());
        }
        i = j.max(i + 1);
    }
    None
}

/// `1.x` (alte Zählung) oder `26.x` (seit 2026 Jahr.Ausgabe).
fn is_minecraft_version(v: &str) -> bool {
    let mut it = v.split('.');
    let major: u32 = it.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    let minor: u32 = it.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    (major == 1 && (2..=21).contains(&minor)) || ((26..=40).contains(&major) && minor <= 12)
}

fn cmp_version(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| s.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parse(a).cmp(&parse(b))
}

/* ---- Übernehmen ---------------------------------------------------------- */

/// Wo die Spieldateien liegen: Prism `.minecraft`, GDLauncher `instance`,
/// die meisten anderen direkt im Instanzordner.
fn game_dir_of(dir: &Path) -> PathBuf {
    for name in [".minecraft", "minecraft", "instance"] {
        let candidate = dir.join(name);
        if candidate.is_dir() && (name != "instance" || looks_like_game_dir(&candidate)) {
            return candidate;
        }
    }
    dir.to_path_buf()
}

/// Übernimmt eine fremde Instanz.
///
/// Kopiert, nicht verschoben -- der andere Launcher bleibt benutzbar.
/// Protokolle und Zwischenspeicher bleiben zurück, die gehören zum alten Lauf.
/// Den Loader installiert der Aufrufer danach.
pub fn import(dir: &Path, hints: &ImportHints) -> Result<crate::instance::InstanceConfig> {
    let foreign = inspect(dir)?;
    let pick = |hint: &Option<String>, found: &str| {
        hint.as_deref().map(str::trim).filter(|h| !h.is_empty()).unwrap_or(found).to_string()
    };
    let mc_version = pick(&hints.mc_version, &foreign.mc_version);
    let loader = pick(&hints.loader, &foreign.loader).to_lowercase();
    let name = pick(&hints.name, &foreign.name);
    if mc_version.is_empty() {
        return Err(Error::other(
            "Die Minecraft-Version dieser Instanz ist unbekannt – bitte vor dem Übernehmen auswählen.",
        ));
    }
    if loader != "vanilla" && crate::loader::LoaderKind::parse(&loader).is_none() {
        return Err(Error::other(format!("{loader} ist kein bekannter Mod-Loader")));
    }
    // Eine gefundene Loader-Fassung gilt nur für den Loader und die
    // Minecraft-Fassung, zu denen sie gehört.
    let same = loader == foreign.loader && mc_version == foreign.mc_version;
    let loader_version = hints
        .loader_version
        .clone()
        .or(if same { foreign.loader_version.clone() } else { None })
        .filter(|v| !v.trim().is_empty());

    let mut instance = crate::instance::create(&name, &mc_version, &loader, false)?;
    instance.fabric_version = if loader == "vanilla" { None } else { loader_version };
    instance.notes = format!("Übernommen aus {} ({})", foreign.launcher, foreign.path);
    crate::instance::save(&instance)?;

    let from = game_dir_of(dir);
    let to = instance.game_dir()?;
    if from.is_dir() {
        let allowed = link_root(dir);
        if let Err(e) = copy_selected(&from, &to, true, &allowed) {
            // Keine halbe Instanz zurücklassen -- ein zweiter Versuch
            // ergäbe sonst eine Dublette.
            if let Ok(d) = crate::paths::instance_dir(&instance.id) {
                let _ = std::fs::remove_dir_all(d);
            }
            return Err(e);
        }
        if !to.join("options.txt").exists() {
            if let Some(src) = shared_settings(dir) {
                copy_settings(&src, &to);
            }
        }
    }

    Ok(instance)
}

/// Einstellungen, Schnellleiste und Serverliste des Spiels -- auch dann
/// mitgenommen, wenn der Launcher sie per Verknüpfung von woanders holt.
const SETTINGS: [&str; 6] = [
    "options.txt", "optionsof.txt", "optionsshaders.txt", "options.amecsapi.txt", "servers.dat", "hotbar.nbt",
];

/// Ist eine Verknüpfung eine Einstellungsdatei, die auf eine gleichnamige
/// Datei zeigt? Nur dann wird ihr auch nach aussen gefolgt; ein Link
/// `options.txt -> ~/.ssh/id_rsa` bleibt so zurück.
fn settings_link(path: &Path, name: &str) -> bool {
    SETTINGS.contains(&name)
        && std::fs::canonicalize(path).is_ok_and(|t| t.is_file() && t.file_name().is_some_and(|n| n == name))
}

/// Manche Launcher (Feather und sein Nachfolger Dawn) legen nur Mods und
/// Welten ins Profil, die Einstellungen aber in einen gemeinsamen Ordner.
/// Gesucht wird in den Ordnern über der Instanz und zuletzt in `.minecraft`.
fn shared_settings(dir: &Path) -> Option<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let data = dirs::data_dir().unwrap_or_else(|| home.join(".local/share"));
    let mut places = Vec::new();
    for up in dir.ancestors().skip(1).take(3) {
        if up == home || up.parent().is_none() {
            break;
        }
        places.extend([up.to_path_buf(), up.join(".minecraft"), up.join("minecraft")]);
    }
    places.extend([data.join(".minecraft"), home.join(".minecraft"), data.join("minecraft")]);
    places.into_iter().find(|p| p.join("options.txt").is_file() && !is_ours(p))
}

fn copy_settings(from: &Path, to: &Path) {
    for name in SETTINGS {
        let (src, dst) = (from.join(name), to.join(name));
        if src.is_file() && !dst.exists() {
            let _ = std::fs::copy(&src, &dst);
        }
    }
}

/// Wohin verknüpfte Dateien zeigen dürfen, damit sie mitkommen: in die
/// Instanz selbst oder in den Datenordner ihres Launchers (die Modrinth-App
/// verlinkt etwa die Schnellleiste nach `ModrinthApp/synced-options`).
/// Liegt die Instanz direkt im Home-Ordner, nur in die Instanz -- sonst
/// könnte ein fremder Ordner per Link beliebige Dateien einsammeln.
fn link_root(dir: &Path) -> PathBuf {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let home = dirs::home_dir().and_then(|h| h.canonicalize().ok());
    match dir.parent().and_then(Path::parent) {
        Some(g) if g.parent().is_some() && Some(g) != home.as_deref() && !home.as_deref().is_some_and(|h| h.starts_with(g)) => g.to_path_buf(),
        _ => dir,
    }
}

/// Bleibt in jeder Tiefe zurück.
const SKIP: [&str; 5] = ["logs", "crash-reports", ".fabric", ".mixin.out", ".cache"];

/// Bleibt nur in der obersten Ebene zurück: Dateien der Launcher selbst.
/// Gerade der offizielle Launcher hat Bibliotheken, Laufzeit und Konten
/// neben den Spieldaten liegen.
const SKIP_TOP: [&str; 24] = [
    "assets", "versions", "libraries", "runtime", "bin", "natives", "webcache", "webcache2",
    "launcher", "staging", "update_files", "cache", "meta", "quickPlay",
    "instance.cfg", "mmc-pack.json", "minecraftinstance.json", "instance.json", "profile.json",
    "launcher_profiles.json", "launcher_accounts.json", "launcher_msa_credentials.bin",
    "usercache.json", "usernamecache.json",
];

fn copy_selected(from: &Path, to: &Path, top: bool, allowed: &Path) -> Result<()> {
    crate::paths::ensure_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if SKIP.contains(&name_str.as_ref()) {
            continue;
        }
        if top
            && (SKIP_TOP.contains(&name_str.as_ref())
                || name_str.starts_with("launcher_")
                || name_str.ends_with(".log"))
        {
            continue;
        }
        let target = to.join(&name);
        let is_link = entry.file_type()?.is_symlink();
        // Verknuepfte Ordner nicht betreten: ein Link auf einen Elternordner
        // wuerde sonst endlos kopieren, einer nach aussen fremde Daten holen.
        if is_link && entry.path().is_dir() {
            continue;
        }
        if entry.path().is_dir() {
            copy_selected(&entry.path(), &target, false, allowed)?;
        } else if is_link
            && !std::fs::canonicalize(entry.path()).is_ok_and(|t| t.starts_with(allowed))
            && !(top && settings_link(&entry.path(), &name_str))
        {
            continue;
        } else if name_str.ends_with(".jar") && crate::mods::jar::launcher_client(&entry.path()).is_some() {
            // Die Client-Mod des alten Launchers laeuft nur dort.
            continue;
        } else if let Err(e) = std::fs::copy(entry.path(), &target) {
            // Ein Link ins Leere (die Modrinth-App verlinkt etwa die
            // Schnellleiste) ist kein Grund, den ganzen Import abzubrechen.
            if !is_link {
                return Err(e.into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("buildmc-fremd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Ein Jar mit nur einer Beschreibungsdatei.
    fn jar(path: &Path, entry: &str, body: &str) {
        use std::io::Write;
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.start_file(entry, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(body.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn verknuepfter_ordner_fuehrt_nicht_in_eine_schleife() {
        let base = tmp("link");
        let von = base.join("von");
        std::fs::create_dir_all(von.join("config")).unwrap();
        std::fs::write(von.join("config/a.txt"), "a").unwrap();
        std::os::unix::fs::symlink(&von, von.join("config/zurueck")).unwrap();
        std::os::unix::fs::symlink(base.join("gibtsnicht"), von.join("hotbar.nbt")).unwrap();
        copy_selected(&von, &base.join("nach"), true, &von).unwrap();
        assert!(base.join("nach/config/a.txt").is_file());
        assert!(!base.join("nach/config/zurueck").exists());
        assert!(!base.join("nach/hotbar.nbt").exists(), "Link ins Leere wird übergangen");
        std::fs::write(base.join("geheim.txt"), "x").unwrap();
        std::os::unix::fs::symlink(base.join("geheim.txt"), von.join("options.txt")).unwrap();
        std::fs::write(von.join("config/b.txt"), "b").unwrap();
        std::os::unix::fs::symlink(von.join("config/b.txt"), von.join("innen.txt")).unwrap();
        let _ = std::fs::remove_dir_all(base.join("nach"));
        copy_selected(&von, &base.join("nach"), true, &von).unwrap();
        assert!(!base.join("nach/options.txt").exists(), "Link nach außen wird nicht gefolgt");
        assert!(base.join("nach/innen.txt").is_file(), "Link innerhalb kommt mit");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn launcherdateien_bleiben_zurueck() {
        let base = tmp("skip");
        let von = base.join(".minecraft");
        for d in ["mods", "saves/Welt", "libraries/x", "versions/1.20.1"] {
            std::fs::create_dir_all(von.join(d)).unwrap();
        }
        std::fs::write(von.join("launcher_accounts.json"), "{}").unwrap();
        std::fs::write(von.join("options.txt"), "").unwrap();
        copy_selected(&von, &base.join("nach"), true, &von).unwrap();
        assert!(base.join("nach/saves/Welt").is_dir());
        assert!(base.join("nach/options.txt").is_file());
        assert!(!base.join("nach/libraries").exists());
        assert!(!base.join("nach/versions").exists());
        assert!(!base.join("nach/launcher_accounts.json").exists(), "Konten nie mitnehmen");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cfg_wird_gelesen() {
        let raw = "[General]\nname=Meine Instanz\n# Kommentar\nJavaPath=/usr/bin/java\nkaputt\n";
        let cfg = parse_cfg(raw);
        assert_eq!(cfg.get("name").unwrap(), "Meine Instanz");
        assert_eq!(cfg.get("JavaPath").unwrap(), "/usr/bin/java");
        assert!(!cfg.contains_key("kaputt"), "Zeilen ohne = werden übergangen");
        assert_eq!(cfg.len(), 2, "Abschnittsmarke und Kommentar zählen nicht");
    }

    #[test]
    fn bestandteile_ergeben_loader_und_version() {
        let pack: MmcPack = serde_json::from_str(
            r#"{"components":[
                {"uid":"net.minecraft","version":"1.21.4"},
                {"uid":"net.fabricmc.fabric-loader","version":"0.19.5"}
            ]}"#,
        ).unwrap();
        let (loader, lv, mc) = loader_from_components(&pack);
        assert_eq!(loader, "fabric");
        assert_eq!(lv.as_deref(), Some("0.19.5"));
        assert_eq!(mc, "1.21.4");
    }

    #[test]
    fn ohne_loader_bleibt_es_vanilla() {
        let pack: MmcPack = serde_json::from_str(
            r#"{"components":[{"uid":"net.minecraft","version":"1.16.5"}]}"#,
        ).unwrap();
        let (loader, lv, mc) = loader_from_components(&pack);
        assert_eq!(loader, "vanilla");
        assert!(lv.is_none());
        assert_eq!(mc, "1.16.5");
    }

    #[test]
    fn neoforge_wird_erkannt() {
        let pack: MmcPack = serde_json::from_str(
            r#"{"components":[{"uid":"net.neoforged","version":"21.1.80"}]}"#,
        ).unwrap();
        assert_eq!(loader_from_components(&pack).0, "neoforge");
    }

    #[test]
    fn prism_instanz_mit_minecraft_unterordner() {
        let dir = tmp("prism");
        std::fs::write(dir.join("instance.cfg"), "[General]\nname=Prism Pack\n").unwrap();
        std::fs::write(dir.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},
            {"uid":"net.neoforged","version":"21.1.80"}]}"#).unwrap();
        std::fs::create_dir_all(dir.join(".minecraft/mods")).unwrap();
        jar(&dir.join(".minecraft/mods/a.jar"), "META-INF/neoforge.mods.toml", "modId=\"a\"");
        let i = inspect(&dir).unwrap();
        assert_eq!((i.name.as_str(), i.mc_version.as_str(), i.loader.as_str(), i.mod_count), ("Prism Pack", "1.21.1", "neoforge", 1));
        assert!(!i.guessed);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn leerer_ordner_wird_abgewiesen() {
        let dir = tmp("leer");
        assert!(inspect(&dir).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn curseforge_instanz() {
        let dir = tmp("cf");
        std::fs::write(dir.join("minecraftinstance.json"), r#"{"name":"All the Mods","gameVersion":"1.20.1",
            "baseModLoader":{"name":"forge-47.2.0","minecraftVersion":"1.20.1"}}"#).unwrap();
        let i = inspect(&dir).unwrap();
        assert_eq!((i.name.as_str(), i.mc_version.as_str(), i.loader.as_str()), ("All the Mods", "1.20.1", "forge"));
        assert_eq!(i.loader_version.as_deref(), Some("47.2.0"));
        assert_eq!(split_loader_name("fabric-0.15.7-1.20.1", Some("1.20.1")).1.as_deref(), Some("0.15.7"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn atlauncher_instanz() {
        let dir = tmp("atl");
        std::fs::write(dir.join("instance.json"), r#"{"id":"1.20.1","libraries":[],
            "launcher":{"name":"Pack","loaderVersion":{"version":"0.15.7","type":"Fabric"}}}"#).unwrap();
        let i = inspect(&dir).unwrap();
        assert_eq!((i.name.as_str(), i.mc_version.as_str(), i.loader.as_str()), ("Pack", "1.20.1", "fabric"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn gdlauncher_instanz_mit_unterordner() {
        let dir = tmp("gdl");
        std::fs::write(dir.join("instance.json"), r#"{"name":"GD","game_configuration":{"version":
            {"release":"1.21.1","modloaders":[{"type_":"neoforge","version":"21.1.80"}]}}}"#).unwrap();
        std::fs::create_dir_all(dir.join("instance/mods")).unwrap();
        jar(&dir.join("instance/mods/a.jar"), "META-INF/neoforge.mods.toml", "modId=\"a\"");
        let i = inspect(&dir).unwrap();
        assert_eq!((i.mc_version.as_str(), i.loader.as_str(), i.mod_count), ("1.21.1", "neoforge", 1));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unbekannter_ordner_verraet_sich_ueber_die_mods() {
        let dir = tmp("dawn");
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        jar(&dir.join("mods/sodium.jar"), "fabric.mod.json", r#"{"id":"sodium","depends":{"minecraft":"~1.21.4"}}"#);
        jar(&dir.join("mods/iris.jar"), "fabric.mod.json", r#"{"id":"iris","depends":{"minecraft":["1.21.4"]}}"#);
        jar(&dir.join("mods/lib.jar"), "fabric.mod.json", r#"{"id":"lib","depends":{"minecraft":">=1.20"}}"#);
        let i = inspect(&dir).unwrap();
        assert_eq!((i.mc_version.as_str(), i.loader.as_str()), ("1.21.4", "fabric"));
        assert!(i.guessed);
        assert_eq!(i.mod_count, 3);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn suche_findet_profile_in_unterordnern() {
        let base = tmp("scan");
        std::fs::create_dir_all(base.join("profiles/PvP/.minecraft/mods")).unwrap();
        jar(&base.join("profiles/PvP/.minecraft/mods/x.jar"), "fabric.mod.json", r#"{"id":"x","depends":{"minecraft":"1.8.9"}}"#);
        std::fs::create_dir_all(base.join("cache/mods")).unwrap();
        jar(&base.join("cache/mods/y.jar"), "fabric.mod.json", r#"{"id":"y"}"#);
        let found = scan(&base, "Dawn");
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, "PvP");
        assert_eq!(found[0].mc_version, "1.8.9");
        assert_eq!(found[0].launcher, "Dawn");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn modrinth_datenbank_neues_und_altes_schema() {
        let dir = tmp("mr");
        let neu = dir.join("neu.db");
        let c = rusqlite::Connection::open(&neu).unwrap();
        c.execute_batch(
            "CREATE TABLE instances (id TEXT, path TEXT, applied_content_set_id TEXT, name TEXT);
             CREATE TABLE instance_content_sets (id TEXT, game_version TEXT, loader TEXT, loader_version TEXT);
             INSERT INTO instances VALUES ('local:1','Horror 1.0.0','cs:1','Horror');
             INSERT INTO instance_content_sets VALUES ('cs:1','1.20.1','neoforge','47.1.106');",
        ).unwrap();
        drop(c);
        let rows = read_modrinth_rows(&neu).unwrap();
        let r = &rows["Horror 1.0.0"];
        assert_eq!((r.name.as_str(), r.game_version.as_str(), r.loader.as_str()), ("Horror", "1.20.1", "neoforge"));

        let alt = dir.join("alt.db");
        let c = rusqlite::Connection::open(&alt).unwrap();
        c.execute_batch(
            "CREATE TABLE profiles (path TEXT, name TEXT, game_version TEXT, mod_loader TEXT, mod_loader_version TEXT);
             INSERT INTO profiles VALUES ('Aged','Aged','1.20.1','fabric','0.16.9');",
        ).unwrap();
        drop(c);
        assert_eq!(read_modrinth_rows(&alt).unwrap()["Aged"].loader_version.as_deref(), Some("0.16.9"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn versions_ids_des_offiziellen_launchers() {
        let s = |v: Option<String>| v.unwrap_or_default();
        let t = |id| { let (l, lv, mc) = parse_version_id(id); (s(l), s(lv), s(mc)) };
        assert_eq!(t("fabric-loader-0.20.1-26.3"), ("fabric".into(), "0.20.1".into(), "26.3".into()));
        assert_eq!(t("1.20.1-forge-47.2.0"), ("forge".into(), "47.2.0".into(), "1.20.1".into()));
        assert_eq!(t("neoforge-21.1.80"), ("neoforge".into(), "21.1.80".into(), "1.21.1".into()));
        assert_eq!(t("1.21.4"), ("vanilla".into(), "".into(), "1.21.4".into()));
        assert_eq!(t("latest-release"), ("".into(), "".into(), "".into()));
    }

    #[test]
    fn fassungen_aus_angaben_und_dateinamen() {
        assert_eq!(version_from_constraint("[1.20.1,1.21)"), Some(("1.20.1".into(), 1)));
        assert_eq!(version_from_constraint("~1.21.4"), Some(("1.21.4".into(), 3)));
        assert_eq!(version_from_constraint("[1.20.1]"), Some(("1.20.1".into(), 3)));
        assert_eq!(version_from_constraint(">=1.20"), Some(("1.20".into(), 1)));
        assert_eq!(version_from_constraint("*"), None);
        assert_eq!(version_from_filename("sodium-fabric-0.6.0+mc1.21.4.jar").as_deref(), Some("1.21.4"));
        assert_eq!(version_from_filename("fabric-api-0.130.0+26.3.jar").as_deref(), Some("26.3"));
        assert_eq!(version_from_filename("jei-1.20.1-forge-15.2.0.jar").as_deref(), Some("1.20.1"));
        assert_eq!(version_from_filename("create-6.0.4.jar"), None);
    }

    /// Zeigt, was auf diesem Rechner gefunden wird: `cargo test --lib echte -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn echte_launcher_auflisten() {
        for l in detect() {
            println!("{} ({}) – {} Instanzen", l.launcher, l.path, l.count);
            for i in l.instances {
                println!("  {} | {} {} {:?} | {} Mods{}", i.name, i.mc_version, i.loader, i.loader_version, i.mod_count, if i.guessed { " (geschätzt)" } else { "" });
                let g = guess_from_mods(&game_dir_of(Path::new(&i.path)).join("mods"));
                println!("    aus den Mods: {:?} {:?}", g.mc_version, g.loader);
            }
        }
    }

    /// Übernimmt die kleinste gefundene Instanz in einen Wegwerf-Datenordner:
    /// `XDG_DATA_HOME=/tmp/x cargo test --lib echter_import -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn echter_import_in_wegwerfordner() {
        let all: Vec<_> = detect().into_iter().flat_map(|l| l.instances).collect();
        let small = all.iter().filter(|i| i.mod_count > 0).min_by_key(|i| i.mod_count).expect("keine Instanz");
        let inst = import(Path::new(&small.path), &ImportHints::default()).unwrap();
        let game = inst.game_dir().unwrap();
        println!("{} -> {} ({} {} {:?})", small.path, game.display(), inst.mc_version, inst.loader, inst.fabric_version);
        assert_eq!(jar_count(&game.join("mods")), small.mod_count);
        for e in std::fs::read_dir(&game).unwrap() {
            println!("  {}", e.unwrap().file_name().to_string_lossy());
        }
    }

    #[cfg(unix)]
    #[test]
    fn verknuepfte_einstellungen_kommen_mit() {
        let base = tmp("optlink");
        std::fs::create_dir_all(base.join("geteilt")).unwrap();
        std::fs::write(base.join("geteilt/options.txt"), "fov:0.5").unwrap();
        std::fs::write(base.join("geheim.txt"), "x").unwrap();
        let von = base.join("profil");
        std::fs::create_dir_all(&von).unwrap();
        std::os::unix::fs::symlink(base.join("geteilt/options.txt"), von.join("options.txt")).unwrap();
        std::os::unix::fs::symlink(base.join("geheim.txt"), von.join("servers.dat")).unwrap();
        copy_selected(&von, &base.join("nach"), true, &von).unwrap();
        assert_eq!(std::fs::read_to_string(base.join("nach/options.txt")).unwrap(), "fov:0.5");
        assert!(!base.join("nach/servers.dat").exists(), "Link auf eine andere Datei bleibt zurück");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn gemeinsame_einstellungen_ueber_dem_profil() {
        let base = tmp("shared");
        std::fs::create_dir_all(base.join("Dawn/profiles/PvP/mods")).unwrap();
        std::fs::create_dir_all(base.join("Dawn/minecraft")).unwrap();
        std::fs::write(base.join("Dawn/minecraft/options.txt"), "gamma:1").unwrap();
        let found = shared_settings(&base.join("Dawn/profiles/PvP")).unwrap();
        assert_eq!(found, base.join("Dawn/minecraft"));
        copy_settings(&found, &base.join("nach"));
        assert!(!base.join("nach/options.txt").exists(), "Ziel fehlt -> nichts erzwingen");
        std::fs::create_dir_all(base.join("nach")).unwrap();
        copy_settings(&found, &base.join("nach"));
        assert_eq!(std::fs::read_to_string(base.join("nach/options.txt")).unwrap(), "gamma:1");
        let _ = std::fs::remove_dir_all(&base);
    }
}
