//! Was der Entdecken-Reiter ueber die reine Suche hinaus kann.
//!
//! - **Projektseite**: Beschreibung, Bilder und Links eines Projekts. Die
//!   Beschreibung kommt als Markdown (Modrinth) oder HTML (CurseForge) und
//!   wird hier in schlichte Bloecke zerlegt. Fremdes HTML landet so nie
//!   ungefiltert im Fenster, das Zugriff auf die Befehle des Launchers hat.
//! - **Upgrade-Radar**: welche Mods einer Instanz es schon fuer eine neuere
//!   Minecraft-Version gibt -- mit zwei Anfragen fuer die ganze Instanz.
//! - **Versions-Wecker**: vorgemerkte Mods, die es fuer eine Version noch
//!   nicht gibt; der Launcher meldet, sobald eine Fassung erscheint.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::{http, paths};

const MODRINTH: &str = "https://api.modrinth.com/v2";
const CURSEFORGE: &str = "https://api.curseforge.com/v1";

/* ---- Projektseite ------------------------------------------------------ */

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    Heading { text: String },
    Text { text: String },
    Item { text: String },
    Image { url: String, alt: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct GalleryImage {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectPage {
    pub blocks: Vec<Block>,
    pub gallery: Vec<GalleryImage>,
    pub links: Vec<ProjectLink>,
}

/// Mehr zeigt das Detailblatt nicht; lange Seiten (Changelogs im Text)
/// wuerden es sonst unbedienbar machen.
const MAX_BLOCKS: usize = 160;

pub async fn page(provider: &str, project_id: &str) -> Result<ProjectPage> {
    if project_id.is_empty() || !project_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(Error::other("Ungültige Projektkennung"));
    }
    match provider {
        "curseforge" => curseforge_page(project_id).await,
        _ => modrinth_page(project_id).await,
    }
}

async fn modrinth_page(id: &str) -> Result<ProjectPage> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        body: String,
        #[serde(default)]
        gallery: Vec<RawImage>,
        source_url: Option<String>,
        issues_url: Option<String>,
        wiki_url: Option<String>,
        discord_url: Option<String>,
        slug: String,
        project_type: String,
    }
    #[derive(Deserialize)]
    struct RawImage {
        url: String,
        #[serde(default)]
        featured: bool,
        title: Option<String>,
        #[serde(default)]
        ordering: i64,
    }

    let mut raw: Raw = http::get_json(&format!("{MODRINTH}/project/{id}")).await?;
    raw.gallery.sort_by_key(|g| (!g.featured, g.ordering));

    let mut links = vec![ProjectLink {
        label: "Auf Modrinth".into(),
        url: format!("https://modrinth.com/{}/{}", raw.project_type, raw.slug),
    }];
    for (label, url) in [
        ("Quellcode", raw.source_url),
        ("Fehler melden", raw.issues_url),
        ("Wiki", raw.wiki_url),
        ("Discord", raw.discord_url),
    ] {
        if let Some(url) = url.filter(|u| is_https(u)) {
            links.push(ProjectLink { label: label.into(), url });
        }
    }

    Ok(ProjectPage {
        blocks: blocks_from_markdown(&raw.body),
        gallery: raw
            .gallery
            .into_iter()
            .filter(|g| is_https(&g.url))
            .map(|g| GalleryImage { url: g.url, title: g.title.unwrap_or_default() })
            .collect(),
        links,
    })
}

