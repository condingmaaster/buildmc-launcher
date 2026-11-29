//! Eigene Inhaltsanalyse von Mod-Dateien -- ohne Schlüssel, ohne Netz.
//!
//! VirusTotal und ClamAV sind optional; ohne sie prüfte der Launcher
//! bisher gar nichts. Diese Schicht läuft immer: sie öffnet die `.jar`,
//! liest die Klassen (auch eingebettete Jars unter `META-INF/jars`) und
//! sucht nach dem, was Minecraft-Schadsoftware bisher ausgemacht hat:
//!
//! * **bekannte Kennzeichen** konkreter Schädlinge (Fractureiser 2023:
//!   `dev/neko/nekoclient`, die Adressen seiner Server),
//! * **Zugangsdaten-Diebstahl**: Pfade zu Discord-Tokens, Browser-
//!   Passwörtern oder Launcher-Konten zusammen mit einem Versandweg
//!   (Discord-Webhook, Telegram-Bot, Netzverbindung),
//! * **Code-Nachlader**: eine Klasse, die Code aus dem Netz holt und ihn
//!   selbst lädt (`URLClassLoader`/`defineClass` + Netz) -- genau so
//!   arbeitete Fractureiser,
//! * **ausführbare Beigaben** (`.exe`, `.bat`, `.ps1`, `.vbs`) und
//!   Programmstarts.
//!
//! Gesucht wird in den Konstanten der Klassendateien (Namen und Texte
//! stehen dort als UTF-8). Das ist eine Heuristik, kein Virenscanner: ein
//! Treffer heißt „ansehen“, nicht „verseucht“ -- deshalb Stufen statt
//! Ja/Nein, und nur „Gefahr“ zählt beim Spielstart als Fund.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Hochzählen, wenn sich die Prüfregeln ändern -- dann wird jede Datei
/// beim nächsten Mal neu angesehen (ohne VirusTotal erneut zu fragen).
pub const ENGINE: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Info,
    Warn,
    Risk,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub level: Level,
    pub title: String,
    pub detail: String,
    /// Klasse oder Datei im Archiv, in der es auffiel.
    #[serde(default)]
    pub at: Option<String>,
}

/// Bekannte Kennzeichen echter Schädlinge.
const KNOWN: &[(&str, &str)] = &[
    ("dev/neko/nekoclient", "Fractureiser"),
    ("dev/neko/nekoinjector", "Fractureiser"),
    ("dev.neko.nekoclient", "Fractureiser"),
    ("skyrage.de", "Fractureiser"),
    ("85.217.144.130", "Fractureiser"),
    ("107.189.3.101", "Fractureiser"),
];

/// Wo Zugangsdaten liegen, die nichts in einer Mod zu suchen haben.
const SECRETS: &[(&str, &str)] = &[
    ("discord/Local Storage", "Discord-Anmeldung"),
    ("discordcanary/Local Storage", "Discord-Anmeldung"),
    ("discordptb/Local Storage", "Discord-Anmeldung"),
    ("Local Storage/leveldb", "Browser-/Discord-Speicher"),
    ("Login Data", "gespeicherte Browser-Passwörter"),
    ("User Data/Default", "Browser-Profil"),
    ("Mozilla/Firefox/Profiles", "Firefox-Profil"),
    ("launcher_accounts", "Minecraft-Launcher-Konten"),
    ("launcher_msa_credentials", "Minecraft-Launcher-Konten"),
    (".feather/accounts", "Feather-Konten"),
    ("lunarclient/settings/game/accounts", "Lunar-Konten"),
    ("Exodus/exodus.wallet", "Krypto-Wallet"),
    ("Electrum/wallets", "Krypto-Wallet"),
];

/// Versandwege für Beute. Pastebin gehört nicht dazu: Mods wie FancyMenu
/// laden darüber ganz offen Texte.
const EXFIL: &[&str] = &[
    "discord.com/api/webhooks", "discordapp.com/api/webhooks", "api.telegram.org/bot",
];

/// Tatsächlicher Netzverkehr. `java/net/URL` allein reicht nicht: als
/// Typ steht es in jedem Klassenpfad-Werkzeug (Fehlalarm bei ImmediatelyFast
/// und ViaFabricPlus über die Bibliothek `net.lenni0451.reflect`).
const NET: &[&str] = &[
    "openConnection", "java/net/Socket", "java/net/http/HttpClient", "okhttp3/", "org/apache/http/",
];

