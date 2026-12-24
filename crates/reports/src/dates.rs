//! The dates that the law sets for a client after the year end. They inform and warn; they decide nothing. The list is
//! `data/masters/DATES.json`, and each row names its law and the page where it was read.
use crate::{date, day_number, Given};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

pub type Day = (i32, u32, u32);

/// A fixed day of the year in which the financial year ends, or so many months, days or clear days from another date.
#[derive(Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    pub day: Option<(u32, u32)>,
    pub after: String,
    pub before: String,
    pub months: u32,
    pub days: i64,
    pub clear: i64,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Extension {
    pub year_end: i32,
    pub date: String,
    /// Only the additional fee is waived until then. The day in the Act stays.
    pub fee_only: bool,
    pub source: String,
    pub url: String,
}

#[derive(Deserialize, Debug)]
pub struct Row {
    pub id: String,
    pub entities: Vec<String>,
    pub law: String,
    pub what: String,
    pub condition: String,
    /// first, not_first, meeting, opc, or empty for every client of these entities.
    pub when: String,
    pub rule: Rule,
    /// The answer that holds the date a person entered.
    pub against: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub extended: Vec<Extension>,
    pub source: String,
    pub url: String,
    pub checked_on: String,
}

#[derive(Deserialize)]
pub struct Dates {
    pub rows: Vec<Row>,
    pub not_listed: String,
}

pub fn all() -> &'static Dates {
    static ALL: OnceLock<Dates> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/DATES.json")).expect("DATES.json is checked by the tests"))
}

#[derive(Serialize, Clone, Debug)]
pub struct Due {
    pub id: String,
    pub law: String,
    pub what: String,
    pub condition: String,
    /// The day in the Act, or none while the date it counts from is not entered.
    pub due: Option<String>,
    /// The last day after an extension, when there is one.
    pub extended: Option<Extension>,
    /// Said when the day rests on a date that nobody entered yet.
    pub assumed: Option<String>,
    pub entered: Option<String>,
    /// How many days the entered date is late. Nothing when it is in time or not entered.
    pub late: Option<i64>,
    /// Days from today to the last day. Below zero when it has passed.
    pub left: Option<i64>,
    pub source: String,
    pub url: String,
    pub checked_on: String,
}

fn length(y: i32, m: u32) -> u32 {
    (28..=31).rev().find(|d| date(&format!("{y:04}-{m:02}-{d:02}")).is_some()).unwrap_or(28)
}
/// So many months later, on the last day of the month when the day does not exist: 31 March and six months is 30 September.
pub fn add_months((y, m, d): Day, n: u32) -> Day {
    let at = m - 1 + n;
    let (y, m) = (y + (at / 12) as i32, at % 12 + 1);
    (y, m, d.min(length(y, m)))
}
pub fn add_days((mut y, mut m, d): Day, n: i64) -> Day {
    let mut d = i64::from(d) + n;
    while d < 1 {
        (y, m) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
        d += i64::from(length(y, m));
    }
    while d > i64::from(length(y, m)) {
        d -= i64::from(length(y, m));
        (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    }
    (y, m, d as u32)
}
fn iso((y, m, d): Day) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

/// The dates of one client year.
pub fn dates(g: &Given, today: Day) -> Vec<Due> {
    let close: Day = (g.books.year_end, 3, 31);
    let end = iso(close);
    let given = |k: &str| g.answers.get(k).and_then(Value::as_str).and_then(date);
    let yes = |k: &str| g.answers.get(k).and_then(Value::as_bool);
    // Figures of last year mean that it is not the first year. Without them only a person can say.
    let first = if g.books.no_last_year() { yes("first_year") } else { Some(false) };
    let opc = if g.entity == "COMPANY" { yes("is_opc") } else { Some(false) };
    let shows = |w: &str| match w {
        "first" => first != Some(false) && opc != Some(true),
        "not_first" => first != Some(true) && opc != Some(true),
        "meeting" => opc != Some(true),
        "opc" => opc != Some(false),
        _ => true,
    };
    let last_meeting = add_months(close, if first == Some(true) { 9 } else { 6 });
    all()
        .rows
        .iter()
        .filter(|r| r.entities.iter().any(|e| e == g.entity) && shows(&r.when))
        .filter(|r| r.from.as_ref().is_none_or(|f| *f <= end) && r.to.as_ref().is_none_or(|t| *t >= end))
        .map(|r| {
            let mut assumed = None;
            let base = match format!("{}{}", r.rule.after, r.rule.before).as_str() {
                "agm" => given("agm_date").or_else(|| {
                    assumed = Some("The meeting date is not entered, so this counts from the last day for the meeting".to_string());
                    Some(last_meeting)
                }),
                "previous_agm" => given("previous_agm_date").or_else(|| {
                    assumed = Some("Enter the date of the last annual general meeting on R4".to_string());
                    None
                }),
                _ => Some(close),
            };
            let due = match r.rule.day {
                Some((m, d)) => Some((close.0, m, d)),
                None => base.map(|b| if r.rule.clear > 0 { add_days(b, -r.rule.clear - 1) } else { add_days(add_months(b, r.rule.months), r.rule.days) }),
            };
            let extended = r.extended.iter().find(|x| x.year_end == close.0 && due.is_some_and(|d| date(&x.date).is_some_and(|e| day_number(e) > day_number(d)))).cloned();
            let last = extended.as_ref().and_then(|x| date(&x.date)).or(due);
            let entered = r.against.as_deref().and_then(given);
            Due {
                id: r.id.clone(),
                law: r.law.clone(),
                what: r.what.clone(),
                condition: r.condition.clone(),
                late: entered.zip(last).map(|(e, l)| day_number(e) - day_number(l)).filter(|n| *n > 0),
                left: last.map(|l| day_number(l) - day_number(today)),
                due: due.map(iso),
                entered: entered.map(iso),
                extended,
                assumed,
                source: r.source.clone(),
                url: r.url.clone(),
                checked_on: r.checked_on.clone(),
            }
        })
        .collect()
}

/// Said when a law has no row for this year.
pub fn not_listed(g: &Given) -> Option<&'static str> {
    let end = iso((g.books.year_end, 3, 31));
    let tax = |r: &&Row| r.law.starts_with("Income-tax") && r.from.as_ref().is_none_or(|f| *f <= end) && r.to.as_ref().is_none_or(|t| *t >= end);
    all().rows.iter().find(tax).is_none().then_some(all().not_listed.as_str())
}
