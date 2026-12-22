//! The Schedule III library agent and the books group agent. Their knowledge is in `data/masters/`.
use crate::words::words;
use crate::{Item, Vote};
use finstruct_engine::{master::MasterLine, Format, Master};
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

/// What the formats outside Ind AS add: the head that stands for each Division II head, and rules of their own.
#[derive(Deserialize)]
struct RawFormats {
    same_as: HashMap<Format, HashMap<String, String>>,
    rules: HashMap<Format, Vec<RawRule>>,
}

struct Formats {
    same_as: HashMap<Format, HashMap<String, String>>,
    rules: HashMap<Format, Vec<Rule>>,
}

fn formats() -> &'static Formats {
    static FORMATS: OnceLock<Formats> = OnceLock::new();
    FORMATS.get_or_init(|| {
        let raw: RawFormats = serde_json::from_str(include_str!("../../../data/masters/FORMATS.json")).expect("FORMATS.json");
        Formats { same_as: raw.same_as, rules: raw.rules.into_iter().map(|(f, r)| (f, r.into_iter().map(prepare).collect())).collect() }
    })
}

/// The head of this format that stands for a Division II head. `None` where the format has nothing like it.
pub fn same_as(format: Format, code: &str) -> Option<&str> {
    if format == Format::Div2 {
        return Some(code);
    }
    formats().same_as.get(&format)?.get(code).map(String::as_str)
}

/// The Division II heads that a head of this format stands for.
pub fn stands_for(format: Format, code: &str) -> Vec<&'static str> {
    let mut out: Vec<&str> = formats().same_as.get(&format).into_iter().flatten().filter(|(_, c)| *c == code).map(|(ia, _)| ia.as_str()).collect();
    out.sort_unstable();
    out
}

fn prepare(r: RawRule) -> Rule {
    Rule {
        code: r.code,
        debit: r.side.map(|s| s == "DR"),
        any: r.any.iter().map(|p| Phrase { words: words(p.trim_end_matches('!')), strong: p.ends_with('!'), text: p.trim_end_matches('!').into() }).collect(),
        not: r.not.iter().map(|p| words(p)).filter(|w| !w.is_empty()).collect(),
    }
}

fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let raw: RawLibrary = serde_json::from_str(include_str!("../../../data/masters/LIBRARY.json")).expect("LIBRARY.json");
        raw.rules.into_iter().map(prepare).collect()
    })
}

fn holds(name: &[String], phrase: &[String]) -> bool {
    !phrase.is_empty() && phrase.iter().all(|w| name.contains(w))
}

/// Up to two votes: the best head, and a second one when it fits as well.
pub fn library_votes(i: &Item, format: Format) -> Vec<Vote> {
    let name = words(&i.name);
    let mut hits: Vec<Vote> = Vec::new();
    let shared = rules().iter().filter_map(|r| Some((r, same_as(format, &r.code)?)));
    let own = formats().rules.get(&format).into_iter().flatten().map(|r| (r, r.code.as_str()));
    // A ledger named exactly like one head of this format, whatever the shared library would say.
    if format != Format::Div2 {
        let mut same = Master::of(format).lines.iter().filter(|l| l.mappable() && words(&l.sub_heading) == name);
        if let (Some(l), None) = (same.next(), same.next()) {
            if i.nil() || l.signed || l.is_debit() == i.debit() {
                let vote = |l: &MasterLine, why: String| Vote { agent: 'L', code: l.code.clone(), score: 92, why };
                let mut votes = vec![vote(l, format!("Same name as \"{}\"", l.sub_heading))];
                // The name does not say when the amount falls due, so both the long and the short head stand and a person decides.
                votes.extend(other_term(format, l).map(|o| vote(o, "The name does not say if it falls due within a year".into())));
                return votes;
            }
        }
    }
    let mut own_done = false;
    for (r, code, mine) in own.map(|r| (r.0, r.1, true)).chain(shared.map(|r| (r.0, r.1, false))) {
        // What the format says of itself comes before the shared library.
        if !mine && !own_done {
            own_done = true;
            if !hits.is_empty() {
                break;
            }
        }
        if r.debit.is_some_and(|d| d != i.debit() && !i.nil()) || r.not.iter().any(|n| holds(&name, n)) {
            continue;
        }
        let Some((score, text)) = r.any.iter().filter(|p| holds(&name, &p.words)).map(|p| (score(p, &name), &p.text)).max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(a.1))) else {
            continue;
        };
        match hits.iter_mut().find(|h| h.code == code) {
            Some(h) if h.score >= score => {}
            Some(h) => (h.score, h.why) = (score, format!("Name matches \"{text}\"")),
            None => hits.push(Vote { agent: 'L', code: code.into(), score, why: format!("Name matches \"{text}\"") }),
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

pub fn group_vote(i: &Item, format: Format) -> Option<GroupHint> {
    static GROUPS: OnceLock<HashMap<String, RawGroup>> = OnceLock::new();
    let groups = GROUPS.get_or_init(|| {
        let raw: RawGroups = serde_json::from_str(include_str!("../../../data/masters/GROUPS.json")).expect("GROUPS.json");
        raw.groups.into_iter().map(|g| (words(&g.name).join(" "), g)).collect()
    });
    let name = i.group.as_deref()?;
    // A sub-group comes with its parents, nearest first: "Chennai debtors > Sundry Debtors".
    let g = name.split('>').find_map(|part| groups.get(&words(part).join(" ")))?;
    let vote = g.code.as_deref().and_then(|c| same_as(format, c)).map(|code| Vote {
        agent: 'G',
        code: code.into(),
        score: g.score,
        why: format!("Kept under \"{}\" in the books", g.name),
    });
    Some(GroupHint { name: name.into(), statement: g.statement.clone(), vote, note: g.note.clone() })
}

/// Every accounting word the masters use: the heads, the library and the usual groups. No client's text is in it.
pub fn vocabulary() -> &'static HashSet<String> {
    static WORDS: OnceLock<HashSet<String>> = OnceLock::new();
    WORDS.get_or_init(|| {
        let groups: RawGroups = serde_json::from_str(include_str!("../../../data/masters/GROUPS.json")).expect("GROUPS.json");
        let heads = Format::ALL.into_iter().flat_map(|f| &Master::of(f).lines).flat_map(|l| words(&l.label()));
        let library = rules().iter().chain(formats().rules.values().flatten()).flat_map(|r| &r.any).flat_map(|p| p.words.clone());
        heads.chain(library).chain(groups.groups.iter().flat_map(|g| words(&g.name))).collect()
    })
}

/// The short-term head beside a long-term one, or the other way round, whose name shares the most words.
fn other_term(format: Format, l: &MasterLine) -> Option<&'static MasterLine> {
    let other = if let Some(h) = l.heading.strip_prefix("Long-term ") { format!("Short-term {h}") } else { format!("Long-term {}", l.heading.strip_prefix("Short-term ")?) };
    let name = words(&l.sub_heading);
    Master::of(format)
        .lines
        .iter()
        .filter(|o| o.mappable() && o.heading == other)
        .max_by_key(|o| (words(&o.sub_heading).iter().filter(|w| name.contains(w)).count(), std::cmp::Reverse(o.order)))
}
