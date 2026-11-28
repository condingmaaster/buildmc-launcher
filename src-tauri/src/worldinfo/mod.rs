//! Welt-Steckbrief aus `level.dat` (gzip-NBT): Name, Spielmodus, Schwierigkeit,
//! Seed, Spielversion, zuletzt gespielt. Nur lesend.

use std::io::Read;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;
use crate::serverlist::{decode, field, Nbt};

const MAX_LEVEL_DAT: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct WorldInfo {
    pub level_name: String,
    /// "survival" | "creative" | "adventure" | "spectator" | "unknown"
    pub game_mode: String,
    /// "peaceful" | "easy" | "normal" | "hard" | "unknown"
    pub difficulty: String,
    pub hardcore: bool,
    pub cheats: bool,
    pub seed: Option<i64>,
    pub version: Option<String>,
    /// Unix-Sekunden, 0 wenn unbekannt.
    pub last_played: u64,
}

fn int(c: &[(String, Nbt)], k: &str) -> Option<i64> {
    match field(c, k)? {
        Nbt::Byte(v) => Some(*v as i64),
        Nbt::Short(v) => Some(*v as i64),
        Nbt::Int(v) => Some(*v as i64),
        Nbt::Long(v) => Some(*v),
        _ => None,
    }
}

fn compound<'a>(c: &'a [(String, Nbt)], k: &str) -> Option<&'a [(String, Nbt)]> {
    match field(c, k)? {
        Nbt::Compound(v) => Some(v),
        _ => None,
    }
}

/// Aus dem entpackten NBT-Wurzelinhalt den Steckbrief bauen.
pub fn parse(bytes: &[u8]) -> Result<WorldInfo> {
    let (_, root) = decode(bytes).map_err(|_| Error::other("Die level.dat ist beschaedigt"))?;
    let data = compound(&root, "Data").ok_or_else(|| Error::other("Die level.dat ist beschaedigt"))?;
    let level_name = match field(data, "LevelName") {
        Some(Nbt::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let game_mode = match int(data, "GameType") {
        Some(0) => "survival",
        Some(1) => "creative",
        Some(2) => "adventure",
        Some(3) => "spectator",
        _ => "unknown",
    };
    let difficulty = match int(data, "Difficulty") {
        Some(0) => "peaceful",
        Some(1) => "easy",
        Some(2) => "normal",
        Some(3) => "hard",
        _ => "unknown",
    };
    let seed = compound(data, "WorldGenSettings")
        .and_then(|w| int(w, "seed"))
        .or_else(|| int(data, "RandomSeed"));
    let version = compound(data, "Version").and_then(|v| match field(v, "Name") {
        Some(Nbt::Str(s)) => Some(s.clone()),
        _ => None,
    });
    let last_played = int(data, "LastPlayed").filter(|v| *v > 0).map(|v| (v / 1000) as u64).unwrap_or(0);
    Ok(WorldInfo {
        level_name,
        game_mode: game_mode.into(),
        difficulty: difficulty.into(),
        hardcore: int(data, "hardcore").unwrap_or(0) != 0,
        cheats: int(data, "allowCommands").unwrap_or(0) != 0,
        seed,
        version,
        last_played,
    })
}

pub fn info(instance_id: &str, folder: &str) -> Result<WorldInfo> {
    let dir = paths::safe_join(&paths::instance_game_dir(instance_id)?.join("saves"), folder)?;
    let file = dir.join("level.dat");
    let meta = std::fs::symlink_metadata(&file).map_err(|_| Error::not_found("Diese Welt hat keine level.dat"))?;
    if !meta.is_file() {
        return Err(Error::not_found("Diese Welt hat keine level.dat"));
    }
    let f = std::fs::File::open(&file)?;
    let mut raw = Vec::new();
    f.take(MAX_LEVEL_DAT).read_to_end(&mut raw)?;
    let mut plain = Vec::new();
    if raw.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(&raw[..])
            .take(MAX_LEVEL_DAT)
            .read_to_end(&mut plain)
            .map_err(|_| Error::other("Die level.dat ist beschaedigt"))?;
    } else {
        plain = raw;
    }
    parse(&plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(out: &mut Vec<u8>, t: &str) {
        out.extend((t.len() as u16).to_be_bytes());
        out.extend(t.as_bytes());
    }

    fn sample() -> Vec<u8> {
        let mut o = vec![10];
        s(&mut o, "");
        o.push(10); s(&mut o, "Data");
        o.push(8); s(&mut o, "LevelName"); s(&mut o, "Meine Welt");
        o.push(3); s(&mut o, "GameType"); o.extend(1i32.to_be_bytes());
        o.push(1); s(&mut o, "Difficulty"); o.push(3);
        o.push(1); s(&mut o, "hardcore"); o.push(1);
        o.push(4); s(&mut o, "LastPlayed"); o.extend(1_700_000_000_000i64.to_be_bytes());
        o.push(10); s(&mut o, "WorldGenSettings");
        o.push(4); s(&mut o, "seed"); o.extend((-42i64).to_be_bytes());
        o.push(0);
        o.push(10); s(&mut o, "Version");
        o.push(8); s(&mut o, "Name"); s(&mut o, "1.21.1");
        o.push(0);
        o.push(0);
        o.push(0);
        o
    }

    #[test]
    fn liest_steckbrief() {
        let i = parse(&sample()).unwrap();
        assert_eq!(i.level_name, "Meine Welt");
        assert_eq!(i.game_mode, "creative");
        assert_eq!(i.difficulty, "hard");
        assert!(i.hardcore && !i.cheats);
        assert_eq!(i.seed, Some(-42));
        assert_eq!(i.version.as_deref(), Some("1.21.1"));
        assert_eq!(i.last_played, 1_700_000_000);
    }

    #[test]
    fn kaputt_ist_fehler() {
        assert!(parse(&[10, 0]).is_err());
        assert!(parse(&[]).is_err());
    }
}
