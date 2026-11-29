//! Die Beschreibung verstehen -- ohne Sprachmodell.
//!
//! Wer schreibt „Technik mit zwei Kumpels, mein Laptop ist eher schwach,
//! Shader brauche ich nicht", soll danach nicht gefragt werden, worum es
//! geht, ob er auf Servern spielt, wie stark sein Rechner ist und ob er
//! Shader will. Genau das macht den Unterschied zwischen einem Formular
//! und etwas, das zuhört.
//!
//! Der Weg ist bewusst schlicht und dafür vorhersagbar:
//!
//! * Text vereinheitlichen (klein, Umlaute ausgeschrieben, Satzzeichen weg).
//! * Ein Wortschatz je Antwort -- Wortstämme, Umgangssprache, Mod-Namen,
//!   englische Begriffe. Tippfehler bis zu einem Buchstaben werden
//!   verziehen.
//! * Verneinung erkennen („keine Shader", „Shader brauche ich nicht").
//! * Was der Nutzer früher geschrieben und dann selbst beantwortet hat,
//!   erweitert den Wortschatz (siehe `memory`).
//!
//! Erkannt wird nur, was eindeutig ist. Alles andere wird weiterhin
//! gefragt -- und jede Annahme bleibt sichtbar und mit einem Klick
//! änderbar.

use std::collections::BTreeMap;

use serde::Serialize;

use super::questions::Question;

/// Eine aus dem Text abgeleitete Antwort.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Inferred {
    pub question: String,
    pub options: Vec<String>,
    /// Die Wörter, an denen es erkannt wurde -- wird angezeigt, damit
    /// eine Fehldeutung sofort auffällt.
    pub because: String,
    /// Aus früheren Sitzungen gelernt statt aus dem festen Wortschatz.
    #[serde(default)]
    pub learned: bool,
    /// Anzeigetexte der Antworten, für die Live-Vorschau.
    #[serde(default)]
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Understanding {
    pub inferred: Vec<Inferred>,
    /// Eine Minecraft-Version, die im Text stand.
    pub version: Option<String>,
    /// Hinweise, etwa wenn ein nicht unterstützter Loader genannt wurde.
    pub notes: Vec<String>,
}

/* ---- Text vereinheitlichen -------------------------------------------- */

pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            // Punkte bleiben (Versionen); Satzzeichen werden zur Grenze,
            // über die keine Verneinung hinwegreicht.
            c if c.is_alphanumeric() || c == '.' => out.push(c),
            ',' | ';' | '!' | '?' | ':' | '\n' => out.push_str(" | "),
            _ => out.push(' '),
        }
    }
    out
}

const BREAK: &str = "|";

pub fn tokens(normalized: &str) -> Vec<String> {
    let mut out = Vec::new();
    for t in normalized.split_whitespace() {
        let word = t.trim_matches('.');
        if !word.is_empty() {
            out.push(word.to_string());
        }
        // Satzende: "Laptop schwach. Keine Shader" -- das "keine" gehört
        // nicht mehr zum Laptop.
        if t.len() > 1 && t.ends_with('.') {
            out.push(BREAK.to_string());
        }
    }
    out
}

/// Abstand nach Damerau-Levenshtein (benachbarte Vertauschung zählt als
/// ein Fehler) -- „sahder" soll wie „shader" gelten.
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// Passt ein Wort zu einem Stamm? Stämme gelten als Wortanfang
/// („automatisier" trifft „automatisierung"); ab sechs Buchstaben wird ein
/// Tippfehler verziehen -- darunter wäre „karte" schon „kartoffel".
fn stem_matches(token: &str, stem: &str) -> bool {
    if token.starts_with(stem) {
        return true;
    }
    let n = stem.chars().count();
    if n < 6 || token.chars().count() + 1 < n {
        return false;
    }
    let head: String = token.chars().take(n).collect();
    distance(&head, stem) <= 1 || distance(token, stem) <= 1
}

/* ---- Wortschatz ------------------------------------------------------- */

