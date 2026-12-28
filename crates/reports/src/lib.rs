//! The auditor's report with its annexures, the Board's report and the AGM notice.
//!
//! Nothing here decides for a person. The wording is built only from answers a person gave, from the confirmed opinion and
//! from the figures of the statements. An answer that is missing is listed, and shown in the draft as not yet answered.
mod auditor;
mod board;
pub mod dates;
pub mod decide;
pub mod doc;
pub mod format;
mod group;
pub mod look;
mod notice;
pub mod opinion;
pub mod pdf;
pub mod read_docx;
pub mod statements;
pub mod templates;
mod word;

use doc::Doc;
use finstruct_engine::{money::show, Books, Format, Pack, Paise};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub use pdf::pdf;
pub use word::docx;

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Yes,
    Amount,
    Count,
    Date,
    Text,
    Choice,
    /// A choice with words of its own.
    Status,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Question {
    pub key: String,
    pub kind: Kind,
    pub label: String,
    pub group: String,
    #[serde(default)]
    pub choices: Vec<(String, String)>,
    /// The choices that print the person's words, so they cannot be saved without them.
    #[serde(default)]
    pub words_for: Vec<String>,
}

/// One clause of the Companies (Auditor's Report) Order, 2020.
#[derive(Deserialize, Debug)]
pub struct Clause {
    pub key: String,
    pub clause: String,
    label: String,
    yes: String,
    no: String,
    words_for: Vec<String>,
    pub affirmative: String,
    pub negative: String,
    pub reason: Option<String>,
}

impl Clause {
    /// "vii(b)" as the Order is cited: "3(vii)(b)".
    pub fn cited(&self) -> String {
        match self.clause.split_once('(') {
            Some((main, rest)) => format!("3({main})({rest}"),
            None => format!("3({})", self.clause),
        }
    }
}

#[derive(Deserialize)]
pub struct Wording {
    pub limits: Value,
    pub questions: Vec<Question>,
    pub caro_heads: BTreeMap<String, String>,
    pub caro: Vec<Clause>,
}

pub const CARO: &str = "CARO 2020 (Annexure A)";

pub fn wording() -> &'static Wording {
    static W: OnceLock<Wording> = OnceLock::new();
    W.get_or_init(|| {
        let mut w: Wording = serde_json::from_str(include_str!("../../../data/masters/REPORTS.json")).expect("REPORTS.json is checked by the tests");
        for c in &w.caro {
            let mut choices = vec![("affirmative".to_string(), c.yes.clone()), ("negative".to_string(), c.no.clone())];
            choices.push(("not_applicable".into(), "Not applicable, for the reason below".into()));
            choices.push(("qualified".into(), "In our own words, below".into()));
            let mut words_for = c.words_for.clone();
            words_for.push("qualified".into());
            if c.reason.is_none() {
                words_for.push("not_applicable".into());
            }
            w.questions.push(Question { key: c.key.clone(), kind: Kind::Status, label: format!("{}: {}", c.cited(), c.label), group: CARO.into(), choices, words_for });
        }
        w
    })
}

pub fn question(key: &str) -> Option<&'static Question> {
    wording().questions.iter().find(|q| q.key == key)
}

/// "2026-05-16" or "16-05-2026" as a date that exists.
pub fn date(text: &str) -> Option<(i32, u32, u32)> {
    let p: Vec<&str> = text.trim().split(['-', '/', '.']).collect();
    let [a, b, c] = p[..] else { return None };
    let (y, m, d) = if a.len() == 4 { (a, b, c) } else { (c, b, a) };
    if y.len() != 4 {
        return None;
    }
    let (y, m, d): (i32, u32, u32) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    ((1..=12).contains(&m) && d >= 1 && d <= days[m as usize - 1]).then_some((y, m, d))
}

pub const UDIN: &str = "UDIN:";