const LOADER: &[&str] = &["java/net/URLClassLoader", "defineClass"];

const EXEC_FILES: &[&str] = &[".exe", ".bat", ".cmd", ".ps1", ".vbs", ".scr", ".msi"];
const NATIVE_FILES: &[&str] = &[".dll", ".so", ".dylib", ".jnilib"];

/// Grenzen gegen präparierte Archive.
const MAX_ENTRY: u64 = 8 * 1024 * 1024;
const MAX_TOTAL: u64 = 192 * 1024 * 1024;
const MAX_DEPTH: u8 = 2;

/// Alle Suchbegriffe in einem Automaten: eine Klasse wird einmal gelesen,
/// statt einmal je Begriff (bei Hunderten Mods der Unterschied zwischen
/// Sekunden und Minuten).
fn needles() -> &'static (aho_corasick::AhoCorasick, Vec<&'static str>) {
    static AC: std::sync::OnceLock<(aho_corasick::AhoCorasick, Vec<&'static str>)> = std::sync::OnceLock::new();
    AC.get_or_init(|| {
        let mut all: Vec<&'static str> = Vec::new();
        all.extend(KNOWN.iter().map(|(n, _)| *n));
        all.extend(SECRETS.iter().map(|(n, _)| *n));
        all.extend(EXFIL);
        all.extend(NET);
        all.extend(LOADER);
        all.extend(["java/lang/ProcessBuilder", "java/lang/Process;", "java/lang/Runtime", "exec"]);
        (aho_corasick::AhoCorasick::new(&all).expect("feste Suchbegriffe"), all)
    })
}

/// Welche Begriffe in einer Klasse vorkommen.
struct Hits(std::collections::HashSet<&'static str>);

impl Hits {
    fn of(bytes: &[u8]) -> Hits {
        let (ac, all) = needles();
        Hits(ac.find_overlapping_iter(bytes).map(|m| all[m.pattern().as_usize()]).collect())
    }

    fn has(&self, needle: &str) -> bool {
        self.0.contains(needle)
    }

    fn any<'a>(&self, list: &[&'a str]) -> Option<&'a str> {
        list.iter().copied().find(|n| self.has(n))
    }
}

/// Klassenname ohne `.class`, für die Anzeige.
fn class_name(entry: &str) -> String {
    entry.trim_end_matches(".class").replace('/', ".")
}

#[derive(Default)]
struct Scan {
    findings: Vec<Finding>,
    budget: u64,
    /// Klassen/Archive, die wegen Größe, Tiefe oder Lesefehler nicht
    /// angesehen wurden -- dahinter könnte sich etwas verstecken.
    skipped: u32,
}

impl Scan {
    fn push(&mut self, f: Finding) {
        // Gleiches nur einmal je Titel melden -- sonst listet eine Mod mit
        // zwanzig Netzklassen zwanzig gleiche Zeilen.
        if !self.findings.iter().any(|x| x.title == f.title && x.level == f.level) {
            self.findings.push(f);
        }
    }