struct Rule {
    question: &'static str,
    option: &'static str,
    /// Einzelne Stämme oder Wortgruppen (mit Leerzeichen).
    words: &'static [&'static str],
}

const fn r(question: &'static str, option: &'static str, words: &'static [&'static str]) -> Rule {
    Rule { question, option, words }
}

/// Reihenfolge zählt bei Einzelfragen: der erste Treffer gewinnt.
const RULES: &[Rule] = &[
    // Loader
    r("loader", "vanilla", &["ohne mods", "keine mods", "pures minecraft", "reines minecraft",
                             "reines vanilla", "pures vanilla", "nur vanilla", "unmodded"]),
    r("loader", "quilt", &["quilt"]),
    r("loader", "fabric", &["fabric"]),
    // Worum es geht
    r("ziel", "technik", &["technik", "tech", "automatisier", "maschine", "fabrik", "create!", "fliessband", "energie", "industrie", "mekanism", "redstone"]),
    r("ziel", "abenteuer", &["abenteuer", "erkund", "dungeon", "rpg", "quest", "adventure",
                             "bosse", "bossfight", "entdeck"]),
    r("ziel", "bauen", &["bauen", "baue", "deko", "gestalt", "bloecke", "building", "build"]),
    r("ziel", "magie", &["magie", "magisch", "zauber", "magic", "hexe", "ritual"]),
    r("ziel", "landwirtschaft", &["farm", "kochen", "essen", "anbau", "landwirtschaft", "pflanz",
                                  "garten", "cooking", "farmer"]),
    r("ziel", "kreaturen", &["kreatur", "tiere", "mobs", "monster", "drachen", "haustier"]),
    r("ziel", "ausruestung", &["waffe", "ruestung", "schwert", "werkzeug", "weapons", "armor"]),
    r("ziel", "handel", &["wirtschaft", "handel", "geld", "shop", "economy"]),
    r("ziel", "minispiele", &["minispiel", "minigame", "parkour"]),
    r("ziel", "vanilla_plus", &["vanilla plus", "vanilla nur besser", "wie vanilla", "vanillaplus",
                                "nur performance", "nur fps", "nur optimier"]),
    // Spielstil
    r("spielstil", "gemuetlich", &["gemuetlich", "entspann", "chill", "cozy", "ruhig", "gemuet",
                                   "peaceful", "friedlich"]),
    r("spielstil", "fordernd", &["schwer", "hardcore", "herausforder", "fordernd", "schwierig",
                                 "challenge", "knallhart"]),
    r("spielstil", "aufbau", &["kreativmodus", "creative", "kreativ"]),
    // Welt
    r("welt", "biome", &["biom", "landschaft", "terrain", "terralith"]),
    r("welt", "strukturen", &["bauwerk", "struktur", "ruine", "doerfer", "structures"]),
    r("welt", "dimensionen", &["dimension"]),
    r("welt", "hoehlen", &["hoehle", "cave"]),
    // Rechner
    r("geraet", "schwach", &["schwach", "langsam", "alter laptop", "alter pc", "kartoffel",
                             "potato", "lagt", "laggt", "ruckelt", "ruckel", "wenig fps", "low end",
                             "lowend", "onboard", "integrierte grafik", "intel hd"]),
    r("geraet", "stark", &["gaming pc", "gaming rechner", "starker pc", "starker rechner", "high end",
                           "highend", "rtx", "radeon rx", "beast", "monster pc"]),
    // Leistung
    r("leistungsziel", "hoechste", &["pvp", "competitive", "maximale fps", "max fps", "hoechste fps",
                                     "so viele fps", "mehr fps", "bedwars",
                                     "bildrate geht vor", "fps gehen vor", "fps geht vor"]),
    r("leistungsziel", "sichtweite", &["sichtweite", "weit sehen", "render distance", "distant horizons",
                                       "renderdistanz", "fernsicht"]),
    r("leistungsziel", "gleichmaessig", &["fluessig", "ohne ruckler", "keine ruckler", "smooth",
                                          "stabil", "gleichmaessig"]),
    // Optik
    r("optik", "shader", &["shader", "schatten", "realistisch", "raytracing", "rtx shader", "complementary",
                           "bsl", "schoene grafik", "huebsch", "spiegelung"]),
    r("optik", "texturen_hoch", &["hd texturen", "hochaufloes", "realistische texturen", "faithful 64",
                                  "64x"]),
    r("optik", "texturen_treu", &["texturen", "texturepack", "resourcepack", "ressourcenpaket",
                                  "faithful"]),
    // Klang
    r("audio", "raumklang", &["raumklang", "sound physics", "echo", "3d sound"]),
    r("audio", "klangpaket", &["klangpaket", "soundpack", "musik"]),
    // Bequemlichkeit
    r("komfort", "karte", &["minimap", "minikarte", "karte", "wegpunkt", "xaero", "journeymap", "map"]),
    r("komfort", "rezepte", &["rezept", "jei", "rei", "emi", "crafting hilfe", "recipe"]),
    r("komfort", "inventar", &["inventar", "sortier", "inventory"]),
    r("komfort", "lager", &["lager", "kisten", "truhe", "storage", "backpack", "rucksack"]),
    r("komfort", "zoom", &["zoom", "fernglas"]),
    r("komfort", "hinweise", &["hud", "tooltip", "jade", "wthit"]),
    // Erleichterungen
    r("barrierefreiheit", "farbsehen", &["farbenblind", "farbsehschwaech", "rotgruen", "farbblind"]),
    r("barrierefreiheit", "lesbarkeit", &["grosse schrift", "groessere schrift", "schlecht lesen",
                                          "sehschwaech", "lesbar"]),
    r("barrierefreiheit", "untertitel", &["untertitel", "schwerhoer", "taub", "hoergeschaedigt"]),
    // Server
    r("server", "ja", &["oeffentliche server", "oeffentlichen server", "hypixel", "gommehd",
                        "public server", "grosse server", "auf servern"]),
    r("server", "freunde", &["freund", "kumpel", "kumpels", "bruder", "schwester", "zu zweit", "zu dritt",
                             "zu viert", "zusammen", "gemeinsam", "eigener server", "eigenen server",
                             "coop", "koop", "multiplayer", "mitspieler", "clan", "familie"]),
    r("server", "nein", &["allein", "alleine", "solo", "singleplayer", "einzelspieler", "nur ich"]),
    // Umfang
    r("umfang", "schlank", &["wenige mods", "wenig mods", "schlank", "leichtgewicht", "lightweight",
                             "nicht zu viele", "minimal"]),
    r("umfang", "gross", &["viele mods", "riesig", "kitchen sink", "hunderte", "grosses paket",
                           "grossen modpack", "riesiges"]),
];

