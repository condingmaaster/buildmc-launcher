//! Welten einer Instanz: auflisten, einzeln sichern, duplizieren, loeschen.
//!
//! Ganze-Instanz-Sicherungen (`snapshot`) sind fuer "ich will nur diese
//! eine Welt retten" zu grob. Hier wird pro Welt gesichert; die Zips liegen
//! unter `snapshots/<instanz>/welten/`. Loeschen sichert vorher immer
//! automatisch -- eine versehentlich geloeschte Welt ist sonst unwiederbringlich.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    /// Ordnername in `saves/` (zugleich die ID).
    pub folder: String,
    pub size_bytes: u64,
    /// Letzte Aenderung (Unix-Sekunden), 0 wenn unbekannt.
    pub modified: u64,
    /// Hat eine `level.dat` -- sonst ist es vermutlich keine Welt.
    pub valid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldBackup {
    pub file: String,
    pub world: String,
    pub size_bytes: u64,
    pub created: u64,
}

fn saves_dir(instance_id: &str) -> Result<PathBuf> {
    Ok(paths::instance_game_dir(instance_id)?.join("saves"))
}

fn backups_dir(instance_id: &str) -> Result<PathBuf> {
    let d = paths::safe_join(&paths::snapshots()?, instance_id)?.join("welten");
    paths::ensure_dir(&d)?;
    Ok(d)
}

fn world_path(instance_id: &str, folder: &str) -> Result<PathBuf> {
    let p = paths::safe_join(&saves_dir(instance_id)?, folder)?;
    if !p.is_dir() {
        return Err(Error::not_found("Diese Welt gibt es nicht"));
    }
    Ok(p)
}

/// Das Welt-Symbol (`icon.png`, <= 256 KB, nur echte Datei) als `data:`-URL; `None` wenn es keins gibt.
pub fn icon(instance_id: &str, folder: &str) -> Result<Option<String>> {
    let p = world_path(instance_id, folder)?.join("icon.png");
    let Ok(meta) = std::fs::symlink_metadata(&p) else { return Ok(None) };
    if !meta.is_file() || meta.len() > 256 * 1024 {
        return Ok(None);
    }
    let data = std::fs::read(&p)?;
    if !data.starts_with(b"\x89PNG") {
        return Ok(None);
    }
    Ok(Some(format!("data:image/png;base64,{}", crate::screenshot::base64(&data))))
}

fn uniq() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static Z: AtomicU64 = AtomicU64::new(0);
    Z.fetch_add(1, Ordering::Relaxed)
}

fn dir_stats(dir: &Path) -> (u64, u64) {
    let mut size = 0u64;
    let mut newest = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            // Symlinks nicht verfolgen (Schleifen, Dateien ausserhalb).
            if e.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
                continue;
            }
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                size += meta.len();
                let m = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                newest = newest.max(m);
            }
        }
    }
    (size, newest)
}

pub fn list(instance_id: &str) -> Result<Vec<World>> {
    let saves = saves_dir(instance_id)?;
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(&saves) else { return Ok(out) };
    for e in rd.flatten() {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        // Zwischenordner einer Wiederherstellung (".restore-…") sind keine Welten.
        if e.file_name().to_string_lossy().starts_with(".restore-") {
            continue;
        }
        let path = e.path();
        let (size_bytes, modified) = dir_stats(&path);
        out.push(World {
            folder: e.file_name().to_string_lossy().into_owned(),
            size_bytes,
            modified,
            valid: path.join("level.dat").is_file(),
        });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.folder.cmp(&b.folder)));
    Ok(out)
}

fn add_dir(
    zip: &mut zip::ZipWriter<std::fs::File>,
    root: &Path,
    current: &Path,
    options: &zip::write::FileOptions<'_, ()>,
) -> Result<()> {
    for entry in std::fs::read_dir(current)? {
        let entry = entry?;
        if entry.file_type()?.is_symlink() {
            continue;
        }
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            add_dir(zip, root, &path, options)?;
        } else {
            zip.start_file(rel, *options)?;
            let mut src = std::fs::File::open(&path)?;
            std::io::copy(&mut src, zip)?;
        }
    }
    Ok(())
}

