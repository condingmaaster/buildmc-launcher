//! Das Spielerprofil: was für ein Spieler bist du?
//!
//! Vier Quellen, alle ohne Mod und ohne Bildschirmaufnahme:
//!
//! * **Weltstatistiken**, die Minecraft selbst schreibt (Strecke, Kämpfe,
//!   Abbau, Gebautes, Hergestelltes, Tode) -- über alle Instanzen.
//! * **Live**, solange der Launcher offen ist: jede Zeile des laufenden
//!   Spiels -- Fortschritte, Tode, besiegte Spieler, Server, Lags.
//! * **Die Spielprotokolle** aller Instanzen, rückwirkend: Zeit auf
//!   Servern, eigene Fortschritte, Tode und besiegte Spieler (siehe
//!   [`history`]). Jede neue Sitzung landet dort von selbst.
//! * **Importierte Server-Statistiken** (`world/stats/<uuid>.json`), weil
//!   im Mehrspieler die Weltstatistik auf dem Server liegt.
//!
//! Daraus entstehen Spielertypen, Empfehlungen und Vorbelegungen für den
//! Assistenten. Alles bleibt auf diesem Rechner und lässt sich abschalten
//! und löschen.

pub mod history;

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::Result;

/* ---- Live: das laufende Spiel ----------------------------------------- */

#[derive(Default)]
struct Live {
    since: Option<std::time::Instant>,
    /// Liest dieselben Zeilen wie der Rückblick, nur sofort.
    facts: history::Live,
}

fn live() -> &'static Mutex<HashMap<String, Live>> {
    static L: std::sync::OnceLock<Mutex<HashMap<String, Live>>> = std::sync::OnceLock::new();
    L.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Wird für jede Zeile des laufenden Spiels aufgerufen -- billig halten.
pub fn observe_line(instance_id: &str, line: &str) {
    if !history::interesting(line) || !crate::store::load_config().player_profile {
        return;
    }
    let Ok(mut map) = live().lock() else { return };
    let l = map.entry(instance_id.to_string()).or_default();
    l.since.get_or_insert_with(std::time::Instant::now);
    l.facts.line(line);
}

/// Was gerade läuft: für die Profilkarte, solange gespielt wird.
fn live_now() -> Option<LiveNow> {
    let map = live().lock().ok()?;
    let mut out = LiveNow::default();
    for l in map.values() {
        out.minutes += l.since.map_or(0, |s| s.elapsed().as_secs() / 60) as u32;
        let f = l.facts.peek();
        out.advancements += f.advancements.len() as u32;
        out.deaths += f.deaths;
        out.pvp_kills += f.pvp_kills;
        out.server = out.server.or_else(|| l.facts.server());
    }
    (!map.is_empty()).then_some(out)
}

/// Spielende: das Gesehene in das gespeicherte Profil übernehmen und neue
/// Protokolle gleich einlesen, damit das Profil ohne Wartezeit bereitsteht.
pub fn game_ended(instance_id: &str) {
    let l = live().lock().ok().and_then(|mut m| m.remove(instance_id));
    if !crate::store::load_config().player_profile {
        return;
    }
    let secs = l.as_ref().and_then(|l| l.since).map_or(0, |s| s.elapsed().as_secs());
    let f = l.map(|l| l.facts.finish()).unwrap_or_default();
    let _ = update(|p| {
        p.sessions += 1;
        p.live_seconds += secs;
        p.lag_events += f.lag;
        p.advancements += f.advancements.len() as u32;
        p.deaths += f.deaths;
        p.pvp_kills += f.pvp_kills;
        for a in f.advancements {
            p.recent_advancements.retain(|x| x != &a);
            p.recent_advancements.insert(0, a);
        }
        p.recent_advancements.truncate(8);
        for (host, t) in f.servers {
            *p.servers.entry(host).or_default() += t.joins.max(1);
        }
    });
    std::thread::spawn(|| { let _ = history::all(); });
}

