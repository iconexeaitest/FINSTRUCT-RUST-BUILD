//! The reference library: provisions in our own words with a link to the official text, quoted beside a note as
//! working paper evidence. The memory agent recalls what was quoted before for the same disclosure. It shares the
//! kind of disclosure and the entry between clients, never a name, a figure or a remark.
use crate::actions::User;
use crate::db::now;
use crate::model::{dberr, Res, Year};
use finstruct_engine::Format;
use finstruct_reports::doc::{Block, Doc, Style};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Link {
    pub label: String,
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub framework: String,
    pub title: String,
    pub provision: String,
    pub simple_text: Vec<String>,
    pub exceptions: Vec<String>,
    pub supports: Vec<String>,
    pub heads: Vec<String>,
    pub applies_from: Option<String>,
    pub applies_to: Option<String>,
    pub amended_by: Option<String>,
    pub date_basis: Option<String>,
    pub links: Vec<Link>,
    pub source_note: Vec<String>,
    pub version: u32,
    pub checked_on: String,
}

pub fn entries() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/STUDY.json")).expect("the library is checked by the tests"))
}
pub fn entry(id: &str) -> Option<&'static Entry> {
    entries().iter().find(|e| e.id == id)
}

/// The three notes that hold words only. Every other note comes from the statements.
const WORDS: [&str; 3] = ["Corporate information", "Accounting policies", "Contingent liabilities and commitments"];

/// Captions that the library knows under another name.
const SAME: [(&str, &str); 20] = [
    ("debtors", "trade receivables"),
    ("cash and bank balances", "cash and cash equivalents"),
    ("fixed assets", "property, plant and equipment"),
    ("depreciation", "depreciation and amortisation expense"),
    ("secured loans", "borrowings"),
    ("unsecured loans", "borrowings"),
    ("member deposits", "borrowings"),
    ("establishment expenses", "employee benefits expense"),
    ("partners' capital account", "partners' contribution"),
    ("partners' capital accounts", "partners' contribution"),
    ("partners' current accounts", "partners' current account"),
    ("capital account", "owners' capital"),
    ("capital / members' fund", "owners' capital"),
    ("corpus investments", "investments"),
    ("other investments", "investments"),
    ("grants", "government grants"),
    ("capital grants", "government grants"),
    ("corporate information", "basis of preparation"),
    ("related party disclosures", "related parties"),
    ("trade and other receivables", "trade receivables"),
];
/// Words that only say when or how a balance is shown.
const LOOSE: [&str; 14] = ["non", "current", "long", "short", "term", "net", "and", "of", "the", "in", "on", "for", "account", "accounts"];

fn kind(note: &str) -> String {
    note.trim().to_lowercase()
}
fn core(t: &str) -> BTreeSet<String> {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1 && !LOOSE.contains(w)).map(|w| w.trim_end_matches('s').to_string()).collect()
}
/// How well an entry fits a note: the same caption, then a part of it, then the subject.
fn fit(e: &Entry, note: &str) -> u32 {
    let k = kind(note);
    let name = SAME.iter().find(|s| s.0 == k).map_or(k.as_str(), |s| s.1);
    let n = core(name);
    let near = |t: &String| {
        let c = core(t);
        !c.is_empty() && !n.is_empty() && (c.is_subset(&n) || n.is_subset(&c)) && c.len().abs_diff(n.len()) < 3
    };
    let exact = |t: &String| kind(t) == name || core(t) == n;
    let head = if e.heads.iter().any(exact) {
        6
    } else if e.heads.iter().any(near) {
        3
    } else {
        0
    };
    let subject = if e.supports.iter().any(exact) {
        5
    } else if e.supports.iter().any(near) {
        2
    } else {
        0
    };
    let title = u32::from(!n.is_empty() && n.is_subset(&core(&e.title))) * 3;
    head + subject + title
}

/// Whether an entry belongs to this client's framework and year. A person may still quote any entry.
pub fn suits(e: &Entry, y: &Year) -> bool {
    let end = format!("{}-03-31", y.year_end);
    if e.applies_from.as_ref().is_some_and(|d| *d > end) || e.applies_to.as_ref().is_some_and(|d| *d < end) {
        return false;
    }
    let f = e.framework.as_str();
    match y.kind() {
        Format::Div2 => matches!(f, "Schedule III, Division II" | "Other Ind AS") || (y.new_format_applies() && f.starts_with("Ind AS")),
        Format::Div1 => matches!(f, "Schedule III, Division I" | "Accounting Standards (AS)"),
        Format::Llp => matches!(f, "ICAI: LLPs" | "ICAI: AS for non-company entities" | "Accounting Standards (AS)"),
        _ => matches!(f, "ICAI: non-corporate entities" | "ICAI: AS for non-company entities" | "Accounting Standards (AS)"),
    }
}

