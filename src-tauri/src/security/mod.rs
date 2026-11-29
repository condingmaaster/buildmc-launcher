//! Sicherheitspruefung vor jedem Spielstart.
//!
//! Eine einzige Pruefstelle statt vieler: nicht nur, was gerade
//! heruntergeladen wurde, sondern jede `.jar`-Datei im Mods-Ordner einer
//! Instanz -- egal ob sie ueber die Suche, "Lokale Mod hinzufuegen", ein
//! importiertes Modpack oder von Hand hineinkopiert dorthin gelangte.
//!
//! Vier Schichten, ein Zwischenspeicher:
//! * **Herkunft** (immer): ist genau diese Datei bei Modrinth
//!   veroeffentlicht? Eine Abfrage fuer alle Hashes, ohne Schluessel.
//! * **Inhalt** (immer, offline, siehe `inspect.rs`): eigene Analyse der
//!   Klassen auf bekannte Schaedlinge, Konto-Diebe und Code-Nachlader.
//! * VirusTotal (Hash-Abfrage, siehe `virustotal.rs`) -- braucht einen
//!   persoenlichen Schluessel. Gefragt wird nur fuer Dateien, die nicht
//!   von Modrinth stammen oder bei der Inhaltsanalyse auffielen: bei vier
//!   Anfragen je Minute wuerde sonst eine einzige Instanz eine Stunde dauern.
//! * ein lokaler Scanner: unter Windows Microsoft Defender (siehe
//!   `defender.rs`), sonst ClamAV (siehe `clamav.rs`), falls installiert.
//!
//! Der Zwischenspeicher ist **hash-basiert, nicht instanzbasiert**:
//! dieselbe Datei in drei Instanzen wird nur einmal geprueft, und eine
//! unveraenderte Datei loest nie erneut eine Netzabfrage aus.

pub mod clamav;
pub mod defender;
pub mod inspect;
pub mod keys;
pub mod quarantine;
pub mod virustotal;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::error::Result;
use inspect::{Finding, Level};

/// Wie strikt ein Fund behandelt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Warnt, laesst den Start aber zu -- ein einzelner Fehlalarm einer
    /// Antiviren-Engine soll nie versehentlich das Spiel aussperren.
    Warn,
    /// Verweigert den Start, bis der Nutzer bewusst uebergeht.
    Block,
}

impl Default for Mode {
    fn default() -> Self {
        Mode::Warn
    }
}

/// Woher eine Datei nachweislich stammt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Origin {
    pub source: String,
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub icon_url: Option<String>,
}

fn yes() -> bool {
    true
}

/// Das Urteil zu genau einer Datei, wie es im Zwischenspeicher steht und
/// der Oberflaeche gezeigt wird.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileVerdict {
    pub sha1: String,
    pub filename: String,
    /// Zaehlt beim Spielstart als Fund (siehe `judge`).
    pub flagged: bool,
    /// Urteil von VirusTotal/ClamAV -- "2 von 71 Engines", "ClamAV:
    /// Fund", "Nicht geprüft (…)".
    pub reason: String,
    pub checked_at: String,
    /// Hat der Nutzer diesen Hash ausdruecklich als Ausnahme freigegeben?
    #[serde(default)]
    pub allowed: bool,
    /// Ergebnis der eigenen Inhaltsanalyse.
    #[serde(default)]
    pub findings: Vec<Finding>,
    #[serde(default)]
    pub origin: Option<Origin>,
    /// "ok", "info", "warn" oder "risk" -- fuer die Anzeige.
    #[serde(default)]
    pub level: String,
    /// Stand der Inhaltsregeln, mit dem zuletzt geprueft wurde.
    #[serde(default)]
    pub engine: u32,
    #[serde(default)]
    pub origin_checked: bool,
    /// VirusTotal/ClamAV haben ein Urteil geliefert. Alte Eintraege kamen
    /// nur mit Urteil in den Speicher, daher standardmaessig ja.
    #[serde(default = "yes")]
    pub external_checked: bool,
    /// Ein Treffer von VirusTotal oder ClamAV.
    #[serde(default)]
    pub external_flagged: bool,
}

