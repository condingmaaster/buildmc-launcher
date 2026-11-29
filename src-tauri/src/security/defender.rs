//! Microsoft Defender als lokaler Scanner unter Windows.
//!
//! ClamAV gibt es unter Windows praktisch nie -- dafür ist Defender auf
//! jedem Rechner schon da. `MpCmdRun.exe -Scan -ScanType 3 -File <pfad>`
//! prüft genau eine Datei, `-DisableRemediation` verhindert, dass Defender
//! dabei selbst etwas löscht oder verschiebt (das entscheidet der Nutzer
//! hier über die Quarantäne). Exitcode 0 = nichts gefunden, 2 = Fund,
//! alles andere ein Fehler beim Scannen.
//!
//! Läuft ein anderer Virenscanner, ist Defender abgeschaltet und
//! `MpCmdRun` antwortet mit einem Fehler -- dann wird die Schicht
//! übersprungen, wie ClamAV ohne Installation.

use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

use super::clamav::Outcome;

#[cfg(windows)]
fn mpcmdrun() -> Option<PathBuf> {
    // Neuere Fassungen liegen versioniert unter ProgramData, die alte unter
    // Program Files bleibt als Rückfall.
    let data = std::env::var_os("ProgramData").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
        .join(r"Microsoft\Windows Defender\Platform");
    let mut newest: Option<PathBuf> = None;
    if let Ok(read) = std::fs::read_dir(&data) {
        let mut dirs: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.join("MpCmdRun.exe").is_file()).collect();
        dirs.sort();
        newest = dirs.pop().map(|d| d.join("MpCmdRun.exe"));
    }
    newest.or_else(|| {
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        Some(pf.join(r"Windows Defender\MpCmdRun.exe")).filter(|p| p.is_file())
    })
}

pub(crate) fn deute_exitcode(code: Option<i32>) -> Outcome {
    match code {
        Some(0) => Outcome::Clean,
        Some(2) => Outcome::Infected,
        _ => Outcome::ScanFailed,
    }
}

pub fn verfuegbar() -> bool {
    #[cfg(windows)]
    { mpcmdrun().is_some() }
    #[cfg(not(windows))]
    { false }
}

/// Scannt eine Datei. `None` außerhalb von Windows oder ohne Defender.
pub fn scan(path: &Path) -> Option<Outcome> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let bin = mpcmdrun()?;
        let out = std::process::Command::new(bin)
            .args(["-Scan", "-ScanType", "3", "-DisableRemediation", "-File"])
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        Some(deute_exitcode(out.status.code()))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

#[cfg(test)]
#[test]
fn exitcodes() {
    assert_eq!(deute_exitcode(Some(0)), Outcome::Clean);
    assert_eq!(deute_exitcode(Some(2)), Outcome::Infected);
    assert_eq!(deute_exitcode(Some(1)), Outcome::ScanFailed);
}