async fn curseforge_page(id: &str) -> Result<ProjectPage> {
    #[derive(Deserialize)]
    struct Wrap<T> {
        data: T,
    }
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        screenshots: Vec<RawShot>,
        links: Option<RawLinks>,
    }
    #[derive(Deserialize)]
    struct RawShot {
        url: String,
        #[serde(default)]
        title: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawLinks {
        website_url: Option<String>,
        wiki_url: Option<String>,
        issues_url: Option<String>,
        source_url: Option<String>,
    }

    let key = crate::ai::keys::curseforge_api_key()
        .ok_or_else(|| Error::not_found("Kein CurseForge-Schlüssel hinterlegt"))?;
    let header = "x-api-key";
    let raw: Wrap<Raw> =
        http::get_json_with_key(&format!("{CURSEFORGE}/mods/{id}"), header, &key).await?;
    let html: Wrap<String> =
        http::get_json_with_key(&format!("{CURSEFORGE}/mods/{id}/description"), header, &key)
            .await
            .unwrap_or(Wrap { data: String::new() });

    let mut links = Vec::new();
    if let Some(l) = raw.data.links {
        for (label, url) in [
            ("Auf CurseForge", l.website_url),
            ("Quellcode", l.source_url),
            ("Fehler melden", l.issues_url),
            ("Wiki", l.wiki_url),
        ] {
            if let Some(url) = url.filter(|u| is_https(u)) {
                links.push(ProjectLink { label: label.into(), url });
            }
        }
    }

    Ok(ProjectPage {
        blocks: blocks_from_markdown(&html.data),
        gallery: raw
            .data
            .screenshots
            .into_iter()
            .filter(|s| is_https(&s.url))
            .map(|s| GalleryImage { url: s.url, title: s.title })
            .collect(),
        links,
    })
}

fn is_https(url: &str) -> bool {
    url.starts_with("https://") && !url.contains(char::is_whitespace)
}

/// Abzeichen ("Downloads 2M", "Discord online") sind Bilder ohne Inhalt.
fn is_badge(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    ["shields.io", "badge", "cf.way2muchnoise", "modrinth.com/api", "bstats.org", "img.buymeacoffee", "ko-fi.com"]
        .iter()
        .any(|b| u.contains(b))
}

/// Werbe- und Hinweisbanner ("Buy me a coffee", "Available on Fabric")
/// liegen oft als normale Bilder vor; erkennbar sind sie am Alternativtext.
fn is_banner_alt(alt: &str) -> bool {
    let a = alt.to_ascii_lowercase();
    ["coffee", "ko-fi", "kofi", "patreon", "donate", "discord", "available on", "support me", "sponsor"]
        .iter()
        .any(|b| a.contains(b))
}

/// Zerlegt Markdown -- samt eingestreutem HTML, wie es auf Modrinth
/// ueblich ist -- in Bloecke. Alles, was nicht Ueberschrift, Absatz,
/// Aufzaehlung oder Bild ist, wird zu reinem Text oder faellt weg.
pub fn blocks_from_markdown(source: &str) -> Vec<Block> {
    let text = html_to_markdown(source);
    let mut out = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut in_code = false;

    let flush = |para: &mut Vec<String>, out: &mut Vec<Block>| {
        let joined = para.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
        if !joined.is_empty() {
            out.push(Block::Text { text: joined });
        }
        para.clear();
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if line.is_empty() || line.starts_with('|') || line.chars().all(|c| matches!(c, '-' | '*' | '_' | '=')) {
            flush(&mut para, &mut out);
            continue;
        }

        // Bilder zuerst herausloesen; der Rest der Zeile bleibt Text.
        let (rest, images) = take_images(line);
        if !images.is_empty() {
            flush(&mut para, &mut out);
            out.extend(images);
        }
        let line = rest.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(h) = line.strip_prefix('#') {
            flush(&mut para, &mut out);
            let t = inline(h.trim_start_matches('#'));
            if !t.is_empty() {
                out.push(Block::Heading { text: t });
            }
        } else if let Some(item) = list_item(line) {
            flush(&mut para, &mut out);
            let t = inline(item);
            if !t.is_empty() {
                out.push(Block::Item { text: t });
            }
        } else {
            let t = inline(line.trim_start_matches('>'));
            if !t.is_empty() {
                para.push(t);
            }
        }
        if out.len() >= MAX_BLOCKS {
            break;
        }
    }
    flush(&mut para, &mut out);
    out.truncate(MAX_BLOCKS);
    out
}

fn list_item(line: &str) -> Option<&str> {
    for p in ["- ", "* ", "+ "] {
        if let Some(r) = line.strip_prefix(p) {
            return Some(r);
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        let rest = &line[digits..];
        if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(r);
        }
    }
    None
}