impl FileVerdict {
    fn fresh(sha1: String, filename: String) -> Self {
        FileVerdict {
            sha1, filename, flagged: false, reason: String::new(), checked_at: crate::instance::now(),
            allowed: false, findings: Vec::new(), origin: None, level: "ok".into(), engine: 0,
            origin_checked: false, external_checked: false, external_flagged: false,
        }
    }

    fn worst(&self) -> Option<Level> {
        self.findings.iter().map(|f| f.level).max()
    }

    /// Gesamturteil. Gefahr aus der Inhaltsanalyse oder ein Treffer von
    /// VirusTotal/ClamAV ist ein Fund; eine Warnung nur, wenn die Datei
    /// nicht nachweislich von Modrinth stammt. Konnte die Herkunft nicht
    /// geprüft werden (offline), zählt sie als unbekannt -- sonst würde ein
    /// fehlendes Netz Warnungen stillschweigend durchwinken.
    fn judge(&mut self) {
        let worst = self.worst();
        let unknown = self.origin.is_none();
        self.flagged = self.external_flagged
            || worst == Some(Level::Risk)
            || (worst == Some(Level::Warn) && unknown);
        self.level = if self.flagged { "risk" } else {
            match worst {
                Some(Level::Warn) | Some(Level::Risk) => "warn",
                Some(Level::Info) => "info",
                None => "ok",
            }
        }.into();
    }

