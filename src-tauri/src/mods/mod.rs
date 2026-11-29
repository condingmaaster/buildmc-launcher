//! Modverwaltung: auflisten, installieren, entfernen, umschalten.

pub mod check;
pub mod compare;
pub mod jar;
pub mod listing;
pub mod meta;
pub mod plan;
pub mod profiles;
pub mod tags;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;

use crate::download::{self, Item, Sink};
use crate::error::{Error, Result};
use crate::{modrinth, paths};

pub use meta::{is_enabled, toggled_name, ModMeta};

/// Eine installierte Mod, wie die Oberflaeche sie sieht.
#[derive(Debug, Clone, Serialize)]
pub struct InstalledMod {
    pub filename: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub provider: Option<String>,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub icon_url: Option<String>,
    /// Neuere passende Fassung, sofern gesucht wurde.
    pub update_available: Option<String>,
    pub depends_on: Vec<String>,
    pub size_bytes: u64,
}

pub(crate) fn mods_dir(instance_id: &str) -> Result<PathBuf> {
    let dir = paths::instance_game_dir(instance_id)?.join("mods");
    paths::ensure_dir(&dir)?;
    Ok(dir)
}

/// Alle Dateien im Mod-Ordner, mit dem was wir ueber sie wissen.
///
/// Zu jeder Datei wird zuerst die Ablage befragt; fehlt dort ein Eintrag --
/// weil die Datei von Hand hineingelegt wurde --, wird die Mod selbst
/// gelesen.
pub fn list(instance_id: &str) -> Result<Vec<InstalledMod>> {
    let dir = mods_dir(instance_id)?;
    let known = meta::load(instance_id);
    let mut out = Vec::new();

    for entry in std::fs::read_dir(&dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let filename = entry.file_name().to_string_lossy().into_owned();
        if !filename.ends_with(".jar") && !filename.ends_with(".jar.disabled") {
            continue;
        }

        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let enabled = meta::is_enabled(&filename);

        // Die Ablage kann den Eintrag unter beiden Namen fuehren.
        let record = known
            .get(&filename)
            .or_else(|| known.get(&meta::toggled_name(&filename)));

        let (name, version, provider, project_id, version_id, icon_url, depends_on) =
            match record {
                Some(m) => {
                    // Titel aus dem Portal, Fassung aus der Datei: die
                    // Fassungsnummer des Portals ist oft eine andere als
                    // die, die die Mod selbst nennt.
                    let from_jar = jar::read(&path);
                    (
                        if m.title.is_empty() { from_jar.name } else { m.title.clone() },
                        from_jar.version,
                        Some(m.provider.clone()),
                        Some(m.project_id.clone()),
                        Some(m.version_id.clone()),
                        m.icon_url.clone(),
                        m.depends_on.clone(),
                    )
                }
                None => {
                    let from_jar = jar::read(&path);
                    (from_jar.name, from_jar.version, None, None, None, None, Vec::new())
                }
            };

        out.push(InstalledMod {
            filename,
            name,
            version,
            enabled,
            provider,
            project_id,
            version_id,
            icon_url,
            update_available: None,
            depends_on,
            size_bytes,
        });
    }

    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// Holt Symbole und Titel fuer alle Eintraege nach, denen sie fehlen.
///
/// Ein Sammelabruf statt eines Aufrufs je Mod -- bei hundert Eintraegen
/// waere das sonst ein Sturm von Anfragen.
pub async fn enrich(instance_id: &str, mods: &mut [InstalledMod]) -> Result<()> {
    identify_by_hash(instance_id, mods).await;
    let missing: Vec<String> = mods
        .iter()
        .filter(|m| m.icon_url.is_none())
        .filter_map(|m| m.project_id.clone())
        .collect();

    if missing.is_empty() {
        return Ok(());
    }

    let found = modrinth::projects(&missing).await.unwrap_or_default();
    let mut store = meta::load(instance_id);

    for m in mods.iter_mut() {
        let Some(id) = &m.project_id else { continue };
        let Some((title, icon)) = found.get(id) else { continue };

        m.icon_url = icon.clone();
        if m.name.is_empty() {
            m.name = title.clone();
        }

        // Gleich mitschreiben, damit der naechste Aufruf ohne Netz auskommt.
        if let Some(record) = store.get_mut(&m.filename) {
            record.icon_url = icon.clone();
            if record.title.is_empty() {
                record.title = title.clone();
            }
        }
    }

    let _ = meta::save(instance_id, &store);
    Ok(())
}

/// Erkennt Mods ohne Herkunft (importiert, von Hand kopiert) ueber ihre
/// SHA-1 bei Modrinth und vermerkt sie, als waeren sie von dort installiert.
///
/// Was Modrinth nicht kennt, wird je Sitzung nur einmal gefragt -- sonst
/// wuerde jedes Oeffnen der Mod-Liste alle Dateien erneut einlesen.
async fn identify_by_hash(instance_id: &str, mods: &mut [InstalledMod]) {
    use std::collections::HashSet;
    use std::sync::Mutex;
    static GEFRAGT: Mutex<Option<HashSet<String>>> = Mutex::new(None);

    let Ok(dir) = mods_dir(instance_id) else { return };
    let schluessel = |m: &InstalledMod| format!("{instance_id}/{}/{}", m.filename, m.size_bytes);
    let offen: Vec<(usize, std::path::PathBuf)> = {
        let mut g = GEFRAGT.lock().unwrap_or_else(|e| e.into_inner());
        let gefragt = g.get_or_insert_with(HashSet::new);
        mods.iter()
            .enumerate()
            .filter(|(_, m)| m.project_id.is_none())
            .filter(|(_, m)| gefragt.insert(schluessel(m)))
            .map(|(i, m)| (i, dir.join(&m.filename)))
            .collect()
    };
    if offen.is_empty() {
        return;
    }

    let hashes: Vec<(usize, String)> = tokio::task::spawn_blocking(move || {
        use sha1::{Digest, Sha1};
        offen.into_iter()
            .filter_map(|(i, p)| {
                let bytes = std::fs::read(p).ok()?;
                Some((i, format!("{:x}", Sha1::digest(&bytes))))
            })
            .collect()
    })
    .await
    .unwrap_or_default();

    let liste: Vec<String> = hashes.iter().map(|(_, h)| h.clone()).collect();
    let Ok(treffer) = modrinth::versions_by_hash(&liste).await else {
        // Ohne Netz beim naechsten Mal erneut versuchen.
        let mut g = GEFRAGT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(gefragt) = g.as_mut() {
            for (i, _) in &hashes {
                gefragt.remove(&schluessel(&mods[*i]));
            }
        }
        return;
    };

    let mut store = meta::load(instance_id);
    let mut geaendert = false;
    for (i, h) in hashes {
        let Some((project, version)) = treffer.get(&h) else { continue };
        let m = &mut mods[i];
        m.provider = Some("modrinth".into());
        m.project_id = Some(project.clone());
        m.version_id = Some(version.clone());
        store.entry(m.filename.clone()).or_insert_with(|| meta::ModMeta {
            provider: "modrinth".into(),
            project_id: project.clone(),
            version_id: version.clone(),
            ..Default::default()
        });
        geaendert = true;
    }
    if geaendert {
        let _ = meta::save(instance_id, &store);
    }
}

/// Installiert eine Fassung in eine Instanz.
///
/// `provider` fehlt bei alten Aufrufen -- dann gilt Modrinth, wie es vor
/// CurseForge immer der Fall war.
pub async fn install(
    instance_id: &str,
    version_id: &str,
    provider: Option<&str>,
    sink: Arc<dyn Sink>,
) -> Result<InstalledMod> {
    let instance = crate::instance::load(instance_id)?;
    let von_curseforge = provider == Some("curseforge");
    let version = if von_curseforge {
        crate::curseforge::version(version_id).await?
    } else {
        modrinth::version(version_id).await?
    };
    plan::ensure_fit(&version, &instance.mc_version, &instance.loader)?;
    let dir = mods_dir(instance_id)?;
    // Der Name kommt aus der Portal-Antwort -- "../" darf nicht aus mods/ fuehren.
    if !crate::paths::is_bare_name(&version.filename) {
        return Err(Error::other(format!("Ungültiger Dateiname: {}", version.filename)));
    }
    let target = dir.join(&version.filename);

    download::fetch_all(
        vec![Item {
            url: version.url.clone(),
            target: target.clone(),
            sha1: version.sha1.clone(),
            size: version.size_bytes,
        }],
        1,
        true,
        "Mod wird geladen",
        "mod",
        sink,
    )
    .await?;

    // Titel und Symbol gleich mitnehmen, damit die Liste sofort vollstaendig ist.
    // CurseForge hat keinen Sammelabfrage-Endpunkt wie Modrinth -- bei
    // genau einem Projekt macht das ohnehin keinen Unterschied.
    let (title, icon_url) = if von_curseforge {
        crate::curseforge::project(&version.project_id)
            .await
            .unwrap_or((version.name.clone(), None))
    } else {
        modrinth::projects(&[version.project_id.clone()])
            .await
            .unwrap_or_default()
            .get(&version.project_id)
            .cloned()
            .unwrap_or((version.name.clone(), None))
    };

    meta::set(
        instance_id,
        &version.filename,
        ModMeta {
            provider: version.provider.clone(),
            project_id: version.project_id.clone(),
            version_id: version.version_id.clone(),
            title: title.clone(),
            icon_url: icon_url.clone(),
            depends_on: Vec::new(),
            installed_at: crate::instance::now(),
        },
    )?;

    let from_jar = jar::read(&target);
    Ok(InstalledMod {
        filename: version.filename,
        name: title,
        version: from_jar.version,
        enabled: true,
        provider: Some(version.provider),
        project_id: Some(version.project_id),
        version_id: Some(version.version_id),
        icon_url,
        update_available: None,
        depends_on: Vec::new(),
        size_bytes: version.size_bytes,
    })
}

/// Legt eine vorhandene Datei in die Instanz.
pub fn add_local(instance_id: &str, source: &Path) -> Result<InstalledMod> {
    if !source.is_file() {
        return Err(Error::not_found(format!("{} ist keine Datei", source.display())));
    }
    let name = source
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| Error::other("Dateiname nicht lesbar"))?;

    if !name.ends_with(".jar") {
        return Err(Error::other("Nur .jar-Dateien können als Mod hinzugefügt werden"));
    }

    let target = mods_dir(instance_id)?.join(&name);
    std::fs::copy(source, &target)?;

    let info = jar::read(&target);
    Ok(InstalledMod {
        filename: name,
        name: info.name,
        version: info.version,
        enabled: true,
        provider: None,
        project_id: None,
        version_id: None,
        icon_url: None,
        update_available: None,
        depends_on: Vec::new(),
        size_bytes: std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0),
    })
}