/// A UDIN as ICAI makes it: two digits of the year, six of the membership number, six letters or digits and four
/// digits. `member` is the membership number of the person who signs, `from` the year in which the audited year ends.
pub fn udin(text: &str, member: &str, from: i32) -> Result<String, String> {
    let t: String = text.chars().filter(|c| !c.is_whitespace() && *c != '-').flat_map(char::to_uppercase).collect();
    let digits = |r: std::ops::Range<usize>| t.get(r).is_some_and(|p| p.bytes().all(|b| b.is_ascii_digit()));
    if t.len() != 18 || !t.bytes().all(|b| b.is_ascii_alphanumeric()) || !digits(0..8) || !digits(14..18) {
        return Err("A UDIN has 18 characters: 2 digits for the year, 6 for the membership number, 6 letters or digits, then 4 digits".into());
    }
    if !member.is_empty() && t[2..8] != format!("{member:0>6}") {
        return Err(format!("This UDIN is for membership number {}, but {member:0>6} signs this year", &t[2..8]));
    }
    if t[..2].parse::<i32>().is_ok_and(|y| y < from % 100) {
        return Err(format!("This UDIN was made in 20{}, before the year ended on 31 March {from}", &t[..2]));
    }
    Ok(t)
}

/// Days since a fixed day, to count between two dates.
pub fn day_number((y, m, d): (i32, u32, u32)) -> i64 {
    let (y, m) = if m > 2 { (y as i64, m as i64) } else { (y as i64 - 1, m as i64 + 12) };
    365 * y + y / 4 - y / 100 + y / 400 + (153 * (m - 3) + 2) / 5 + d as i64
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday", "Monday"];

pub fn long_date(d: (i32, u32, u32)) -> String {
    format!("{} {} {}", d.2, MONTHS[d.1 as usize - 1], d.0)
}
fn week_date(d: (i32, u32, u32)) -> String {
    format!("{}, {}", DAYS[day_number(d).rem_euclid(7) as usize], long_date(d))
}

/// Checks an answer and puts it in the form it is stored in: a yes or no, paise, a whole number, an ISO date, words, or a
/// choice with its words.
pub fn clean(q: &Question, v: &Value) -> Result<Value, String> {
    let text = v.as_str().map(|s| s.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect::<String>().trim().to_string());
    let long = |t: &str| if t.chars().count() > 20_000 { Err("That is too long".to_string()) } else { Ok(()) };
    match q.kind {
        Kind::Yes => v.as_bool().map(Value::from).ok_or("Choose yes or no".into()),
        Kind::Amount => {
            let p = finstruct_engine::money::parse_amount(text.as_deref().filter(|t| !t.is_empty()).ok_or("Enter an amount")?)?;
            if p < 0 && q.key != "reserves_surplus" {
                return Err("This cannot be negative".into());
            }
            Ok(p.into())
        }
        Kind::Count => text.and_then(|t| t.parse::<u32>().ok()).filter(|n| *n < 10_000).map(Value::from).ok_or("Enter a whole number".into()),
        Kind::Date => text.as_deref().and_then(date).map(|(y, m, d)| format!("{y:04}-{m:02}-{d:02}").into()).ok_or("Enter a date like 16-05-2026".into()),
        Kind::Text => {
            let t = text.filter(|t| !t.is_empty()).ok_or("Enter an answer")?;
            long(&t)?;
            Ok(t.into())
        }
        Kind::Choice => q.choices.iter().find(|c| Some(&c.0) == text.as_ref()).map(|c| c.0.clone().into()).ok_or("Choose one of the answers".into()),
        Kind::Status => {
            let s = v["status"].as_str().unwrap_or("");
            if !q.choices.iter().any(|c| c.0 == s) {
                return Err("Choose one of the answers".into());
            }
            let words = v["words"].as_str().unwrap_or("").replace("\r\n", "\n").trim().to_string();
            long(&words)?;
            if words.is_empty() && q.words_for.iter().any(|w| w == s) {
                return Err("This answer prints your words in the report. Enter them".into());
            }
            Ok(serde_json::json!({"status": s, "words": words}))
        }
    }
}

/// What the reports are built from.
pub struct Given<'a> {
    pub books: &'a Books,
    pub pack: &'a Pack,
    /// COMPANY, SECTION8, LLP, PARTNERSHIP, TRUST, NPO, AOP_BOI or PROPRIETORSHIP.
    pub entity: &'a str,
    pub answers: &'a BTreeMap<String, Value>,
    /// The opinion as the reviewer confirmed it.
    pub opinion: Option<&'a opinion::Decision>,
    /// On the parent's own year: the group it stands in, where that year is open.
    pub family: Option<&'a finstruct_engine::group::Printed>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Gap {
    /// The question to answer, when one answer closes the gap.
    pub key: Option<String>,
    pub label: String,
}