    fn complete(&self) -> bool {
        self.engine >= inspect::ENGINE && self.origin_checked && self.external_checked
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    #[serde(default)]
    entries: HashMap<String, FileVerdict>,
}

/// Laden-Aendern-Schreiben des Zwischenspeichers nacheinander -- sonst
/// loescht eine Pruefung die Freigabe, die gleichzeitig gesetzt wurde.
static CACHE_LOCK: Mutex<()> = Mutex::new(());

fn cache_path() -> Result<PathBuf> {
    Ok(crate::paths::root()?.join("security_cache.json"))
}

fn load_cache() -> Cache {
    cache_path()
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default()
}

fn save_cache(cache: &Cache) -> Result<()> {
    // Ueber `store::write`, nicht direkt `std::fs::write`: erst in eine
    // Nebendatei, dann umbenennen -- ein Absturz mitten im Schreiben
    // wuerde sonst den Zwischenspeicher beschaedigen, und `load_cache`
    // faellt bei einer unlesbaren Datei still auf "leer" zurueck, was
    // jede bereits geprüfte Datei erneut die VirusTotal-Ratenbegrenzung
    // kosten wuerde.
    crate::store::write(&cache_path()?, cache)
}

fn update_cache(f: impl FnOnce(&mut Cache)) -> Result<()> {
    let _g = CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = load_cache();
    f(&mut cache);
    save_cache(&cache)
}

pub(crate) fn sha1_of(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha1::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

/// VirusTotal und ClamAV fuer eine Datei. `ask_vt`: nur fuer Dateien ohne
/// nachgewiesene Herkunft oder mit Auffaelligkeiten (siehe oben).
async fn external(v: &mut FileVerdict, path: PathBuf, ask_vt: bool) {
    // Beide Schichten gleichzeitig: VirusTotal ist ein ratenbegrenzter
    // Netzwerkaufruf (die Begrenzung sitzt in `virustotal::lookup` selbst
    // und wirkt ueber alle gleichzeitig laufenden Pruefungen hinweg),
    // ClamAV ein blockierender Unterprozess (deshalb in spawn_blocking).
    let sha1 = v.sha1.clone();
    // Ohne Schluessel antwortet `lookup` mit „unbekannt“ -- das ist kein Urteil.
    let ask_vt = ask_vt && keys::is_configured();
    let (vt, clamav) = tokio::join!(
        async { if ask_vt { virustotal::lookup(&sha1).await.ok() } else { None } },
        tokio::task::spawn_blocking(move || local_scan(&path)),
    );
    let clamav = clamav.unwrap_or(None);

    let (flagged, reason, done) = match (&vt, clamav) {
        (Some(virustotal::Verdict::Flagged { engines, total }), _) => {
            (true, format!("VirusTotal: {engines} von {total} Engines melden einen Fund"), true)
        }
        (_, Some(clamav::Outcome::Infected)) => (true, format!("{} meldet einen Fund", local_name()), true),
        (Some(virustotal::Verdict::Clean { .. }), _) => (false, "Unauffällig (VirusTotal)".to_string(), true),
        (_, Some(clamav::Outcome::Clean)) => (false, format!("Unauffällig ({})", local_name()), true),
        (Some(virustotal::Verdict::Unknown), _) => (false, "VirusTotal kennt die Datei nicht".to_string(), true),
        (None, Some(clamav::Outcome::ScanFailed)) => {
            (false, format!("Nicht geprüft ({}-Scan fehlgeschlagen)", local_name()), false)
        }
        (None, None) if !ask_vt && v.origin.is_some() => {
            (false, "Von Modrinth bestätigt".to_string(), true)
        }
        (None, None) => (false, "Nicht geprüft (kein Schlüssel, kein lokaler Scanner)".to_string(), false),
    };
    v.external_flagged = flagged;
    v.reason = reason;
    v.external_checked = done;
}

/// Der lokale Scanner dieses Systems: Defender unter Windows, sonst ClamAV.
fn local_scan(path: &Path) -> Option<clamav::Outcome> {
    if cfg!(windows) { defender::scan(path).or_else(|| clamav::scan(path)) } else { clamav::scan(path) }
}

fn local_name() -> &'static str {
    if cfg!(windows) && defender::verfuegbar() { "Microsoft Defender" } else { "ClamAV" }
}

/// Wie viele Dateien gleichzeitig bewertet werden. ClamAV-Aufrufe sind
/// eigene Betriebssystemprozesse -- unbegrenzt viele gleichzeitig waeren
/// unnoetiger Druck auf den Rechner. VirusTotal braucht keine eigene
/// Deckelung hier, das regelt bereits dessen Ratenbegrenzung.
const GLEICHZEITIG: usize = 6;

/// Die Jar-Dateien eines Mod-Ordners mit Hash. `with_disabled`:
/// abgeschaltete (`.jar.disabled`) mitnehmen -- fuer den Bericht, nicht
/// fuer die Startpruefung.
fn hash_dir(dir: &Path, with_disabled: bool) -> Result<Vec<(PathBuf, String, String)>> {
    let Ok(read) = std::fs::read_dir(dir) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for e in read.flatten() {
        let path = e.path();
        if !path.is_file() {
            continue;
        }
        let filename = e.file_name().to_string_lossy().into_owned();
        if !(filename.ends_with(".jar") || with_disabled && filename.ends_with(".jar.disabled")) {
            continue;
        }
        let Ok(sha1) = sha1_of(&path) else { continue };
        out.push((path, sha1, filename));
    }
    out.sort_by(|a, b| a.2.to_lowercase().cmp(&b.2.to_lowercase()));
    Ok(out)
}

/// Prueft eine Liste von Dateien mit allen Schichten und liefert das
/// Urteil zu jeder -- aus dem Speicher, wo moeglich.
async fn check(files: Vec<(PathBuf, String, String)>) -> Result<Vec<FileVerdict>> {
    use futures::stream::{self, StreamExt};

    let cache = load_cache();
    let mut done = Vec::new();
    let mut todo = Vec::new();
    for (path, sha1, filename) in files {
        match cache.entries.get(&sha1) {
            Some(v) if v.complete() => done.push(FileVerdict { filename, ..v.clone() }),
            Some(v) => todo.push((path, FileVerdict { filename, ..v.clone() })),
            None => todo.push((path, FileVerdict::fresh(sha1, filename))),
        }
    }
    drop(cache);

    if !todo.is_empty() {
        // Herkunft: eine Abfrage fuer alle offenen Hashes.
        let need: Vec<String> = todo.iter().filter(|(_, v)| !v.origin_checked).map(|(_, v)| v.sha1.clone()).collect();
        if !need.is_empty() {
            if let Ok(found) = crate::modrinth::versions_by_hash(&need).await {
                let ids: Vec<String> = {
                    let mut ids: Vec<String> = found.values().map(|(p, _)| p.clone()).collect();
                    ids.sort();
                    ids.dedup();
                    ids
                };
                let titles = crate::modrinth::projects(&ids).await.unwrap_or_default();
                for (_, v) in todo.iter_mut().filter(|(_, v)| !v.origin_checked) {
                    v.origin = found.get(&v.sha1).map(|(project, _)| {
                        let (title, icon_url) = titles.get(project).cloned().unwrap_or_else(|| (project.clone(), None));
                        Origin { source: "modrinth".into(), project_id: project.clone(), title, icon_url }
                    });
                    v.origin_checked = true;
                }
            }
        }

        let checked: Vec<FileVerdict> = stream::iter(todo)
            .map(|(path, mut v)| async move {
                if v.engine < inspect::ENGINE {
                    let p = path.clone();
                    v.findings = tokio::task::spawn_blocking(move || inspect::inspect(&p)).await.unwrap_or_default();
                    v.engine = inspect::ENGINE;
                }
                if !v.external_checked {
                    let ask_vt = v.origin.is_none() || v.worst() >= Some(Level::Warn);
                    external(&mut v, path, ask_vt).await;
                }
                v.checked_at = crate::instance::now();
                v.judge();
                v
            })
            .buffer_unordered(GLEICHZEITIG)
            .collect()
            .await;

        // Frisch laden: waehrend der Minuten im Netz kann der Nutzer eine
        // Ausnahme gesetzt haben, die der alte Stand sonst wieder loeschte.
        let mut merged = Vec::new();
        update_cache(|cache| {
            for mut v in checked {
                if let Some(old) = cache.entries.get(&v.sha1) {
                    v.allowed = old.allowed;
                }
                cache.entries.insert(v.sha1.clone(), v.clone());
                merged.push(v);
            }
        })?;
        done.extend(merged);
    }
    for v in &mut done {
        v.judge();
    }
    done.sort_by(|a, b| a.filename.to_lowercase().cmp(&b.filename.to_lowercase()));
    Ok(done)
}

async fn hash_blocking(dir: PathBuf, with_disabled: bool) -> Result<Vec<(PathBuf, String, String)>> {
    // Ordner lesen und jede Datei hashen ist blockierendes Dateisystem-E/A
    // -- direkt in einer async-Funktion haette es Tokio-Arbeitsthreads und
    // damit die Oberflaeche blockiert ("reagiert nicht").
    tokio::task::spawn_blocking(move || hash_dir(&dir, with_disabled))
        .await
        .map_err(|e| crate::Error::other(format!("Dateipruefung abgebrochen: {e}")))?
}

/// Prueft alle `.jar`-Dateien im Mods-Ordner einer Instanz.
///
/// Gibt die Funde zurueck, die nicht vom Nutzer freigegeben sind -- eine
/// leere Liste heisst "alles in Ordnung", nie ein Fehler nur weil kein
/// Schluessel hinterlegt ist.
pub async fn verify_instance(instance_id: &str) -> Result<Vec<FileVerdict>> {
    let dir = crate::mods::mods_dir(instance_id)?;
    let files = hash_blocking(dir.clone(), false).await?;
    let unreadable = unreadable_jars(&dir, &files);
    let mut out: Vec<FileVerdict> = check(files).await?.into_iter().filter(|v| v.flagged && !v.allowed).collect();
    // Eine Mod, die sich nicht lesen lässt, ist ungeprüft -- nicht harmlos.
    for filename in unreadable {
        let mut v = FileVerdict::fresh(String::new(), filename);
        v.flagged = true;
        v.level = "risk".into();
        v.reason = "Die Datei ließ sich nicht lesen und daher nicht prüfen".into();
        out.push(v);
    }
    Ok(out)
}

/// `.jar`-Dateien im Ordner, die beim Hashen fehlten (gesperrt, unlesbar).
fn unreadable_jars(dir: &Path, hashed: &[(PathBuf, String, String)]) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    read.flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".jar") && !hashed.iter().any(|h| &h.2 == n))
        .collect()
}