/* ---- Gespeichert ------------------------------------------------------ */

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stored {
    /// Live beobachtete Sitzungen (Launcher war offen).
    #[serde(default)]
    pub sessions: u32,
    #[serde(default)]
    pub lag_events: u32,
    /// Live beobachtete Spielzeit -- Bezug für die Lag-Häufigkeit.
    #[serde(default, alias = "lag_seconds")]
    pub live_seconds: u64,
    #[serde(default)]
    pub advancements: u32,
    #[serde(default)]
    pub deaths: u32,
    #[serde(default)]
    pub pvp_kills: u32,
    #[serde(default)]
    pub recent_advancements: Vec<String>,
    #[serde(default)]
    pub servers: BTreeMap<String, u32>,
    /// Bezeichnung (Server oder Welt) -> importierte Statistik.
    #[serde(default)]
    pub imported: BTreeMap<String, Totals>,
}

static LOCK: Mutex<()> = Mutex::new(());

fn file() -> Result<std::path::PathBuf> {
    Ok(crate::paths::root()?.join("player-profile.json"))
}

fn load_stored() -> Stored {
    file().ok().and_then(|p| crate::store::read(&p).ok()).unwrap_or_default()
}

fn update(f: impl FnOnce(&mut Stored)) -> Result<()> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load_stored();
    f(&mut s);
    crate::store::write(&file()?, &s)
}

/// Bezeichnung aus dem Pfad: `…/farmwelt/world/players/stats/<uuid>.json`
/// -> `farmwelt`. Übersprungen werden die Ordner, die jeder Server hat
/// (ab 26.1 liegen die Dateien unter `players/stats`, davor unter `stats`).
fn import_label(path: &std::path::Path) -> String {
    let parts: Vec<String> = path.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let generic = |p: &str| matches!(p, "stats" | "players" | "world" | "welt" | "world_nether" | "world_the_end");
    if let Some(i) = parts.iter().rposition(|p| p == "stats") {
        if let Some(name) = parts[..i].iter().rev().find(|p| !generic(p) && p.as_str() != "/") {
            return name.clone();
        }
    }
    path.file_stem().map_or_else(|| "Import".into(), |s| s.to_string_lossy().into_owned())
}

/// Liest Statistik-Dateien eines Servers (oder einer Welt) ein. Gleiche
/// Bezeichnung ersetzt den alten Stand, statt doppelt zu zählen.
pub fn import(paths: &[std::path::PathBuf]) -> Result<Vec<String>> {
    let mut got: BTreeMap<String, Totals> = BTreeMap::new();
    for p in paths {
        let label = import_label(p);
        let w = crate::worldstats::read_file(p, &label).ok_or_else(|| crate::Error::other(format!(
            "„{}“ ist keine Minecraft-Statistik (erwartet: world/stats/<uuid>.json).",
            p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        )))?;
        let t = got.entry(label).or_default();
        t.add(&Totals::from(&w));
    }
    let labels: Vec<String> = got.keys().cloned().collect();
    update(|s| s.imported.extend(got))?;
    Ok(labels)
}

pub fn unimport(label: &str) -> Result<()> {
    update(|s| { s.imported.remove(label); })
}

/// Löscht alles Gelernte: Profil, Protokoll-Rückblick und Gedächtnis des
/// Assistenten. Die Weltstatistiken gehören Minecraft und bleiben.
pub fn forget() -> Result<()> {
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let p = file()?;
        if p.exists() {
            std::fs::remove_file(p)?;
        }
    }
    history::forget()?;
    crate::assistant::memory::forget()
}

/* ---- Auswertung ------------------------------------------------------- */

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub play_seconds: u64,
    pub distance_m: u64,
    pub mob_kills: u64,
    pub deaths: u64,
    pub blocks_mined: u64,
    pub items_used: u64,
    pub items_crafted: u64,
}