/// Holt `![alt](url)` aus einer Zeile. Auch verlinkte Bilder
/// `[![alt](bild)](ziel)` -- das Ziel faellt weg.
fn take_images(line: &str) -> (String, Vec<Block>) {
    let mut rest = String::new();
    let mut images = Vec::new();
    let mut s = line;
    while let Some(start) = s.find("![") {
        rest.push_str(&s[..start]);
        let after = &s[start + 2..];
        let Some(close) = after.find("](") else {
            rest.push_str(&s[start..]);
            s = "";
            break;
        };
        let alt = &after[..close];
        let tail = &after[close + 2..];
        let Some(end) = tail.find(')') else {
            rest.push_str(&s[start..]);
            s = "";
            break;
        };
        let url = tail[..end].split_whitespace().next().unwrap_or("");
        if is_https(url) && !is_badge(url) && !is_banner_alt(alt) {
            images.push(Block::Image { url: url.to_string(), alt: alt.to_string() });
        }
        s = &tail[end + 1..];
    }
    rest.push_str(s);
    // Reste verlinkter Bilder: "[](ziel)" bzw. ein einzelnes "[".
    let rest = strip_empty_links(&rest);
    (rest, images)
}

fn strip_empty_links(s: &str) -> String {
    let mut out = s.to_string();
    while let Some(i) = out.find("[](") {
        match out[i..].find(')') {
            Some(j) => out.replace_range(i..i + j + 1, ""),
            None => break,
        }
    }
    out.replace("[]", "")
}

/// Inline-Markdown zu reinem Text: Links behalten ihren Text, Betonungen
/// und Code-Haekchen fallen weg.
fn inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match (after.find("]("), after.find(']')) {
            (Some(mid), Some(first)) if mid == first => {
                let label = &after[..mid];
                let tail = &after[mid + 2..];
                match tail.find(')') {
                    Some(end) => {
                        out.push_str(label);
                        rest = &tail[end + 1..];
                    }
                    None => {
                        out.push_str(&rest[open..]);
                        rest = "";
                    }
                }
            }
            _ => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    let out = out.replace("**", "").replace("__", "").replace('`', "").replace("~~", "");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Wandelt die gaengigen HTML-Bausteine in Markdown und entfernt den Rest.
fn html_to_markdown(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let Some(gt) = rest[lt..].find('>') else {
            out.push_str(&rest[lt..]);
            rest = "";
            break;
        };
        let tag = &rest[lt + 1..lt + gt];
        rest = &rest[lt + gt + 1..];

        let lower = tag.to_ascii_lowercase();
        let name: String = lower
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        let closing = lower.starts_with('/');

        // Inhalt von script/style komplett verwerfen.
        if !closing && (name == "script" || name == "style") {
            let end = format!("</{name}");
            match rest.to_ascii_lowercase().find(&end) {
                Some(i) => {
                    rest = &rest[i..];
                    if let Some(g) = rest.find('>') {
                        rest = &rest[g + 1..];
                    }
                }
                None => rest = "",
            }
            continue;
        }

        match (name.as_str(), closing) {
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => out.push_str("\n\n## "),
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => out.push_str("\n\n"),
            ("li", false) => out.push_str("\n- "),
            ("br", _) => out.push('\n'),
            ("p" | "div" | "ul" | "ol" | "center" | "table" | "tr" | "blockquote", _) => out.push_str("\n\n"),
            ("img", false) => {
                if let Some(src) = attribute(tag, "src") {
                    let alt = attribute(tag, "alt").unwrap_or_default();
                    out.push_str(&format!("\n![{alt}]({src})\n"));
                }
            }
            _ => {}
        }
    }
    out.push_str(rest);
    decode_entities(&out)
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let after = lower[at + name.len()..].trim_start();
        if before_ok && after.starts_with('=') {
            let value_start = tag.len() - after.len() + 1;
            let v = tag[value_start..].trim_start();
            let (quote, body) = match v.chars().next() {
                Some(q @ ('"' | '\'')) => (Some(q), &v[1..]),
                _ => (None, v),
            };
            let end = match quote {
                Some(q) => body.find(q),
                None => body.find(char::is_whitespace),
            }
            .unwrap_or(body.len());
            return Some(decode_entities(&body[..end]));
        }
        from = at + name.len();
    }
    None
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
}

/* ---- Vorschlaege ------------------------------------------------------ */