/// Bericht einer Instanz fuer die Oberflaeche.
#[derive(Debug, Clone, Serialize)]
pub struct InstanceReport {
    pub instance_id: String,
    pub name: String,
    pub files: Vec<FileVerdict>,
    pub checked_at: String,
}

pub async fn report(instance_id: &str) -> Result<InstanceReport> {
    let name = crate::instance::load(instance_id).map(|i| i.name).unwrap_or_else(|_| instance_id.to_string());
    let files = hash_blocking(crate::mods::mods_dir(instance_id)?, true).await?;
    let files = check(files).await?;
    let r = InstanceReport { instance_id: instance_id.to_string(), name, files, checked_at: crate::instance::now() };
    remember_scan(&r);
    Ok(r)
}

/// Alle Instanzen nacheinander. Dateien, die in mehreren Instanzen liegen,
/// kosten dank Zwischenspeicher nur einmal.
pub async fn report_all() -> Result<Vec<InstanceReport>> {
    let mut out = Vec::new();
    let mut failed = Vec::new();
    for inst in crate::instance::list().unwrap_or_default() {
        match report(&inst.id).await {
            Ok(r) => out.push(r),
            Err(e) => failed.push(format!("{}: {e}", inst.name)),
        }
    }
    // Nicht „alles unauffällig“ melden, wenn eine Instanz gar nicht geprüft wurde.
    if out.is_empty() && !failed.is_empty() {
        return Err(crate::Error::other(format!("Prüfung fehlgeschlagen – {}", failed.join("; "))));
    }
    for f in &failed {
        eprintln!("[security] Instanz nicht geprüft: {f}");
    }
    Ok(out)
}