/// Wörter, die das Folgende oder Vorherige verneinen.
const NEGATORS: &[&str] = &["kein", "keine", "keinen", "keiner", "keinem", "ohne", "nicht", "nie",
                            "niemals", "weder", "no", "without"];
/// Verben, nach denen ein „nicht" das Vorherige verneint: „Shader brauche
/// ich nicht", „Magie mag ich nicht".
const WANT_VERBS: &[&str] = &["brauch", "will", "mag", "moecht", "wuensch", "benoetig", "need", "want"];

/// Füllwörter, aus denen nichts gelernt wird.
pub const STOPWORDS: &[&str] = &[
    "aber", "alle", "alles", "also", "auch", "auf", "aus", "bei", "bin", "bis", "bitte", "das", "dass",
    "dem", "den", "der", "des", "die", "dies", "diese", "dieser", "doch", "dort", "durch", "eher", "ein",
    "eine", "einen", "einer", "eines", "einfach", "etwas", "fuer", "gerne", "gern", "gibt", "haben", "habe",
    "hat", "hier", "ich", "ihr", "immer", "ist", "jetzt", "kann", "koennen", "mache", "machen", "mal",
    "man", "mehr", "mein", "meine", "meinen", "meiner", "mich", "mir", "mit", "muss", "nach", "noch",
    "nur", "oder", "schon", "sehr", "sein", "sich", "sie", "sind", "so", "soll", "sollte", "spiel",
    "spielen", "spiele", "ueber", "und", "uns", "unser", "viel", "vom", "von", "vor", "waere", "war",
    "was", "weil", "wenn", "werden", "wie", "wir", "wird", "wo", "zu", "zum", "zur", "minecraft", "mods",
    "mod", "instanz", "paket", "modpack", "will", "moechte", "haette", "ganz", "richtig", "halt",
];

