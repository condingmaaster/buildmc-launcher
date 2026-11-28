//! Nach neuen Fassungen sehen.
//!
//! Die Veroeffentlichungen liegen als GitHub-Releases. Geprueft wird die
//! Versionsnummer, nicht das Datum -- ein spaeter nachgereichtes Paket
//! einer aelteren Fassung darf keine Aktualisierung ausloesen.
//!
//! Eingespielt wird erst, wenn der Nutzer "Jetzt aktualisieren" waehlt,
//! und immer mit dem Paket, das zur vorhandenen Installation passt: wer
//! per NSIS installiert hat, bekommt wieder NSIS, wer per MSI, wieder MSI.
//! Ein fremdes Paket ueber eine Installation zu legen, liess unter Windows
//! zwei Eintraege nebeneinander stehen -- das erzwang bisher Deinstallieren
//! und Neuinstallieren. Die Store-Fassung aktualisiert der Store selbst.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::{http, paths};

const RELEASES_URL: &str =
    "https://api.github.com/repos/condingmaaster/buildmc-launcher/releases?per_page=20";

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    /// Von GitHub selbst berechnet, z. B. `sha256:ab12...`.
    #[serde(default)]
    pub digest: Option<String>,
}

/// Wie der laufende Launcher installiert wurde.
///
/// Tauri traegt das beim Paketbau in die Programmdatei ein; ein Lauf aus
/// `cargo`/`tauri dev` und die Store-Fassung (`--no-bundle`) tragen keins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallKind {
    Nsis,
    Msi,
    Deb,
    AppImage,
    /// Kein bekanntes Paket: nur herunterladen, der Nutzer spielt es ein.
    Manual,
}

impl InstallKind {
    pub fn detect() -> Self {
        use tauri::utils::config::BundleType;
        match tauri::utils::platform::bundle_type() {
            Some(BundleType::Nsis) => Self::Nsis,
            Some(BundleType::Msi) => Self::Msi,
            Some(BundleType::Deb) => Self::Deb,
            Some(BundleType::AppImage) => Self::AppImage,
            _ => Self::Manual,
        }
    }

    /// Endungen der passenden Pakete, die beste zuerst.
    fn suffixes(self) -> &'static [&'static str] {
        match self {
            Self::Nsis => &["-setup.exe", ".exe"],
            Self::Msi => &[".msi"],
            Self::Deb => &[".deb"],
            Self::AppImage => &[".appimage"],
            Self::Manual if cfg!(target_os = "windows") => &["-setup.exe", ".exe", ".msi"],
            Self::Manual if cfg!(target_os = "macos") => &[".dmg", ".app.tar.gz"],
            Self::Manual => &[".deb", ".appimage"],
        }
    }
}

/// Laeuft die Fassung aus dem Microsoft Store?
///
/// Zur Laufzeit erkannt, damit Store- und Webseitenfassung aus demselben
/// Code kommen: Store-Apps liegen immer unter `WindowsApps`.
pub fn is_store_build() -> bool {
    if option_env!("BUILDMC_STORE").is_some() {
        return true;
    }
    cfg!(target_os = "windows")
        && std::env::current_exe()
            .map(|p| p.to_string_lossy().to_ascii_lowercase().contains("\\windowsapps\\"))
            .unwrap_or(false)
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub name: String,
    pub notes: String,
    pub url: String,
    pub filename: String,
    pub size: u64,
    pub prerelease: bool,
    /// Bis zu drei Zeilen aus den Versionshinweisen fuer den Hinweis.
    pub summary: Vec<String>,
    pub install: InstallKind,
    pub sha256: Option<String>,
}

/// Die ersten Stichpunkte der Versionshinweise, ohne Markdown-Zierrat.
///
/// Ueberschriften und Leerzeilen fallen weg; Aufzaehlungszeichen, Fett-
/// sternchen und Code-Haekchen auch, damit die Zeilen im Hinweis lesbar sind.
pub fn summarize(body: &str, max: usize) -> Vec<String> {
    body.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("---"))
        .map(|l| {
            let l = l.trim_start_matches(|c: char| matches!(c, '-' | '*' | '+' | ' '));
            l.replace("**", "").replace('`', "")
        })
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            if l.chars().count() > 110 {
                let cut: String = l.chars().take(107).collect();
                format!("{}…", cut.trim_end())
            } else {
                l
            }
        })
        .take(max)
        .collect()
}