/* ---- Letzte Pruefung je Instanz (fuer die Uebersicht) ---------------- */

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScanSummary {
    pub instance_id: String,
    pub checked_at: String,
    pub files: usize,
    pub risk: usize,
    pub warn: usize,
    pub verified: usize,
}

fn scans_path() -> Result<PathBuf> {
    Ok(crate::paths::root()?.join("security_scans.json"))
}

static SCANS_LOCK: Mutex<()> = Mutex::new(());

fn remember_scan(r: &InstanceReport) {
    let _g = SCANS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = last_scans();
    all.retain(|s| s.instance_id != r.instance_id);
    all.push(ScanSummary {
        instance_id: r.instance_id.clone(),
        checked_at: r.checked_at.clone(),
        files: r.files.len(),
        risk: r.files.iter().filter(|f| f.flagged && !f.allowed).count(),
        warn: r.files.iter().filter(|f| f.level == "warn").count(),
        verified: r.files.iter().filter(|f| f.origin.is_some()).count(),
    });
    if let Ok(p) = scans_path() {
        let _ = crate::store::write(&p, &all);
    }
}

pub fn last_scans() -> Vec<ScanSummary> {
    scans_path().ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default()
}

/// Markiert einen Hash als vom Nutzer bewusst freigegeben -- ein
/// Fehlalarm, den der Nutzer kennt und uebergeht.
pub fn allow_hash(sha1: &str, allowed: bool) -> Result<()> {
    update_cache(|cache| {
        if let Some(eintrag) = cache.entries.get_mut(sha1) {
            eintrag.allowed = allowed;
        }
    })
}