impl Totals {
    fn add(&mut self, o: &Totals) {
        self.play_seconds += o.play_seconds;
        self.distance_m += o.distance_m;
        self.mob_kills += o.mob_kills;
        self.deaths += o.deaths;
        self.blocks_mined += o.blocks_mined;
        self.items_used += o.items_used;
        self.items_crafted += o.items_crafted;
    }
}

impl From<&crate::worldstats::WorldStats> for Totals {
    fn from(w: &crate::worldstats::WorldStats) -> Self {
        Totals {
            play_seconds: w.play_seconds,
            distance_m: w.distance_m,
            mob_kills: w.mob_kills,
            deaths: w.deaths,
            blocks_mined: w.blocks_mined,
            items_used: w.items_used,
            items_crafted: w.items_crafted,
        }
    }
}

/// Was die Protokolle zusammen ergeben.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Online {
    pub server_seconds: u64,
    pub joins: u32,
    pub deaths: u32,
    pub pvp_kills: u32,
    pub advancements: u32,
    pub lag: u32,
    /// Server -> Sekunden, meiste zuerst.
    pub servers: Vec<(String, u64)>,
    pub recent_advancements: Vec<String>,
}

fn online(logs: Vec<history::Dated>) -> Online {
    let mut logs = logs;
    logs.sort_by_key(|d| std::cmp::Reverse(d.modified));
    let mut o = Online::default();
    let mut per: BTreeMap<String, u64> = BTreeMap::new();
    for d in &logs {
        let f = &d.facts;
        o.deaths += f.deaths;
        o.pvp_kills += f.pvp_kills;
        o.advancements += f.advancements.len() as u32;
        o.lag += f.lag;
        for (host, t) in &f.servers {
            o.server_seconds += t.seconds;
            o.joins += t.joins;
            *per.entry(host.clone()).or_default() += t.seconds;
        }
        for a in f.advancements.iter().rev() {
            if o.recent_advancements.len() < 8 && !o.recent_advancements.contains(a) {
                o.recent_advancements.push(a.clone());
            }
        }
    }
    o.servers = per.into_iter().filter(|(_, s)| *s >= 60).collect();
    o.servers.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
    o
}

