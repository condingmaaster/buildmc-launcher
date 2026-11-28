//! Discord-Anwesenheit: "Spielt Minecraft 1.21.4 · Fabric" samt Spielzeit.
//!
//! Ein eigener Faden schaut alle paar Sekunden nach, welches Spiel laeuft,
//! statt sich in Start und Ende einzuhaken -- so bleibt der Startweg frei
//! von Discord, und ein haengendes oder fehlendes Discord kann nie einen
//! Start verzoegern. Ohne laufendes Discord passiert schlicht nichts.
//!
//! Discord verlangt eine eigene Anwendungskennung. Sie kommt beim Bauen aus
//! `BUILDMC_DISCORD_APP_ID`; fehlt sie, gibt es die Funktion nicht und die
//! Einstellung wird gar nicht erst angezeigt, statt still nichts zu tun.

use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};

const APP_ID: Option<&str> = option_env!("BUILDMC_DISCORD_APP_ID");
const TAKT: std::time::Duration = std::time::Duration::from_secs(10);

pub fn available() -> bool {
    APP_ID.is_some_and(|id| !id.trim().is_empty())
}

/// Was Discord zeigen soll -- oder `None`, wenn nichts laeuft.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Presence {
    pub details: String,
    pub state: String,
    pub started: i64,
}

/// Bei mehreren laufenden Spielen zaehlt das zuletzt gestartete.
pub fn presence(running: &[(String, String, String, String)]) -> Option<Presence> {
    let (name, mc, loader, started) = running.iter().max_by(|a, b| a.3.cmp(&b.3))?;
    let started = chrono::DateTime::parse_from_rfc3339(started).ok()?.timestamp();
    let loader = match loader.as_str() {
        "" | "vanilla" => String::new(),
        "buildmc" => " · Fabric".into(),
        "neoforge" => " · NeoForge".into(),
        l => format!(" · {}{}", l[..1].to_uppercase(), &l[1..]),
    };
    let more = if running.len() > 1 { format!(" (+{})", running.len() - 1) } else { String::new() };
    Some(Presence {
        details: format!("Minecraft {mc}{loader}"),
        state: format!("{name}{more}"),
        started,
    })
}

fn current() -> Option<Presence> {
    let list: Vec<_> = crate::launch::process::running()
        .into_iter()
        .filter_map(|r| {
            let i = crate::instance::load(&r.instance_id).ok()?;
            Some((i.name, i.mc_version, i.loader, r.started_at))
        })
        .collect();
    presence(&list)
}

/// Startet den Faden. Mehrfaches Aufrufen schadet nicht.
pub fn start() {
    let Some(id) = APP_ID.filter(|_| available()) else { return };
    static GESTARTET: std::sync::Once = std::sync::Once::new();
    GESTARTET.call_once(|| {
        std::thread::spawn(move || {
            let mut client: Option<DiscordIpcClient> = None;
            let mut shown: Option<Presence> = None;
            loop {
                let want = if crate::store::load_config().discord_rpc { current() } else { None };
                if want != shown {
                    // Verbindung erst aufbauen, wenn es etwas zu zeigen gibt;
                    // geht sie verloren (Discord beendet), beim naechsten
                    // Takt neu versuchen.
                    if client.is_none() && want.is_some() {
                        let mut c = DiscordIpcClient::new(id);
                        if c.connect().is_ok() { client = Some(c); }
                    }
                    if let Some(c) = client.as_mut() {
                        let ok = match &want {
                            Some(p) => c.set_activity(
                                Activity::new()
                                    .details(p.details.as_str())
                                    .state(p.state.as_str())
                                    .timestamps(Timestamps::new().start(p.started))
                                    .assets(Assets::new().large_image("logo").large_text("BuildMC Launcher")),
                            ).is_ok(),
                            None => c.clear_activity().is_ok(),
                        };
                        if ok {
                            shown = want;
                        } else {
                            let _ = c.close();
                            client = None;
                        }
                    } else if want.is_none() {
                        shown = None;
                    }
                }
                std::thread::sleep(TAKT);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(name: &str, mc: &str, loader: &str, at: &str) -> (String, String, String, String) {
        (name.into(), mc.into(), loader.into(), at.into())
    }

    #[test]
    fn nichts_laeuft_nichts_zeigen() {
        assert_eq!(presence(&[]), None);
    }

    #[test]
    fn zeigt_version_loader_und_name() {
        let p = presence(&[r("Grade So", "1.21.4", "buildmc", "2026-11-29T10:00:00+00:00")]).unwrap();
        assert_eq!(p.details, "Minecraft 1.21.4 · Fabric");
        assert_eq!(p.state, "Grade So");
        assert_eq!(p.started, 1_795_946_400);
    }

    #[test]
    fn bei_mehreren_zaehlt_das_neueste() {
        let p = presence(&[
            r("Alt", "1.20.1", "forge", "2026-11-29T09:00:00+00:00"),
            r("Neu", "1.21.11", "vanilla", "2026-11-29T10:00:00+00:00"),
        ]).unwrap();
        assert_eq!(p.details, "Minecraft 1.21.11");
        assert_eq!(p.state, "Neu (+1)");
    }
}