/// Wo im Text steht ein Wortschatz-Eintrag? Liefert die Position des
/// (ersten) Wortes jedes Treffers. Ein `!` am Ende verlangt das ganze
/// Wort ("create!" soll nicht "creative" treffen).
fn find(words: &[String], phrase: &str) -> Vec<usize> {
    let (phrase, forced) = match phrase.strip_suffix('!') {
        Some(p) => (p, true),
        None => (phrase, false),
    };
    let parts: Vec<&str> = phrase.split(' ').collect();
    let mut hits = Vec::new();
    if parts.len() == 1 {
        // Ganz kurze Stämme (rei, emi, rtx, bsl ...) nur als ganzes Wort --
        // sonst trifft "rei" jedes "reiten".
        let exact = forced || phrase.chars().count() <= 3;
        for (i, t) in words.iter().enumerate() {
            if (exact && t == phrase) || (!exact && stem_matches(t, phrase)) {
                hits.push(i);
            }
        }
        return hits;
    }
    'outer: for i in 0..words.len() {
        if i + parts.len() > words.len() {
            break;
        }
        for (k, p) in parts.iter().enumerate() {
            let t = &words[i + k];
            let last = k + 1 == parts.len();
            let ok = if last && p.chars().count() > 3 { stem_matches(t, p) } else { t == p };
            if !ok {
                continue 'outer;
            }
        }
        hits.push(i);
    }
    hits
}

/// Ist der Treffer an `at` (über `len` Wörter) verneint?
fn negated(words: &[String], at: usize, len: usize) -> bool {
    // Rückwärts bis zu drei Wörter, aber nie über eine Satzgrenze oder ein
    // "aber" hinweg: "keine Shader, aber Minikarte" will die Minikarte.
    for w in words[..at].iter().rev().take(3) {
        if w == BREAK || matches!(w.as_str(), "aber" | "und" | "sondern" | "dafuer" | "but") {
            break;
        }
        if NEGATORS.contains(&w.as_str()) {
            return true;
        }
    }
    // „X brauche ich nicht": Verb und „nicht" in den nächsten Wörtern.
    let after: Vec<&String> = words.iter().skip(at + len).take(4).take_while(|w| *w != BREAK).collect();
    let verb = after.iter().position(|w| WANT_VERBS.iter().any(|v| w.starts_with(v)));
    let nicht = after.iter().position(|w| matches!(w.as_str(), "nicht" | "nie" | "kein" | "keine"));
    matches!((verb, nicht), (Some(v), Some(n)) if n > v)
}

/// Eine Minecraft-Version im Text: 1.20.1, 1.21, 26.3 ...
fn find_version(words: &[String]) -> Option<String> {
    words.iter().find_map(|w| {
        let parts: Vec<&str> = w.split('.').collect();
        if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
            return None;
        }
        let major: u32 = parts[0].parse().ok()?;
        let minor: u32 = parts[1].parse().ok()?;
        let plausible = (major == 1 && (7..=21).contains(&minor)) || ((25..=40).contains(&major) && minor <= 9);
        plausible.then(|| w.clone())
    })
}

/// Gelerntes: Wort -> (Frage, Antwort). Kommt aus `memory`.
pub type Learned = Vec<(String, String, String)>;

