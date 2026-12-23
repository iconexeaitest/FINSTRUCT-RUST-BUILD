//! Reads the client's own columns: the mapping a person chose in the file, the mapping key, the account class and the
//! standard. A mapping chosen in the file counts as a person's word; the others are one more opinion.
use crate::library::same_as;
use crate::{Item, Vote};
use finstruct_engine::{Format, Master};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Raw {
    keys: HashMap<String, String>,
    rules: Vec<Rule>,
}
#[derive(Deserialize)]
struct Rule {
    class: String,
    #[serde(rename = "ref")]
    refs: Vec<String>,
    words: Vec<String>,
    code: String,
    why: String,
}

fn list() -> &'static Raw {
    static LIST: OnceLock<Raw> = OnceLock::new();
    LIST.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/HINTS.json")).expect("HINTS.json"))
}

fn low(t: &str) -> String {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn contra(i: &Item) -> bool {
    low(&i.hint.class).starts_with("contra")
}

/// The statement that the class or the statement column names: BS, PL or OCI.
pub fn statement(i: &Item) -> Option<&'static str> {
    let (c, s) = (low(&i.hint.class), low(&i.hint.statement));
    let from = |t: &str| match t {
        "bs" | "balance sheet" => Some("BS"),
        "pl" | "p l" | "profit and loss" => Some("PL"),
        "oci" => Some("OCI"),
        _ => None,
    };
    from(&s).or_else(|| match c.split(' ').next().unwrap_or("") {
        "asset" | "assets" | "contra" | "liability" | "liabilities" | "equity" => Some("BS"),
        "income" | "expense" | "expenses" | "revenue" | "tax" => Some("PL"),
        "oci" => Some("OCI"),
        _ => None,
    })
}

pub fn hint_votes(i: &Item, format: Format) -> Vec<Vote> {
    let master = Master::of(format);
    if let Some(l) = master.by_name(&i.hint.sub).or_else(|| master.by_ref(&i.hint.sub)) {
        return vec![Vote { agent: 'M', code: l.code.clone(), score: 95, why: "Mapping chosen in the file".into() }];
    }
    let vote = |ia: &str, score: u32, why: String| {
        let code = same_as(format, ia)?;
        master.get(code).filter(|l| l.mappable()).map(|_| Vote { agent: 'H', code: code.into(), score, why })
    };
    let key = i.hint.key.trim().to_uppercase().replace([' ', '-', '.'], "_");
    if let Some(v) = list().keys.get(&key).and_then(|c| vote(c, 88, format!("Mapping key {key} in the file"))) {
        return vec![v];
    }
    let (class, name, refs) = (low(&i.hint.class), low(&i.name), low(&i.hint.reference));
    let word = |t: &str, w: &str| t.split(' ').any(|x| x == w) || w.contains(' ') && t.contains(w);
    list()
        .rules
        .iter()
        .filter(|r| class.starts_with(&r.class))
        .find_map(|r| {
            let by_ref = r.refs.iter().any(|x| word(&refs, x));
            let by_name = r.words.iter().any(|x| word(&name, x));
            let score = if r.refs.is_empty() || by_ref && by_name {
                87
            } else if by_ref || by_name {
                80
            } else {
                return None;
            };
            vote(&r.code, score, format!("The file marks it as {}", r.why))
        })
        .into_iter()
        .collect()
}