/// An answer that the figures or another answer speak against.
#[derive(Serialize, Clone, Debug)]
pub struct Conflict {
    pub id: String,
    pub text: String,
    /// Why the person keeps the answer.
    pub why: Option<String>,
    /// "": a reason closes it. "print": two papers of the year contradict each other, so the reason is printed in
    /// the report, where a reader finds both. "fix": only another answer closes it.
    pub rule: &'static str,
}

impl Conflict {
    pub fn open(&self) -> bool {
        self.why.is_none() || self.rule == "fix"
    }
}

#[derive(Serialize)]
pub struct Report {
    pub kind: &'static str,
    pub title: &'static str,
    /// Why this report is not written for this client.
    pub not_needed: Option<String>,
    pub doc: Doc,
    pub gaps: Vec<Gap>,
    pub conflicts: Vec<Conflict>,
    /// The questions this report read, in the order it read them, and whether it can do without the answer.
    pub asked: Vec<(String, bool)>,
}

pub const KINDS: [(&str, &str); 3] = [("auditor", "Independent Auditor's Report"), ("board", "Board's Report"), ("notice", "AGM Notice")];

pub fn build(g: &Given, kind: &str) -> Option<Report> {
    build_with(g, kind, None)
}

/// The report in the program's own words, without any other wording.
pub fn standard(g: &Given, kind: &str) -> Option<Doc> {
    let none = g.answers.iter().filter(|a| !a.0.starts_with("own.")).map(|(k, v)| (k.clone(), v.clone())).collect();
    build(&Given { answers: &none, ..*g }, kind).map(|r| r.doc)
}

/// The report with a format of the office's own.
pub fn build_with(g: &Given, kind: &str, chosen: Option<&format::Chosen>) -> Option<Report> {
    let (kind, title) = *KINDS.iter().find(|k| k.0 == kind)?;
    let f = Facts::new(g);
    let not_needed = decide::not_needed(&f, kind);
    let mut doc = Doc::default();
    if not_needed.is_none() {
        match kind {
            "auditor" => auditor::write(&f, &mut doc),
            "board" => board::write(&f, &mut doc),
            _ => notice::write(&f, &mut doc),
        }
        let fields = chosen.map(|_| format::Fields::of(g)).unwrap_or_default();
        f.gaps.borrow_mut().extend(format::apply(&mut doc, kind, g.answers, chosen, &fields));
    }
    let conflicts = if not_needed.is_none() { decide::conflicts(&f, kind) } else { vec![] };
    let mut gaps: Vec<Gap> = Vec::new();
    for x in f.gaps.into_inner() {
        if !gaps.contains(&x) {
            gaps.push(x);
        }
    }
    Some(Report { kind, title, not_needed, doc, gaps, conflicts, asked: f.asked.into_inner() })
}

pub const GAP: &str = "[Not yet answered: ";

/// Reads the answers, and keeps a list of what was asked for and what was missing.
pub(crate) struct Facts<'a> {
    pub g: &'a Given<'a>,
    pub decisions: Vec<decide::Decision>,
    pub gaps: RefCell<Vec<Gap>>,
    pub asked: RefCell<Vec<(String, bool)>>,
}