/// Versteht die Beschreibung so weit, wie es eindeutig geht.
///
/// `questions` sind die tatsächlich gestellten Fragen: nur was dort als
/// Frage und Antwort existiert, wird übernommen.
pub fn understand(goal: &str, questions: &[Question], learned: &Learned) -> Understanding {
    let norm = normalize(goal);
    let words = tokens(&norm);
    let mut out = Understanding { version: find_version(&words), ..Default::default() };

    let has = |q: &str, o: &str| {
        questions.iter().any(|x| x.id == q && x.options.iter().any(|y| y.id == o))
    };
    let multi = |q: &str| questions.iter().find(|x| x.id == q).is_some_and(|x| x.multi);

    // Frage -> (gewählte Antworten, Belegwörter, gelernt?)
    let mut found: BTreeMap<String, (Vec<String>, Vec<String>, bool)> = BTreeMap::new();
    let mut denied: BTreeMap<String, Vec<String>> = BTreeMap::new();

    let take = |q: &str, o: &str, word: String, learned: bool, found: &mut BTreeMap<String, (Vec<String>, Vec<String>, bool)>| {
        let e = found.entry(q.to_string()).or_insert_with(|| (Vec::new(), Vec::new(), learned));
        if e.0.iter().any(|x| x == o) {
            return;
        }
        // Einzelfragen: der erste Treffer bleibt.
        if !multi(q) && !e.0.is_empty() {
            return;
        }
        e.0.push(o.to_string());
        if !e.1.contains(&word) {
            e.1.push(word);
        }
        e.2 &= learned;
    };

    for rule in RULES {
        if !has(rule.question, rule.option) {
            continue;
        }
        for phrase in rule.words {
            for at in find(&words, phrase) {
                let len = phrase.trim_end_matches('!').split(' ').count();
                let shown = words[at..at + len].join(" ");
                if negated(&words, at, len) {
                    denied.entry(rule.question.to_string()).or_default().push(shown);
                } else {
                    take(rule.question, rule.option, shown, false, &mut found);
                }
            }
        }
    }

    // Gelerntes nur dort, wo der feste Wortschatz nichts gefunden hat.
    for (word, q, o) in learned {
        if found.contains_key(q) || !has(q, o) {
            continue;
        }
        if let Some(at) = words.iter().position(|w| w == word) {
            if !negated(&words, at, 1) {
                take(q, o, word.clone(), true, &mut found);
            }
        }
    }

    // „Shader auf schwachem Rechner" -> sparsame Shader. Genau das würde
    // man von jemandem erwarten, der mitdenkt.
    let schwach = found.get("geraet").is_some_and(|(o, _, _)| o.iter().any(|x| x == "schwach"));
    if schwach && has("optik", "shader_sparsam") {
        if let Some((opts, why, _)) = found.get_mut("optik") {
            if let Some(s) = opts.iter_mut().find(|x| *x == "shader") {
                *s = "shader_sparsam".into();
                why.push("schwacher Rechner".into());
            }
        }
    }

    // Nur Verneinungen in einer Frage: die "nichts davon"-Antwort.
    for (q, why) in &denied {
        if found.contains_key(q) {
            continue;
        }
        let none = match q.as_str() {
            "optik" => "keine",
            "komfort" => continue, // "keine Minikarte" heisst nicht "gar nichts"
            "audio" => "keine_audio",
            "welt" => "keine_welt",
            _ => continue,
        };
        if has(q, none) {
            found.insert(q.clone(), (vec![none.into()], why.iter().map(|w| format!("kein {w}")).collect(), false));
        }
    }

    // Forge/NeoForge kann der Assistent nicht anlegen -- ehrlich sagen,
    // statt es still zu übergehen.
    if words.iter().any(|w| w == "forge" || w == "neoforge") && !found.contains_key("loader") {
        out.notes.push(
            "Forge und NeoForge legt der Assistent nicht an — er schlägt Fabric vor, \
             dort gibt es für fast alles ein Gegenstück. Forge-Instanzen gehen über „Neu“ in der Bibliothek."
                .into(),
        );
    }

    out.inferred = found
        .into_iter()
        .map(|(question, (options, because, learned))| Inferred {
            labels: options
                .iter()
                .map(|o| {
                    questions
                        .iter()
                        .find(|q| q.id == question)
                        .and_then(|q| q.options.iter().find(|x| &x.id == o))
                        .map_or_else(|| o.clone(), |x| x.label.clone())
                })
                .collect(),
            question,
            options,
            because: because.join(", "),
            learned,
        })
        .collect();
    // In Katalog-Reihenfolge, damit die Anzeige der Fragenfolge entspricht.
    out.inferred.sort_by_key(|i| questions.iter().position(|q| q.id == i.question).unwrap_or(usize::MAX));
    out
}