/// Vollstaendige Treffer fuer bekannte Modrinth-Kennungen -- fuer die
/// Vorschlaege "Passt zu deinen Mods". Welche Mods vorgeschlagen werden,
/// entscheidet die Oberflaeche; hier wird nur nachgeschlagen.
pub async fn projects(ids: &[String]) -> Result<Vec<crate::modrinth::SearchResult>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    #[derive(Deserialize)]
    struct Raw {
        id: String,
        slug: String,
        title: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        downloads: u64,
        #[serde(default)]
        followers: u64,
        icon_url: Option<String>,
        #[serde(default)]
        categories: Vec<String>,
        project_type: String,
        #[serde(default)]
        loaders: Vec<String>,
        #[serde(default)]
        game_versions: Vec<String>,
        #[serde(default)]
        updated: String,
        license: Option<License>,
        #[serde(default)]
        client_side: String,
        #[serde(default)]
        server_side: String,
    }
    #[derive(Deserialize)]
    struct License {
        id: String,
    }
    let safe: Vec<&String> = ids
        .iter()
        .filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .collect();
    let list = serde_json::to_string(&safe)?;
    let url = format!("{MODRINTH}/projects?ids={}", urlencoding(&list));
    let raw: Vec<Raw> = http::get_json(&url).await?;
    Ok(raw
        .into_iter()
        .map(|p| crate::modrinth::SearchResult {
            provider: "modrinth".into(),
            project_id: p.id,
            slug: p.slug,
            title: p.title,
            description: p.description,
            author: String::new(),
            downloads: p.downloads,
            follows: p.followers,
            icon_url: p.icon_url.filter(|u| !u.is_empty()),
            categories: p.categories,
            project_type: p.project_type,
            loaders: p.loaders,
            game_versions: p.game_versions,
            updated_at: p.updated,
            license: p.license.map(|l| l.id),
            client_side: p.client_side,
            server_side: p.server_side,
        })
        .collect())
}