/// Alle bisherigen Urteile, neueste zuerst -- fuer die Uebersicht.
pub fn history() -> Vec<FileVerdict> {
    let mut alle: Vec<FileVerdict> = load_cache().entries.into_values().collect();
    for v in &mut alle {
        v.judge();
    }
    alle.sort_by(|a, b| b.checked_at.cmp(&a.checked_at));
    alle
}

/// Vergisst alle Urteile (Freigaben bleiben erhalten), damit alles neu
/// geprueft wird.
pub fn reset_cache() -> Result<()> {
    update_cache(|cache| cache.entries.retain(|_, v| {
        if v.allowed {
            v.engine = 0;
            v.origin_checked = false;
            v.external_checked = false;
        }
        v.allowed
    }))
}

/// Was die Oberflaeche ueber den Zustand der Pruefung wissen muss.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub virustotal_configured: bool,
    pub virustotal_key_hint: Option<String>,
    pub clamav_available: bool,
    /// Microsoft Defender gefunden (nur Windows).
    pub defender_available: bool,
    /// "windows", "linux" oder "macos" -- die Oberfläche erklärt je System.
    pub platform: &'static str,
    pub mode: Mode,
    pub auto_scan: bool,
    pub known_files: usize,
    pub allowed: usize,
    pub quarantined: usize,
    pub scans: Vec<ScanSummary>,
}

pub fn status() -> Status {
    let config = crate::store::load_config();
    let cache = load_cache();
    Status {
        virustotal_configured: keys::is_configured(),
        virustotal_key_hint: keys::masked(),
        clamav_available: clamav::verfuegbar(),
        defender_available: defender::verfuegbar(),
        platform: std::env::consts::OS,
        mode: config.security_mode,
        auto_scan: config.security_auto_scan,
        known_files: cache.entries.len(),
        allowed: cache.entries.values().filter(|v| v.allowed).count(),
        quarantined: quarantine::list().len(),
        scans: last_scans(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eintrag(level: Option<Level>, origin: bool) -> FileVerdict {
        let mut v = FileVerdict::fresh("abc".into(), "x.jar".into());
        v.origin_checked = true;
        v.origin = origin.then(|| Origin {
            source: "modrinth".into(), project_id: "p".into(), title: "P".into(), icon_url: None,
        });
        if let Some(level) = level {
            v.findings.push(Finding { level, title: "t".into(), detail: "d".into(), at: None });
        }
        v
    }

    #[test]
    fn urteil_je_stufe_und_herkunft() {
        let mut v = eintrag(None, false);
        v.judge();
        assert!(!v.flagged);
        assert_eq!(v.level, "ok");

        let mut v = eintrag(Some(Level::Warn), true);
        v.judge();
        assert!(!v.flagged, "Warnung bei Modrinth-Datei ist kein Fund");
        assert_eq!(v.level, "warn");

        let mut v = eintrag(Some(Level::Warn), false);
        v.judge();
        assert!(v.flagged, "Warnung bei unbekannter Herkunft ist ein Fund");

        let mut v = eintrag(Some(Level::Warn), false);
        v.origin_checked = false;
        v.judge();
        assert!(v.flagged, "Offline ungeprüfte Herkunft winkt Warnungen nicht durch");

        let mut v = eintrag(Some(Level::Risk), true);
        v.judge();
        assert!(v.flagged);
        assert_eq!(v.level, "risk");

        let mut v = eintrag(Some(Level::Info), false);
        v.judge();
        assert!(!v.flagged);
        assert_eq!(v.level, "info");
    }

    #[test]
    fn alte_eintraege_werden_neu_angesehen() {
        let alt: FileVerdict = serde_json::from_str(
            r#"{"sha1":"a","filename":"x.jar","flagged":false,"reason":"Unauffällig (VirusTotal)","checked_at":"2026-01-01T00:00:00Z"}"#,
        ).unwrap();
        assert!(alt.external_checked, "VirusTotal nicht erneut fragen");
        assert!(!alt.complete(), "Inhalt und Herkunft fehlen noch");
    }
}
