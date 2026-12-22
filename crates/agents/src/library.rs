//! The Schedule III library agent and the books group agent. Their knowledge is in `data/masters/`.
use crate::words::words;
use crate::{Item, Vote};
use finstruct_engine::Master;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Deserialize)]
struct RawRule {
    code: String,
    side: Option<String>,
    any: Vec<String>,
    #[serde(default)]
    not: Vec<String>,
}
#[derive(Deserialize)]
struct RawLibrary {
    rules: Vec<RawRule>,
}
struct Phrase {
    words: Vec<String>,
    strong: bool,
    text: String,
}
struct Rule {
    code: String,
    debit: Option<bool>,
    any: Vec<Phrase>,
    not: Vec<Vec<String>>,
}

fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let raw: RawLibrary = serde_json::from_str(include_str!("../../../data/masters/LIBRARY.json")).expect("LIBRARY.json");
        raw.rules
            .into_iter()
            .map(|r| Rule {
                code: r.code,
                debit: r.side.map(|s| s == "DR"),
                any: r.any.iter().map(|p| Phrase { words: words(p.trim_end_matches('!')), strong: p.ends_with('!'), text: p.trim_end_matches('!').into() }).collect(),
                not: r.not.iter().map(|p| words(p)).filter(|w| !w.is_empty()).collect(),
            })
            .collect()
    })
}

fn holds(name: &[String], phrase: &[String]) -> bool {
    !phrase.is_empty() && phrase.iter().all(|w| name.contains(w))
}

/// Up to two votes: the best head, and a second one when it fits as well.
pub fn library_votes(i: &Item) -> Vec<Vote> {
    let name = words(&i.name);
    let mut hits: Vec<Vote> = Vec::new();
    for r in rules() {
        if r.debit.is_some_and(|d| d != i.debit() && !i.nil()) || r.not.iter().any(|n| holds(&name, n)) {
            continue;
        }
        let Some((score, text)) = r.any.iter().filter(|p| holds(&name, &p.words)).map(|p| (score(p, &name), &p.text)).max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(a.1))) else {
            continue;
        };
        match hits.iter_mut().find(|h| h.code == r.code) {
            Some(h) if h.score >= score => {}
            Some(h) => (h.score, h.why) = (score, format!("Name matches \"{text}\"")),
            None => hits.push(Vote { agent: 'L', code: r.code.clone(), score, why: format!("Name matches \"{text}\"") }),
        }
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.code.cmp(&b.code)));
    let top = hits.first().map(|h| h.score).unwrap_or(0);
    hits.into_iter().take_while(|h| h.score + 4 >= top).take(2).collect()
}

/// More matching words, and fewer words left unexplained, make a stronger match.
fn score(p: &Phrase, name: &[String]) -> u32 {
    let n = p.words.len() as u32 + u32::from(p.strong);
    let explained = 10 * p.words.len() as u32 / name.len().max(1) as u32;
    (58 + 10 * n.min(3) + explained.min(10)).min(96)
}

#[derive(Deserialize)]
struct RawGroup {
    name: String,
    statement: String,
    code: Option<String>,
    #[serde(default)]
    score: u32,
    note: Option<String>,
}
#[derive(Deserialize)]
struct RawGroups {
    groups: Vec<RawGroup>,
}

pub struct GroupHint {
    pub name: String,
    /// BS or PL
    pub statement: String,
    pub vote: Option<Vote>,
    pub note: Option<String>,
}

pub fn group_vote(i: &Item) -> Option<GroupHint> {
    static GROUPS: OnceLock<HashMap<String, RawGroup>> = OnceLock::new();
    let groups = GROUPS.get_or_init(|| {
        let raw: RawGroups = serde_json::from_str(include_str!("../../../data/masters/GROUPS.json")).expect("GROUPS.json");
        raw.groups.into_iter().map(|g| (words(&g.name).join(" "), g)).collect()
    });
    let name = i.group.as_deref()?;
    // A sub-group comes with its parents, nearest first: "Chennai debtors > Sundry Debtors".
    let g = name.split('>').find_map(|part| groups.get(&words(part).join(" ")))?;
    let vote = g.code.clone().map(|code| Vote { agent: 'G', code, score: g.score, why: format!("Kept under \"{}\" in the books", g.name) });
    Some(GroupHint { name: name.into(), statement: g.statement.clone(), vote, note: g.note.clone() })
}

/// Every accounting word the masters use: the heads, the library and the usual groups. No client's text is in it.
pub fn vocabulary() -> &'static HashSet<String> {
    static WORDS: OnceLock<HashSet<String>> = OnceLock::new();
    WORDS.get_or_init(|| {
        let groups: RawGroups = serde_json::from_str(include_str!("../../../data/masters/GROUPS.json")).expect("GROUPS.json");
        let heads = Master::div2().lines.iter().flat_map(|l| words(&l.label()));
        let library = rules().iter().flat_map(|r| &r.any).flat_map(|p| p.words.clone());
        heads.chain(library).chain(groups.groups.iter().flat_map(|g| words(&g.name))).collect()
    })
}
