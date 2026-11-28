//! Mod-Loader installieren.
//!
//! Fabric und Quilt stellen eine Meta-API bereit, die ein fertiges
//! Versionsprofil liefert: eine Versions-JSON mit `inheritsFrom`, die von
//! der Grundversion erbt und nur die eigenen Bibliotheken und Argumente
//! ergaenzt. Installieren heisst deshalb schlicht: Profil holen, ablegen.
//! Den Rest erledigt die vorhandene Startkette, die Vererbung ohnehin
//! aufloest.
//!
//! **Forge und NeoForge gehen diesen Weg nicht.** Sie liefern kein Profil,
//! sondern einen Installer-Jar, der mit Java ausgefuehrt werden muss und
//! dabei die Minecraft-Jar umschreibt. Der Installer kennt einen Modus ohne
//! Fenster (`--installClient <Ordner>`) und legt Versions-JSON und
//! Bibliotheken genau dort ab, wo die Startkette sie ohnehin sucht -- im
//! Launcher-Stamm mit `versions/` und `libraries/`.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::{http, paths};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind {
    Fabric,
    Quilt,
    NeoForge,
    Forge,
}

impl LoaderKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "fabric" => Some(Self::Fabric),
            "quilt" => Some(Self::Quilt),
            "neoforge" => Some(Self::NeoForge),
            "forge" => Some(Self::Forge),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::NeoForge => "NeoForge",
            Self::Forge => "Forge",
        }
    }

    /// Nur diese beiden lassen sich ueber ein Profil installieren.
    fn meta_base(self) -> Option<&'static str> {
        match self {
            Self::Fabric => Some("https://meta.fabricmc.net/v2"),
            Self::Quilt => Some("https://meta.quiltmc.org/v3"),
            _ => None,
        }
    }

    /// Wie das Versionsverzeichnis heisst.
    ///
    /// Die Benennung stammt aus dem offiziellen Installer und wird von
    /// allen Launchern so erwartet.
    pub fn version_id(self, loader_version: &str, mc_version: &str) -> String {
        match self {
            Self::Fabric => format!("fabric-loader-{loader_version}-{mc_version}"),
            Self::Quilt => format!("quilt-loader-{loader_version}-{mc_version}"),
            // NeoForge fuer 1.20.1 ist noch der Forge-Abzweig und benennt sich wie Forge.
            Self::NeoForge if neoforge_legacy(mc_version) => {
                format!("{mc_version}-forge-{}", forge_short(loader_version, mc_version))
            }
            Self::NeoForge => format!("neoforge-{loader_version}"),
            Self::Forge => format!("{mc_version}-forge-{loader_version}"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LoaderVersion {
    pub version: String,
    /// Als endgueltig gekennzeichnet. Voreinstellung sollte immer eine
    /// stabile Fassung sein.
    pub stable: bool,
    /// Bereits abgelegt?
    pub installed: bool,
}

/* ---- Rohformat der Meta-APIs ------------------------------------------ */

#[derive(Debug, Deserialize)]
struct MetaEntry {
    loader: MetaLoader,
}

#[derive(Debug, Deserialize)]
struct MetaLoader {
    version: String,
    #[serde(default)]
    stable: bool,
}

/// Die verfuegbaren Loader-Fassungen fuer eine Minecraft-Version.
///
/// Die Liste kommt neueste zuerst; stabile werden vorgezogen, damit die
/// Voreinstellung in der Oberflaeche nicht zufaellig eine Vorabfassung ist.
pub async fn versions(kind: LoaderKind, mc_version: &str) -> Result<Vec<LoaderVersion>> {
    let Some(base) = kind.meta_base() else {
        return installer_versions(kind, mc_version).await;
    };

    let raw: Vec<MetaEntry> =
        http::get_json(&format!("{base}/versions/loader/{mc_version}")).await?;

    let mut out: Vec<LoaderVersion> = raw
        .into_iter()
        .map(|e| {
            let id = kind.version_id(&e.loader.version, mc_version);
            LoaderVersion {
                installed: paths::version_json(&id).map(|p| p.exists()).unwrap_or(false),
                version: e.loader.version,
                stable: e.loader.stable,
            }
        })
        .collect();

    // Stabile zuerst, Reihenfolge innerhalb davon unveraendert (neueste oben).
    out.sort_by_key(|v| !v.stable);
    Ok(out)
}

/// Die empfohlene Fassung: die neueste stabile.
pub async fn recommended(kind: LoaderKind, mc_version: &str) -> Result<String> {
    let list = versions(kind, mc_version).await?;
    list.iter()
        .find(|v| v.stable)
        .or_else(|| list.first())
        .map(|v| v.version.clone())
        .ok_or_else(|| {
            Error::not_found(format!(
                "Für Minecraft {mc_version} gibt es keine {}-Fassung",
                kind.label()
            ))
        })
}

/// Holt das Profil und legt es ab.
///
/// Gibt die Versions-Id zurueck, unter der gestartet wird.
pub async fn install(kind: LoaderKind, mc_version: &str, loader_version: &str) -> Result<String> {
    let Some(base) = kind.meta_base() else {
        return install_with_installer(kind, mc_version, loader_version).await;
    };

    let id = kind.version_id(loader_version, mc_version);
    let target = paths::version_json(&id)?;
    if target.exists() {
        return Ok(id);
    }

    let url = format!("{base}/versions/loader/{mc_version}/{loader_version}/profile/json");
    let bytes = http::get_bytes(&url).await.map_err(|e| {
        Error::other(format!(
            "{} {loader_version} für Minecraft {mc_version} ließ sich nicht laden: {e}",
            kind.label()
        ))
    })?;

    // Vor dem Ablegen pruefen, ob es wirklich ein Profil ist -- eine
    // Fehlerseite waere sonst als Versions-JSON abgelegt und fiele erst
    // beim Start auf.
    let parsed: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| Error::other("Die Antwort ist kein gültiges Versionsprofil"))?;
    if parsed.get("inheritsFrom").is_none() || parsed.get("mainClass").is_none() {
        return Err(Error::other(
            "Die Antwort sieht nicht wie ein Loader-Profil aus",
        ));
    }

    paths::ensure_parent(&target)?;
    write_atomic(&target, &bytes)?;
    Ok(id)
}

/* ---- Forge und NeoForge ---------------------------------------------- */

/// Erst in eine Nebendatei schreiben, dann umbenennen -- ein Abbruch
/// hinterlaesst so nie eine halbe Datei unter dem endgueltigen Namen.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let tmp = crate::store::tmp_name(path);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

const NEOFORGE_LIST: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";
/// NeoForge fuer 1.20.1 liegt noch unter dem alten Forge-Namen.
const NEOFORGE_LEGACY_LIST: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/forge";
const NEOFORGE_LEGACY_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/forge";
const FORGE_LIST: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json";
const FORGE_PROMOS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";

/// Der Anfang der NeoForge-Fassungen fuer eine Minecraft-Version.
///
/// NeoForge laesst die fuehrende "1." weg und ergaenzt eine fehlende
/// Unterversion: 1.21.1 -> `21.1.`, 1.21 -> `21.0.`. Ab der neuen
/// Jahreszaehlung bleibt die Nummer vollstaendig: 26.3 -> `26.3.0.`,
/// 26.1.2 -> `26.1.2.`.
fn neoforge_prefix(mc_version: &str) -> Option<String> {
    let (rest, alt) = match mc_version.strip_prefix("1.") {
        Some(r) => (r, true),
        None => (mc_version, false),
    };
    let mut teile: Vec<&str> = rest.split('.').collect();
    if teile.iter().any(|t| t.is_empty() || !t.chars().all(|c| c.is_ascii_digit())) {
        return None; // Snapshots, Vorabversionen
    }
    let soll = if alt { 2 } else { 3 };
    while teile.len() < soll {
        teile.push("0");
    }
    Some(format!("{}.", teile.join(".")))
}

/// Die erste NeoForge-Generation (47.1.x) gab es nur fuer 1.20.1, als
/// `net.neoforged:forge` mit Forge-Benennung -- Modpacks nennen sie trotzdem
/// `neoforge-47.1.106`.
fn neoforge_legacy(mc_version: &str) -> bool {
    mc_version == "1.20.1"
}

/// Zahlenfolge einer Fassung, damit 21.1.99 vor 21.1.268 einsortiert wird.
fn numeric_key(v: &str) -> Vec<u64> {
    v.split(['.', '-'])
        .map(|t| t.parse().unwrap_or(0))
        .collect()
}

fn is_prerelease(v: &str) -> bool {
    let v = v.to_ascii_lowercase();
    v.contains("beta") || v.contains("alpha") || v.contains("rc")
}

/// Forge-Fassung ohne vorangestellte Minecraft-Version: `1.20.1-47.2.0` -> `47.2.0`.
fn forge_short(entry: &str, mc_version: &str) -> String {
    entry
        .strip_prefix(&format!("{mc_version}-"))
        .unwrap_or(entry)
        .to_string()
}

/// Ohne Fenster installieren kann erst der Installer ab Minecraft 1.13.
fn forge_supported(mc_version: &str) -> bool {
    let teile: Vec<u32> = mc_version.split('.').map(|t| t.parse().unwrap_or(0)).collect();
    match teile.as_slice() {
        [1, minor, ..] => *minor >= 13,
        [major, ..] => *major > 1,
        _ => false,
    }
}

async fn installer_versions(kind: LoaderKind, mc_version: &str) -> Result<Vec<LoaderVersion>> {
    let mut list: Vec<(String, bool)> = match kind {
        LoaderKind::NeoForge => {
            #[derive(Deserialize)]
            struct Liste { versions: Vec<String> }
            if neoforge_legacy(mc_version) {
                let raw: Liste = http::get_json(NEOFORGE_LEGACY_LIST).await?;
                raw.versions
                    .into_iter()
                    .map(|v| forge_short(&v, mc_version))
                    .map(|v| { let stabil = !is_prerelease(&v); (v, stabil) })
                    .collect()
            } else {
            let Some(prefix) = neoforge_prefix(mc_version) else {
                return Ok(Vec::new());
            };
            let raw: Liste = http::get_json(NEOFORGE_LIST).await?;
            raw.versions
                .into_iter()
                .filter(|v| v.starts_with(&prefix))
                .map(|v| { let stabil = !is_prerelease(&v); (v, stabil) })
                .collect()
            }
        }
        LoaderKind::Forge => {
            if !forge_supported(mc_version) {
                return Ok(Vec::new());
            }
            let raw: std::collections::HashMap<String, Vec<String>> =
                http::get_json(FORGE_LIST).await?;
            // Forge kennzeichnet "empfohlen" gesondert; ohne die Angabe
            // gilt jede Fassung als stabil -- Forge veroeffentlicht keine
            // Vorabfassungen in dieser Liste.
            #[derive(Deserialize)]
            struct Promos { promos: std::collections::HashMap<String, String> }
            let empfohlen = http::get_json::<Promos>(FORGE_PROMOS).await.ok()
                .and_then(|p| p.promos.get(&format!("{mc_version}-recommended")).cloned());
            raw.get(mc_version)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|e| forge_short(&e, mc_version))
                .map(|v| {
                    let stabil = empfohlen.as_deref().map_or(!is_prerelease(&v), |r| r == v);
                    (v, stabil)
                })
                .collect()
        }
        _ => Vec::new(),
    };

    // Neueste zuerst, stabile vorgezogen.
    list.sort_by_key(|b| std::cmp::Reverse(numeric_key(&b.0)));
    let mut out: Vec<LoaderVersion> = list
        .into_iter()
        .map(|(version, stable)| {
            let id = kind.version_id(&version, mc_version);
            LoaderVersion {
                installed: paths::version_json(&id).map(|p| p.exists()).unwrap_or(false),
                version,
                stable,
            }
        })
        .collect();
    out.sort_by_key(|v| !v.stable);
    Ok(out)
}

fn installer_url(kind: LoaderKind, mc_version: &str, loader_version: &str) -> String {
    match kind {
        LoaderKind::NeoForge if neoforge_legacy(mc_version) => {
            let full = format!("{mc_version}-{}", forge_short(loader_version, mc_version));
            format!("{NEOFORGE_LEGACY_MAVEN}/{full}/forge-{full}-installer.jar")
        }
        LoaderKind::NeoForge => format!(
            "{NEOFORGE_MAVEN}/{loader_version}/neoforge-{loader_version}-installer.jar"
        ),
        _ => {
            let full = format!("{mc_version}-{loader_version}");
            format!("{FORGE_MAVEN}/{full}/forge-{full}-installer.jar")
        }
    }
}

/// Laedt den Installer und fuehrt ihn ohne Fenster aus.
async fn install_with_installer(
    kind: LoaderKind,
    mc_version: &str,
    loader_version: &str,
) -> Result<String> {
    let id = kind.version_id(loader_version, mc_version);
    let target = paths::version_json(&id)?;
    if target.exists() {
        return Ok(id);
    }
    if kind == LoaderKind::Forge && !forge_supported(mc_version) {
        return Err(Error::other(format!(
            "Forge für Minecraft {mc_version} lässt sich nicht automatisch installieren \
             (erst ab 1.13 möglich)."
        )));
    }

    // Zwei gleichzeitige Installer schrieben beide in `libraries/`.
    static LAUF: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _lauf = LAUF.lock().await;
    if target.exists() {
        return Ok(id); // inzwischen von einem anderen Aufruf installiert
    }

    let root = paths::root()?;
    let jar = root.join("installer").join(format!("{}-{loader_version}.jar", id));
    // Eine abgeschnittene Jar aus einem frueheren Versuch nicht wiederverwenden.
    if jar.exists() && !std::fs::read(&jar).map(|b| b.starts_with(b"PK") && b.len() > 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&jar);
    }
    if !jar.exists() {
        let url = installer_url(kind, mc_version, loader_version);
        let bytes = http::get_bytes(&url).await.map_err(|e| {
            Error::other(format!(
                "{} {loader_version}-Installer ließ sich nicht laden: {e}",
                kind.label()
            ))
        })?;
        // Ein Jar ist ein Zip -- eine Fehlerseite faellt hier auf.
        if !bytes.starts_with(b"PK") {
            return Err(Error::other("Der Installer ist keine gültige Jar-Datei"));
        }
        paths::ensure_parent(&jar)?;
        write_atomic(&jar, &bytes)?;
    }

    // Der Installer bricht ohne diese Datei ab ("no launcher profile").
    let profiles = root.join("launcher_profiles.json");
    if !profiles.exists() {
        std::fs::write(&profiles, br#"{"profiles":{}}"#)?;
    }

    // Java: dieselbe Fassung, die die Grundversion braucht -- die
    // Verarbeitungsschritte des Installers laufen mit Minecraft-Bibliotheken.
    let major = crate::manifest::resolve(mc_version).await?.required_java();
    let java = match crate::java::pick(major, None) {
        Ok(j) => j,
        Err(Error::NoJava(m)) => crate::java::install::install(m).await?,
        Err(e) => return Err(e),
    };

    let label = kind.label();
    let ausgabe = tokio::task::spawn_blocking(move || {
        let mut cmd = std::process::Command::new(&java.path);
        cmd.arg("-jar").arg(&jar).arg("--installClient").arg(&root).current_dir(&root);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.output()
    })
    .await
    .map_err(|e| Error::other(format!("{label}-Installer abgebrochen: {e}")))??;

    if !ausgabe.status.success() || !target.exists() {
        let text = String::from_utf8_lossy(&ausgabe.stdout).to_string()
            + &String::from_utf8_lossy(&ausgabe.stderr);
        let ende: Vec<&str> = text.lines().rev().take(6).collect();
        let ende: Vec<&str> = ende.into_iter().rev().collect();
        return Err(Error::other(format!(
            "{label} {loader_version} ließ sich nicht installieren:\n{}",
            ende.join("\n")
        )));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_fuer_1_20_1_nutzt_den_alten_forge_namen() {
        // Gemeldet 28.11.: CurseForge-Paket mit "neoforge-47.1.106" lief auf 404.
        assert_eq!(
            installer_url(LoaderKind::NeoForge, "1.20.1", "47.1.106"),
            "https://maven.neoforged.net/releases/net/neoforged/forge/1.20.1-47.1.106/forge-1.20.1-47.1.106-installer.jar"
        );
        // So heisst die Version laut version.json im echten Installer.
        assert_eq!(LoaderKind::NeoForge.version_id("47.1.106", "1.20.1"), "1.20.1-forge-47.1.106");
        assert_eq!(LoaderKind::NeoForge.version_id("1.20.1-47.1.106", "1.20.1"), "1.20.1-forge-47.1.106");
        assert_eq!(LoaderKind::NeoForge.version_id("21.1.77", "1.21.1"), "neoforge-21.1.77");
    }

    #[test]
    fn versions_ids_folgen_der_ueblichen_benennung() {
        assert_eq!(
            LoaderKind::Fabric.version_id("0.19.5", "1.21.4"),
            "fabric-loader-0.19.5-1.21.4"
        );
        assert_eq!(
            LoaderKind::Quilt.version_id("0.29.1", "1.21.4"),
            "quilt-loader-0.29.1-1.21.4"
        );
        assert_eq!(
            LoaderKind::Forge.version_id("47.2.0", "1.20.1"),
            "1.20.1-forge-47.2.0"
        );
    }

    #[test]
    fn kennungen_werden_erkannt() {
        assert_eq!(LoaderKind::parse("fabric"), Some(LoaderKind::Fabric));
        assert_eq!(LoaderKind::parse("NeoForge"), Some(LoaderKind::NeoForge));
        // Vanilla und der BuildMC-Client sind keine Loader.
        assert_eq!(LoaderKind::parse("vanilla"), None);
        assert_eq!(LoaderKind::parse("buildmc"), None);
    }

    #[test]
    fn nur_fabric_und_quilt_haben_eine_meta_api() {
        // Forge und NeoForge laufen ueber den Installer.
        assert!(LoaderKind::Fabric.meta_base().is_some());
        assert!(LoaderKind::Quilt.meta_base().is_some());
        assert!(LoaderKind::NeoForge.meta_base().is_none());
        assert!(LoaderKind::Forge.meta_base().is_none());
    }

    #[test]
    fn neoforge_fassungen_passen_zur_minecraft_version() {
        assert_eq!(neoforge_prefix("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(neoforge_prefix("1.21").as_deref(), Some("21.0."));
        assert_eq!(neoforge_prefix("1.20.4").as_deref(), Some("20.4."));
        assert_eq!(neoforge_prefix("26.3").as_deref(), Some("26.3.0."));
        assert_eq!(neoforge_prefix("26.1.2").as_deref(), Some("26.1.2."));
        assert_eq!(neoforge_prefix("25w14a"), None);
        // 1.21.1 darf nicht 1.21.10 erwischen
        assert!(!"21.10.64".starts_with(neoforge_prefix("1.21.1").unwrap().as_str()));
    }

    #[test]
    fn forge_kurzform_und_grenze() {
        assert_eq!(forge_short("1.20.1-47.2.0", "1.20.1"), "47.2.0");
        assert!(forge_supported("1.13.2") && forge_supported("1.20.1") && forge_supported("26.3"));
        assert!(!forge_supported("1.12.2") && !forge_supported("1.7.10"));
    }

    #[test]
    fn fassungen_werden_numerisch_sortiert() {
        assert!(numeric_key("21.1.268") > numeric_key("21.1.99"));
        assert!(is_prerelease("21.6.20-beta") && !is_prerelease("21.1.268"));
    }

    #[test]
    fn installer_adressen() {
        assert_eq!(
            installer_url(LoaderKind::NeoForge, "1.21.1", "21.1.268"),
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.268/neoforge-21.1.268-installer.jar"
        );
        assert_eq!(
            installer_url(LoaderKind::Forge, "1.20.1", "47.4.10"),
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.4.10/forge-1.20.1-47.4.10-installer.jar"
        );
    }

    /// Echte Profile aus den Installern (version.json) muessen durch die
    /// eigene Startkette passen: Kennung, Eltern, Bibliotheken mit Adresse
    /// und die Ignorierliste, die die Client-Jar unter `${version_name}.jar`
    /// erwartet -- genau so heisst sie in `versions/<id>/<id>.jar`.
    #[test]
    fn echte_installer_profile_passen_zur_startkette() {
        use crate::launch::args::{expand, Substitutions};
        use crate::manifest::rules::RuleContext;
        for (raw, kind, lv, mc) in [
            (include_str!("fixtures/neoforge-21.1.200.json"), LoaderKind::NeoForge, "21.1.200", "1.21.1"),
            (include_str!("fixtures/forge-1.20.1-47.4.10.json"), LoaderKind::Forge, "47.4.10", "1.20.1"),
        ] {
            let info: crate::manifest::VersionInfo = serde_json::from_str(raw).expect("Profil liest sich");
            let id = kind.version_id(lv, mc);
            assert_eq!(info.id, id);
            assert_eq!(info.inherits_from.as_deref(), Some(mc));
            assert!(info.libraries.iter().all(|l| !l.name.is_empty()));

            let subs = Substitutions::new()
                .set("version_name", &info.id)
                .set("library_directory", "/L")
                .set("classpath_separator", ":");
            let jvm = expand(&info.arguments.as_ref().unwrap().jvm, &RuleContext::current(), &subs);
            let ignore = jvm.iter().find(|a| a.starts_with("-DignoreList=")).expect("Ignorierliste");
            assert!(ignore.contains(&format!("{id}.jar")), "{ignore}");
            assert!(jvm.iter().all(|a| !a.contains("${")), "offene Platzhalter: {jvm:?}");
        }
    }
}