fn stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Setzt `part` unter dem Namen `target` in Kraft, ohne eine bestehende Datei zu ersetzen
/// (Hardlink schlaegt bei vorhandenem Ziel fehl); wo Hardlinks fehlen, bleibt es beim Umbenennen.
fn publish_new(part: &Path, target: &Path) -> Result<()> {
    match std::fs::hard_link(part, target) {
        Ok(()) => {
            let _ = std::fs::remove_file(part);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(part);
            Err(Error::other("Eine Datei mit diesem Namen entstand gerade eben – bitte nochmal versuchen"))
        }
        Err(_) => {
            // Dateisystem ohne Hardlinks (FAT/exFAT): rename ersetzt, daher vorher pruefen.
            if target.exists() {
                let _ = std::fs::remove_file(part);
                return Err(Error::other("Eine Datei mit diesem Namen entstand gerade eben – bitte nochmal versuchen"));
            }
            std::fs::rename(part, target)?;
            Ok(())
        }
    }
}

fn has_symlink(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    rd.flatten().any(|e| match e.file_type() {
        Ok(t) if t.is_symlink() => true,
        Ok(t) if t.is_dir() => has_symlink(&e.path()),
        _ => false,
    })
}

/// Sichert eine Welt als Zip (Ordner in `saves/<welt>/` bleibt als Wurzel erhalten,
/// so laesst sich das Archiv direkt nach `saves/` entpacken). Atomar: erst `.part`.
pub fn backup(instance_id: &str, folder: &str) -> Result<WorldBackup> {
    let src = world_path(instance_id, folder)?;
    let dir = backups_dir(instance_id)?;
    let mut n = 0u32;
    let (file, target) = loop {
        let name = format!("{folder}-{}{}.zip", stamp(), if n == 0 { String::new() } else { format!("-{n}") });
        let t = dir.join(&name);
        if !t.exists() {
            break (name, t);
        }
        n += 1;
    };
    let part = crate::store::tmp_name(&dir.join(&file));

    let result = (|| -> Result<()> {
        let f = std::fs::File::create(&part)?;
        let mut zip = zip::ZipWriter::new(f);
        let options: zip::write::FileOptions<'_, ()> =
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let root = src.parent().unwrap_or(&src).to_path_buf();
        add_dir(&mut zip, &root, &src, &options)?;
        zip.finish()?.flush()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    publish_new(&part, &target)?;
    Ok(WorldBackup {
        size_bytes: std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0),
        file,
        world: folder.to_string(),
        created: stamp(),
    })
}

/// Ergebnis von `backup_all`: gesicherte Welten und die, bei denen es nicht klappte.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupAll {
    pub done: Vec<WorldBackup>,
    pub failed: Vec<String>,
}

/// Sichert alle gueltigen Welten (mit level.dat) nacheinander. Ein Fehler bei einer
/// Welt stoppt die anderen nicht; er wird in `failed` gemeldet.
pub fn backup_all(instance_id: &str) -> Result<BackupAll> {
    let mut out = BackupAll { done: Vec::new(), failed: Vec::new() };
    for w in list(instance_id)?.into_iter().filter(|w| w.valid) {
        match backup(instance_id, &w.folder) {
            Ok(b) => out.done.push(b),
            Err(_) => out.failed.push(w.folder),
        }
    }
    Ok(out)
}

const AUTO_FILE: &str = "auto-welten.json";
const MAX_AUTO: usize = 20;