/// The entry that fits the first of these subjects for which the client's framework has one.
pub fn best(y: &Year, subjects: &[String]) -> Option<&'static Entry> {
    let own: Vec<&Entry> = entries().iter().filter(|e| suits(e, y)).collect();
    subjects.iter().find_map(|s| own.iter().map(|e| (fit(e, s), *e)).filter(|x| x.0 >= 5).max_by(|a, b| a.0.cmp(&b.0).then(b.1.id.cmp(&a.1.id))).map(|x| x.1))
}

struct Row {
    id: i64,
    note: String,
    entry: String,
    used: bool,
    shown: Value,
}

fn rows(c: &Connection, year: i64) -> Res<Vec<Row>> {
    c.prepare("SELECT id,note,entry,used,copy,remark,by_whom,at FROM quotes WHERE year=?1 ORDER BY id")
        .and_then(|mut q| {
            q.query_map([year], |r| {
                let (id, note, entry, used): (i64, String, String, bool) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
                let copy: Value = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(Value::Null);
                let shown = json!({"id": id, "note": note, "entry": copy, "remark": r.get::<_, String>(5)?, "by": r.get::<_, String>(6)?, "at": r.get::<_, String>(7)?});
                Ok(Row { id, note, entry, used, shown })
            })?
            .collect()
        })
        .map_err(dberr)
}

