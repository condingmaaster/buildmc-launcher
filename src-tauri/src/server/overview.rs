//! Alle Server, die man kennt -- gespeicherte und solche, auf denen man
//! schon spielt, ohne sie hier eingetragen zu haben.
//!
//! Quellen: die gespeicherte Liste des Launchers, die Serverlisten
//! (`servers.dat`) aller Instanzen und -- nur mit eingeschaltetem
//! Spielerprofil -- die Spielprotokolle (Spielzeit je Server und Instanz,
//! Mitspieler). Daraus kommt auch, mit welcher Instanz man einem Server am
//! besten beitritt.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::profile::history::{self, server_name};

#[derive(Debug, Clone, Serialize)]
pub struct KnownServer {
    /// Id in der gespeicherten Liste; None = Vorschlag.
    pub saved_id: Option<String>,
    pub name: String,
    pub address: String,
    pub favorite: bool,
    /// Instanz für den Beitritt und warum gerade diese.
    pub instance_id: Option<String>,
    pub instance_reason: String,
    /// Von Hand gewählt (sonst Vorschlag).
    pub instance_chosen: bool,
    /// Gespielte Zeit laut Protokollen (nur mit Spielerprofil).
    pub seconds: u64,
    pub joins: u32,
    /// Zuletzt dort gespielt (Unix-Sekunden, Protokolldatum).
    pub last_played: u64,
    /// Mitspieler, die dort oft dabei waren, häufigste zuerst.
    pub friends: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Overview {
    pub saved: Vec<KnownServer>,
    pub suggested: Vec<KnownServer>,
    /// Ob die Protokolle mitgelesen wurden (Spielerprofil an).
    pub learned: bool,
}

#[derive(Default)]
struct Played {
    seconds: u64,
    joins: u32,
    last: u64,
    per_instance: BTreeMap<String, u64>,
    hosts: BTreeMap<String, u32>,
    met: BTreeMap<String, u32>,
}

/// „Minecraft-Server" ist der Name, den das Spiel von selbst vergibt --
/// dann sagt die Adresse mehr.
fn telling_name(name: &str, group: &str) -> String {
    let squashed: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    if squashed.is_empty() || squashed == "minecraftserver" { group.to_string() } else { name.to_string() }
}

/// Ab so vielen gemeinsamen Beitritten gilt jemand als Mitspieler.
const FRIEND_MIN: u32 = 3;

fn hours(secs: u64) -> String {
    let h = secs as f64 / 3600.0;
    if h < 1.0 { format!("{} min", (secs / 60).max(1)) } else { format!("{} h", h.round() as u64) }
}

pub fn overview() -> Overview {
    let learned = crate::store::load_config().player_profile;
    let instances = crate::instance::list().unwrap_or_default();
    let inst_name = |id: &str| instances.iter().find(|i| i.id == id).map(|i| i.name.clone());

    // Serverlisten der Instanzen: Gruppe -> (Name, Adresse, Instanzen).
    let mut listed: BTreeMap<String, (String, String, Vec<String>)> = BTreeMap::new();
    for inst in &instances {
        for s in crate::serverlist::list(&inst.id).unwrap_or_default() {
            let e = listed.entry(server_name(&s.ip)).or_insert_with(|| (s.name.clone(), s.ip.clone(), Vec::new()));
            e.2.push(inst.id.clone());
        }
    }

    // Protokolle.
    let mut played: BTreeMap<String, Played> = BTreeMap::new();
    let mut me = BTreeSet::new();
    if learned {
        for d in history::all() {
            if let Some(u) = &d.facts.user {
                me.insert(u.clone());
            }
            for (group, t) in &d.facts.servers {
                let p = played.entry(group.clone()).or_default();
                p.seconds += t.seconds;
                p.joins += t.joins;
                p.last = p.last.max(d.modified);
                *p.per_instance.entry(d.instance.clone()).or_default() += t.seconds;
            }
            for (host, n) in &d.facts.hosts {
                *played.entry(server_name(host)).or_default().hosts.entry(host.clone()).or_default() += n;
            }
            for (group, names) in &d.facts.met {
                let p = played.entry(group.clone()).or_default();
                for (name, n) in names {
                    *p.met.entry(name.clone()).or_default() += n;
                }
            }
        }
    }

    let build = |group: &str, saved: Option<&super::SavedServer>| -> KnownServer {
        let p = played.get(group);
        let l = listed.get(group);
        let mut instance_id = None;
        let mut instance_reason = String::new();
        let mut instance_chosen = false;
        if let Some(id) = saved.and_then(|s| s.instance_id.clone()).filter(|id| inst_name(id).is_some()) {
            instance_id = Some(id);
            instance_reason = "von dir gewählt".into();
            instance_chosen = true;
        } else if let Some((id, secs)) = p.and_then(|p| p.per_instance.iter()
            .filter(|(id, _)| inst_name(id).is_some())
            .max_by_key(|(_, s)| **s))
        {
            instance_id = Some(id.clone());
            instance_reason = format!("damit hier {} gespielt", hours(*secs));
        } else if let Some(id) = l.and_then(|l| l.2.iter()
            .max_by_key(|id| instances.iter().find(|i| &i.id == *id).map(|i| i.last_played.clone())))
        {
            instance_id = Some(id.clone());
            instance_reason = format!("steht in der Serverliste von „{}“", inst_name(id).unwrap_or_default());
        }
        let mut friends: Vec<(&String, &u32)> = p.map(|p| p.met.iter()
            .filter(|(n, c)| **c >= FRIEND_MIN && !me.contains(*n)).collect()).unwrap_or_default();
        friends.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        // Adresse für Vorschläge: die am häufigsten benutzte, sonst die aus der Serverliste.
        let address = saved.map(|s| s.address.clone())
            .or_else(|| p.and_then(|p| p.hosts.iter().max_by_key(|(_, n)| **n).map(|(h, _)| h.clone())))
            .or_else(|| l.map(|l| l.1.clone()))
            .unwrap_or_else(|| group.to_string());
        KnownServer {
            saved_id: saved.map(|s| s.id.clone()),
            name: saved.map(|s| s.name.clone()).or_else(|| l.map(|l| telling_name(&l.0, group)))
                .unwrap_or_else(|| group.to_string()),
            address,
            favorite: saved.is_some_and(|s| s.favorite),
            instance_id,
            instance_reason,
            instance_chosen,
            seconds: p.map_or(0, |p| p.seconds),
            joins: p.map_or(0, |p| p.joins),
            last_played: p.map_or(0, |p| p.last),
            friends: friends.into_iter().take(8).map(|(n, _)| n.clone()).collect(),
        }
    };

    let saved_list = crate::store::load_servers();
    let saved_groups: BTreeSet<String> = saved_list.iter().map(|s| server_name(&s.address)).collect();
    let saved: Vec<KnownServer> = saved_list.iter().map(|s| build(&server_name(&s.address), Some(s))).collect();

    let mut groups: BTreeSet<String> = listed.keys().cloned().collect();
    groups.extend(played.iter().filter(|(_, p)| p.seconds >= 600).map(|(g, _)| g.clone()));
    let mut suggested: Vec<KnownServer> = groups.iter()
        .filter(|g| !saved_groups.contains(*g) && g.as_str() != "Lokales Netz")
        .map(|g| build(g, None))
        .collect();
    suggested.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    suggested.truncate(12);

    Overview { saved, suggested, learned }
}

/// Gegen die echten Daten dieses Rechners: `cargo test --lib echte_server -- --ignored --nocapture`
#[cfg(test)]
#[test]
fn standardname_wird_ersetzt() {
    assert_eq!(telling_name("Minecraft\u{2010}Server", "cousinsmp.de"), "cousinsmp.de");
    assert_eq!(telling_name("Nova", "cousinsmp.de"), "Nova");
}

#[cfg(test)]
#[test]
#[ignore]
fn echte_server() {
    let o = overview();
    for s in o.saved.iter().chain(o.suggested.iter()) {
        eprintln!("{:>5} h  {:<28} {:<30} {:?} ({})  Freunde: {:?}", s.seconds / 3600, s.name, s.address,
                  s.instance_id.as_deref().map(|i| &i[..8.min(i.len())]), s.instance_reason, s.friends);
    }
}