    fn class(&mut self, name: &str, bytes: &[u8]) {
        let hits = Hits::of(bytes);
        if hits.0.is_empty() {
            return;
        }
        for (needle, what) in KNOWN {
            if hits.has(needle) {
                self.push(Finding {
                    level: Level::Risk,
                    title: format!("Bekannte Schadsoftware ({what})"),
                    detail: format!("Enthält das Kennzeichen „{needle}“ eines bekannten Minecraft-Schädlings."),
                    at: Some(class_name(name)),
                });
            }
        }

        let net = hits.any(NET).is_some();
        let exfil = hits.any(EXFIL);
        let secrets: Vec<&str> = SECRETS.iter().filter(|(n, _)| hits.has(n)).map(|(_, w)| *w).collect();
        if !secrets.is_empty() && (exfil.is_some() || net) {
            let mut what = secrets.clone();
            what.dedup();
            self.push(Finding {
                level: Level::Risk,
                title: "Greift auf Zugangsdaten zu und sendet ins Netz".into(),
                detail: format!("Liest {} und hat einen Versandweg{}. Typisch für Konto-Diebe.",
                                what.join(", "),
                                exfil.map(|e| format!(" ({e})")).unwrap_or_default()),
                at: Some(class_name(name)),
            });
        } else if !secrets.is_empty() {
            self.push(Finding {
                level: Level::Warn,
                title: "Kennt Speicherorte von Zugangsdaten".into(),
                detail: format!("Erwähnt {} -- eine Mod braucht das normalerweise nicht.", secrets.join(", ")),
                at: Some(class_name(name)),
            });
        } else if let Some(e) = exfil {
            self.push(Finding {
                level: Level::Warn,
                title: "Sendet an einen Webhook oder Bot".into(),
                detail: format!("Enthält „{e}“. Manche Mods melden so Fehler, Diebe ihre Beute."),
                at: Some(class_name(name)),
            });
        }

        if net && hits.any(LOADER).is_some() && !name.starts_with("org/spongepowered/") {
            self.push(Finding {
                level: Level::Warn,
                title: "Lädt Code aus dem Netz nach".into(),
                detail: "Eine Klasse baut Netzverbindungen auf und lädt selbst Klassen. So arbeiten \
                         Nachlader wie Fractureiser -- aber auch manche Bibliotheken.".into(),
                at: Some(class_name(name)),
            });
        }

        if hits.has("java/lang/ProcessBuilder")
            || (hits.has("java/lang/Runtime") && hits.has("exec") && hits.has("java/lang/Process;")) {
            self.push(Finding {
                level: Level::Info,
                title: "Kann Programme starten".into(),
                detail: "Nutzt ProcessBuilder oder Runtime.exec -- oft nur, um einen Link im Browser \
                         zu öffnen.".into(),
                at: Some(class_name(name)),
            });
        }
    }

    fn archive<R: Read + std::io::Seek>(&mut self, reader: R, depth: u8) {
        let Ok(mut zip) = zip::ZipArchive::new(reader) else {
            if depth == 0 {
                self.push(Finding {
                    level: Level::Warn,
                    title: "Keine gültige Jar-Datei".into(),
                    detail: "Die Datei lässt sich nicht als Archiv öffnen.".into(),
                    at: None,
                });
            }
            return;
        };
        for i in 0..zip.len() {
            let Ok(mut entry) = zip.by_index(i) else { self.skipped += 1; continue };
            if !entry.is_file() {
                continue;
            }
            let name = entry.name().to_string();
            let lower = name.to_ascii_lowercase();
            if let Some(ext) = EXEC_FILES.iter().find(|e| lower.ends_with(**e)) {
                self.push(Finding {
                    level: Level::Warn,
                    title: "Enthält ein ausführbares Programm".into(),
                    detail: format!("Im Archiv liegt eine {ext}-Datei. Mods brauchen so etwas fast nie."),
                    at: Some(name.clone()),
                });
                continue;
            }
            if NATIVE_FILES.iter().any(|e| lower.ends_with(e)) {
                self.push(Finding {
                    level: Level::Info,
                    title: "Enthält native Programmteile".into(),
                    detail: "Bibliotheken für das Betriebssystem (.dll/.so) -- üblich etwa für \
                             Discord-Anbindung oder Grafik, aber nicht vom Java-Schutz erfasst.".into(),
                    at: Some(name.clone()),
                });
                continue;
            }
            let is_class = lower.ends_with(".class");
            let is_jar = lower.ends_with(".jar");
            if !is_class && !is_jar {
                continue;
            }
            let size = entry.size();
            if (is_jar && depth >= MAX_DEPTH) || size > MAX_ENTRY || self.budget + size > MAX_TOTAL {
                self.skipped += 1;
                continue;
            }
            let mut buf = Vec::with_capacity(size as usize);
            if (&mut entry).take(MAX_ENTRY).read_to_end(&mut buf).is_err() {
                self.skipped += 1;
                continue;
            }
            self.budget += buf.len() as u64;
            if is_class {
                self.class(&name, &buf);
            } else {
                self.archive(std::io::Cursor::new(buf), depth + 1);
            }
        }
    }
}