/// Inhaltswörter, aus denen gelernt werden darf: keine Füllwörter, nichts,
/// was der feste Wortschatz ohnehin kennt, keine Zahlen.
pub fn learnable_words(goal: &str) -> Vec<String> {
    let words = tokens(&normalize(goal));
    let mut out: Vec<String> = Vec::new();
    for w in &words {
        if w.chars().count() < 4 || w.chars().any(|c| c.is_ascii_digit()) || STOPWORDS.contains(&w.as_str()) {
            continue;
        }
        let known = RULES.iter().any(|r| r.words.iter().any(|p| !p.contains(' ') && stem_matches(w, p)));
        if !known && !out.contains(w) {
            out.push(w.clone());
        }
    }
    out
}

/* ---- Antworten in Worten ---------------------------------------------- */

/// Ein Satz, der zusammenfasst, was verstanden wurde -- in wechselnden
/// Formulierungen, damit es nicht nach Vorlage klingt.
pub fn reading(goal: &str, inferred: &[Inferred], questions: &[Question], open: usize) -> String {
    let label = |q: &str, o: &str| -> String {
        questions
            .iter()
            .find(|x| x.id == q)
            .and_then(|x| x.options.iter().find(|y| y.id == o))
            .map(|y| y.label.clone())
            .unwrap_or_else(|| o.to_string())
    };
    let parts: Vec<String> = inferred
        .iter()
        .map(|i| {
            let labels: Vec<String> = i.options.iter().map(|o| label(&i.question, o)).collect();
            match i.question.as_str() {
                "geraet" => format!("Rechner: {}", labels.join(", ").to_lowercase()),
                "server" => labels.join(", ").to_lowercase(),
                _ => labels.join(" + "),
            }
        })
        .collect();

    let seed = goal.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    let rest = match open {
        0 => "Mehr muss ich nicht wissen.".to_string(),
        1 => "Eine Sache noch.".to_string(),
        n => format!("Dazu noch {n} kurze Fragen."),
    };
    if parts.is_empty() {
        return match seed % 3 {
            0 => format!("Verstanden. Damit es passt, frage ich ein paar Dinge nach. {rest}"),
            1 => format!("Alles klar — ich gehe es mit dir Schritt für Schritt durch. {rest}"),
            _ => format!("Gut, lass uns das zusammen zuschneiden. {rest}"),
        };
    }
    let list = join_de(&parts);
    match seed % 3 {
        0 => format!("Alles klar: {list}. {rest}"),
        1 => format!("Verstanden — {list}. {rest}"),
        _ => format!("Okay, ich habe mitgenommen: {list}. {rest}"),
    }
}