impl<'a> Facts<'a> {
    fn new(g: &'a Given<'a>) -> Self {
        let mut f = Facts { g, decisions: vec![], gaps: Default::default(), asked: Default::default() };
        f.decisions = decide::decide(g);
        f
    }
    fn note(&self, key: &str, optional: bool) {
        debug_assert!(question(key).is_some(), "{key} is not in REPORTS.json");
        let mut a = self.asked.borrow_mut();
        match a.iter_mut().find(|x| x.0 == key) {
            Some(x) => x.1 &= optional,
            None => a.push((key.into(), optional)),
        }
    }
    /// An answer the report can do without.
    pub fn may(&self, key: &str) -> Option<&'a Value> {
        self.note(key, true);
        self.g.answers.get(key)
    }
    pub fn may_text(&self, key: &str) -> Option<String> {
        self.may(key).and_then(Value::as_str).map(Into::into)
    }
    pub fn yes(&self, key: &str) -> Option<bool> {
        self.g.answers.get(key).and_then(Value::as_bool)
    }
    /// An amount a person gave, in paise. It decides something and is not printed.
    pub fn sum(&self, key: &str) -> Option<Paise> {
        self.g.answers.get(key).and_then(Value::as_i64)
    }
    pub fn gap(&self, label: impl Into<String>) -> String {
        let label = label.into();
        self.gaps.borrow_mut().push(Gap { key: None, label: label.clone() });
        format!("{GAP}{label}]")
    }
    /// An answer the report needs: the answer, or the gap that stands in its place.
    pub fn need(&self, key: &str) -> Result<&'a Value, String> {
        self.note(key, false);
        self.g.answers.get(key).ok_or_else(|| {
            let label = question(key).map_or(key, |q| &q.label).to_string();
            self.gaps.borrow_mut().push(Gap { key: Some(key.into()), label: label.clone() });
            format!("{GAP}{label}]")
        })
    }
    pub fn text(&self, key: &str) -> String {
        match self.need(key) {
            Ok(Value::String(s)) => s.clone(),
            Ok(v) => v.to_string(),
            Err(gap) => gap,
        }
    }
    /// The same, for the end of a sentence.
    pub fn phrase(&self, key: &str) -> String {
        self.text(key).trim_end_matches('.').into()
    }
    pub fn date(&self, key: &str) -> String {
        self.need(key).map_or_else(|e| e, |v| v.as_str().and_then(date).map(long_date).unwrap_or_default())
    }
    pub fn week_date(&self, key: &str) -> String {
        self.need(key).map_or_else(|e| e, |v| v.as_str().and_then(date).map(week_date).unwrap_or_default())
    }
    pub fn day(&self, key: &str) -> Option<(i32, u32, u32)> {
        self.g.answers.get(key).and_then(Value::as_str).and_then(date)
    }
    /// The choice and its words. A gap comes back as words without a choice.
    pub fn status(&self, key: &str) -> (&'a str, String) {
        match self.need(key) {
            Ok(v) => (v["status"].as_str().unwrap_or(""), v["words"].as_str().unwrap_or("").into()),
            Err(gap) => ("", gap),
        }
    }
    /// A standard sentence when the answer is "none", otherwise the person's words.
    pub fn none_or(&self, key: &str, none: &str) -> String {
        let (s, words) = self.status(key);
        if s == "none" {
            none.into()
        } else {
            words
        }
    }
    /// What the program worked out about this client. An open decision is a gap, with the questions that close it.
    pub fn decided(&self, name: &str) -> Option<bool> {
        let d = self.decisions.iter().find(|d| d.name == name)?;
        if d.yes.is_none() {
            for k in &d.missing {
                let _ = self.need(k);
            }
            if d.missing.is_empty() {
                self.gap(format!("{}: {}", d.title, d.why));
            }
        }
        d.yes
    }

    // ---- the client
    pub fn company(&self) -> &str {
        &self.g.books.company
    }
    pub fn is_company(&self) -> bool {
        matches!(self.g.entity, "COMPANY" | "SECTION8")
    }
    pub fn ind_as(&self) -> bool {
        self.g.books.format == Format::Div2
    }
    pub fn listed(&self) -> bool {
        self.public() && self.need("is_listed").is_ok_and(|v| *v == Value::Bool(true))
    }
    pub fn public(&self) -> bool {
        self.is_company() && self.need("is_public").is_ok_and(|v| *v == Value::Bool(true))
    }
    pub fn year_end(&self) -> String {
        format!("31 March {}", self.g.books.year_end)
    }
    pub fn fy(&self, back: i32) -> String {
        let y = self.g.books.year_end - back;
        format!("{}-{:02}", y - 1, y % 100)
    }
    /// "Company", "Firm" and the rest, as the report calls the client.
    pub fn noun(&self) -> &'static str {
        if self.g.books.group.is_some() {
            return "Group";
        }
        match self.g.entity {
            "COMPANY" | "SECTION8" => "Company",
            "LLP" => "LLP",
            "PARTNERSHIP" => "Firm",
            "TRUST" => "Trust",
            "NPO" => "Organisation",
            "AOP_BOI" => "Association",
            _ => "Entity",
        }
    }
    pub fn addressee(&self) -> &'static str {
        match self.g.entity {
            "COMPANY" | "SECTION8" | "AOP_BOI" => "Members",
            "LLP" | "PARTNERSHIP" => "Partners",
            "TRUST" => "Trustees",
            // The report on a society goes to those who appoint the auditor.
            "NPO" if self.g.books.new_layout() => "Members",
            "NPO" => "Managing Committee",
            _ => "Proprietor",
        }
    }
    /// Who answers for the statements (SA 700). An association whose office bearers sign has a committee that does.
    pub fn in_charge(&self) -> &'static str {
        let office = ["sign.first", "sign.second"].iter().filter_map(|k| self.g.books.facts.get(*k)).map(|t| t.to_lowercase()).collect::<String>();
        let bearer = ["president", "chair", "secretary", "treasurer", "committee"].iter().any(|w| office.contains(w));
        if self.g.entity == "NPO" || self.g.entity == "AOP_BOI" && self.g.books.new_layout() && bearer {
            "Managing Committee"
        } else {
            self.addressee()
        }
    }
    /// True only when a person said so. No figures for last year may also mean that they were never imported.
    pub fn first_year(&self) -> bool {
        self.g.books.no_last_year() && self.need("first_year").is_ok_and(|v| *v == Value::Bool(true))
    }
    pub fn first_year_words(&self) -> String {
        let what = if matches!(self.g.entity, "COMPANY" | "SECTION8" | "LLP") { "incorporation" } else { "formation" };
        format!(
            "This being the first financial year of the {} since its {what} on {}, no comparative figures for the previous year are presented.",
            self.noun(),
            self.date("formation_date")
        )
    }
    pub fn has_cash_flow(&self) -> bool {
        self.g.books.cash_flow_left_out().is_none() && !self.g.pack.cfs.lines.is_empty()
    }
    /// The name of a statement of this year, as it is headed. Section 2(40)(ii) gives a company that is not for
    /// profit an income and expenditure account.
    pub fn result_title(&self) -> &str {
        if self.section8() {
            Format::Npo.result_title()
        } else {
            self.g.books.result_title()
        }
    }
    pub fn section8(&self) -> bool {
        self.g.entity == "SECTION8"
    }
    /// What the year left: a surplus or deficit where nobody takes a profit.
    pub fn gain(&self) -> &'static str {
        match (self.section8() || self.g.books.surplus(), self.profit() < 0) {
            (true, false) => "surplus",
            (true, true) => "deficit",
            (false, false) => "profit",
            (false, true) => "loss",
        }
    }
    pub fn profit(&self) -> Paise {
        self.g.pack.cy("pl.pat")
    }
    pub fn figure(&self, key: &str) -> Option<[Option<Paise>; 2]> {
        self.g.pack.sheets().find_map(|s| s.get(key)).map(|l| [l.cy, l.py])
    }
    /// An amount as printed in the unit of the statements.
    pub fn amount(&self, v: Paise) -> String {
        let h = self.g.books.unit.hundredths(v);
        if h == 0 {
            "-".into()
        } else {
            show(h)
        }
    }
    /// "₹ 10.13 crore".
    pub fn money(&self, v: Paise) -> String {
        let word = self.g.books.unit.label().trim_start_matches('₹');
        format!("₹ {}{word}", show(self.g.books.unit.hundredths(v)))
    }
}