/// Untersucht eine Jar-Datei. Nie ein Fehler: was nicht lesbar ist, wird
/// übersprungen bzw. als eigener Hinweis gemeldet.
pub fn inspect(path: &Path) -> Vec<Finding> {
    let mut scan = Scan::default();
    match std::fs::File::open(path) {
        Ok(f) => scan.archive(std::io::BufReader::new(f), 0),
        Err(e) => scan.push(Finding {
            level: Level::Warn,
            title: "Datei nicht lesbar".into(),
            detail: e.to_string(),
            at: None,
        }),
    }
    if scan.skipped > 0 {
        scan.push(Finding {
            level: Level::Warn,
            title: "Nicht vollständig geprüft".into(),
            detail: format!(
                "{} Teil(e) waren zu groß, zu tief verschachtelt oder nicht lesbar und wurden nicht \
                 angesehen. Bei Mods von Modrinth unbedenklich, sonst lieber genauer hinsehen.",
                scan.skipped
            ),
            at: None,
        });
    }
    scan.findings.sort_by(|a, b| b.level.cmp(&a.level));
    scan.findings
}

pub fn inspect_bytes(bytes: Vec<u8>) -> Vec<Finding> {
    let mut scan = Scan::default();
    scan.archive(std::io::Cursor::new(bytes), 0);
    if scan.skipped > 0 {
        scan.push(Finding {
            level: Level::Warn,
            title: "Nicht vollständig geprüft".into(),
            detail: format!(
                "{} Teil(e) waren zu groß, zu tief verschachtelt oder nicht lesbar und wurden nicht \
                 angesehen. Bei Mods von Modrinth unbedenklich, sonst lieber genauer hinsehen.",
                scan.skipped
            ),
            at: None,
        });
    }
    scan.findings.sort_by(|a, b| b.level.cmp(&a.level));
    scan.findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut out);
            for (name, body) in files {
                z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(body).unwrap();
            }
            z.finish().unwrap();
        }
        out.into_inner()
    }

    #[test]
    fn harmlose_mod_ist_still() {
        let f = inspect_bytes(jar(&[("a/B.class", b"java/lang/String net/minecraft/Foo"),
                                     ("fabric.mod.json", b"{}")]));
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn fractureiser_wird_erkannt() {
        let f = inspect_bytes(jar(&[("x/Y.class", b"dev/neko/nekoclient/Client java/net/URLClassLoader")]));
        assert_eq!(f[0].level, Level::Risk);
        assert!(f[0].title.contains("Fractureiser"));
    }

    #[test]
    fn tokendieb_ist_gefahr_bloesser_webhook_nur_warnung() {
        let dieb = inspect_bytes(jar(&[("s/T.class",
            b"discord/Local Storage/leveldb https://discord.com/api/webhooks/1/x openConnection")]));
        assert_eq!(dieb[0].level, Level::Risk);
        let melder = inspect_bytes(jar(&[("c/R.class", b"https://discord.com/api/webhooks/1/x")]));
        assert_eq!(melder[0].level, Level::Warn);
    }

    #[test]
    fn eingebettete_jar_wird_mitgeprueft() {
        let innen = jar(&[("e/V.class", b"skyrage.de")]);
        let f = inspect_bytes(jar(&[("META-INF/jars/lib.jar", &innen)]));
        assert!(f.iter().any(|x| x.level == Level::Risk));
    }

    #[test]
    fn exe_und_native_stufen() {
        let f = inspect_bytes(jar(&[("bin/run.exe", b"MZ"), ("natives/x.dll", b"MZ")]));
        assert_eq!(f[0].level, Level::Warn);
        assert!(f.iter().any(|x| x.level == Level::Info));
    }

    #[test]
    fn kaputtes_archiv_ist_warnung() {
        let f = inspect_bytes(b"kein zip".to_vec());
        assert_eq!(f[0].level, Level::Warn);
    }
}

/// Gegen alle Mods dieses Rechners: `cargo test --lib echte_mods_inhalt -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore]
fn echte_mods_inhalt() {
    let root = crate::paths::root().unwrap().join("instances");
    let mut seen = std::collections::HashSet::new();
    let (mut n, mut hits) = (0, 0);
    for inst in std::fs::read_dir(root).unwrap().flatten() {
        let Ok(read) = std::fs::read_dir(inst.path().join("mods")) else { continue };
        for e in read.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".jar") || !seen.insert(name.clone()) { continue }
            n += 1;
            let f = inspect(&e.path());
            if f.iter().any(|x| x.level >= Level::Warn) {
                hits += 1;
                for x in f.iter().filter(|x| x.level >= Level::Warn) {
                    eprintln!("{:?} {name}: {} [{}]", x.level, x.title, x.at.as_deref().unwrap_or(""));
                }
            }
        }
    }
    eprintln!("{hits} von {n} Mods mit Warnung oder Gefahr");
}