fn join_de(parts: &[String]) -> String {
    match parts.len() {
        0 => String::new(),
        1 => parts[0].clone(),
        n => format!("{} und {}", parts[..n - 1].join(", "), parts[n - 1]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::questions::{catalogue, Context};

    fn get<'a>(u: &'a Understanding, q: &str) -> Option<&'a Vec<String>> {
        u.inferred.iter().find(|i| i.question == q).map(|i| &i.options)
    }

    fn cat() -> Vec<Question> {
        catalogue(&Context { versions: vec!["1.21.11".into(), "1.21.4".into(), "1.20.1".into()], system_ram_mb: 16384 })
    }

    #[test]
    fn typische_beschreibung_wird_verstanden() {
        let u = understand(
            "Ich will mit zwei Kumpels ein Technik-Paket spielen. Mein Laptop ist eher schwach, \
             Bildrate geht vor Optik. Eine Minikarte wäre schön, Shader brauche ich nicht.",
            &cat(), &vec![]);
        assert_eq!(get(&u, "ziel").unwrap(), &vec!["technik".to_string()]);
        assert_eq!(get(&u, "server").unwrap(), &vec!["freunde".to_string()]);
        assert_eq!(get(&u, "geraet").unwrap(), &vec!["schwach".to_string()]);
        assert_eq!(get(&u, "komfort").unwrap(), &vec!["karte".to_string()]);
        assert_eq!(get(&u, "optik").unwrap(), &vec!["keine".to_string()], "verneinte Shader");
    }

    #[test]
    fn tippfehler_und_umlaute() {
        let u = understand("Magie und Abentuer, gemütlich, mit Sahdern", &cat(), &vec![]);
        let ziel = get(&u, "ziel").unwrap();
        assert!(ziel.contains(&"magie".to_string()) && ziel.contains(&"abenteuer".to_string()));
        assert_eq!(get(&u, "spielstil").unwrap(), &vec!["gemuetlich".to_string()]);
        assert_eq!(get(&u, "optik").unwrap(), &vec!["shader".to_string()]);
    }

    #[test]
    fn shader_auf_schwachem_rechner_werden_sparsam() {
        let u = understand("alter Laptop, aber schöne Shader", &cat(), &vec![]);
        assert_eq!(get(&u, "optik").unwrap(), &vec!["shader_sparsam".to_string()]);
    }

    #[test]
    fn kurze_staemme_nur_als_ganzes_wort() {
        // "rei" darf nicht in "reiten" stecken.
        let u = understand("Ich will reiten und Pferde", &cat(), &vec![]);
        assert!(get(&u, "komfort").is_none());
    }

    #[test]
    fn version_und_vanilla() {
        let u = understand("Reines Minecraft ohne Mods auf 1.20.1", &cat(), &vec![]);
        assert_eq!(u.version.as_deref(), Some("1.20.1"));
        assert_eq!(get(&u, "loader").unwrap(), &vec!["vanilla".to_string()]);
        let neu = understand("am liebsten 26.3", &cat(), &vec![]);
        assert_eq!(neu.version.as_deref(), Some("26.3"));
        assert_eq!(understand("ich habe 16.5 GB", &cat(), &vec![]).version, None);
    }

    #[test]
    fn forge_wird_ehrlich_abgelehnt() {
        let u = understand("Forge mit Create", &cat(), &vec![]);
        assert!(!u.notes.is_empty());
        assert_eq!(get(&u, "ziel").unwrap(), &vec!["technik".to_string()]);
    }

    #[test]
    fn gelerntes_greift_nur_wo_sonst_nichts_ist() {
        let learned = vec![("skyblock".to_string(), "ziel".to_string(), "regeln".to_string())];
        let u = understand("Skyblock", &cat(), &learned);
        let i = u.inferred.iter().find(|i| i.question == "ziel").unwrap();
        assert_eq!(i.options, vec!["regeln".to_string()]);
        assert!(i.learned);
        let u = understand("Skyblock mit Technik", &cat(), &learned);
        assert_eq!(get(&u, "ziel").unwrap(), &vec!["technik".to_string()]);
    }

    #[test]
    fn lernbare_woerter_ohne_fuellwoerter_und_bekanntes() {
        let w = learnable_words("Ich will Skyblock mit Technik und 8 GB");
        assert_eq!(w, vec!["skyblock".to_string()]);
    }

    #[test]
    fn zusammenfassung_klingt_nach_satz() {
        let q = cat();
        let u = understand("Technik mit Freunden", &q, &vec![]);
        let s = reading("Technik mit Freunden", &u.inferred, &q, 3);
        assert!(s.contains("Technik und Automatisierung"), "{s}");
        assert!(s.contains("3 kurze Fragen"), "{s}");
    }
}
