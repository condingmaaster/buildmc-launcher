//! Spielstatistiken je Welt (`saves/<Welt>/stats/*.json`), nur lesend.
//!
//! Ab Minecraft 1.13 liegt je Spieler eine JSON-Datei mit
//! `{"stats": {"minecraft:custom": {...}, "minecraft:mined": {...}, ...}}`.
//! Aeltere Formate werden ausgelassen (Welt erscheint dann ohne Werte).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::Result;
use crate::paths;

/// Mehr als das liest niemand sinnvoll; schuetzt vor riesigen/kaputten Dateien.
const MAX_STAT_FILE: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CountEntry {
    /// Technische Kennung ohne `minecraft:`-Vorsatz, z. B. `stone`.
    pub id: String,
    pub count: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorldStats {
    pub world: String,
    /// Anzahl der Spielerdateien, aus denen summiert wurde.
    pub players: u32,
    /// Spielzeit in Sekunden (Ticks / 20).
    pub play_seconds: u64,
    /// Gelaufene/gefahrene/geflogene Strecke in Metern (cm / 100).
    pub distance_m: u64,
    pub deaths: u64,
    pub mob_kills: u64,
    pub jumps: u64,
    pub blocks_mined: u64,
    pub items_crafted: u64,
    /// Benutzte Gegenstände (Blöcke setzen, Werkzeuge, Essen ...).
    #[serde(default)]
    pub items_used: u64,
    pub damage_dealt: u64,
    /// Haeufigste abgebaute Bloecke (bis 5).
    pub top_mined: Vec<CountEntry>,
    /// Haeufigste getoetete Kreaturen (bis 5).
    pub top_killed: Vec<CountEntry>,
}

fn group<'a>(stats: &'a Value, name: &str) -> Option<&'a serde_json::Map<String, Value>> {
    stats.get("stats")?.get(name)?.as_object()
}

fn num(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

fn strip(id: &str) -> String {
    id.strip_prefix("minecraft:").unwrap_or(id).to_string()
}

fn top(map: &std::collections::HashMap<String, u64>) -> Vec<CountEntry> {
    let mut v: Vec<CountEntry> = map.iter().map(|(k, c)| CountEntry { id: k.clone(), count: *c }).collect();
    v.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));
    v.truncate(5);
    v
}

/// Sammelt mehrere Spielerdateien zu einer Summe.
#[derive(Default)]
struct Acc {
    s: WorldStats,
    mined: std::collections::HashMap<String, u64>,
    killed: std::collections::HashMap<String, u64>,
    ticks: u64,
    cm: u64,
}

impl Acc {
    /// Eine Spielerdatei hinzunehmen; false, wenn sie keine Statistik ist.
    fn add(&mut self, path: &std::path::Path) -> bool {
        if std::fs::metadata(path).map(|m| m.len() > MAX_STAT_FILE).unwrap_or(true) {
            return false;
        }
        let Ok(text) = std::fs::read_to_string(path) else { return false };
        let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return false };
        if v.get("stats").is_none() {
            return false;
        }
        let s = &mut self.s;
        s.players += 1;
        if let Some(c) = group(&v, "minecraft:custom") {
            for (k, val) in c {
                let n = num(val);
                match k.as_str() {
                    // play_one_minute hiess bis 1.16 so, zaehlt aber Ticks.
                    "minecraft:play_time" | "minecraft:play_one_minute" => self.ticks = self.ticks.saturating_add(n),
                    "minecraft:deaths" => s.deaths = s.deaths.saturating_add(n),
                    "minecraft:mob_kills" => s.mob_kills = s.mob_kills.saturating_add(n),
                    "minecraft:jump" => s.jumps = s.jumps.saturating_add(n),
                    "minecraft:damage_dealt" => s.damage_dealt = s.damage_dealt.saturating_add(n / 10),
                    k if k.ends_with("_one_cm") => self.cm = self.cm.saturating_add(n),
                    _ => {}
                }
            }
        }
        if let Some(m) = group(&v, "minecraft:mined") {
            for (k, val) in m {
                let n = num(val);
                s.blocks_mined = s.blocks_mined.saturating_add(n);
                let e = self.mined.entry(strip(k)).or_default();
                *e = e.saturating_add(n);
            }
        }
        if let Some(m) = group(&v, "minecraft:crafted") {
            for val in m.values() {
                s.items_crafted = s.items_crafted.saturating_add(num(val));
            }
        }
        if let Some(m) = group(&v, "minecraft:used") {
            for val in m.values() {
                s.items_used = s.items_used.saturating_add(num(val));
            }
        }
        if let Some(m) = group(&v, "minecraft:killed") {
            for (k, val) in m {
                let e = self.killed.entry(strip(k)).or_default();
                *e = e.saturating_add(num(val));
            }
        }
        true
    }

    fn finish(mut self, world: &str) -> WorldStats {
        self.s.world = world.to_string();
        self.s.play_seconds = self.ticks / 20;
        self.s.distance_m = self.cm / 100;
        self.s.top_mined = top(&self.mined);
        self.s.top_killed = top(&self.killed);
        self.s
    }
}

