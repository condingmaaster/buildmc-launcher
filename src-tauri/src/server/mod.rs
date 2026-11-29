//! Gespeicherte Server.

pub mod lan;
pub mod overview;
pub mod ping;

use serde::{Deserialize, Serialize};

pub use lan::{discover, LanServer};
pub use ping::{ping, ServerStatus};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedServer {
    pub id: String,
    pub name: String,
    pub address: String,
    pub favorite: bool,
    /// Instanz, mit der beigetreten wird; None = Vorschlag des Launchers.
    pub instance_id: Option<String>,
}

impl Default for SavedServer {
    fn default() -> Self {
        Self { id: String::new(), name: String::new(), address: String::new(), favorite: false, instance_id: None }
    }
}

/// Zerlegt `host:port`. Ohne Port gilt Minecrafts Standard 25565.
pub fn split_address(address: &str) -> (String, u16) {
    match address.rsplit_once(':') {
        Some((host, port)) => match port.parse() {
            Ok(p) => (host.to_string(), p),
            // Kein Port, sondern Teil einer IPv6-Adresse o. ae.
            Err(_) => (address.to_string(), 25565),
        },
        None => (address.to_string(), 25565),
    }
}

/// Loest einen SRV-Eintrag auf, wie es Minecraft beim Beitreten tut.
///
/// Viele Server nennen nur ihre Domain (`cousinsmp.de`), waehrend die
/// Domain selbst auf die Webseite zeigt und der Spielserver hinter
/// `_minecraft._tcp.<domain>` steht. Ohne diesen Schritt galt so ein
/// Server als nicht erreichbar, obwohl man im Spiel problemlos draufkam.
/// Mit ausdruecklichem Port wird -- wie im Spiel -- nicht nachgesehen.
pub async fn resolve_srv(address: &str) -> String {
    let address = address.trim();
    if has_explicit_port(address) || address.parse::<std::net::IpAddr>().is_ok() {
        return address.to_string();
    }
    let Ok(resolver) = hickory_resolver::TokioAsyncResolver::tokio_from_system_conf() else {
        return address.to_string();
    };
    let lookup = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        resolver.srv_lookup(format!("_minecraft._tcp.{address}.")),
    )
    .await;
    match lookup {
        Ok(Ok(found)) => found
            .iter()
            .min_by_key(|r| (r.priority(), std::cmp::Reverse(r.weight())))
            .map(|r| format!("{}:{}", r.target().to_utf8().trim_end_matches('.'), r.port()))
            .unwrap_or_else(|| address.to_string()),
        _ => address.to_string(),
    }
}

fn has_explicit_port(address: &str) -> bool {
    matches!(address.rsplit_once(':'), Some((_, p)) if p.parse::<u16>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::{has_explicit_port, split_address};

    #[test]
    fn ausdruecklicher_port_wird_erkannt() {
        assert!(has_explicit_port("localhost:25566"));
        assert!(!has_explicit_port("cousinsmp.de"));
        assert!(!has_explicit_port("play.example.org:"));
    }

    #[test]
    fn adresse_wird_zerlegt() {
        assert_eq!(split_address("play.buildmc.io"), ("play.buildmc.io".into(), 25565));
        assert_eq!(split_address("localhost:25566"), ("localhost".into(), 25566));
        assert_eq!(split_address("192.168.1.42:25565"), ("192.168.1.42".into(), 25565));
    }
}