#[derive(Debug, Clone, Serialize)]
pub struct Trait {
    pub id: String,
    pub label: String,
    /// 0..1
    pub score: f32,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub title: String,
    pub detail: String,
    /// Suchbegriff für Entdecken, falls es etwas zu installieren gibt.
    pub query: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fact {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerProfile {
    pub enabled: bool,
    pub hours: f32,
    /// Genug gespielt, um etwas zu sagen?
    pub enough: bool,
    pub headline: String,
    pub traits: Vec<Trait>,
    pub facts: Vec<Fact>,
    pub suggestions: Vec<Suggestion>,
    pub recent_advancements: Vec<String>,
    /// Stunden auf Servern laut Spielprotokollen.
    pub server_hours: f32,
    /// Importierte Server-Statistiken (Bezeichnungen).
    pub imported: Vec<String>,
    /// Viel Mehrspieler, aber nichts importiert: Strecke, Abbau usw. fehlen.
    pub import_hint: bool,
    /// Gerade läuft ein Spiel.
    pub live: Option<LiveNow>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LiveNow {
    pub minutes: u32,
    pub server: Option<String>,
    pub advancements: u32,
    pub deaths: u32,
    pub pvp_kills: u32,
}

/// Ab so viel Spielzeit gibt es ein Profil.
const MIN_HOURS: f32 = 1.0;

fn clamp01(x: f64) -> f32 {
    x.clamp(0.0, 1.0) as f32
}

fn de(n: f64) -> String {
    let n = n.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// Spielertypen. Die Schwellen entsprechen grob dem, was ein
/// „durchschnittliches" Vanilla-Spiel pro Stunde ergibt -- der Wert 1
/// heisst „deutlich mehr als üblich". Weltstatistiken zählen erst ab einer
/// Stunde, sonst sind die Raten Zufall; Tode und besiegte Spieler kommen
/// sonst aus den Server-Protokollen.
pub fn traits(t: &Totals, o: &Online) -> Vec<Trait> {
    let h = t.play_seconds as f64 / 3600.0;
    let sh = o.server_seconds as f64 / 3600.0;
    let mut v = Vec::new();
    if h >= MIN_HOURS as f64 {
        let placed = t.items_used.saturating_sub(t.blocks_mined) as f64;
        v.extend([
            Trait { id: "entdecker".into(), label: "Entdecker".into(),
                    score: clamp01(t.distance_m as f64 / h / 8000.0),
                    detail: format!("{} m pro Stunde unterwegs", de(t.distance_m as f64 / h)) },
            Trait { id: "kaempfer".into(), label: "Kämpfer".into(),
                    score: clamp01(t.mob_kills as f64 / h / 60.0),
                    detail: format!("{} besiegte Kreaturen pro Stunde", de(t.mob_kills as f64 / h)) },
            Trait { id: "baumeister".into(), label: "Baumeister".into(),
                    score: clamp01(placed / h / 1200.0),
                    detail: format!("etwa {} gesetzte Blöcke pro Stunde", de(placed / h)) },
            Trait { id: "bergarbeiter".into(), label: "Bergarbeiter".into(),
                    score: clamp01(t.blocks_mined as f64 / h / 1500.0),
                    detail: format!("{} abgebaute Blöcke pro Stunde", de(t.blocks_mined as f64 / h)) },
            Trait { id: "tueftler".into(), label: "Tüftler".into(),
                    score: clamp01(t.items_crafted as f64 / h / 400.0),
                    detail: format!("{} hergestellte Gegenstände pro Stunde", de(t.items_crafted as f64 / h)) },
        ]);
    }
    let (deaths, dh) = if h >= MIN_HOURS as f64 { (t.deaths as f64, h) } else { (o.deaths as f64, sh) };
    if dh >= MIN_HOURS as f64 {
        v.push(Trait { id: "draufgaenger".into(), label: "Draufgänger".into(),
                       score: clamp01(deaths / dh / 3.0),
                       detail: format!("{} Tode pro Stunde", format!("{:.1}", deaths / dh).replace('.', ",")) });
    }
    if sh >= MIN_HOURS as f64 {
        v.push(Trait { id: "pvp".into(), label: "PvP-Spieler".into(),
                       score: clamp01(o.pvp_kills as f64 / sh / 2.0),
                       detail: format!("{} besiegte Spieler, {} pro Stunde auf Servern", de(o.pvp_kills as f64),
                                       format!("{:.1}", o.pvp_kills as f64 / sh).replace('.', ",")) });
        v.push(Trait { id: "abenteurer".into(), label: "Abenteurer".into(),
                       score: clamp01(o.advancements as f64 / sh / 1.5),
                       detail: format!("{} Fortschritte auf Servern", de(o.advancements as f64)) });
    }
    v.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    v
}

fn hang(id: &str) -> &'static str {
    match id {
        "entdecker" => "Hang zum Erkunden",
        "kaempfer" => "Hang zum Kämpfen",
        "baumeister" => "Hang zum Bauen",
        "bergarbeiter" => "Hang zum Bergbau",
        "tueftler" => "Hang zum Tüfteln",
        "pvp" => "Hang zum PvP",
        "abenteurer" => "Hang zum Abenteuer",
        _ => "Hang zum Risiko",
    }
}

pub fn headline(traits: &[Trait]) -> String {
    match traits {
        [a, b, ..] if a.score >= 0.25 && (b.score >= 0.4 || (b.score >= 0.6 * a.score && b.score >= 0.2)) => {
            format!("{} mit {}", a.label, hang(&b.id))
        }
        [a, ..] if a.score >= 0.25 => a.label.clone(),
        _ => "Allrounder".into(),
    }
}

/// `lag_per_h`: „Can't keep up"-Meldungen je Stunde, `share`: Anteil der
/// Spielzeit auf Servern.
pub fn suggestions(traits: &[Trait], lag: u32, lag_per_h: f64, share: f64) -> Vec<Suggestion> {
    let mut out = Vec::new();
    if lag >= 3 && lag_per_h >= 2.0 {
        out.push(Suggestion {
            title: "Dein Spiel kommt oft nicht hinterher".into(),
            detail: format!(
                "{lag}× meldete Minecraft „Can't keep up“ — die Welt rechnet langsamer als sie sollte. \
                 Lithium und eine kleinere Simulationsdistanz helfen am meisten."
            ),
            query: Some("lithium".into()),
        });
    }
    if share >= 0.6 {
        out.push(Suggestion {
            title: "Minikarte, die auf Servern funktioniert".into(),
            detail: "Du spielst vor allem online. Eine Minikarte läuft nur bei dir und merkt sich \
                     Wegpunkte je Server — erlaubt ist sie fast überall.".into(),
            query: Some("minimap".into()),
        });
    }
    for t in traits.iter().filter(|t| t.score >= 0.35).take(3) {
        let (title, detail, query) = match t.id.as_str() {
            "entdecker" => ("Weltkarte und Wegpunkte",
                            "Du legst große Strecken zurück — eine Weltkarte merkt sich alles Erkundete.",
                            "world map"),
            "kaempfer" => ("Mehr Tiefe im Kampf",
                           "Du kämpfst viel. Kampf-Mods bringen Ausweichen, Kombos und stärkere Gegner.",
                           "combat"),
            "baumeister" => ("Bauwerkzeuge",
                             "Du baust viel. Werkzeuge zum Füllen, Spiegeln und Kopieren sparen Stunden.",
                             "building tools"),
            "bergarbeiter" => ("Erzadern auf einmal abbauen",
                               "Du baust viel ab. Mit Vein-Mining fällt eine ganze Ader mit einem Schlag.",
                               "vein mining"),
            "tueftler" => ("Rezepte nachschlagen",
                           "Du stellst viel her. Ein Rezeptbuch wie EMI zeigt jedes Rezept mit einem Klick.",
                           "recipe viewer"),
            "pvp" => ("Übersicht im Kampf",
                      "Du besiegst oft andere Spieler. Eine Anzeige für Rüstung, Tränke und Effekte hilft im PvP.",
                      "armor hud"),
            "abenteurer" => ("Fortschritte im Blick",
                             "Du sammelst viele Fortschritte. Eine Übersicht zeigt, was dir noch fehlt.",
                             "advancements"),
            _ => ("Grabstein statt verlorenem Inventar",
                  "Du stirbst öfter. Ein Grabstein bewahrt das Inventar, bis du zurück bist.",
                  "gravestone"),
        };
        out.push(Suggestion { title: title.into(), detail: detail.into(), query: Some(query.into()) });
    }
    out
}

/// Vorbelegungen für den Assistenten: Frage -> (Antwort, Begründung).
/// Bewusst nur Spielstil und Bequemlichkeit -- *worum* es in einer neuen
/// Instanz gehen soll, sagt die Beschreibung, nicht die Vergangenheit.
pub fn assistant_hints(traits: &[Trait]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let Some(top) = traits.first().filter(|t| t.score >= 0.4) else { return out };
    let style = match top.id.as_str() {
        "baumeister" => Some("gemuetlich"),
        "kaempfer" if top.score >= 0.6 => Some("fordernd"),
        _ => None,
    };
    if let Some(s) = style {
        out.push(("spielstil".into(), s.into(), format!("du spielst meist als {}", top.label)));
    }
    if traits.iter().any(|t| t.id == "entdecker" && t.score >= 0.5) {
        out.push(("komfort".into(), "karte".into(), "du legst große Strecken zurück".into()));
    }
    out
}

fn totals(stored: &Stored) -> Totals {
    let mut t = Totals::default();
    for inst in crate::instance::list().unwrap_or_default() {
        for w in crate::worldstats::list(&inst.id).unwrap_or_default() {
            t.add(&Totals::from(&w));
        }
    }
    for i in stored.imported.values() {
        t.add(i);
    }
    t
}

fn hours(secs: u64) -> String {
    let h = secs as f64 / 3600.0;
    if h < 10.0 { format!("{} h", format!("{h:.1}").replace('.', ",")) } else { format!("{} h", de(h)) }
}

/// Liest Welten und Protokolle -- aufwendig, nicht im Hauptfaden aufrufen.
pub fn build() -> PlayerProfile {
    let enabled = crate::store::load_config().player_profile;
    let stored = if enabled { load_stored() } else { Stored::default() };
    let t = if enabled { totals(&stored) } else { Totals::default() };
    let o = if enabled { online(history::all()) } else { Online::default() };
    let live = if enabled { live_now() } else { None };

    let all_secs = t.play_seconds.max(o.server_seconds);
    let hours_f = all_secs as f32 / 3600.0;
    let enough = enabled && hours_f >= MIN_HOURS;
    let tr = if enough { traits(&t, &o) } else { Vec::new() };
    // Weltstatistik und Protokoll überlappen beim Import; der Anteil ist
    // deshalb nur grob, reicht aber für „spielt vor allem online".
    let sp_secs = t.play_seconds.saturating_sub(stored.imported.values().map(|i| i.play_seconds).sum());
    let share = o.server_seconds as f64 / (o.server_seconds + sp_secs).max(1) as f64;

    let mut facts = vec![Fact { label: "Gespielt".into(), value: hours(all_secs) }];
    if o.server_seconds > 0 {
        facts.push(Fact { label: "Auf Servern".into(), value: hours(o.server_seconds) });
    }
    if let Some((host, secs)) = o.servers.first() {
        facts.push(Fact { label: "Lieblingsserver".into(), value: format!("{host} ({})", hours(*secs)) });
    }
    if t.play_seconds > 0 {
        facts.push(Fact { label: "Strecke".into(), value: format!("{} km", de(t.distance_m as f64 / 1000.0)) });
        facts.push(Fact { label: "Abgebaut".into(), value: de(t.blocks_mined as f64) });
        facts.push(Fact { label: "Besiegt".into(), value: de(t.mob_kills as f64) });
    }
    if o.pvp_kills > 0 {
        facts.push(Fact { label: "Spieler besiegt".into(), value: de(o.pvp_kills as f64) });
    }
    let deaths = if t.play_seconds >= 3600 { t.deaths } else { o.deaths as u64 };
    facts.push(Fact { label: "Tode".into(), value: de(deaths as f64) });
    if o.advancements > 0 {
        facts.push(Fact { label: "Fortschritte".into(), value: de(o.advancements as f64) });
    }
    if stored.sessions > 0 {
        facts.push(Fact { label: "Live beobachtet".into(),
                          value: format!("{} Sitzungen, {}", stored.sessions, hours(stored.live_seconds)) });
    }

    // Lags: live gemessen ist genauer, sonst aus den Protokollen.
    let (lag, lag_h) = if stored.live_seconds >= 1800 {
        (stored.lag_events, stored.lag_events as f64 / (stored.live_seconds as f64 / 3600.0))
    } else {
        (o.lag, o.lag as f64 / (all_secs as f64 / 3600.0).max(0.5))
    };

    let mut recent = stored.recent_advancements.clone();
    for a in o.recent_advancements {
        if recent.len() < 8 && !recent.contains(&a) {
            recent.push(a);
        }
    }

    PlayerProfile {
        enabled,
        hours: hours_f,
        enough,
        headline: if enough { headline(&tr) } else { String::new() },
        suggestions: if enough { suggestions(&tr, lag, lag_h, share) } else { Vec::new() },
        traits: tr,
        facts,
        recent_advancements: recent,
        server_hours: o.server_seconds as f32 / 3600.0,
        import_hint: enabled && stored.imported.is_empty() && o.server_seconds >= 3600 && share >= 0.5,
        imported: stored.imported.keys().cloned().collect(),
        live,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_mehrspieler_reicht_fuer_ein_profil() {
        let o = Online { server_seconds: 20 * 3600, pvp_kills: 200, deaths: 30, advancements: 10, ..Default::default() };
        let tr = traits(&Totals::default(), &o);
        assert_eq!(tr[0].id, "pvp");
        assert!(tr.iter().all(|t| t.id != "entdecker"), "ohne Weltstatistik keine Strecke");
        assert_eq!(headline(&tr), "PvP-Spieler mit Hang zum Risiko");
        let s = suggestions(&tr, 0, 0.0, 1.0);
        assert_eq!(s[0].query.as_deref(), Some("minimap"));
        assert!(s.iter().any(|s| s.query.as_deref() == Some("armor hud")));
    }

    #[test]
    fn importbezeichnung_aus_dem_pfad() {
        let p = std::path::Path::new("/srv/nova/world/stats/abc.json");
        assert_eq!(import_label(p), "nova");
        assert_eq!(import_label(std::path::Path::new("/home/j/farmwelt/world/players/stats/a.json")), "farmwelt");
        assert_eq!(import_label(std::path::Path::new("/x/Farmwelt/stats/a.json")), "Farmwelt");
        assert_eq!(import_label(std::path::Path::new("/tmp/meine.json")), "meine");
    }

    #[test]
    fn typen_und_ueberschrift() {
        let t = Totals {
            play_seconds: 10 * 3600,
            distance_m: 90_000,
            mob_kills: 50,
            deaths: 3,
            blocks_mined: 4000,
            items_used: 4000 + 7000,
            items_crafted: 500,
        };
        let tr = traits(&t, &Online::default());
        assert_eq!(tr[0].id, "entdecker");
        assert_eq!(headline(&tr), "Entdecker mit Hang zum Bauen");
        let s = suggestions(&tr, 0, 0.0, 0.0);
        assert_eq!(s[0].query.as_deref(), Some("world map"));
        let h = assistant_hints(&tr);
        assert!(h.iter().any(|(q, o, _)| q == "komfort" && o == "karte"));
    }

    #[test]
    fn haeufige_lags_fuehren_zur_empfehlung() {
        let s = suggestions(&[], 12, 6.0, 0.0);
        assert_eq!(s[0].query.as_deref(), Some("lithium"));
    }

    #[test]
    fn zahlen_mit_tausenderpunkt() {
        assert_eq!(de(1234567.0), "1.234.567");
        assert_eq!(de(12.0), "12");
    }

    /// `BUILDMC_STATS=a.json:b.json cargo test --lib echtes_profil -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn echtes_profil() {
        let mut t = Totals::default();
        for p in std::env::var("BUILDMC_STATS").unwrap_or_default().split(':').filter(|p| !p.is_empty()) {
            let p = std::path::PathBuf::from(p);
            let w = crate::worldstats::read_file(&p, &import_label(&p)).expect("Statistik");
            eprintln!("{}: {} h", import_label(&p), w.play_seconds / 3600);
            t.add(&Totals::from(&w));
        }
        let o = online(history::all());
        let tr = traits(&t, &o);
        eprintln!("{}", headline(&tr));
        for x in &tr { eprintln!("{:>14} {:.2}  {}", x.label, x.score, x.detail); }
        for s in suggestions(&tr, o.lag, 0.0, 0.9) { eprintln!("-> {} [{:?}]", s.title, s.query); }
    }
}
