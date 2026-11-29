//! Rückblick aus den Spielprotokollen (`logs/*.log`, `logs/*.log.gz`)
//! aller Instanzen -- vor allem für Mehrspieler, wo die Statistik auf dem
//! Server liegt und nicht auf diesem Rechner.
//!
//! Gelesen werden nur Systemzeilen: Server-Beitritte (mit Spielzeit),
//! eigene Fortschritte, eigene Tode, besiegte Spieler und Lags. Wer man
//! selbst ist, steht im Protokoll (`Setting user: …`). Chat-Nachrichten von
//! Spielern werden übergangen und nichts davon gespeichert.
//!
//! Ausgewertete Dateien werden mit Größe und Änderungszeit gemerkt; ein
//! zweiter Durchlauf liest nur, was neu ist.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Mehr liest niemand sinnvoll aus einem einzigen Protokoll.
const MAX_LOG_BYTES: u64 = 96 * 1024 * 1024;
/// Längere Sitzungen am Stück sind eher vergessene Fenster im Menü.
const MAX_SESSION_SECS: u32 = 8 * 3600;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerTime {
    pub joins: u32,
    pub seconds: u64,
}

/// Was ein Protokoll verrät.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LogFacts {
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub servers: BTreeMap<String, ServerTime>,
    #[serde(default)]
    pub advancements: Vec<String>,
    #[serde(default)]
    pub deaths: u32,
    #[serde(default)]
    pub pvp_kills: u32,
    #[serde(default)]
    pub lag: u32,
    /// Genaue Adresse wie eingegeben -> Beitritte (für „Übernehmen").
    #[serde(default)]
    pub hosts: BTreeMap<String, u32>,
    /// Server -> Mitspieler -> wie oft sie beitraten, während man selbst
    /// dort war. Nur Namen und Zähler.
    #[serde(default)]
    pub met: BTreeMap<String, BTreeMap<String, u32>>,
}

/// `[12:34:56]` oder `[29Nov2026 12:34:56.789]` -> Sekunden des Tages.
fn time_of(line: &str) -> Option<u32> {
    let inner = line.strip_prefix('[')?.split(']').next()?;
    let hms = inner.rsplit(' ').next()?;
    let mut it = hms.split(':');
    let h: u32 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let s: u32 = it.next()?.get(..2)?.parse().ok()?;
    (h < 24 && m < 60 && s < 61).then_some(h * 3600 + m * 60 + s)
}