pub fn remove(instance_id: &str, filename: &str) -> Result<()> {
    let dir = mods_dir(instance_id)?;
    let path = paths::safe_join(&dir, filename)?;
    if path.exists() {
        std::fs::remove_file(&path)?;
    } else {
        // Vielleicht liegt sie im anderen Zustand vor.
        let alt = dir.join(meta::toggled_name(filename));
        if alt.exists() {
            std::fs::remove_file(alt)?;
        }
    }
    meta::remove(instance_id, filename)
}

/// Schaltet eine Mod an oder aus, indem die Datei umbenannt wird.
/// Schaltet Client-Mods anderer Launcher ab (siehe `jar::launcher_client`).
///
/// Sie kamen frueher beim Import mit oder werden von Hand hineinkopiert und
/// lassen das Spiel beim Start abstuerzen. Abgeschaltet statt geloescht:
/// die Datei bleibt, wer sie zurueckholen will, kann das.
pub fn park_launcher_clients(instance_id: &str) -> Vec<(String, &'static str)> {
    let Ok(dir) = mods_dir(instance_id) else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let filename = entry.file_name().to_string_lossy().into_owned();
        if !filename.ends_with(".jar") {
            continue;
        }
        if let Some(client) = jar::launcher_client(&entry.path()) {
            if toggle(instance_id, &filename).is_ok() {
                out.push((filename, client));
            }
        }
    }
    out
}