fn auto_list(dir: &Path) -> Vec<String> {
    std::fs::read(dir.join(AUTO_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
        .unwrap_or_default()
}

/// Sichert vor dem Spielstart die zuletzt geaenderte Welt und raeumt aeltere
/// automatische Sicherungen ab (handgemachte bleiben unangetastet: nur Dateien aus
/// `auto-welten.json` werden je Instanz auf `keep` gekuerzt). `None`, wenn es keine Welt gibt.
pub fn auto_backup(instance_id: &str, keep: u8) -> Result<Option<WorldBackup>> {
    let keep = (keep as usize).clamp(1, MAX_AUTO);
    let worlds = match list(instance_id) {
        Ok(w) => w,
        Err(_) => return Ok(None),
    };
    let Some(w) = worlds.into_iter().filter(|w| w.valid).max_by_key(|w| w.modified) else {
        return Ok(None);
    };
    let b = backup(instance_id, &w.folder)?;
    let dir = backups_dir(instance_id)?;
    let mut names = auto_list(&dir);
    names.push(b.file.clone());
    let mut blieben = Vec::new();
    while names.len() > keep {
        let old = names.remove(0);
        // Nur Namen aus unserer Liste und nur einfache Dateinamen loeschen.
        if !old.contains(['/', '\\']) && old.ends_with(".zip") {
            match std::fs::remove_file(dir.join(&old)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => blieben.push(old), // spaeter erneut
                _ => {}
            }
        }
    }
    blieben.append(&mut names);
    crate::store::write(&dir.join(AUTO_FILE), &blieben)?;
    Ok(Some(b))
}

pub fn list_backups(instance_id: &str) -> Result<Vec<WorldBackup>> {
    let dir = backups_dir(instance_id)?;
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".zip") else { continue };
        let meta = e.metadata()?;
        let created = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // "<welt>-<zeit>[-n]": Weltname ist alles vor dem letzten Zeitstempel.
        let world = stem
            .rsplit_once('-')
            .map(|(w, tail)| {
                if tail.len() < 6 && w.rsplit_once('-').is_some() { w.rsplit_once('-').unwrap().0 } else { w }
            })
            .unwrap_or(stem)
            .to_string();
        out.push(WorldBackup { file: name, world, size_bytes: meta.len(), created });
    }
    out.sort_by(|a, b| b.created.cmp(&a.created).then(a.file.cmp(&b.file)));
    Ok(out)
}

