//! Ratios: the ones Schedule III lists, the ones the auditor looks at for CARO, and the office's own. They are always
//! worked out and shown. Whether they are printed is the client's choice.
use crate::db::now;
use crate::model::{dberr, Res, Year};
use finstruct_engine::notes::Cell;
use finstruct_engine::{build, Books, Master, Pack, Paise, RowKind};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

/// Ratios of the Schedule III list that clause 3(xix) of CARO 2020 turns on: can the company pay what falls due?
const CARO: [&str; 5] = ["Current ratio", "Debt-equity ratio", "Debt service coverage", "Net capital turnover", "Return on capital employed"];

#[derive(Serialize, Clone)]
pub struct Ratio {
    /// schedule or own
    pub set: &'static str,
    /// Also one of those for clause 3(xix) of CARO.
    pub caro: bool,
    pub id: Option<i64>,
    pub name: String,
    pub over: String,
    pub under: String,
    pub cy: String,
    pub py: String,
    pub change: String,
    pub why: String,
}

/// The books as they stand, with the ratios in the notes whatever the client chose to print.
pub fn all(books: &Books) -> Books {
    let mut b = books.clone();
    b.facts.remove("ratios.print");
    b
}

fn show(over: Paise, under: Paise, percent: bool) -> String {
    if under == 0 {
        return "n/a".into();
    }
    let v = over as f64 / under as f64 * if percent { 100.0 } else { 1.0 };
    format!("{v:.2}{}", if percent { "%" } else { "" })
}

fn change(cy: &str, py: &str) -> String {
    let n = |t: &str| t.trim_end_matches('%').parse::<f64>().ok();
    match (n(cy), n(py)) {
        (Some(a), Some(b)) if b != 0.0 => format!("{:.2}%", (a - b) / b * 100.0),
        _ => "n/a".into(),
    }
}

type Parts = Vec<(String, i64)>;