/// Gleiche Server unter verschiedenen Namen zusammenfassen:
/// `pi.cousinsmp.de` und `lobby.cousinsmp.de` sind `cousinsmp.de`.
pub fn server_name(host: &str) -> String {
    let host = host.trim_end_matches('.');
    let host = host.rsplit_once(':').map_or(host, |(h, p)| if p.chars().all(|c| c.is_ascii_digit()) { h } else { host });
    let host = host.trim_end_matches('.');
    let is_ip = host.split('.').count() == 4 && host.split('.').all(|p| p.parse::<u8>().is_ok());
    if is_ip {
        let lan = host.starts_with("127.") || host.starts_with("192.168.") || host.starts_with("10.");
        return if lan { "Lokales Netz".into() } else { host.into() };
    }
    if host == "localhost" {
        return "Lokales Netz".into();
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() > 2 { parts[parts.len() - 2..].join(".") } else { host.to_string() }
}

fn connect_host(line: &str) -> Option<String> {
    let i = line.find("Connecting to ")?;
    let host = line[i + "Connecting to ".len()..].split(',').next()?.trim().to_ascii_lowercase();
    let plausible = !host.is_empty() && host.len() <= 100 && (host.contains('.') || host == "localhost");
    (plausible && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_')))
        .then_some(host)
}

const ADVANCEMENT: [&str; 6] = [
    " has made the advancement [", " has completed the challenge [", " has reached the goal [",
    " hat den Fortschritt [", " hat die Herausforderung [", " hat das Ziel [",
];

/// Verben, mit denen Todesmeldungen beginnen (nach dem Spielernamen).
const DEATH_DE: [&str; 17] = [
    "wurde ", "fiel ", "ertrank", "verbrannte", "starb", "ging in Flammen auf", "versuchte,",
    "erfror", "verhungerte", "erstickte", "verglühte", "explodierte", "prallte", "verdorrte",
    "stürzte", "ist gestorben", "wollte ",
];
const DEATH_EN: [&str; 17] = [
    "was ", "died", "fell ", "drowned", "burned", "blew up", "hit the ground", "tried to swim",
    "walked into", "went up in flames", "went off", "froze", "starved", "suffocated",
    "experienced kinetic", "withered away", "discovered the floor",
];
/// „wurde …"/„was …" ohne Tod.
const NOT_DEATH: [&str; 9] = [
    "teleport", "gebannt", "gekickt", "banned", "kicked", "befördert", "promoted", "entbannt", "gemutet",
];

fn is_death(rest: &str) -> bool {
    (DEATH_DE.iter().chain(DEATH_EN.iter()).any(|v| rest.starts_with(v)))
        && !NOT_DEATH.iter().any(|n| rest.contains(n))
}

const JOINED: [&str; 3] = ["hat das Spiel betreten", "joined the game", "ist dem Spiel beigetreten"];

pub fn is_player_name(s: &str) -> bool {
    (3..=16).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Systemmeldung nach `[CHAT] `; Rang-Vorsätze wie `[Admin] ` entfernt.
fn chat(line: &str) -> Option<&str> {
    let i = line.find("[CHAT] ")?;
    let mut rest = &line[i + "[CHAT] ".len()..];
    while let Some(r) = rest.strip_prefix('[').and_then(|r| r.split_once("] ")).map(|(_, r)| r) {
        rest = r;
    }
    Some(rest)
}

/// `rest` beginnt mit `name ` -- Wortgrenze beachten.
fn after_name<'a>(rest: &'a str, name: &str) -> Option<&'a str> {
    rest.strip_prefix(name)?.strip_prefix(' ')
}

fn mentions(rest: &str, name: &str) -> bool {
    [" von ", " by "].iter().any(|p| {
        rest.match_indices(&format!("{p}{name}")).any(|(i, m)| {
            let end = i + m.len();
            rest[end..].chars().next().map_or(true, |c| !(c.is_alphanumeric() || c == '_'))
        })
    })
}

/// Lohnt die Zeile einen genaueren Blick? Billiger Vorfilter fürs Live-Lesen.
pub fn interesting(line: &str) -> bool {
    line.contains("[CHAT] ") || line.contains("Connecting to ") || line.contains("Setting user: ")
        || line.contains("Can't keep up!") || line.contains("Client disconnected") || line.contains("Stopping!")
}

/// Liest ein Protokoll Zeile für Zeile -- rückblickend wie live.
#[derive(Default)]
pub struct Live {
    f: LogFacts,
    clock: u32, // fortlaufend, auch über Mitternacht
    prev_day: Option<u32>,
    open: Option<(String, u32)>,
}

impl Live {
    fn close(&mut self) {
        if let Some((host, from)) = self.open.take() {
            let e = self.f.servers.entry(server_name(&host)).or_default();
            e.joins += 1;
            e.seconds += self.clock.saturating_sub(from).min(MAX_SESSION_SECS) as u64;
        }
    }

    /// Der Server, auf dem gerade gespielt wird.
    pub fn server(&self) -> Option<String> {
        self.open.as_ref().map(|(h, _)| server_name(h))
    }

    /// Stand bis jetzt, ohne die laufende Sitzung abzuschließen.
    pub fn peek(&self) -> &LogFacts {
        &self.f
    }

    pub fn finish(mut self) -> LogFacts {
        self.close();
        self.f
    }

    pub fn line(&mut self, line: &str) {
        if let Some(t) = time_of(line) {
            if let Some(p) = self.prev_day {
                // Rückwärts um mehr als eine Minute: Mitternacht.
                self.clock += if t + 60 < p { t + 86_400 - p } else { t.saturating_sub(p) };
            }
            self.prev_day = Some(t);
        }
        let f = &mut self.f;
        if let Some(i) = line.find("Setting user: ") {
            let u = line[i + 14..].trim();
            if !u.is_empty() && u.len() <= 16 {
                f.user = Some(u.to_string());
            }
            return;
        }
        if line.contains("Can't keep up!") {
            f.lag += 1;
            return;
        }
        if let Some(host) = connect_host(line) {
            self.close();
            *self.f.hosts.entry(host.clone()).or_default() += 1;
            self.open = Some((host, self.clock));
            return;
        }
        if line.contains("Client disconnected with reason") || line.contains("Stopping!") {
            self.close();
            return;
        }
        let Some(rest) = chat(line) else { return };
        // Spielernachrichten (`<Name> …`, `Name: …`, `Name » …`) übergehen.
        if rest.starts_with('<') {
            return;
        }
        let Some(me) = f.user.as_deref() else { return };
        if let Some((who, tail)) = rest.split_once(' ') {
            let joined = JOINED.iter().any(|j| tail == *j);
            if joined && who != me && is_player_name(who) {
                if let Some((host, _)) = &self.open {
                    *f.met.entry(server_name(host)).or_default().entry(who.to_string()).or_default() += 1;
                }
                return;
            }
        }
        if let Some(own) = after_name(rest, me) {
            if own.contains(": ") || own.starts_with('»') {
                return;
            }
            if let Some(m) = ADVANCEMENT.iter().find_map(|m| own.strip_prefix(m.trim_start())) {
                let name = m.rsplit_once(']').map_or(m, |(n, _)| n).trim();
                if !name.is_empty() && name.len() <= 80 {
                    f.advancements.push(name.to_string());
                }
            } else if is_death(own) {
                f.deaths += 1;
            }
        } else if let Some((victim, tail)) = rest.split_once(' ') {
            if is_player_name(victim) && is_death(tail) && mentions(tail, me) {
                f.pvp_kills += 1;
            }
        }
    }
}

/// Wertet ein ganzes Protokoll aus.
pub fn scan<R: BufRead>(reader: R) -> LogFacts {
    let mut l = Live::default();
    for raw in reader.split(b'\n').map_while(|r| r.ok()) {
        l.line(&String::from_utf8_lossy(&raw));
    }
    l.finish()
}

pub fn scan_file(path: &Path) -> Option<LogFacts> {
    let file = std::fs::File::open(path).ok()?;
    let gz = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gz"));
    let reader: Box<dyn Read> = if gz {
        Box::new(flate2::read::GzDecoder::new(file).take(MAX_LOG_BYTES))
    } else {
        Box::new(file.take(MAX_LOG_BYTES))
    };
    Some(scan(BufReader::new(reader)))
}

/* ---- Alle Instanzen, mit Zwischenspeicher ----------------------------- */

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Cached {
    size: u64,
    modified: u64,
    facts: LogFacts,
}

/// Höher setzen, wenn [`LogFacts`] neue Felder bekommt -- dann wird alles
/// neu gelesen statt mit leeren Feldern weitergerechnet.
const CACHE_VERSION: u32 = 2;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    files: BTreeMap<String, Cached>,
}