/// The lines of an answer that has several.
pub(crate) fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(Into::into).collect()
}

/// Splits an answer at lines of three or more hyphens.
pub(crate) fn blocks(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for l in text.lines() {
        if l.trim().len() >= 3 && l.trim().chars().all(|c| c == '-') {
            out.push(String::new());
        } else if let Some(last) = out.last_mut() {
            last.push_str(l);
            last.push('\n');
        }
    }
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// The items of an answer. Without a line of hyphens each line is an item, unless the second line names a resolution.
pub(crate) fn items(text: &str) -> Vec<String> {
    let b = blocks(text);
    let l = lines(text);
    if b.len() == 1 && l.len() > 1 && resolution_kind(&l[1]).is_none() {
        return l;
    }
    b
}

pub(crate) fn resolution_kind(line: &str) -> Option<&'static str> {
    match line.trim().trim_end_matches(':').trim().to_lowercase().as_str() {
        "special resolution" => Some("Special"),
        "ordinary resolution" => Some("Ordinary"),
        _ => None,
    }
}

/// "a, b and c".
pub(crate) fn and(list: &[String]) -> String {
    match list {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

pub(crate) fn ordinal(n: u64) -> String {
    let end = if (10..=20).contains(&(n % 100)) { "th" } else { ["th", "st", "nd", "rd"].get((n % 10) as usize).copied().unwrap_or("th") };
    format!("{n}{end}")
}
