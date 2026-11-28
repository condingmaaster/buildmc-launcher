//! Ressourcen- und Shaderpakete einer Instanz: auflisten, Aktiv-Status, loeschen.
//!
//! Minecraft haelt die aktiven Ressourcenpakete in `options.txt`
//! (`resourcePacks:["vanilla","file/Name.zip"]`), Iris die Shader in
//! `config/iris.properties` (`shaderPack=Name.zip`). Beides wird nur gelesen.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackFile {
    /// Datei- oder Ordnername (zugleich die ID).
    pub file: String,
    /// "resource" oder "shader".
    pub kind: String,
    pub size_bytes: u64,
    pub modified: u64,
    /// In den Spieleinstellungen aktiviert (soweit lesbar).
    pub active: bool,
}

fn folder(kind: &str) -> Result<&'static str> {
    match kind {
        "resource" => Ok("resourcepacks"),
        "shader" => Ok("shaderpacks"),
        _ => Err(Error::other("Unbekannte Paketart")),
    }
}

/// Namen der aktivierten Ressourcenpakete aus dem Inhalt der `options.txt`.
pub fn active_resource_packs(options: &str) -> Vec<String> {
    let Some(line) = options.lines().find_map(|l| l.strip_prefix("resourcePacks:")) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(line.trim())
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.strip_prefix("file/").unwrap_or(&p).to_string())
        .collect()
}

/// Name des aktiven Shaderpakets aus `iris.properties`.
pub fn active_shader(props: &str) -> Option<String> {
    props
        .lines()
        .find_map(|l| l.trim().strip_prefix("shaderPack="))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v != "(internal)" && v != "(off)")
}

fn size_of(p: &std::path::Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(p) else { return 0 };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            total += size_of(&e.path());
        }
    }
    total
}

pub fn list(instance_id: &str, kind: &str) -> Result<Vec<PackFile>> {
    let game = paths::instance_game_dir(instance_id)?;
    let dir = game.join(folder(kind)?);
    let active: Vec<String> = if kind == "resource" {
        active_resource_packs(&std::fs::read_to_string(game.join("options.txt")).unwrap_or_default())
    } else {
        active_shader(&std::fs::read_to_string(game.join("config").join("iris.properties")).unwrap_or_default())
            .into_iter()
            .collect()
    };
    let Ok(rd) = std::fs::read_dir(&dir) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let file = e.file_name().to_string_lossy().into_owned();
        // Ordner sind erlaubt (entpackte Pakete), Versteckdateien nicht.
        if file.starts_with('.') || (ft.is_file() && !file.to_ascii_lowercase().ends_with(".zip")) {
            continue;
        }
        let modified = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        out.push(PackFile {
            active: active.iter().any(|a| a == &file),
            size_bytes: size_of(&e.path()),
            kind: kind.to_string(),
            file,
            modified,
        });
    }
    out.sort_by_key(|p| p.file.to_ascii_lowercase());
    Ok(out)
}

pub fn delete(instance_id: &str, kind: &str, file: &str) -> Result<()> {
    let dir = paths::instance_game_dir(instance_id)?.join(folder(kind)?);
    let p = paths::safe_join(&dir, file)?;
    let meta = std::fs::symlink_metadata(&p).map_err(|_| Error::not_found("Dieses Paket gibt es nicht"))?;
    if meta.is_dir() {
        std::fs::remove_dir_all(&p)?;
    } else {
        std::fs::remove_file(&p)?;
    }
    // Die Liste der installierten Shader im Instanzprofil nachfuehren.
    if kind == "shader" {
        if let Ok(mut inst) = crate::instance::load(instance_id) {
            if inst.shader_packs.iter().any(|s| s == file) {
                inst.shader_packs.retain(|s| s != file);
                crate::instance::save(&inst)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("pack-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        let g = paths::instance_game_dir(&id).unwrap();
        paths::ensure_dir(&g.join("resourcepacks")).unwrap();
        paths::ensure_dir(&g.join("shaderpacks")).unwrap();
        id
    }

    #[test]
    fn aktive_pakete_werden_gelesen() {
        let o = "version:3\nresourcePacks:[\"vanilla\",\"file/Faithful.zip\"]\nlang:de_de\n";
        assert_eq!(active_resource_packs(o), ["vanilla", "Faithful.zip"]);
        assert!(active_resource_packs("lang:de").is_empty());
        assert!(active_resource_packs("resourcePacks:kaputt").is_empty());
        assert_eq!(active_shader("a=b\nshaderPack=BSL.zip\n").as_deref(), Some("BSL.zip"));
        assert_eq!(active_shader("shaderPack=(internal)"), None);
        assert_eq!(active_shader("x=1"), None);
    }

    #[test]
    fn liste_zeigt_zips_und_ordner_mit_aktivstatus() {
        let id = temp("liste");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("resourcepacks/Faithful.zip"), [1u8; 100]).unwrap();
        std::fs::write(g.join("resourcepacks/readme.txt"), b"x").unwrap();
        paths::ensure_dir(&g.join("resourcepacks/Entpackt")).unwrap();
        std::fs::write(g.join("resourcepacks/Entpackt/pack.mcmeta"), [1u8; 50]).unwrap();
        std::fs::write(g.join("options.txt"), "resourcePacks:[\"vanilla\",\"file/Faithful.zip\"]\n").unwrap();
        let l = list(&id, "resource").unwrap();
        assert_eq!(l.len(), 2);
        let f = l.iter().find(|p| p.file == "Faithful.zip").unwrap();
        assert!(f.active && f.size_bytes == 100);
        let e = l.iter().find(|p| p.file == "Entpackt").unwrap();
        assert!(!e.active && e.size_bytes == 50);
        assert!(list(&id, "unsinn").is_err());
    }

    #[test]
    fn loeschen_lehnt_pfadtricks_ab_und_entfernt_pakete() {
        let id = temp("loeschen");
        let g = paths::instance_game_dir(&id).unwrap();
        std::fs::write(g.join("shaderpacks/BSL.zip"), b"z").unwrap();
        std::fs::write(g.join("options.txt"), b"wichtig").unwrap();
        assert!(delete(&id, "shader", "../options.txt").is_err());
        assert!(g.join("options.txt").exists());
        delete(&id, "shader", "BSL.zip").unwrap();
        assert!(!g.join("shaderpacks/BSL.zip").exists());
        assert!(delete(&id, "shader", "BSL.zip").is_err());
    }
}