fn cache_file() -> crate::error::Result<std::path::PathBuf> {
    Ok(crate::paths::root()?.join("player-history.json"))
}

pub fn forget() -> crate::error::Result<()> {
    let p = cache_file()?;
    if p.exists() {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

/// Ein Protokoll mitsamt Datum, damit die neuesten Fortschritte oben stehen.
pub struct Dated {
    pub instance: String,
    pub modified: u64,
    pub facts: LogFacts,
}

/// Alle Protokolle aller Instanzen. Aufwendig beim ersten Mal.
pub fn all() -> Vec<Dated> {
    let mut cache: Cache = cache_file().ok().and_then(|p| crate::store::read(&p).ok()).unwrap_or_default();
    let mut changed = cache.version != CACHE_VERSION;
    if changed {
        cache = Cache::default();
    }
    let mut seen = BTreeMap::new();
    let mut out = Vec::new();
    for inst in crate::instance::list().unwrap_or_default() {
        let Ok(dir) = crate::paths::instance_game_dir(&inst.id) else { continue };
        let Ok(rd) = std::fs::read_dir(dir.join("logs")) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            let is_log = name.ends_with(".log") || name.ends_with(".log.gz");
            if !is_log || name.starts_with("debug") {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            let key = e.path().to_string_lossy().into_owned();
            let entry = match cache.files.remove(&key) {
                Some(c) if c.size == meta.len() && c.modified == modified => c,
                _ => {
                    changed = true;
                    let Some(facts) = scan_file(&e.path()) else { continue };
                    Cached { size: meta.len(), modified, facts }
                }
            };
            out.push(Dated { instance: inst.id.clone(), modified: entry.modified, facts: entry.facts.clone() });
            seen.insert(key, entry);
        }
    }
    // Was übrig bleibt, gibt es nicht mehr.
    changed |= !cache.files.is_empty();
    cache.files = seen;
    cache.version = CACHE_VERSION;
    if changed {
        if let Ok(p) = cache_file() {
            let _ = crate::store::write(&p, &cache);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
[22:10:00] [main/INFO]: Setting user: CodingMaster_
[22:10:30] [Render thread/INFO]: Connecting to pi.cousinsmp.de, 25565
[22:11:00] [Render thread/INFO]: Connecting to voice chat server: 'pi.cousinsmp.de:25793'
[22:20:00] [Render thread/INFO]: [System] [CHAT] CodingMaster_ hat den Fortschritt [Diamanten!] erzielt
[22:21:00] [Render thread/INFO]: [System] [CHAT] Flowe_X2 hat den Fortschritt [Das Ende?] erzielt
[22:22:00] [Render thread/INFO]: [System] [CHAT] Flowe_X2 hat das Spiel betreten
[22:23:00] [Render thread/INFO]: [System] [CHAT] CodingMaster_ hat das Spiel betreten
[22:30:00] [Render thread/INFO]: [System] [CHAT] ShadyGamer_ wurde von CodingMaster_ mit [Klinge] zerschmettert
[22:31:00] [Render thread/INFO]: [System] [CHAT] ShadyGamer_ wurde von CodingMaster_X erschlagen
[22:40:00] [Render thread/INFO]: [System] [CHAT] CodingMaster_ wurde zu Flowe_X2 teleportiert
[23:50:00] [Render thread/INFO]: [System] [CHAT] CodingMaster_ fiel aus zu großer Höhe
[23:55:00] [Render thread/INFO]: [System] [CHAT] <Max> CodingMaster_ wurde von mir erschlagen haha
[00:10:30] [Render thread/WARN]: Client disconnected with reason: Zeitüberschreitung
[00:20:00] [Render thread/INFO]: Connecting to hugosmp.net, 25565
[00:30:00] [Render thread/INFO]: [System] [CHAT] CodingMaster_ was slain by Zombie
[00:40:00] [Render thread/INFO]: Stopping!
";

    #[test]
    fn protokoll_wird_ausgewertet() {
        let f = scan(LOG.as_bytes());
        assert_eq!(f.user.as_deref(), Some("CodingMaster_"));
        assert_eq!(f.advancements, vec!["Diamanten!".to_string()], "nur eigene Fortschritte");
        assert_eq!(f.pvp_kills, 1, "CodingMaster_X ist jemand anderes");
        assert_eq!(f.deaths, 2, "Teleport und Spielerchat zählen nicht");
        let c = f.servers["cousinsmp.de"];
        assert_eq!(c.joins, 1);
        assert_eq!(c.seconds, 2 * 3600, "über Mitternacht gerechnet");
        assert_eq!(f.servers["hugosmp.net"].seconds, 20 * 60);
        assert_eq!(f.met["cousinsmp.de"].get("Flowe_X2"), Some(&1));
        assert!(!f.met["cousinsmp.de"].contains_key("CodingMaster_"), "man selbst ist kein Mitspieler");
        assert_eq!(f.hosts.get("pi.cousinsmp.de"), Some(&1));
    }

    #[test]
    fn servernamen() {
        assert_eq!(server_name("lobby.cousinsmp.de"), "cousinsmp.de");
        assert_eq!(server_name("cousinsmp.de:25566"), "cousinsmp.de");
        assert_eq!(server_name("mc.cousinsmp.de."), "cousinsmp.de");
        assert_eq!(server_name("192.168.43.222"), "Lokales Netz");
        assert_eq!(server_name("31.70.117.27"), "31.70.117.27");
        assert_eq!(time_of("[29Nov2026 12:34:56.789] [main/INFO]"), Some(45296));
    }
}

/// Gegen die echten Protokolle dieses Rechners: `cargo test --lib echte_protokolle -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore]
fn echte_protokolle() {
    let o = super::online(all());
    eprintln!("{o:#?}");
}
