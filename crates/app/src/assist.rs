//! What the assistant and the Help screen know: the help text, the reference library, the masters and the open year.
//! It only reads. Every passage is shown as it stands, with its source.
use crate::model::{Cache, Gate, Res, Stage, Year};
use crate::{policies, reports, study};
use finstruct_agents::answer::{answer, Passage};
use finstruct_engine::{build, money::show, Format, RowKind};
use finstruct_reports::{dates, wording};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock, PoisonError};

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub what: String,
    pub steps: Vec<String>,
    pub tips: Vec<String>,
    /// Words that people use for it, for the search and for the library entry on the hover card.
    pub subjects: Vec<String>,
    pub picture: String,
}
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Walk {
    pub key: String,
    pub entity: String,
    pub division: String,
    pub title: String,
    pub lead: String,
    pub steps: Vec<Step>,
}
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub screen: String,
    pub text: String,
    #[serde(default)]
    pub picture: Option<String>,
}
#[derive(Deserialize, Serialize, Debug)]
pub struct Help {
    pub screens: BTreeMap<String, Screen>,
    pub walks: Vec<Walk>,
}

pub fn help() -> &'static Help {
    static ALL: OnceLock<Help> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../../../data/help/HELP.json")).expect("HELP.json is checked by the tests"))
}

const NAMES: [(&str, &str); 27] = [
    ("H1", "Home"),
    ("C1", "Client master"),
    ("C2", "Trial balance import"),
    ("C3", "Branches"),
    ("C4", "Group"),
    ("M1", "Mapping"),
    ("W1", "Working trial balance"),
    ("W2", "Workings"),
    ("M2", "Adjustments"),
    ("N1", "Notes"),
    ("N2", "Accounting policies"),
    ("F1", "Balance sheet"),
    ("F2", "Profit and loss"),
    ("F3", "Cash flow"),
    ("F4", "Changes in equity"),
    ("F5", "Ratios"),
    ("R1", "Reports"),
    ("R2", "Auditor's report"),
    ("R3", "Board's report"),
    ("R4", "AGM notice"),
    ("O1", "Files"),
    ("G1", "Agent run"),
    ("G2", "Review and lock"),
    ("L1", "Reference library"),
    ("S1", "Settings"),
    ("T1", "Test tracker"),
    ("H2", "Help"),
];
fn name(code: &str) -> &'static str {
    NAMES.iter().find(|n| n.0 == code).map_or("", |n| n.1)
}
fn day(iso: &str) -> String {
    iso.split('-').rev().collect::<Vec<_>>().join("-")
}

/// The help of every screen and every walk. A tip stands on its own, because each one answers a question.
fn from_help() -> Vec<Passage> {
    let mut out = Vec::new();
    for (code, s) in &help().screens {
        let at = Passage {
            kind: "help",
            title: name(code).into(),
            source: format!("Help, {code} {}", name(code)),
            screen: Some(code.clone()),
            words: s.subjects.join(";"),
            weight: 100,
            ..Default::default()
        };
        out.push(Passage { text: s.what.clone(), points: s.steps.clone(), ..at.clone() });
        // A tip or a step comes first when it holds the words, and the other steps stand under it.
        for (list, weight) in [(&s.steps, 108), (&s.tips, 104)] {
            out.extend(list.iter().map(|t| Passage { text: t.clone(), points: s.steps.iter().filter(|x| *x != t).cloned().collect(), weight, ..at.clone() }));
        }
    }
    for w in &help().walks {
        out.push(Passage {
            kind: "help",
            title: format!("A full year for: {}", w.title),
            text: w.lead.clone(),
            points: w.steps.iter().map(|s| format!("{}: {}", s.screen, s.text)).collect(),
            source: format!("Help, walk-through: {}", w.title),
            screen: Some("H2".into()),
            words: format!("prepare statements for {};steps for {}", w.title, w.title),
            weight: 92,
            ..Default::default()
        });
    }
    out
}

