//! Was der Assistent aus früheren Sitzungen gelernt hat -- lokal, ohne Modell.
//!
//! Zwei Dinge:
//!
//! * **Wörter.** Schreibt jemand „Skyblock" und beantwortet danach die
//!   Zielfrage selbst mit „Andere Spielregeln", merkt sich der Assistent
//!   das. Nach zwei übereinstimmenden Sitzungen versteht er das Wort von
//!   allein. So wächst der Wortschatz mit der Art, wie *dieser* Nutzer
//!   schreibt.
//! * **Auswahl.** Welche Vorschläge behalten und welche abgewählt werden.
//!   Was immer wieder abgewählt wird, ist nicht mehr vorausgewählt; was
//!   immer behalten wird, rückt nach oben.
//!
//! Alles bleibt in einer Datei auf diesem Rechner.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::search::Candidate;
use super::understand::Learned;
use crate::error::Result;

/// Ab so vielen übereinstimmenden Sitzungen gilt ein Wort als verstanden.
const WORD_MIN: u32 = 2;
/// Anteil, mit dem ein Wort auf dieselbe Antwort zeigen muss.
const WORD_SHARE: f64 = 0.75;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Pick {
    pub kept: u32,
    pub dropped: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Memory {
    /// Wort -> ("frage:antwort" | "frage:*") -> Anzahl Sitzungen.
    #[serde(default)]
    pub words: BTreeMap<String, BTreeMap<String, u32>>,
    /// Projektkennung -> wie oft behalten/abgewählt.
    #[serde(default)]
    pub picks: BTreeMap<String, Pick>,
}

/// Lesen-Ändern-Schreiben darf sich nicht überholen (zwei Antworten kurz
/// hintereinander verlören sonst eine Zählung).
static LOCK: Mutex<()> = Mutex::new(());

fn file() -> Result<std::path::PathBuf> {
    Ok(crate::paths::root()?.join("assistant-memory.json"))
}

pub fn load() -> Memory {
    file().ok().and_then(|p| crate::store::read(&p).ok()).unwrap_or_default()
}

fn update(f: impl FnOnce(&mut Memory)) -> Result<()> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = load();
    f(&mut m);
    crate::store::write(&file()?, &m)
}

pub fn forget() -> Result<()> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = file()?;
    if p.exists() {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

impl Memory {
    /// Eine selbst gegebene Antwort: jedes unbekannte Wort der Beschreibung
    /// zählt einmal für diese Antwort.
    pub fn note_answer(&mut self, words: &[String], question: &str, choices: &[String]) {
        for w in words {
            let e = self.words.entry(w.clone()).or_default();
            *e.entry(format!("{question}:*")).or_default() += 1;
            for c in choices {
                *e.entry(format!("{question}:{c}")).or_default() += 1;
            }
        }
    }

    /// Wörter, die eindeutig genug auf eine Antwort zeigen.
    pub fn learned(&self) -> Learned {
        let mut out = Vec::new();
        for (word, counts) in &self.words {
            for (key, n) in counts {
                let Some((q, o)) = key.split_once(':') else { continue };
                if o == "*" || *n < WORD_MIN {
                    continue;
                }
                let total = counts.get(&format!("{q}:*")).copied().unwrap_or(*n).max(1);
                if *n as f64 / total as f64 >= WORD_SHARE {
                    out.push((word.clone(), q.to_string(), o.to_string()));
                }
            }
        }
        out
    }

    pub fn note_picks(&mut self, shown: &[String], selected: &[String]) {
        for id in shown {
            let p = self.picks.entry(id.clone()).or_default();
            if selected.contains(id) { p.kept += 1 } else { p.dropped += 1 }
        }
    }

    /// Ordnet die Vorschläge nach dem, was dieser Nutzer bisher behalten
    /// oder abgewählt hat, und erklärt es am Vorschlag.
    pub fn adjust(&self, cands: &mut [Candidate]) {
        for c in cands.iter_mut() {
            let Some(p) = self.picks.get(&c.project.project_id) else { continue };
            if p.kept >= 2 && p.kept >= p.dropped * 2 {
                c.preselected = true;
                c.learned = Some(format!("Hast du bisher {}× genommen", p.kept));
            } else if p.dropped >= 2 && p.dropped > p.kept * 2 {
                c.preselected = false;
                c.learned = Some(format!("Hast du bisher {}× abgewählt", p.dropped));
            }
        }
        let score = |c: &Candidate| -> i64 {
            self.picks.get(&c.project.project_id).map_or(0, |p| p.kept as i64 - p.dropped as i64).clamp(-3, 3)
        };
        // Stabil sortieren: die Reihenfolge der Suche bleibt innerhalb
        // gleicher Erfahrung erhalten.
        cands.sort_by_key(|c| -score(c));
    }
}

pub fn note_answer(goal: &str, question: &str, choices: &[String]) -> Result<()> {
    let words = super::understand::learnable_words(goal);
    if words.is_empty() {
        return Ok(());
    }
    update(|m| m.note_answer(&words, question, choices))
}

pub fn note_picks(shown: &[String], selected: &[String]) -> Result<()> {
    update(|m| m.note_picks(shown, selected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wort_wird_nach_zwei_sitzungen_verstanden() {
        let mut m = Memory::default();
        let w = vec!["skyblock".to_string()];
        m.note_answer(&w, "ziel", &["regeln".into()]);
        assert!(m.learned().is_empty(), "einmal ist Zufall");
        m.note_answer(&w, "ziel", &["regeln".into()]);
        assert_eq!(m.learned(), vec![("skyblock".into(), "ziel".into(), "regeln".into())]);
    }

    #[test]
    fn uneindeutige_woerter_werden_nicht_gelernt() {
        let mut m = Memory::default();
        let w = vec!["projekt".to_string()];
        m.note_answer(&w, "ziel", &["technik".into()]);
        m.note_answer(&w, "ziel", &["magie".into()]);
        m.note_answer(&w, "ziel", &["technik".into()]);
        assert!(m.learned().is_empty(), "2 von 3 reicht nicht");
    }

    fn cand(id: &str, pre: bool) -> Candidate {
        let mut c: Candidate = serde_json::from_value(serde_json::json!({
            "provider": "modrinth", "project_id": id, "slug": id, "title": id, "description": "",
            "author": "", "downloads": 1, "follows": 0, "icon_url": null, "categories": [],
            "project_type": "mod", "loaders": [], "game_versions": [], "updated_at": "",
            "license": null, "client_side": "required", "server_side": "optional",
            "matched": [], "preselected": false
        })).unwrap();
        c.preselected = pre;
        c
    }

    #[test]
    fn auswahl_praegt_vorauswahl_und_reihenfolge() {
        let mut m = Memory::default();
        for _ in 0..2 {
            m.note_picks(&["a".into(), "b".into()], &["b".into()]);
        }
        let mut c = vec![cand("a", true), cand("b", false)];
        m.adjust(&mut c);
        assert_eq!(c[0].project.project_id, "b");
        assert!(c[0].preselected && c[0].learned.is_some());
        assert!(!c[1].preselected, "zweimal abgewählt");
    }
}