/// What the screens show for one year: the quotes, what the memory agent recalls, and entries that fit each note.
pub fn view(c: &Connection, y: &Year, notes: &[&str]) -> Res<Value> {
    let mine = rows(c, y.id)?;
    let here = |note: &str, e: &str| mine.iter().any(|r| r.entry == e && kind(&r.note) == kind(note));
    let past: Vec<(String, String, i64, bool)> = c
        .prepare(
            "SELECT lower(q.note),q.entry,COUNT(*),MAX(y.client=?2) FROM quotes q JOIN years y ON y.id=q.year WHERE q.used=1 AND q.year<>?1 GROUP BY 1,2 ORDER BY 4 DESC,3 DESC,2",
        )
        .and_then(|mut q| q.query_map(params![y.id, y.client.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect())
        .map_err(dberr)?;
    let (mut recalled, mut fits) = (BTreeMap::new(), BTreeMap::new());
    for note in WORDS.iter().chain(notes) {
        let before: Vec<Value> = past
            .iter()
            .filter(|p| p.0 == kind(note) && !here(note, &p.1) && entry(&p.1).is_some_and(|e| suits(e, y)))
            .take(3)
            .map(|p| json!({"entry": p.1, "times": p.2, "same_client": p.3}))
            .collect();
        if !before.is_empty() {
            recalled.insert(note.to_string(), before);
        }
        let mut best: Vec<(u32, &str)> = entries().iter().filter(|e| suits(e, y)).map(|e| (fit(e, note), e.id.as_str())).filter(|x| x.0 >= 3).collect();
        best.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        fits.insert(note.to_string(), best.into_iter().take(8).map(|x| x.1).collect::<Vec<_>>());
    }
    Ok(json!({"quotes": mine.iter().filter(|r| r.used).map(|r| &r.shown).collect::<Vec<_>>(), "recalled": recalled, "fits": fits}))
}

/// The memory agent's line on G1.
pub fn step(view: &Value) -> Value {
    let n = view["recalled"].as_object().map_or(0, |m| m.values().filter_map(Value::as_array).map(Vec::len).sum::<usize>());
    let result = match n {
        0 => "Nothing to recall for these notes".to_string(),
        1 => "1 provision quoted before for the same disclosure. A person decides on N1".to_string(),
        n => format!("{n} provisions quoted before for the same disclosures. A person decides on N1"),
    };
    json!({"agent": "Memory agent", "job": "Recall provisions quoted before for the same disclosure", "result": result, "state": "done"})
}

/// Quotes an entry beside a note, takes a quote away, or puts a recalled entry aside for this year.
pub fn act(c: &Connection, u: &User, action: &str, y: &Year, notes: &[&str], b: &Value) -> Res<(&'static str, String)> {
    if action == "unquote" {
        let r = rows(c, y.id)?.into_iter().find(|r| r.used && Some(r.id) == b["id"].as_i64()).ok_or("That quote is not in this year")?;
        c.execute("DELETE FROM quotes WHERE id=?1", [r.id]).map_err(dberr)?;
        return Ok(("Quote removed", format!("{} from {}", r.entry, r.note)));
    }
    let e = entry(b["entry"].as_str().unwrap_or("")).ok_or("That entry is not in the library")?;
    let note = b["note"].as_str().unwrap_or("");
    let note = WORDS.iter().chain(notes).find(|n| **n == note).ok_or("That note is not in this year")?;
    let remark = b["remark"].as_str().unwrap_or("").trim();
    if remark.chars().count() > 1000 {
        return Err("The remark is longer than 1000 characters".into());
    }
    let there: Option<bool> = c.query_row("SELECT used FROM quotes WHERE year=?1 AND note=?2 AND entry=?3", params![y.id, note, e.id], |r| r.get(0)).optional().map_err(dberr)?;
    if there == Some(true) {
        return Err(format!("{} is already quoted beside {note}", e.id));
    }
    let used = action == "quote";
    // The words are kept as they were quoted, so a later version of the library does not change a working paper.
    let copy = serde_json::to_string(e).map_err(|x| x.to_string())?;
    c.execute(
        "INSERT INTO quotes(year,note,entry,used,copy,remark,by_whom,at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) \
         ON CONFLICT(year,note,entry) DO UPDATE SET used=?4,copy=?5,remark=?6,by_whom=?7,at=?8",
        params![y.id, note, e.id, used, copy, remark, u.name, now()],
    )
    .map_err(dberr)?;
    Ok(if used { ("Provision quoted", format!("{} beside {note}: {}", e.id, e.provision)) } else { ("Recalled provision put aside", format!("{} for {note}", e.id)) })
}

/// The working paper: every quoted provision with its note, words, source and the person's remark.
pub fn paper(c: &Connection, y: &Year) -> Res<Doc> {
    let all: Vec<Row> = rows(c, y.id)?.into_iter().filter(|r| r.used).collect();
    if all.is_empty() {
        return Err("No provision is quoted in this year yet".into());
    }
    let say = |text: String, style: Style| Block::Para { text, level: 0, style };
    let mut blocks = vec![
        Block::Title { text: "Working paper: provisions quoted beside the notes".into(), listed: false },
        say(format!("{}, year ended 31 March {}", y.client.name, y.year_end), Style::Centre),
        say("Summaries in simple words. The official text prevails.".into(), Style::Under),
    ];
    let mut last = "";
    for r in &all {
        let e: Entry = serde_json::from_value(r.shown["entry"].clone()).map_err(|_| "A quote could not be read")?;
        if r.note != last {
            blocks.push(Block::Heading { level: 1, text: r.note.clone() });
            last = &r.note;
        }
        blocks.push(Block::Heading { level: 2, text: format!("{} ({}, version {})", e.title, e.id, e.version) });
        blocks.push(say(e.provision.clone(), Style::Bold));
        blocks.extend(e.simple_text.iter().chain(&e.exceptions).map(|t| Block::Item { mark: "•".into(), text: t.clone(), level: 0, style: Style::Plain }));
        blocks.extend(e.links.iter().map(|l| say(format!("Source: {}\n{}", l.label, l.url), Style::Plain)));
        let text = |k: &str| r.shown[k].as_str().unwrap_or("").to_string();
        if !text("remark").is_empty() {
            blocks.push(say(format!("Remark: {}", text("remark")), Style::Plain));
        }
        blocks.push(say(format!("Quoted by {}, {}", text("by"), text("at")), Style::Italic));
    }
    Ok(Doc { blocks, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_is_whole_and_links_to_an_official_text() {
        let official = ["www.icai.org", "resource.cdn.icai.org", "egazette.gov.in", "www.incometaxindia.gov.in"];
        let ids: BTreeSet<_> = entries().iter().map(|e| &e.id).collect();
        assert_eq!((entries().len(), ids.len()), (232, 232));
        for e in entries() {
            assert!(!e.title.is_empty() && !e.provision.is_empty() && !e.simple_text.is_empty() && !e.links.is_empty(), "{}", e.id);
            assert!(e.links.iter().all(|l| l.url.strip_prefix("https://").is_some_and(|u| official.contains(&u.split('/').next().unwrap_or("")))), "{}", e.id);
        }
    }

    #[test]
    fn a_note_finds_its_own_provisions() {
        let first = |note: &str, framework: &str| {
            let mut all: Vec<_> =
                entries().iter().filter(|e| e.framework.contains(framework)).map(|e| (fit(e, note), e.id.clone(), e.title.clone())).filter(|x| x.0 >= 3).collect();
            all.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            all
        };
        for (note, framework) in [
            ("Trade receivables", "Division II"),
            ("Trade payables", "Division I"),
            ("Borrowings", "Division II"),
            ("Property, plant and equipment", "Division II"),
            ("Inventories", "Ind AS"),
            ("Leases", "Other Ind AS"),
            ("Related party disclosures", "Other Ind AS"),
            ("Accounting policies", "Other Ind AS"),
            ("Contingent liabilities and commitments", "Division II"),
            ("Debtors", "Accounting Standards"),
            ("Partners' capital account", "LLPs"),
            ("Long-term provisions", "Accounting Standards"),
            ("Revenue from operations", "Division I"),
        ] {
            let got = first(note, framework);
            println!("{note} / {framework}: {:?}", got.iter().take(4).map(|x| format!("{} {} {}", x.0, x.1, x.2)).collect::<Vec<_>>());
            if note != "Debtors" {
                assert!(!got.is_empty(), "{note}");
            }
        }
        assert!(first("Inventories", "").iter().all(|x| !x.2.contains("Trade receivables")));
    }
}