/// The library and the masters. With a year open, the framework of the client comes first.
fn from_masters(y: Option<&Year>) -> Vec<Passage> {
    let mut out: Vec<Passage> = study::entries()
        .iter()
        .map(|e| Passage {
            kind: "library",
            title: e.title.clone(),
            text: e.simple_text.join(" "),
            points: e.exceptions.clone(),
            source: format!("Reference library, {}: {}", e.id, e.provision),
            screen: Some("L1".into()),
            entry: Some(e.id.clone()),
            words: e.supports.iter().chain(&e.heads).chain([&e.provision]).cloned().collect::<Vec<_>>().join(";"),
            weight: match y {
                Some(y) if study::suits(e, y) => 100,
                Some(_) => 72,
                None => 94,
            },
        })
        .collect();
    let ind = y.is_none_or(|y| y.kind() == Format::Div2);
    out.extend(policies::texts(ind).into_iter().map(|(title, text, source)| Passage {
        kind: "policy",
        title: format!("Accounting policy: {title}"),
        text,
        source: format!("Accounting policies on N2, based on {source}"),
        screen: Some("N2".into()),
        weight: 98,
        ..Default::default()
    }));
    out.extend(wording().questions.iter().map(|q| Passage {
        kind: "question",
        title: q.label.clone(),
        text: format!("The reports ask for this, under {}.", q.group),
        source: "Questions of the reports, R1 to R4".into(),
        screen: Some(if q.key.starts_with("caro") { "R2" } else { "R1" }.into()),
        weight: 74,
        ..Default::default()
    }));
    if y.is_none() {
        out.extend(dates::all().rows.iter().map(|r| {
            let more = r
                .extended
                .iter()
                .map(|x| format!("For the year ended 31-03-{}: {} {}. {}", x.year_end, if x.fee_only { "no extra fee up to" } else { "extended to" }, day(&x.date), x.source));
            Passage {
                kind: "date",
                title: r.what.clone(),
                text: match r.rule.day {
                    Some((m, d)) => format!("Last day: {d:02}-{m:02} after the year end. {}.", r.condition),
                    None => format!("{}.", r.condition),
                },
                points: more.collect(),
                source: r.source.clone(),
                screen: Some("R1".into()),
                words: "due date;last day;filing;deadline;held".into(),
                weight: 114,
                ..Default::default()
            }
        }));
    }
    out
}

/// What the open year says about itself: the next step, the open checks, its dates and the lines of its statements.
fn from_year(c: &Connection, y: &Year, cache: &mut Cache) -> Res<Vec<Passage>> {
    let whose = format!("{}, year ended 31-03-{}", y.client.name, y.year_end);
    let (stage, gates) = (y.stage(c)?, y.gates(c, cache)?);
    let open: Vec<&Gate> = gates.iter().filter(|g| !g.ok).collect();
    let mut out = vec![Passage {
        kind: "next",
        title: "What is next for this client".into(),
        text: format!("{}.{}", stage.next.trim_end_matches('.'), if stage.with == "nobody" { String::new() } else { format!(" This waits for the {}.", stage.with) }),
        points: open.iter().map(|g| format!("{}: {}", g.label, g.result)).collect(),
        source: format!("The checks of {whose}"),
        screen: Some(stage.screen.into()),
        words: "next step;what is left;what is pending;still open;open checks;status;stage;why can I not sign;cannot lock;who has to act".into(),
        weight: 125,
        ..Default::default()
    }];
    out.extend(gates.iter().map(|g| Passage {
        kind: "check",
        title: format!("Check: {}", g.label),
        text: format!("{}: {}", if g.ok { "Passed" } else { "Open" }, g.result),
        source: format!("The checks of {whose}"),
        screen: Some(g.screen.into()),
        words: "check".into(),
        weight: 88,
        ..Default::default()
    }));
    if !y.mapped() {
        return Ok(out);
    }
    for d in reports::due(c, y)?.into_iter().filter(|d| d.own.as_ref().is_none_or(|o| o.status == "approved")) {
        let last = d.extended.as_ref().map(|x| format!(" {} {}.", if x.fee_only { "No extra fee up to" } else { "Extended to" }, day(&x.date))).unwrap_or_default();
        out.push(Passage {
            kind: "date",
            title: d.what,
            text: match &d.due {
                Some(t) => format!("Last day: {}.{last} {}.", day(t), d.condition),
                None => format!("{}. {}.", d.assumed.clone().unwrap_or_default(), d.condition),
            },
            points: d
                .assumed
                .filter(|_| d.due.is_some())
                .into_iter()
                .chain(d.extended.map(|x| x.source))
                .chain(d.changes.iter().filter(|o| o.status == "approved").map(|o| format!("Changed by the office to {}. {}", day(&o.date), o.source)))
                .collect(),
            source: d.source,
            screen: Some("R1".into()),
            words: "due date;last day;filing;deadline;held".into(),
            weight: 118,
            ..Default::default()
        });
    }
    let pack = build(&y.books());
    let amount = |v: Option<i64>| v.map(|v| if v < 0 { format!("₹ ({})", show(-v)) } else { format!("₹ {}", show(v)) });
    let mut seen = std::collections::HashSet::new();
    for s in [&pack.bs, &pack.pl, &pack.oci, &pack.cfs] {
        let on = if s.id == "bs" { "at" } else { "for the year ended" };
        let screen = match s.id.as_str() {
            "bs" => "F1",
            "cf" => "F3",
            _ => "F2",
        };
        // One caption split over several lines, such as "Trade payables: others", is asked about as one figure too.
        let mut split: Vec<(&str, i64, Option<i64>, usize)> = Vec::new();
        for l in s.lines.iter().filter(|l| l.kind == RowKind::Line) {
            let (Some((name, _)), Some(v)) = (l.label.split_once(": "), l.cy) else { continue };
            match split.iter_mut().find(|x| x.0 == name) {
                Some(x) => (x.1, x.2, x.3) = (x.1 + v, x.2.zip(l.py).map(|(a, b)| a + b), x.3 + 1),
                None => split.push((name, v, l.py, 1)),
            }
        }
        for (name, now, last, _) in split.into_iter().filter(|x| x.3 > 1 && s.id != "cf") {
            let last = amount(last).map_or("Last year is not entered".into(), |v| format!("Last year: {v}"));
            out.push(Passage {
                kind: "figure",
                title: name.into(),
                text: format!("{name}, total: {} {on} 31-03-{}. {last}.", amount(Some(now)).unwrap_or_default(), y.year_end),
                source: format!("{}{whose}", s.title),
                screen: Some(screen.into()),
                words: "amount;figure;value;total;balance;last year;this year;client".into(),
                weight: 130,
                ..Default::default()
            });
        }
        let mut group = "";
        for (i, l) in s.lines.iter().enumerate() {
            if matches!(l.kind, RowKind::Section | RowKind::Group) {
                group = &l.label;
                // A caption with several lines below it, such as trade payables, is asked about as one figure.
                let below: Vec<_> = s.lines[i + 1..].iter().take_while(|x| x.kind == RowKind::Line).collect();
                let sum = |v: fn(&&finstruct_engine::Line) -> Option<i64>| below.iter().map(v).sum::<Option<i64>>();
                if let (true, true, Some(now)) = (s.id != "cf", below.len() > 1, sum(|x| x.cy)) {
                    let last = amount(sum(|x| x.py)).map_or("Last year is not entered".into(), |v| format!("Last year: {v}"));
                    out.push(Passage {
                        kind: "figure",
                        title: l.label.clone(),
                        text: format!("{}: {} {on} 31-03-{}. {last}.", l.label, amount(Some(now)).unwrap_or_default(), y.year_end),
                        source: format!("{}{whose}", s.title),
                        screen: Some(screen.into()),
                        words: "amount;figure;value;total;balance;last year;this year;client".into(),
                        weight: 128,
                        ..Default::default()
                    });
                }
                continue;
            }
            let (Some(now), true) = (amount(l.cy), seen.insert((s.id.clone(), l.key.clone()))) else { continue };
            let last = amount(l.py).map_or("Last year is not entered".into(), |v| format!("Last year: {v}"));
            out.push(Passage {
                kind: "figure",
                title: if s.id == "cf" { format!("{} in the cash flow", l.label) } else { l.label.clone() },
                text: format!("{}: {now} {on} 31-03-{}. {last}.", l.label, y.year_end),
                source: format!("{}, {}{whose}", s.title, if group.is_empty() || group == l.label { String::new() } else { format!("under {group}, ") }),
                screen: Some(screen.into()),
                words: format!("{group};amount;figure;value;{}total;last year;this year;client", if s.id == "bs" { "balance;" } else { "" }),
                weight: 125,
                ..Default::default()
            });
        }
    }
    Ok(out)
}

