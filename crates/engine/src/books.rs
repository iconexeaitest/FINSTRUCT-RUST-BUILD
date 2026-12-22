//! What the statements are built from.
use crate::master::{Category, Master};
use crate::money::{Paise, Unit};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A trial balance ledger whose head a person has confirmed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ledger {
    pub id: i64,
    pub name: String,
    pub code: String,
    /// Ind AS 118 category a person chose; `None` follows the head.
    pub category: Option<Category>,
    /// Cash flow line a person chose (see `cashflow::choices`); `None` follows the head.
    #[serde(default)]
    pub flow: Option<String>,
    pub cy: Paise,
    pub py: Paise,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntryLine {
    pub name: String,
    pub code: String,
    pub cy: Paise,
    pub py: Paise,
}

/// A posted entry. Each year of it sums to zero.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub no: i64,
    pub narration: String,
    pub lines: Vec<EntryLine>,
}

/// Moves an amount between two lines of the cash flow (Ind AS 7, paragraph 43). Net cash never changes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reclass {
    pub description: String,
    pub to_line: String,
    pub from_line: String,
    pub amount: Paise,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Books {
    pub company: String,
    /// Calendar year in which the financial year ends, on 31 March.
    pub year_end: i32,
    pub unit: Unit,
    pub ledgers: Vec<Ledger>,
    pub entries: Vec<Entry>,
    pub reclass: Vec<Reclass>,
    pub facts: BTreeMap<String, String>,
}

impl Books {
    /// Balance per code, `[this year, last year]`, ledgers and posted entries together.
    pub fn by_code(&self) -> HashMap<&str, [Paise; 2]> {
        let mut map: HashMap<&str, [Paise; 2]> = HashMap::new();
        for (code, cy, py) in self.ledgers.iter().map(|l| (&l.code, l.cy, l.py)).chain(self.entries.iter().flat_map(|e| e.lines.iter().map(|l| (&l.code, l.cy, l.py)))) {
            let slot = map.entry(code.as_str()).or_default();
            slot[0] += cy;
            slot[1] += py;
        }
        map
    }
    /// What a ledger and the posted entries on it bring, `[this year, last year]`. Where two ledgers share a
    /// name and head, the entries go with the first.
    /// Ind AS 118 is the format in force for years beginning on or after 1 April 2027.
    pub fn new_format_applies(&self) -> bool {
        self.year_end >= 2028
    }
    pub fn with_entries(&self, id: i64) -> [Paise; 2] {
        let Some(l) = self.ledgers.iter().find(|l| l.id == id) else { return [0; 2] };
        self.entry_lines(l).fold([l.cy, l.py], |a, (_, x)| [a[0] + x.cy, a[1] + x.py])
    }
    /// The posted entry lines on a ledger, each with its place among all entry lines.
    pub fn entry_lines<'a>(&'a self, l: &'a Ledger) -> impl Iterator<Item = (usize, &'a EntryLine)> {
        let first = self.ledgers.iter().find(|x| x.name == l.name && x.code == l.code).is_some_and(|x| x.id == l.id);
        self.entries.iter().flat_map(|e| &e.lines).enumerate().filter(move |(_, x)| first && x.name == l.name && x.code == l.code)
    }
    /// An amount a person entered as a fact, in paise.
    pub fn amount_fact(&self, key: &str) -> Option<Paise> {
        self.facts.get(key)?.parse().ok()
    }
    /// Ledgers whose balance is on the wrong side for their head and that no posted entry has cleared.
    pub fn wrong_side(&self) -> Vec<&Ledger> {
        let master = Master::div2();
        self.ledgers
            .iter()
            .filter(|l| {
                let Some(m) = master.get(&l.code) else { return false };
                if m.signed || self.facts.contains_key(&format!("net:{}", l.id)) {
                    return false;
                }
                let cleared: Paise = self.entries.iter().flat_map(|e| &e.lines).filter(|x| x.code == l.code && x.name == l.name).map(|x| x.cy).sum();
                let left = l.cy + cleared;
                if m.is_debit() {
                    left < 0
                } else {
                    left > 0
                }
            })
            .collect()
    }
}