/// The lines a person may put into a ratio: every figure of the balance sheet and of the result of the year.
pub fn choices(pack: &Pack) -> Vec<(String, String)> {
    [&pack.bs, &pack.pl]
        .into_iter()
        .flat_map(|s| {
            let mut group = String::new();
            s.lines
                .iter()
                .filter_map(|l| match l.kind {
                    RowKind::Section | RowKind::Group => {
                        group = l.label.clone();
                        None
                    }
                    RowKind::Line => Some((l.key.clone(), format!("{} ({})", l.label, if group.is_empty() { &s.title } else { &group }))),
                    _ => Some((l.key.clone(), l.label.clone())),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn sum(pack: &Pack, parts: &Parts, year: usize) -> Paise {
    parts.iter().map(|(k, s)| s * pack.values.get(k).and_then(|v| v[year]).unwrap_or(0)).sum()
}

fn words(choices: &[(String, String)], parts: &Parts) -> String {
    let mut out = String::new();
    for (i, (k, s)) in parts.iter().enumerate() {
        let name = choices.iter().find(|c| c.0 == *k).map_or("a line that is not there now", |c| c.1.as_str());
        out.push_str(match (i, *s < 0) {
            (0, false) => "",
            (0, true) => "Less ",
            (_, false) => " plus ",
            _ => " less ",
        });
        out.push_str(name);
    }
    out
}

/// Where a signed year keeps the office's ratios, beside its settings.
pub const KEPT: &str = "own_ratios";
type Own = (i64, String, String, String, bool);

/// The ratios the office defined for this client. A signed year has the ones it was signed with.
pub fn own(c: &Connection, y: &Year) -> Res<Vec<Own>> {
    let kept: Option<String> = c.query_row("SELECT kept FROM years WHERE id=?1", [y.id], |r| r.get(0)).map_err(dberr)?;
    if let Some(l) = kept.and_then(|k| serde_json::from_str::<Value>(&k).ok()).and_then(|k| serde_json::from_value(k[KEPT].clone()).ok()) {
        return Ok(l);
    }
    c.prepare("SELECT id,name,over,under,percent FROM ratios WHERE client=?1 ORDER BY id")
        .and_then(|mut q| q.query_map([y.client.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect())
        .map_err(dberr)
}

pub fn view(c: &Connection, y: &Year, books: &Books) -> Res<Vec<Ratio>> {
    let books = all(books);
    let pack = build(&books);
    let mut out = Vec::new();
    let table = pack.notes.iter().flat_map(|n| &n.tables).find(|t| t.id == "ratios");
    for r in table.into_iter().flat_map(|t| &t.rows).take_while(|r| r.kind != RowKind::Group) {
        let text = |i: usize| match r.cells.get(i) {
            Some(Cell::Text { text } | Cell::Calc { text, .. }) => text.clone(),
            Some(Cell::Words { text, .. }) => text.clone().unwrap_or_default(),
            _ => String::new(),
        };
        out.push(Ratio {
            set: "schedule",
            caro: CARO.iter().any(|c| r.label.starts_with(c)),
            id: None,
            name: r.label.clone(),
            over: text(0),
            under: text(1),
            cy: text(2),
            py: text(3),
            change: text(4),
            why: text(5),
        });
    }
    if table.is_none() {
        out.extend(usual(&books, &pack));
    }
    let list = choices(&pack);
    for (id, name, over, under, percent) in own(c, y)? {
        let read = |t: &str| serde_json::from_str::<Parts>(t).unwrap_or_default();
        let (over, under) = (read(&over), read(&under));
        let [cy, py] = [0, 1].map(|n| show(sum(&pack, &over, n), sum(&pack, &under, n), percent));
        out.push(Ratio {
            set: "own",
            caro: false,
            id: Some(id),
            name,
            over: words(&list, &over),
            under: words(&list, &under),
            change: change(&cy, &py),
            cy,
            py,
            why: String::new(),
        });
    }
    Ok(out)
}

/// A few ratios for an entity outside Schedule III, from the heads of its own format.
fn usual(books: &Books, pack: &Pack) -> Vec<Ratio> {
    let master = Master::of(books.format);
    let by = books.by_code();
    let sum = |pick: &dyn Fn(&finstruct_engine::master::MasterLine) -> bool, n: usize| -> Paise {
        by.iter().filter_map(|(c, v)| master.get(c).filter(|m| pick(m)).map(|m| m.sign() * v[n])).sum()
    };
    let assets = |m: &finstruct_engine::master::MasterLine| m.statement == "BS" && m.side.as_deref() == Some("ASSETS");
    let low = |m: &finstruct_engine::master::MasterLine| format!("{} {}", m.group, m.heading).to_lowercase();
    let current = |n| sum(&|m| assets(m) && m.current == Some(true), n);
    let owed = |n| sum(&|m| m.statement == "BS" && !assets(m) && !m.is_fund() && m.current == Some(true), n);
    let debt = |n| sum(&|m| m.statement == "BS" && !assets(m) && low(m).contains("borrowing"), n);
    let funds = |n| {
        sum(&|m| m.is_fund(), n) + if by.keys().any(|c| master.get(c).is_some_and(|m| m.statement == "PL")) { [pack.cy("pl.pat"), pack.py("pl.pat").unwrap_or(0)][n] } else { 0 }
    };
    let sales = |n| sum(&|m| m.statement == "PL" && m.sign() < 0 && !m.heading.to_lowercase().contains("other income"), n);
    let made = |n: usize| [pack.cy("pl.pat"), pack.py("pl.pat").unwrap_or(0)][n];
    let one = |name: &str, over: &str, under: &str, a: &dyn Fn(usize) -> Paise, b: &dyn Fn(usize) -> Paise, percent| {
        let [cy, py] = [0, 1].map(|n| show(a(n), b(n), percent));
        Ratio { set: "schedule", caro: false, id: None, name: name.into(), over: over.into(), under: under.into(), change: change(&cy, &py), cy, py, why: String::new() }
    };
    let word = if books.format.is_non_profit() { "Surplus" } else { "Profit" };
    vec![
        one("Current ratio, times", "Current assets", "Current liabilities", &current, &owed, false),
        one("Debt to own funds, times", "Borrowings", "Own funds, with the result of the year", &debt, &funds, false),
        one(&format!("{word} on income"), &format!("{word} for the year"), "Income of the main activity", &made, &sales, true),
        one(&format!("{word} on own funds"), &format!("{word} for the year"), "Own funds, with the result of the year", &made, &funds, true),
    ]
}

/// The reviewer defines the office's own ratios for a client.
pub fn act(c: &Connection, u: &str, action: &str, y: &Year, b: &Value) -> Res<(String, String)> {
    if action == "ratio_drop" {
        let id = b["id"].as_i64().unwrap_or(0);
        let name: String =
            c.query_row("SELECT name FROM ratios WHERE id=?1 AND client=?2", [id, y.client.id], |r| r.get(0)).optional().map_err(dberr)?.ok_or("That ratio does not exist")?;
        c.execute("DELETE FROM ratios WHERE id=?1", [id]).map_err(dberr)?;
        return Ok(("Own ratio removed".into(), name));
    }
    let name = b["name"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err("Give the ratio a name".into());
    }
    let keys: Vec<String> = choices(&build(&all(&y.books()))).into_iter().map(|k| k.0).collect();
    let parts = |k: &str, what: &str| -> Res<String> {
        let p: Parts = serde_json::from_value(b[k].clone()).map_err(|_| format!("Choose the lines of the {what}"))?;
        if p.is_empty() || p.len() > 12 || p.iter().any(|(k, s)| !keys.contains(k) || ![1, -1].contains(s)) {
            return Err(format!("Choose the lines of the {what}"));
        }
        Ok(json!(p).to_string())
    };
    let (over, under) = (parts("over", "numerator")?, parts("under", "denominator")?);
    c.execute(
        "INSERT INTO ratios(client,name,over,under,percent,by_whom,at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![y.client.id, name, over, under, b["percent"] == true, u, now()],
    )
    .map_err(dberr)?;
    Ok(("Own ratio defined".into(), name))
}
