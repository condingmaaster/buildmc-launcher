//! Mod-Liste als Text zum Teilen (Markdown): Name, Fassung, Quelle.

use super::InstalledMod;
use crate::error::Result;

/// Erzeugt die Liste; Portalprojekte werden verlinkt, abgeschaltete Mods
/// nur auf Wunsch aufgenommen.
pub fn render(title: &str, mc_version: &str, loader: &str, mods: &[InstalledMod], include_disabled: bool) -> String {
    let mut list: Vec<&InstalledMod> = mods.iter().filter(|m| include_disabled || m.enabled).collect();
    list.sort_by_key(|m| m.name.to_lowercase());
    let mut out = format!("# {}\n\nMinecraft {} · {} · {} Mods\n\n", clean(title), clean(mc_version), clean(loader), list.len());
    for m in list {
        let name = clean(&m.name);
        let mut line = match link(m) {
            Some(url) => format!("- [{name}]({url})"),
            None => format!("- {name}"),
        };
        if !m.version.is_empty() {
            line.push_str(&format!(" {}", clean(&m.version)));
        }
        if !m.enabled {
            line.push_str(" (abgeschaltet)");
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Zeilenumbrueche und Klammern raus, damit die Markdown-Zeile heil bleibt.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if matches!(c, '\n' | '\r' | '[' | ']') { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn link(m: &InstalledMod) -> Option<String> {
    let id = m.project_id.as_deref()?;
    // Nur unverfaengliche IDs in die Adresse setzen.
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    match m.provider.as_deref()? {
        "modrinth" => Some(format!("https://modrinth.com/project/{id}")),
        "curseforge" => Some(format!("https://www.curseforge.com/projects/{id}")),
        _ => None,
    }
}

pub fn export(instance_id: &str, include_disabled: bool) -> Result<String> {
    let cfg = crate::instance::load(instance_id)?;
    let mods = super::list(instance_id)?;
    Ok(render(&cfg.name, &cfg.mc_version, &cfg.loader, &mods, include_disabled))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(name: &str, ver: &str, enabled: bool, prov: Option<&str>, id: Option<&str>) -> InstalledMod {
        InstalledMod {
            filename: "x.jar".into(), name: name.into(), version: ver.into(), enabled,
            provider: prov.map(String::from), project_id: id.map(String::from),
            version_id: None, icon_url: None, update_available: None, depends_on: vec![], size_bytes: 1,
        }
    }

    #[test]
    fn renders_sorted_with_links() {
        let out = render("Meine Instanz", "1.21.4", "fabric", &[
            m("Sodium", "0.6", true, Some("modrinth"), Some("AANobbMI")),
            m("Iris", "1.8", true, None, None),
            m("Off", "1", false, None, None),
        ], false);
        assert!(out.contains("2 Mods"));
        assert!(out.find("Iris").unwrap() < out.find("Sodium").unwrap());
        assert!(out.contains("[Sodium](https://modrinth.com/project/AANobbMI) 0.6"));
        assert!(!out.contains("Off"));
    }

    #[test]
    fn disabled_included_on_request() {
        let out = render("x", "1", "fabric", &[m("Off", "", false, None, None)], true);
        assert!(out.contains("- Off (abgeschaltet)"));
    }

    #[test]
    fn hostile_names_and_ids_are_neutralised() {
        let out = render("t\n# boese", "1", "f", &[
            m("a](http://evil)\n- x", "1", true, Some("modrinth"), Some("a/../b")),
        ], false);
        assert!(!out.contains("](http://evil)"));
        assert!(!out.contains("modrinth.com"));
        assert_eq!(out.lines().filter(|l| l.starts_with("- ")).count(), 1);
    }
}