pub fn toggle(instance_id: &str, filename: &str) -> Result<String> {
    let dir = mods_dir(instance_id)?;
    let from = paths::safe_join(&dir, filename)?;
    if !from.exists() {
        return Err(Error::not_found(format!("{filename} liegt nicht im Mod-Ordner")));
    }

    let new_name = meta::toggled_name(filename);
    let to = dir.join(&new_name);
    if to.exists() {
        return Err(Error::other(format!(
            "{new_name} ist bereits vorhanden — die Mod liegt doppelt vor"
        )));
    }

    std::fs::rename(&from, &to)?;
    meta::rename(instance_id, filename, &new_name)?;
    Ok(new_name)
}

/// Sucht zu jeder installierten Mod eine neuere passende Fassung.
pub async fn check_updates(
    instance_id: &str,
    game_version: &str,
    loader: &str,
) -> Result<Vec<InstalledMod>> {
    let mut mods = list(instance_id)?;

    // Nur Modrinth-Mods: eine CurseForge-Kennung bei Modrinth nachzufragen
    // fuehrt bestenfalls ins Leere. Parallel, sonst dauert die Pruefung bei
    // hundert Mods Minuten.
    use futures::stream::{self, StreamExt};
    let anfragen: Vec<(usize, String, String)> = mods
        .iter()
        .enumerate()
        .filter(|(_, m)| m.provider.as_deref().unwrap_or("modrinth") == "modrinth")
        .filter_map(|(i, m)| Some((i, m.project_id.clone()?, m.version_id.clone()?)))
        .collect();
    let antworten: Vec<(usize, String, Vec<modrinth::ModVersion>)> = stream::iter(anfragen)
        .map(|(i, project_id, current)| async move {
            let v = modrinth::versions(&project_id, Some(game_version), Some(loader))
                .await
                .unwrap_or_default();
            (i, current, v)
        })
        .buffer_unordered(8)
        .collect()
        .await;

    for (i, current, available) in antworten {
        // Die neueste endgueltige Fassung, sofern sie eine andere ist.
        if let Some(newest) = available
            .iter()
            .find(|v| v.release_type == "release")
            .or_else(|| available.first())
        {
            if newest.version_id != current {
                mods[i].update_available = Some(newest.version_number.clone());
            }
        }
    }

    Ok(mods)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eigenes Verzeichnis je Test.
    ///
    /// Rust fuehrt Tests nebenlaeufig aus. Teilen sie sich eine Instanz,
    /// raeumt der eine weg, was der andere gerade benutzt -- der Test
    /// schlaegt dann mal fehl und mal nicht. Genau das ist hier passiert.
    fn temp_instance(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static ZAEHLER: AtomicU32 = AtomicU32::new(0);
        let id = format!(
            "test-mods-{}-{marke}-{}",
            std::process::id(),
            ZAEHLER.fetch_add(1, Ordering::Relaxed)
        );
        let dir = paths::instance_game_dir(&id).unwrap().join("mods");
        std::fs::create_dir_all(&dir).unwrap();
        id
    }

    fn cleanup(id: &str) {
        let _ = std::fs::remove_dir_all(paths::instance_dir(id).unwrap());
    }

    #[test]
    fn umschalten_benennt_um_und_zurueck() {
        let id = temp_instance("umschalten");
        let dir = mods_dir(&id).unwrap();
        std::fs::write(dir.join("sodium.jar"), b"x").unwrap();

        let disabled = toggle(&id, "sodium.jar").unwrap();
        assert_eq!(disabled, "sodium.jar.disabled");
        assert!(dir.join("sodium.jar.disabled").exists());
        assert!(!dir.join("sodium.jar").exists());

        let enabled = toggle(&id, "sodium.jar.disabled").unwrap();
        assert_eq!(enabled, "sodium.jar");
        assert!(dir.join("sodium.jar").exists());

        cleanup(&id);
    }

    #[test]
    fn liste_findet_beide_zustaende() {
        let id = temp_instance("liste");
        let dir = mods_dir(&id).unwrap();
        std::fs::write(dir.join("aaa-1.0.jar"), b"x").unwrap();
        std::fs::write(dir.join("bbb-2.0.jar.disabled"), b"x").unwrap();
        // Keine Mod -- muss ausgelassen werden.
        std::fs::write(dir.join("notizen.txt"), b"x").unwrap();

        let mods = list(&id).unwrap();
        assert_eq!(mods.len(), 2, "die Textdatei darf nicht mitgezählt werden");
        assert!(mods.iter().any(|m| m.enabled));
        assert!(mods.iter().any(|m| !m.enabled));

        cleanup(&id);
    }

    #[test]
    fn entfernen_raeumt_auch_den_abgeschalteten_zustand() {
        let id = temp_instance("entfernen");
        let dir = mods_dir(&id).unwrap();
        std::fs::write(dir.join("weg.jar.disabled"), b"x").unwrap();

        remove(&id, "weg.jar").unwrap();
        assert!(!dir.join("weg.jar.disabled").exists());

        cleanup(&id);
    }

    #[test]
    fn nur_jar_dateien_werden_angenommen() {
        let id = temp_instance("nur-jar");
        // Auch die Quelldatei eindeutig benennen.
        let quelle = std::env::temp_dir().join(format!("keine-mod-{}.txt", std::process::id()));
        std::fs::write(&quelle, b"x").unwrap();

        assert!(add_local(&id, &quelle).is_err());

        std::fs::remove_file(&quelle).ok();
        cleanup(&id);
    }
}