/// Stellt eine Weltsicherung wieder her. Eine vorhandene gleichnamige Welt
/// wird zuvor gesichert und dann ersetzt -- nichts geht verloren.
pub fn restore(instance_id: &str, file: &str) -> Result<()> {
    if !paths::is_bare_name(file) || !file.ends_with(".zip") {
        return Err(Error::other(format!("Ungültiger Name: {file}")));
    }
    let archive = backups_dir(instance_id)?.join(file);
    if !archive.is_file() {
        return Err(Error::not_found("Diese Sicherung gibt es nicht"));
    }
    let saves = saves_dir(instance_id)?;
    paths::ensure_dir(&saves)?;
    let staging = saves.join(format!(".restore-{}-{}", stamp(), uniq()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;

    let result = (|| -> Result<Vec<String>> {
        let mut za = zip::ZipArchive::new(std::fs::File::open(&archive)?)?;
        let mut tops = Vec::new();
        for i in 0..za.len() {
            let mut f = za.by_index(i)?;
            // enclosed_name lehnt "../" und absolute Pfade ab.
            let Some(rel) = f.enclosed_name() else {
                return Err(Error::other("Archiv enthält unzulässige Pfade"));
            };
            if let Some(std::path::Component::Normal(t)) = rel.components().next() {
                let t = t.to_string_lossy().into_owned();
                if !tops.contains(&t) {
                    tops.push(t);
                }
            }
            let out = staging.join(&rel);
            if f.is_dir() {
                std::fs::create_dir_all(&out)?;
            } else {
                paths::ensure_parent(&out)?;
                std::io::copy(&mut f, &mut std::fs::File::create(&out)?)?;
            }
        }
        Ok(tops)
    })();
    let tops = match result {
        Ok(t) => t,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    let swap = (|| -> Result<()> {
        for t in &tops {
            let dest = saves.join(t);
            if dest.exists() {
                backup(instance_id, t)?;
                std::fs::remove_dir_all(&dest)?;
            }
            std::fs::rename(staging.join(t), &dest)?;
        }
        Ok(())
    })();
    // Auch bei Fehler aufraeumen -- uebrige Welten bleiben sonst im Zwischenordner liegen.
    if swap.is_ok() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    swap
}

pub fn delete_backup(instance_id: &str, file: &str) -> Result<()> {
    if !paths::is_bare_name(file) || !file.ends_with(".zip") {
        return Err(Error::other(format!("Ungültiger Name: {file}")));
    }
    let p = backups_dir(instance_id)?.join(file);
    if p.is_file() {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

/// Kopiert eine Weltsicherung in einen frei gewaehlten Ordner (z. B. USB-Stick). Nie
/// ueberschreibend ("Name (2).zip"), atomar ueber eine eindeutige `.part`-Datei; gibt den
/// Zielpfad zurueck. Die Sicherung selbst bleibt unveraendert.
pub fn export_backup(instance_id: &str, file: &str, dest_dir: &str) -> Result<String> {
    if !paths::is_bare_name(file) || !file.ends_with(".zip") {
        return Err(Error::other(format!("Ungültiger Name: {file}")));
    }
    let src = backups_dir(instance_id)?.join(file);
    if !src.is_file() {
        return Err(Error::not_found("Diese Sicherung gibt es nicht"));
    }
    let dir = Path::new(dest_dir);
    if !dir.is_dir() {
        return Err(Error::other("Der Zielordner existiert nicht"));
    }
    let stem = file.trim_end_matches(".zip");
    let mut n = 1u32;
    let target = loop {
        let name = if n == 1 { file.to_string() } else { format!("{stem} ({n}).zip") };
        let t = dir.join(name);
        if !t.exists() && t.symlink_metadata().is_err() {
            break t;
        }
        n += 1;
    };
    let part = crate::store::tmp_name(&target);
    if let Err(e) = std::fs::copy(&src, &part) {
        let _ = std::fs::remove_file(&part);
        return Err(e.into());
    }
    if let Err(e) = publish_new(&part, &target) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    Ok(target.to_string_lossy().into_owned())
}

/// Prueft eine Weltsicherung: liest jede Datei vollstaendig (das Zip-Format prueft dabei die
/// CRC-Summen), verlangt eine `level.dat` und begrenzt die entpackte Menge. Veraendert nichts;
/// gibt die Anzahl der geprueften Dateien zurueck.
pub fn verify_backup(instance_id: &str, file: &str) -> Result<u32> {
    if !paths::is_bare_name(file) || !file.ends_with(".zip") {
        return Err(Error::other(format!("Ungültiger Name: {file}")));
    }
    let src = backups_dir(instance_id)?.join(file);
    if !src.is_file() {
        return Err(Error::not_found("Diese Sicherung gibt es nicht"));
    }
    let mut za = zip::ZipArchive::new(std::fs::File::open(&src)?)
        .map_err(|_| Error::other("Das Archiv ist beschädigt (Verzeichnis unlesbar)"))?;
    let mut files = 0u32;
    let mut level = false;
    let mut total: u64 = 0;
    for i in 0..za.len() {
        let mut f = za.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        let n = std::io::copy(&mut (&mut f).take(MAX_IMPORT.saturating_sub(total) + 1), &mut std::io::sink())
            .map_err(|_| Error::other(format!("Beschädigt: {name}")))?;
        total = total.saturating_add(n);
        if total > MAX_IMPORT {
            return Err(Error::other("Das Archiv ist zu groß (über 16 GB entpackt)"));
        }
        if name == "level.dat" || name.ends_with("/level.dat") {
            level = true;
        }
        files += 1;
    }
    if !level {
        return Err(Error::other("In der Sicherung fehlt die level.dat"));
    }
    Ok(files)
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        if e.file_type()?.is_symlink() {
            continue;
        }
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &dest)?;
        } else {
            std::fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}

/// Dupliziert eine Welt unter einem freien Namen ("Welt (Kopie)", "Welt (Kopie 2)").
pub fn duplicate(instance_id: &str, folder: &str) -> Result<String> {
    let src = world_path(instance_id, folder)?;
    let saves = saves_dir(instance_id)?;
    let mut name = format!("{folder} (Kopie)");
    let mut n = 2;
    while saves.join(&name).exists() {
        name = format!("{folder} (Kopie {n})");
        n += 1;
    }
    let dest = saves.join(&name);
    if let Err(e) = copy_dir(&src, &dest) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(e);
    }
    // uid.dat identifiziert die Welt fuer Server-Beitritt; Kopie bekommt eine eigene.
    let _ = std::fs::remove_file(dest.join("uid.dat"));
    Ok(name)
}

/// Benennt den Weltordner um. Der Name darf nichts Pfadartiges enthalten und nie eine
/// bestehende Welt ersetzen (auch nicht unter Gross-/Kleinschreibung).
pub fn rename(instance_id: &str, folder: &str, new_name: &str) -> Result<String> {
    let new_name = new_name.trim();
    let bad = new_name.is_empty()
        || new_name.chars().count() > 64
        || new_name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || new_name.ends_with('.')
        || new_name == "."
        || new_name == "..";
    if bad {
        return Err(Error::other("Dieser Weltname ist nicht erlaubt"));
    }
    let src = world_path(instance_id, folder)?;
    let saves = saves_dir(instance_id)?;
    let lower = new_name.to_lowercase();
    for e in std::fs::read_dir(&saves)?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n != folder && n.to_lowercase() == lower {
            return Err(Error::other("Eine Welt mit diesem Namen gibt es schon"));
        }
    }
    if new_name != folder {
        std::fs::rename(&src, saves.join(new_name))?;
    }
    Ok(new_name.to_string())
}

/// Loescht eine Welt -- nach einer automatischen Sicherung.
pub fn delete(instance_id: &str, folder: &str) -> Result<WorldBackup> {
    let src = world_path(instance_id, folder)?;
    if has_symlink(&src) {
        return Err(Error::other(
            "Die Welt enthält Verknüpfungen (Symlinks), die eine Sicherung nicht mitnimmt – zum Schutz wird nicht gelöscht",
        ));
    }
    let b = backup(instance_id, folder)?;
    std::fs::remove_dir_all(src)?;
    Ok(b)
}

const MAX_IMPORT: u64 = 16 * 1024 * 1024 * 1024;

/// Importiert eine Welt aus einem .zip (Sicherung oder Download). Erkannt wird die Welt
/// an der `level.dat` -- im Wurzelordner des Archivs oder in genau einem Unterordner.
/// Bestehende Welten werden nie angetastet ("Name (2)"); gibt den Zielnamen zurueck.
pub fn import_zip(instance_id: &str, source: &str) -> Result<String> {
    let src = Path::new(source);
    let meta = std::fs::symlink_metadata(src).map_err(|_| Error::not_found("Die Datei gibt es nicht"))?;
    if !meta.is_file() {
        return Err(Error::other("Das ist keine Datei"));
    }
    let mut za = zip::ZipArchive::new(std::fs::File::open(src)?)
        .map_err(|_| Error::other("Das ist kein gültiges Zip-Archiv"))?;
    // Wurzel der Welt suchen: Pfad bis zur kuerzesten level.dat.
    let mut root: Option<PathBuf> = None;
    let mut total: u64 = 0;
    for i in 0..za.len() {
        let f = za.by_index(i)?;
        total = total.saturating_add(f.size());
        let Some(rel) = f.enclosed_name() else {
            return Err(Error::other("Archiv enthält unzulässige Pfade"));
        };
        if !f.is_dir() && rel.file_name().is_some_and(|n| n == "level.dat") {
            let parent = rel.parent().map(|p| p.to_path_buf()).unwrap_or_default();
            if root.as_ref().is_none_or(|r| parent.components().count() < r.components().count()) {
                root = Some(parent);
            }
        }
    }
    if total > MAX_IMPORT {
        return Err(Error::other("Das Archiv ist zu groß (über 16 GB entpackt)"));
    }
    let Some(root) = root else {
        return Err(Error::other("Im Archiv liegt keine Welt (level.dat fehlt)"));
    };
    if root.components().count() > 1 {
        return Err(Error::other("Die Welt liegt zu tief im Archiv verschachtelt"));
    }
    let base = match root.components().next() {
        Some(std::path::Component::Normal(n)) => n.to_string_lossy().into_owned(),
        _ => src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Welt".into()),
    };
    let base: String = base.trim().trim_start_matches('.').to_string();
    if base.is_empty() || !paths::is_bare_name(&base) {
        return Err(Error::other("Der Weltname im Archiv ist ungültig"));
    }
    let saves = saves_dir(instance_id)?;
    paths::ensure_dir(&saves)?;
    let mut name = base.clone();
    let mut n = 2;
    while saves.join(&name).exists() {
        name = format!("{base} ({n})");
        n += 1;
    }
    let staging = saves.join(format!(".restore-import-{}-{}", stamp(), uniq()));
    let _ = std::fs::remove_dir_all(&staging);
    let extract = (|| -> Result<()> {
        std::fs::create_dir_all(&staging)?;
        let mut written: u64 = 0;
        for i in 0..za.len() {
            let mut f = za.by_index(i)?;
            let Some(rel) = f.enclosed_name() else { continue };
            let Ok(inner) = rel.strip_prefix(&root) else { continue };
            if inner.as_os_str().is_empty() {
                continue;
            }
            let out = staging.join(inner);
            if f.is_dir() {
                std::fs::create_dir_all(&out)?;
            } else {
                paths::ensure_parent(&out)?;
                // Tatsaechlich entpackte Bytes zaehlen -- die Groessenangabe im Archiv kann luegen.
                let mut reader = std::io::Read::take(&mut f, MAX_IMPORT - written + 1);
                written += std::io::copy(&mut reader, &mut std::fs::File::create(&out)?)?;
                if written > MAX_IMPORT {
                    return Err(Error::other("Das Archiv ist zu groß (über 16 GB entpackt)"));
                }
            }
        }
        // Jede importierte Welt bekommt ihre eigene uid.dat.
        let _ = std::fs::remove_file(staging.join("uid.dat"));
        std::fs::rename(&staging, saves.join(&name))?;
        Ok(())
    })();
    if let Err(e) = extract {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(marke: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static Z: AtomicU32 = AtomicU32::new(0);
        let id = format!("welt-{}-{marke}-{}", std::process::id(), Z.fetch_add(1, Ordering::Relaxed));
        let w = paths::instance_game_dir(&id).unwrap().join("saves").join("Welt");
        paths::ensure_dir(&w.join("region")).unwrap();
        std::fs::write(w.join("level.dat"), vec![1u8; 2048]).unwrap();
        std::fs::write(w.join("uid.dat"), b"x").unwrap();
        std::fs::write(w.join("region").join("r.0.0.mca"), vec![7u8; 4096]).unwrap();
        // Ordner ohne level.dat
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap().join("saves").join("Leer")).unwrap();
        id
    }

    fn weg(id: &str) {
        let _ = std::fs::remove_dir_all(paths::instance_dir(id).unwrap());
        let _ = std::fs::remove_dir_all(paths::snapshots().unwrap().join(id));
    }

    #[test]
    fn alle_sichern_nur_gueltige_welten() {
        let id = temp("all");
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap().join("saves").join("Zwei")).unwrap();
        std::fs::write(world_path(&id, "Zwei").unwrap().join("level.dat"), b"x").unwrap();
        let r = backup_all(&id).unwrap();
        let mut namen: Vec<_> = r.done.iter().map(|b| b.world.clone()).collect();
        namen.sort();
        assert_eq!(namen, vec!["Welt", "Zwei"]);
        assert!(r.failed.is_empty());
        assert_eq!(list_backups(&id).unwrap().len(), 2);
        weg(&id);
    }

    #[test]
    fn loeschen_verweigert_welt_mit_symlink_und_publish_ersetzt_nie() {
        let id = temp("sym");
        let d = tempdir_fuer(&id);
        let (a, b) = (d.join("a.part"), d.join("b.zip"));
        std::fs::write(&a, b"neu").unwrap();
        std::fs::write(&b, b"alt").unwrap();
        assert!(publish_new(&a, &b).is_err());
        assert_eq!(std::fs::read(&b).unwrap(), b"alt");
        #[cfg(unix)]
        {
            let w = world_path(&id, "Welt").unwrap();
            std::os::unix::fs::symlink(&d, w.join("link")).unwrap();
            assert!(delete(&id, "Welt").is_err());
            assert!(w.is_dir());
        }
        weg(&id);
    }

    fn tempdir_fuer(id: &str) -> PathBuf {
        let d = paths::instance_dir(id).unwrap().join("tmp-pub");
        paths::ensure_dir(&d).unwrap();
        d
    }

    #[test]
    fn umbenennen_prueft_namen() {
        let id = temp("ren");
        paths::ensure_dir(&paths::instance_game_dir(&id).unwrap().join("saves").join("Zwei")).unwrap();
        for bad in ["", "  ", "..", "a/b", "a\\b", "x.", "Zwei", "ZWEI"] {
            assert!(rename(&id, "Welt", bad).is_err(), "{bad:?}");
        }
        assert_eq!(rename(&id, "Welt", " Neu ").unwrap(), "Neu");
        assert!(world_path(&id, "Neu").unwrap().join("level.dat").is_file());
        assert!(world_path(&id, "Welt").is_err());
        assert_eq!(rename(&id, "Neu", "Neu").unwrap(), "Neu");
        weg(&id);
    }

    #[test]
    fn auto_sicherung_kuerzt_nur_eigene() {
        let id = temp("auto");
        let hand = backup(&id, "Welt").unwrap();
        for _ in 0..4 {
            assert!(auto_backup(&id, 2).unwrap().is_some());
        }
        let dir = backups_dir(&id).unwrap();
        assert_eq!(auto_list(&dir).len(), 2);
        let alle = list_backups(&id).unwrap();
        assert_eq!(alle.len(), 3, "handgemachte + 2 automatische");
        assert!(alle.iter().any(|b| b.file == hand.file));
        weg(&id);
        let leer = "welt-leer-auto-test";
        paths::ensure_dir(&paths::instance_game_dir(leer).unwrap()).unwrap();
        assert!(auto_backup(leer, 3).unwrap().is_none());
        weg(leer);
    }

    #[test]
    fn welt_symbol_nur_echtes_png() {
        let id = temp("icon");
        let w = paths::instance_game_dir(&id).unwrap().join("saves").join("Welt");
        assert_eq!(icon(&id, "Welt").unwrap(), None);
        std::fs::write(w.join("icon.png"), b"kein bild").unwrap();
        assert_eq!(icon(&id, "Welt").unwrap(), None);
        std::fs::write(w.join("icon.png"), b"\x89PNG\r\n\x1a\nxyz").unwrap();
        assert!(icon(&id, "Welt").unwrap().unwrap().starts_with("data:image/png;base64,"));
        assert!(icon(&id, "../x").is_err());
        weg(&id);
    }

    #[test]
    fn listet_welten_mit_groesse_und_gueltigkeit() {
        let id = temp("liste");
        let l = list(&id).unwrap();
        assert_eq!(l.len(), 2);
        let w = l.iter().find(|w| w.folder == "Welt").unwrap();
        assert!(w.valid);
        assert_eq!(w.size_bytes, 2048 + 1 + 4096);
        assert!(!l.iter().find(|w| w.folder == "Leer").unwrap().valid);
        weg(&id);
    }

    #[test]
    fn sichern_und_wiederherstellen() {
        let id = temp("restore");
        let b = backup(&id, "Welt").unwrap();
        assert!(b.size_bytes > 0);
        assert_eq!(list_backups(&id).unwrap().len(), 1);
        assert_eq!(list_backups(&id).unwrap()[0].world, "Welt");

        let welt = saves_dir(&id).unwrap().join("Welt");
        std::fs::write(welt.join("level.dat"), b"kaputt").unwrap();
        restore(&id, &b.file).unwrap();
        assert_eq!(std::fs::read(welt.join("level.dat")).unwrap().len(), 2048);
        // Die ueberschriebene Fassung wurde vorher gesichert.
        assert_eq!(list_backups(&id).unwrap().len(), 2);
        weg(&id);
    }

    #[test]
    fn duplizieren_vergibt_freie_namen_und_neue_uid() {
        let id = temp("dup");
        assert_eq!(duplicate(&id, "Welt").unwrap(), "Welt (Kopie)");
        assert_eq!(duplicate(&id, "Welt").unwrap(), "Welt (Kopie 2)");
        let k = saves_dir(&id).unwrap().join("Welt (Kopie)");
        assert!(k.join("level.dat").is_file());
        assert!(!k.join("uid.dat").exists());
        weg(&id);
    }

    #[test]
    fn loeschen_sichert_vorher() {
        let id = temp("del");
        let b = delete(&id, "Welt").unwrap();
        assert!(!saves_dir(&id).unwrap().join("Welt").exists());
        assert!(backups_dir(&id).unwrap().join(&b.file).is_file());
        restore(&id, &b.file).unwrap();
        assert!(saves_dir(&id).unwrap().join("Welt").join("level.dat").is_file());
        weg(&id);
    }

    #[test]
    fn unsichere_namen_werden_abgelehnt() {
        let id = temp("traversal");
        assert!(backup(&id, "../x").is_err());
        assert!(delete(&id, "..").is_err());
        assert!(restore(&id, "../a.zip").is_err());
        assert!(delete_backup(&id, "/etc/passwd").is_err());
        assert!(backup(&id, "Gibtsnicht").is_err());
        weg(&id);
    }

    #[test]
    fn restore_zwischenordner_ist_keine_welt() {
        let id = temp("zwischen");
        let saves = saves_dir(&id).unwrap();
        paths::ensure_dir(&saves.join(".restore-123").join("Rest")).unwrap();
        let namen: Vec<String> = list(&id).unwrap().into_iter().map(|w| w.folder).collect();
        assert!(namen.iter().all(|n| !n.starts_with(".restore-")), "{namen:?}");
    }

    #[test]
    fn import_aus_zip_nie_ueberschreibend() {
        let id = temp("import");
        let b = backup(&id, "Welt").unwrap();
        let zip = backups_dir(&id).unwrap().join(&b.file);
        let n1 = import_zip(&id, &zip.to_string_lossy()).unwrap();
        assert_eq!(n1, "Welt (2)");
        let n2 = import_zip(&id, &zip.to_string_lossy()).unwrap();
        assert_eq!(n2, "Welt (3)");
        let w = saves_dir(&id).unwrap().join("Welt (2)");
        assert!(w.join("level.dat").is_file() && w.join("region").join("r.0.0.mca").is_file());
        assert!(!w.join("uid.dat").exists());
        // Kein Archiv / keine Welt
        let kaputt = saves_dir(&id).unwrap().join("x.zip");
        std::fs::write(&kaputt, b"kein zip").unwrap();
        assert!(import_zip(&id, &kaputt.to_string_lossy()).is_err());
        assert!(import_zip(&id, "/gibt/es/nicht.zip").is_err());
        let namen: Vec<String> = list(&id).unwrap().into_iter().map(|w| w.folder).collect();
        assert!(namen.iter().all(|n| !n.starts_with(".restore-")), "{namen:?}");
        weg(&id);
    }

    #[test]
    fn export_kopiert_nie_ueberschreibend() {
        let id = temp("export");
        let b = backup(&id, "Welt").unwrap();
        let ziel = saves_dir(&id).unwrap().join("..").join("out");
        paths::ensure_dir(&ziel).unwrap();
        let z = ziel.to_string_lossy().to_string();
        let p1 = export_backup(&id, &b.file, &z).unwrap();
        let p2 = export_backup(&id, &b.file, &z).unwrap();
        assert_ne!(p1, p2);
        assert!(p2.ends_with(" (2).zip"), "{p2}");
        assert!(Path::new(&p1).is_file() && Path::new(&p2).is_file());
        assert!(backups_dir(&id).unwrap().join(&b.file).is_file());
        assert!(export_backup(&id, "../x.zip", &z).is_err());
        assert!(export_backup(&id, "gibtsnicht.zip", &z).is_err());
        assert!(export_backup(&id, &b.file, "/gibt/es/nicht").is_err());
        weg(&id);
    }

    #[test]
    fn sicherung_pruefen() {
        let id = temp("verify");
        let b = backup(&id, "Welt").unwrap();
        assert!(verify_backup(&id, &b.file).unwrap() >= 1);
        assert!(verify_backup(&id, "../x.zip").is_err());
        assert!(verify_backup(&id, "gibtsnicht.zip").is_err());
        // abgeschnittenes Archiv wird erkannt
        let p = backups_dir(&id).unwrap().join(&b.file);
        let mut bytes = std::fs::read(&p).unwrap();
        bytes.truncate(bytes.len() / 2);
        std::fs::write(&p, bytes).unwrap();
        assert!(verify_backup(&id, &b.file).is_err());
        weg(&id);
    }
}