/// Summiert die Statistik-Dateien einer Welt.
fn read_world(dir: &std::path::Path, world: &str) -> WorldStats {
    let mut acc = Acc::default();
    if let Ok(rd) = std::fs::read_dir(dir.join("stats")) {
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if !ft.is_file() || ft.is_symlink() || !name.to_ascii_lowercase().ends_with(".json") {
                continue;
            }
            acc.add(&e.path());
        }
    }
    acc.finish(world)
}

/// Eine einzelne Spielerdatei, etwa `world/stats/<uuid>.json` von einem
/// Server. None, wenn es keine Minecraft-Statistik ist.
pub fn read_file(path: &std::path::Path, label: &str) -> Option<WorldStats> {
    let mut acc = Acc::default();
    acc.add(path).then(|| acc.finish(label))
}

pub fn list(instance_id: &str) -> Result<Vec<WorldStats>> {
    let saves = paths::instance_game_dir(instance_id)?.join("saves");
    let Ok(worlds) = std::fs::read_dir(&saves) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for w in worlds.flatten() {
        let Ok(wt) = w.file_type() else { continue };
        let world = w.file_name().to_string_lossy().into_owned();
        // Symlinks nie folgen; Zwischenordner der Wiederherstellung auslassen.
        if !wt.is_dir() || wt.is_symlink() || world.starts_with('.') {
            continue;
        }
        out.push(read_world(&w.path(), &world));
    }
    out.sort_by_key(|w| std::cmp::Reverse(w.play_seconds));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("wstat-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap().join("saves")).unwrap();
        id
    }

    #[test]
    fn summiert_spieler_und_ignoriert_muell() {
        let id = temp("summe");
        let s = paths::instance_game_dir(&id).unwrap().join("saves");
        paths::ensure_dir(&s.join("W/stats")).unwrap();
        std::fs::write(
            s.join("W/stats/a.json"),
            r#"{"stats":{"minecraft:custom":{"minecraft:play_time":2400,"minecraft:deaths":2,"minecraft:walk_one_cm":10000,"minecraft:sprint_one_cm":5000,"minecraft:mob_kills":7,"minecraft:jump":30,"minecraft:damage_dealt":55},
              "minecraft:mined":{"minecraft:stone":100,"minecraft:dirt":40},"minecraft:crafted":{"minecraft:stick":8},"minecraft:killed":{"minecraft:zombie":5}},"DataVersion":3955}"#,
        ).unwrap();
        std::fs::write(
            s.join("W/stats/b.json"),
            "\u{feff}{\"stats\":{\"minecraft:custom\":{\"minecraft:play_one_minute\":1200,\"minecraft:deaths\":1},\"minecraft:mined\":{\"minecraft:stone\":20}}}",
        ).unwrap();
        std::fs::write(s.join("W/stats/kaputt.json"), b"{nicht json").unwrap();
        std::fs::write(s.join("W/stats/alt.json"), r#"{"stat.jump": 3}"#).unwrap();
        std::fs::write(s.join("W/stats/notiz.txt"), b"x").unwrap();
        paths::ensure_dir(&s.join(".restore-x/stats")).unwrap();
        std::fs::write(s.join(".restore-x/stats/a.json"), r#"{"stats":{}}"#).unwrap();
        paths::ensure_dir(&s.join("Leer")).unwrap();

        let l = list(&id).unwrap();
        assert_eq!(l.len(), 2);
        let w = l.iter().find(|w| w.world == "W").unwrap();
        assert_eq!(w.players, 2);
        assert_eq!(w.play_seconds, 180);
        assert_eq!(w.distance_m, 150);
        assert_eq!(w.deaths, 3);
        assert_eq!(w.mob_kills, 7);
        assert_eq!(w.jumps, 30);
        assert_eq!(w.damage_dealt, 5);
        assert_eq!(w.blocks_mined, 160);
        assert_eq!(w.items_crafted, 8);
        assert_eq!(w.top_mined[0], CountEntry { id: "stone".into(), count: 120 });
        assert_eq!(w.top_killed[0].id, "zombie");
        let leer = l.iter().find(|w| w.world == "Leer").unwrap();
        assert_eq!(leer.players, 0);
    }
}