fn urlencoding(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/* ---- Upgrade-Radar ----------------------------------------------------- */

#[derive(Debug, Clone, Serialize)]
pub struct RadarMod {
    pub filename: String,
    pub name: String,
    pub icon_url: Option<String>,
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RadarReport {
    pub target: String,
    /// Gibt es schon fuer die Zielversion.
    pub ready: Vec<RadarMod>,
    /// Bei Modrinth bekannt, aber noch ohne Fassung fuer die Zielversion.
    pub missing: Vec<RadarMod>,
    /// Nur bei Forge-Instanzen: fehlt fuer Forge, gibt es aber fuer
    /// NeoForge. Ab 1.20.2 sind viele Mods ganz zu NeoForge gewechselt --
    /// ohne diese Liste stand AppleSkin fuer 1.21.9 als "fehlt" da.
    pub neoforge: Vec<RadarMod>,
    /// Nicht bei Modrinth -- dazu laesst sich nichts sagen.
    pub unknown: Vec<RadarMod>,
}

/// Prueft alle aktiven Mods einer Instanz gegen eine Minecraft-Version.
///
/// Modrinth beantwortet beides in je einer Anfrage fuer die ganze Liste:
/// `version_files` sagt, welche Dateien es kennt, `version_files/update`
/// nennt die neueste Fassung je Datei fuer Version und Loader.
pub async fn radar(instance_id: &str, target: &str) -> Result<RadarReport> {
    let instance = crate::instance::load(instance_id)?;
    let loader = crate::modrinth::mod_loader(&instance.loader).to_string();
    let mut mods = crate::mods::list(instance_id)?;
    mods.retain(|m| m.enabled);
    let _ = crate::mods::enrich(instance_id, &mut mods).await;

    let dir = crate::mods::mods_dir(instance_id)?;
    let files: Vec<(usize, std::path::PathBuf)> =
        mods.iter().enumerate().map(|(i, m)| (i, dir.join(&m.filename))).collect();
    let hashes: Vec<(usize, String)> = tokio::task::spawn_blocking(move || {
        use sha1::{Digest, Sha1};
        files
            .into_iter()
            .filter_map(|(i, p)| Some((i, format!("{:x}", Sha1::digest(std::fs::read(p).ok()?)))))
            .collect()
    })
    .await
    .map_err(|e| Error::other(e.to_string()))?;

    let list: Vec<String> = hashes.iter().map(|(_, h)| h.clone()).collect();
    let known = crate::modrinth::versions_by_hash(&list).await?;
    let ready = updates_for(&list, &loader, target).await?;
    let neo = if loader == "forge" {
        updates_for(&list, "neoforge", target).await.unwrap_or_default()
    } else {
        HashMap::new()
    };

    let entry = |i: usize| {
        let m = &mods[i];
        RadarMod {
            filename: m.filename.clone(),
            name: m.name.clone(),
            icon_url: m.icon_url.clone(),
            project_id: m.project_id.clone(),
        }
    };
    let mut report = RadarReport {
        target: target.to_string(),
        ready: Vec::new(),
        missing: Vec::new(),
        neoforge: Vec::new(),
        unknown: Vec::new(),
    };
    for (i, hash) in &hashes {
        if ready.contains_key(hash) {
            report.ready.push(entry(*i));
        } else if neo.contains_key(hash) {
            report.neoforge.push(entry(*i));
        } else if known.contains_key(hash) {
            report.missing.push(entry(*i));
        } else {
            report.unknown.push(entry(*i));
        }
    }
    for list in [&mut report.ready, &mut report.missing, &mut report.neoforge, &mut report.unknown] {
        list.sort_by_key(|m| m.name.to_lowercase());
    }
    Ok(report)
}

/// Hash -> neueste passende Fassung (nur die Kennung wird gebraucht).
async fn updates_for(hashes: &[String], loader: &str, target: &str) -> Result<HashMap<String, String>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    #[derive(Deserialize)]
    struct Fassung {
        id: String,
        #[serde(default)]
        game_versions: Vec<String>,
    }
    let body = serde_json::json!({
        "hashes": hashes,
        "algorithm": "sha1",
        "loaders": [loader],
        "game_versions": [target],
    });
    let bytes = http::client()
        .post(format!("{MODRINTH}/version_files/update"))
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let raw: HashMap<String, Fassung> = serde_json::from_slice(&bytes)?;
    // Modrinth antwortet notfalls mit der aktuellen Fassung; nur echte
    // Treffer fuer die Zielversion zaehlen.
    Ok(raw
        .into_iter()
        .filter(|(_, v)| v.game_versions.iter().any(|g| g == target))
        .map(|(h, v)| (h, v.id))
        .collect())
}

/* ---- Versions-Wecker --------------------------------------------------- */

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Watch {
    pub provider: String,
    pub project_id: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub instance_id: String,
    pub mc_version: String,
    pub loader: String,
    /// Gesetzt, sobald eine passende Fassung gefunden wurde.
    #[serde(default)]
    pub ready_version: Option<String>,
}

fn watch_file() -> Result<std::path::PathBuf> {
    Ok(paths::root()?.join("watch.json"))
}

pub fn watches() -> Vec<Watch> {
    watch_file().map(|p| crate::store::read_or_default(&p)).unwrap_or_default()
}

fn same(a: &Watch, b: &Watch) -> bool {
    a.provider == b.provider && a.project_id == b.project_id && a.instance_id == b.instance_id
}

pub fn add_watch(watch: Watch) -> Result<Vec<Watch>> {
    let mut all = watches();
    all.retain(|w| !same(w, &watch));
    all.push(Watch { ready_version: None, ..watch });
    crate::store::write(&watch_file()?, &all)?;
    Ok(all)
}

pub fn remove_watch(provider: &str, project_id: &str, instance_id: &str) -> Result<Vec<Watch>> {
    let mut all = watches();
    all.retain(|w| !(w.provider == provider && w.project_id == project_id && w.instance_id == instance_id));
    crate::store::write(&watch_file()?, &all)?;
    Ok(all)
}

/// Sieht fuer jeden offenen Eintrag nach, ob es inzwischen eine Fassung
/// gibt. Gibt die Eintraege zurueck, die *bei diesem Lauf* fertig wurden.
pub async fn check_watches() -> Result<Vec<Watch>> {
    let mut all = watches();
    let mut newly = Vec::new();
    for w in all.iter_mut().filter(|w| w.ready_version.is_none()) {
        let found = match w.provider.as_str() {
            "curseforge" => {
                crate::curseforge::versions(&w.project_id, Some(&w.mc_version), Some(&w.loader)).await
            }
            _ => crate::modrinth::versions(&w.project_id, Some(&w.mc_version), Some(&w.loader)).await,
        };
        // Ohne Netz einfach beim naechsten Mal.
        if let Some(v) = found.ok().and_then(|v| v.into_iter().next()) {
            w.ready_version = Some(v.version_number);
            newly.push(w.clone());
        }
    }
    if !newly.is_empty() {
        crate::store::write(&watch_file()?, &all)?;
    }
    Ok(newly)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_wird_zu_bloecken() {
        let md = "# Sodium\n\nEin **schneller** Renderer.\nZweite Zeile mit [Link](https://x.org).\n\n## Features\n- Mehr FPS\n- Weniger `Ruckler`\n1. Erstens\n\n![Vergleich](https://cdn.modrinth.com/a.png)\n";
        assert_eq!(
            blocks_from_markdown(md),
            vec![
                Block::Heading { text: "Sodium".into() },
                Block::Text { text: "Ein schneller Renderer. Zweite Zeile mit Link.".into() },
                Block::Heading { text: "Features".into() },
                Block::Item { text: "Mehr FPS".into() },
                Block::Item { text: "Weniger Ruckler".into() },
                Block::Item { text: "Erstens".into() },
                Block::Image { url: "https://cdn.modrinth.com/a.png".into(), alt: "Vergleich".into() },
            ]
        );
    }

    #[test]
    fn html_wird_entschaerft() {
        let html = r#"<h2>Neu</h2><p>Text &amp; mehr<script>alert(1)</script></p><img src="https://media.forgecdn.net/b.png" alt="Bild"><ul><li>Punkt</li></ul><a href="javascript:x">klick</a>"#;
        let b = blocks_from_markdown(html);
        assert_eq!(b[0], Block::Heading { text: "Neu".into() });
        assert_eq!(b[1], Block::Text { text: "Text & mehr".into() });
        assert_eq!(b[2], Block::Image { url: "https://media.forgecdn.net/b.png".into(), alt: "Bild".into() });
        assert_eq!(b[3], Block::Item { text: "Punkt".into() });
        assert_eq!(b[4], Block::Text { text: "klick".into() });
        assert!(!format!("{b:?}").contains("alert"));
    }

    #[test]
    fn abzeichen_und_unsichere_bilder_fallen_weg() {
        let md = "[![Downloads](https://img.shields.io/x.svg)](https://modrinth.com) ![](http://unsicher.org/a.png) Text";
        assert_eq!(blocks_from_markdown(md), vec![Block::Text { text: "Text".into() }]);
    }

    #[test]
    fn werbebanner_fallen_weg() {
        let md = "![Buy me a coffee](https://cdn.modrinth.com/a.png)\n![Available on Fabric](https://cdn.modrinth.com/b.png)\n![Vergleich](https://cdn.modrinth.com/c.png)";
        assert_eq!(
            blocks_from_markdown(md),
            vec![Block::Image { url: "https://cdn.modrinth.com/c.png".into(), alt: "Vergleich".into() }]
        );
    }

    #[test]
    fn codebloecke_und_tabellen_fallen_weg() {
        let md = "Vorher\n```\ngeheim()\n```\n| a | b |\nNachher";
        assert_eq!(
            blocks_from_markdown(md),
            vec![Block::Text { text: "Vorher".into() }, Block::Text { text: "Nachher".into() }]
        );
    }

    #[test]
    fn attribute_werden_gelesen() {
        assert_eq!(attribute(r#"img alt="x" src='https://a/b.png'"#, "src").as_deref(), Some("https://a/b.png"));
        assert_eq!(attribute("img data-src=nein src=https://a/c.png", "src").as_deref(), Some("https://a/c.png"));
        assert_eq!(attribute("img", "src"), None);
    }

    #[test]
    fn ungueltige_kennung_wird_abgewiesen() {
        let r = tokio::runtime::Builder::new_current_thread().build().unwrap();
        assert!(r.block_on(page("modrinth", "../x")).is_err());
        assert!(r.block_on(page("modrinth", "")).is_err());
    }
}