/// Zerlegt eine Versionsangabe in Zahlen.
///
/// Vertraegt `v0.2.0`, `Beta-Release-0.1.3` und `0.2` gleichermassen --
/// die Schreibweise der Marken war in der Vergangenheit uneinheitlich.
pub fn parse_version(text: &str) -> Vec<u32> {
    let digits: String = text
        .chars()
        .map(|c| if c.is_ascii_digit() || c == '.' { c } else { ' ' })
        .collect();

    digits
        .split_whitespace()
        .find(|part| part.contains('.') || part.chars().all(|c| c.is_ascii_digit()))
        .map(|part| {
            part.split('.')
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Ist `candidate` neuer als `current`?
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let a = parse_version(candidate);
    let b = parse_version(current);
    if a.is_empty() {
        return false;
    }
    // Fehlende Stellen gelten als 0, damit 0.2 und 0.2.0 gleich sind.
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Welches Paket zur vorhandenen Installation passt.
pub fn matching_asset(assets: &[ReleaseAsset], kind: InstallKind) -> Option<&ReleaseAsset> {
    for suffix in kind.suffixes() {
        if let Some(found) = assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(suffix))
        {
            return Some(found);
        }
    }
    None
}

/// Sieht nach, ob es etwas Neueres gibt.
///
/// Vorabfassungen werden uebergangen, sofern nicht ausdruecklich gewuenscht.
pub async fn check(current: &str, allow_prerelease: bool) -> Result<Option<UpdateInfo>> {
    let releases: Vec<Release> = http::get_json(RELEASES_URL).await?;

    let newest = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter(|r| allow_prerelease || !r.prerelease)
        .filter(|r| is_newer(&r.tag_name, current))
        .max_by(|a, b| {
            parse_version(&a.tag_name).cmp(&parse_version(&b.tag_name))
        });

    let Some(release) = newest else { return Ok(None) };
    let install = InstallKind::detect();
    let Some(asset) = matching_asset(&release.assets, install) else {
        // Neuere Fassung vorhanden, aber nicht fuer dieses System.
        return Ok(None);
    };

    Ok(Some(UpdateInfo {
        version: release.tag_name.clone(),
        name: if release.name.is_empty() { release.tag_name } else { release.name },
        summary: summarize(&release.body, 3),
        notes: release.body,
        install,
        sha256: asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(str::to_ascii_lowercase),
        url: asset.browser_download_url.clone(),
        filename: asset.name.clone(),
        size: asset.size,
        prerelease: release.prerelease,
    }))
}

/// Laedt das Paket herunter und legt es ab.
///
/// Gibt den Pfad zurueck. Mit `sha256` wird die Datei geprueft, bevor sie
/// liegen bleibt: ein abgebrochener oder veraenderter Download wird nie
/// eingespielt.
pub async fn download(url: &str, filename: &str) -> Result<String> {
    download_checked(url, filename, None).await
}

pub async fn download_checked(url: &str, filename: &str, sha256: Option<&str>) -> Result<String> {
    // Keinen Pfad aus dem Dateinamen zulassen: er kommt von aussen.
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return Err(Error::other("Ungültiger Dateiname im Veröffentlichungspaket"));
    }

    let dir = paths::root()?.join("updates");
    paths::ensure_dir(&dir)?;
    let target = dir.join(filename);
    // Alte Pakete wegraeumen: jedes ist 10-70 MB gross und wird nach dem
    // Einspielen nie wieder gebraucht.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            if e.path() != target && e.path().is_file() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    let bytes = http::get_bytes(url).await?;
    if let Some(expected) = sha256 {
        use sha2::{Digest, Sha256};
        let got = hex(&Sha256::digest(&bytes));
        if !got.eq_ignore_ascii_case(expected) {
            return Err(Error::other(
                "Das Update ist beschädigt angekommen (Prüfsumme stimmt nicht). Bitte später erneut versuchen.",
            ));
        }
    }
    std::fs::write(&target, &bytes)?;
    Ok(target.display().to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Startet das Einspielen des heruntergeladenen Pakets.
///
/// Kehrt zurueck, sobald der Launcher sich beenden darf: unter Windows
/// uebernimmt dann der Installer (der den Launcher danach selbst wieder
/// startet), unter Linux ist das Paket schon eingespielt und die neue
/// Fassung gestartet.
pub fn apply(path: &std::path::Path, kind: InstallKind) -> Result<()> {
    match kind {
        InstallKind::Manual => Err(Error::other(
            "Diese Installation kann sich nicht selbst aktualisieren",
        )),
        #[cfg(target_os = "windows")]
        InstallKind::Nsis => windows::run_nsis(path),
        #[cfg(target_os = "windows")]
        InstallKind::Msi => windows::run_msi(path),
        #[cfg(target_os = "linux")]
        InstallKind::Deb => linux::install_deb(path),
        #[cfg(target_os = "linux")]
        InstallKind::AppImage => linux::replace_appimage(path),
        #[allow(unreachable_patterns)]
        _ => Err(Error::other("Dieses Paket passt nicht zum System")),
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    use crate::error::{Error, Result};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// ERROR_ELEVATION_REQUIRED: der Installer verlangt Adminrechte.
    const NEEDS_ADMIN: i32 = 740;

    /// `/P` ohne Rueckfragen, `/UPDATE` behaelt Verknuepfungen und Daten,
    /// `/R` startet den Launcher nach der Installation wieder.
    pub fn run_nsis(path: &Path) -> Result<()> {
        let args = ["/P", "/UPDATE", "/R"];
        match Command::new(path).args(args).spawn() {
            Ok(_) => Ok(()),
            Err(e) if e.raw_os_error() == Some(NEEDS_ADMIN) => {
                // Mit UAC-Abfrage; Start-Process kann das, Command nicht.
                let p = path.display().to_string().replace('\'', "''");
                Command::new("powershell")
                    .args(["-NoProfile", "-Command"])
                    .arg(format!(
                        "Start-Process -FilePath '{p}' -ArgumentList '/P','/UPDATE','/R' -Verb RunAs"
                    ))
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()?;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// msiexec fragt bei Bedarf selbst nach Adminrechten; danach wird die
    /// neue Fassung gestartet.
    pub fn run_msi(path: &Path) -> Result<()> {
        let exe = std::env::current_exe()?;
        Command::new("cmd")
            .raw_arg(format!(
                "/C msiexec /i \"{}\" /passive /norestart && start \"\" \"{}\"",
                path.display(),
                exe.display()
            ))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| Error::other(format!("Installer ließ sich nicht starten: {e}")))?;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use crate::error::{Error, Result};

    /// Die eigene Programmdatei. Nach dem Ersetzen meldet Linux sie als
    /// "... (deleted)" -- gestartet werden soll aber die neue am alten Ort.
    fn own_exe() -> Result<PathBuf> {
        let exe = std::env::current_exe()?;
        let text = exe.to_string_lossy();
        Ok(PathBuf::from(text.trim_end_matches(" (deleted)")))
    }

    /// Spielt das .deb ein. pkexec zeigt die grafische Passwortabfrage des
    /// Systems; der Launcher sieht das Passwort nie.
    pub fn install_deb(path: &Path) -> Result<()> {
        let status = Command::new("pkexec")
            .arg("dpkg")
            .arg("-i")
            .arg(path)
            .status()
            .map_err(|e| Error::other(format!("pkexec fehlt oder ließ sich nicht starten: {e}")))?;
        if !status.success() {
            return Err(Error::other(
                "Update abgebrochen: Die Passwortabfrage wurde abgelehnt oder dpkg ist gescheitert",
            ));
        }
        Command::new(own_exe()?).spawn()?;
        Ok(())
    }

    /// Legt das neue AppImage an die Stelle des laufenden.
    pub fn replace_appimage(path: &Path) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let target = std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .ok_or_else(|| Error::other("Pfad des AppImage unbekannt"))?;
        // Erst daneben ablegen, dann umbenennen: so liegt nie ein halbes
        // AppImage am alten Ort.
        let tmp = target.with_extension("update.tmp");
        std::fs::copy(path, &tmp)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Command::new(&target).spawn()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> ReleaseAsset {
        ReleaseAsset {
            name: name.into(),
            browser_download_url: format!("https://example.org/{name}"),
            size: 1,
            digest: None,
        }
    }

    #[test]
    fn versionsnummern_aus_verschiedenen_schreibweisen() {
        assert_eq!(parse_version("v0.2.0"), vec![0, 2, 0]);
        assert_eq!(parse_version("Beta-Release-0.1.3"), vec![0, 1, 3]);
        assert_eq!(parse_version("0.2"), vec![0, 2]);
        assert!(parse_version("ohne Zahlen").is_empty());
    }

    #[test]
    fn neuere_fassung_wird_erkannt() {
        assert!(is_newer("0.2.0", "0.1.3"));
        assert!(is_newer("Beta-Release-0.1.3", "0.1.2"));
        assert!(is_newer("1.0.0", "0.9.9"));
    }

    #[test]
    fn gleiche_oder_aeltere_loest_nichts_aus() {
        assert!(!is_newer("0.1.3", "0.1.3"));
        assert!(!is_newer("0.1.2", "0.1.3"));
        // Fehlende Stellen gelten als null.
        assert!(!is_newer("0.2", "0.2.0"));
        assert!(!is_newer("kaputt", "0.1.0"));
    }

    #[test]
    fn paket_passt_zur_installationsart() {
        let assets = vec![
            asset("BuildMC_Launcher_0.6.0_amd64.deb"),
            asset("BuildMC_Launcher_0.6.0_x64_en-US.msi"),
            asset("BuildMC_Launcher_0.6.0_x64-setup.exe"),
            asset("BuildMC_Launcher_0.6.0_amd64.AppImage"),
        ];
        let name = |k| matching_asset(&assets, k).map(|a| a.name.as_str());
        // Wer per NSIS installiert hat, darf kein MSI bekommen -- das
        // ergaebe unter Windows eine zweite Installation daneben.
        assert_eq!(name(InstallKind::Nsis), Some("BuildMC_Launcher_0.6.0_x64-setup.exe"));
        assert_eq!(name(InstallKind::Msi), Some("BuildMC_Launcher_0.6.0_x64_en-US.msi"));
        assert_eq!(name(InstallKind::Deb), Some("BuildMC_Launcher_0.6.0_amd64.deb"));
        assert_eq!(name(InstallKind::AppImage), Some("BuildMC_Launcher_0.6.0_amd64.AppImage"));
    }

    #[test]
    fn ohne_passendes_paket_kein_treffer() {
        assert!(matching_asset(&[asset("quelltext.tar.gz")], InstallKind::Deb).is_none());
        assert!(matching_asset(&[asset("a.deb")], InstallKind::Msi).is_none());
        assert!(matching_asset(&[], InstallKind::Manual).is_none());
    }

    #[test]
    fn hinweis_zeigt_hoechstens_drei_saubere_zeilen() {
        let body = "## Neu in 0.6.0\n\n- **Welten-Reiter** mit Sicherung\n* Mod-Profile\n\n- `Forge` startet mit Java 17\n- vierter Punkt\n";
        assert_eq!(
            summarize(body, 3),
            vec!["Welten-Reiter mit Sicherung", "Mod-Profile", "Forge startet mit Java 17"]
        );
        assert!(summarize("", 3).is_empty());
        let lang = "x".repeat(200);
        assert!(summarize(&lang, 3)[0].chars().count() <= 108);
    }

    #[test]
    fn pruefsumme_in_der_schreibweise_von_github() {
        assert_eq!(hex(&[0x00, 0xab, 0x0f]), "00ab0f");
    }

    #[test]
    fn dateiname_mit_pfad_wird_abgewiesen() {
        let r = tokio::runtime::Builder::new_current_thread().build().unwrap();
        assert!(r.block_on(download("https://x", "../../boese.deb")).is_err());
        assert!(r.block_on(download("https://x", "a/b.deb")).is_err());
    }
}

#[cfg(test)]
mod versions_tests {
    /// Die Versionsnummer steht an drei Stellen, und sie müssen
    /// übereinstimmen.
    ///
    /// Tauri baut das Paket nach `tauri.conf.json`, die Update-Prüfung
    /// vergleicht aber gegen `CARGO_PKG_VERSION` aus der `Cargo.toml`.
    /// Laufen die auseinander, hält sich der Launcher für älter, als er
    /// ist, und bietet dauerhaft eine Aktualisierung auf eine Fassung an,
    /// die bereits installiert ist. Genau das ist bei 0.2.0/0.2.1 passiert.
    #[test]
    fn versionsnummern_stimmen_ueberein() {
        let conf: serde_json::Value = serde_json::from_str(
            include_str!("../../tauri.conf.json"),
        )
        .expect("tauri.conf.json muss lesbar sein");

        let im_bundle = conf["version"].as_str().expect("version fehlt");
        assert_eq!(
            im_bundle,
            env!("CARGO_PKG_VERSION"),
            "tauri.conf.json und Cargo.toml müssen dieselbe Version nennen"
        );
    }

    /// Linux erlaubt kein Leerzeichen im Paketnamen -- die Datei müsste
    /// sonst vor jeder Installation von Hand umbenannt werden.
    #[test]
    fn produktname_ohne_leerzeichen() {
        let conf: serde_json::Value = serde_json::from_str(
            include_str!("../../tauri.conf.json"),
        )
        .unwrap();

        let name = conf["productName"].as_str().expect("productName fehlt");
        assert!(!name.contains(' '), "productName enthält ein Leerzeichen: {name}");
    }
}