/// Answers a typed question.
pub fn ask(c: &Connection, year: Option<&Year>, question: &str, cache: &mut Cache) -> Res<Value> {
    let q = question.trim();
    if q.is_empty() || q.chars().count() > 300 {
        return Err("Type a question of up to 300 characters".into());
    }
    let mut all = from_help();
    all.extend(from_masters(year));
    if let Some(y) = year {
        all.extend(from_year(c, y, cache)?);
    }
    all.extend(crate::learn::passages(c, year.map(|y| y.client.id))?);
    let a = answer(q, &all);
    let mut out = json!(a);
    if !a.known {
        out["says"] = json!("I do not know. Nothing in the help, the library or this client answers that. Try fewer or other words, or ask the reviewer.");
    }
    Ok(out)
}

/// For the card beside the menu: the next step of this client on each screen, and a library entry that fits the screen.
pub fn hints(y: &Year, gates: &[Gate], stage: &Stage) -> Value {
    type Fits = HashMap<(&'static str, i32), Vec<(String, Value)>>;
    static FITS: Mutex<Option<Fits>> = Mutex::new(None);
    let mut kept = FITS.lock().unwrap_or_else(PoisonError::into_inner);
    let fits = kept.get_or_insert_with(HashMap::new).entry((y.kind().name(), y.year_end)).or_insert_with(|| {
        help()
            .screens
            .iter()
            .map(|(code, s)| (code.clone(), study::best(y, &s.subjects).map_or(Value::Null, |e| json!({"id": e.id, "title": e.title, "provision": e.provision}))))
            .collect()
    });
    let mut out = serde_json::Map::new();
    for (code, entry) in fits.iter() {
        let next = if stage.screen == code { Some(stage.next.clone()) } else { gates.iter().find(|g| !g.ok && g.screen == code).map(|g| format!("{}: {}", g.label, g.result)) };
        out.insert(code.clone(), json!({"next": next, "entry": entry}));
    }
    Value::Object(out)
}
