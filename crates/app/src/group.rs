//! A group: the parent and its entities, added up into the group's own year. Each entity stands with the figures it had
//! when it was added; when its year changes afterwards the group is out of date and cannot be signed. Every step of the
//! consolidation is drafted as an entry of the group, and only the reviewer posts it.
use crate::db::now;
use crate::intake::{self, Draft};
use crate::model::{self, dberr, fingerprint, load, Client, Res, Year};
use crate::{branches, files};
use finstruct_engine::{
    group::{self as engine, Gain, Outcome, Pair, Part, Printed, Relation, Row},
    money::show,
    tb::{TbFile, TbRow},
    EntryLine, Master, Paise,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub struct Member {
    pub client: Option<i64>,
    pub year: Option<i64>,
    pub part: Part,
    print: String,
    /// The reviewer's word that an entity may come in without a lock: who, when, why, and for which figures.
    ok: Option<Value>,
}

/// Everything behind a group year.
pub struct Stand {
    pub members: Vec<Member>,
    pub pairs: Vec<Pair>,
    pub gains: Vec<Gain>,
    pub left_out: Vec<(i64, String, String)>,
    pub answers: Value,
    pub outcome: Outcome,
}

impl Stand {
    pub fn parts(&self) -> Vec<Part> {
        self.members.iter().map(|m| m.part.clone()).collect()
    }
    /// Ind AS 108 is for every group under Ind AS. AS 17 is not for a small or medium-sized company.
    pub fn printed(&self) -> Printed {
        Printed {
            parts: self.outcome.shown.clone(),
            left_out: self.left_out.iter().map(|x| (x.1.clone(), x.2.clone())).collect(),
            segments: self.answers["smc"].as_str() != Some("yes"),
        }
    }
    fn trial_balance(&self) -> TbFile {
        let rows = self.outcome.sums.iter().filter(|s| (s.cy, s.py) != (0, 0)).map(|s| TbRow { name: s.name.clone(), cy: s.cy, py: s.py, ..Default::default() }).collect();
        let names: Vec<&str> = self.members.iter().filter(|m| !m.part.rows.is_empty()).map(|m| m.part.name.as_str()).collect();
        let taken: Paise = self.outcome.pairs.iter().map(|p| p.taken[0]).sum();
        let notes = vec![format!("Added from {} entities: {}", names.len(), names.join(", ")), format!("₹ {} between them was taken out on both sides", show(taken))];
        TbFile { rows, has_py: true, columns: vec![], left_out: vec![], notes }
    }
}

fn rows_of<T: DeserializeOwned>(t: &str) -> Vec<T> {
    serde_json::from_str(t).unwrap_or_default()
}

pub fn read(c: &Connection, year: i64, format: &str, year_end: i32) -> Res<Stand> {
    type Raw = (i64, Option<i64>, Option<i64>, String, String, String, String, Option<String>);
    let raw: Vec<Raw> = c
        .prepare("SELECT id,of_client,of_year,data,rows,at_rows,print,ok FROM group_parts WHERE year=?1 ORDER BY id")
        .and_then(|mut q| q.query_map([year], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?.collect())
        .map_err(dberr)?;
    let members: Vec<Member> = raw
        .into_iter()
        .map(|(id, client, of_year, data, rows, at, print, ok)| {
            let part: Part = serde_json::from_str(&data).unwrap_or_default();
            Member { client, year: of_year, part: Part { id, rows: rows_of::<Row>(&rows), at: rows_of(&at), ..part }, print, ok: ok.and_then(|t| serde_json::from_str(&t).ok()) }
        })
        .collect();
    let items: Vec<(i64, String, String)> = c
        .prepare("SELECT id,kind,data FROM group_items WHERE year=?1 ORDER BY id")
        .and_then(|mut q| q.query_map([year], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect())
        .map_err(dberr)?;
    let of = |kind: &'static str| items.iter().filter(move |i| i.1 == kind);
    let pairs: Vec<Pair> = of("pair").filter_map(|i| Some(Pair { id: i.0, ..serde_json::from_str(&i.2).ok()? })).collect();
    let gains: Vec<Gain> = of("gain").filter_map(|i| Some(Gain { id: i.0, ..serde_json::from_str(&i.2).ok()? })).collect();
    let word = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let left_out = of("out").filter_map(|i| serde_json::from_str::<Value>(&i.2).ok().map(|v| (i.0, word(&v, "name"), word(&v, "reason")))).collect();
    let answers = of("answers").next().and_then(|i| serde_json::from_str(&i.2).ok()).unwrap_or(json!({}));
    let parts: Vec<Part> = members.iter().map(|m| m.part.clone()).collect();
    let outcome = engine::consolidate(Year::kind_of(format), year_end, &parts, &pairs, &gains);
    Ok(Stand { members, pairs, gains, left_out, answers, outcome })
}

/// The final closing of every ledger with the posted entries.
fn rows(y: &Year) -> Vec<Row> {
    let books = y.books();
    let mut out: Vec<Row> = Vec::new();
    let lines = books.entries.iter().flat_map(|e| &e.lines).map(|l| (&l.name, &l.code, l.cy, l.py));
    for (name, code, cy, py) in books.ledgers.iter().map(|l| (&l.name, &l.code, l.cy, l.py)).chain(lines) {
        match out.iter_mut().find(|r| r.name == *name && r.code == *code) {
            Some(r) => (r.cy, r.py) = (r.cy + cy, r.py + py),
            None => out.push(Row { name: name.clone(), code: code.clone(), cy, py }),
        }
    }
    out
}

/// What keeps a client year from joining this group.
fn cannot_join(y: &Year, group: &Year) -> Option<String> {
    let diff = y.books().difference();
    Some(if y.group.is_some() {
        "is a group itself. A group within a group is not consolidated in this version".into()
    } else if y.year_end != group.year_end {
        "is of another year".into()
    } else if y.kind() != group.kind() {
        format!("follows {}, not {}. Convert it first", y.kind().name(), group.kind().name())
    } else if y.ledgers.is_empty() || y.awaiting {
        "has no trial balance for this year yet".into()
    } else if !y.mapped() {
        "has ledgers whose head nobody confirmed (M1)".into()
    } else if y.drafts() > 0 {
        "has draft entries. The reviewer posts or rejects them first (M2)".into()
    } else if diff != [0, 0] {
        format!("has a trial balance that is out by ₹ {}. Entities of a group must sum to zero", show(if diff[0] != 0 { diff[0] } else { diff[1] }))
    } else {
        return None;
    })
}

/// The words of a name that tell it from others: "Sterling" of "Sterling Components Private Limited".
fn marks(name: &str) -> Vec<String> {
    const PLAIN: [&str; 16] = [
        "private",
        "limited",
        "india",
        "indian",
        "company",
        "group",
        "holdings",
        "holding",
        "industries",
        "international",
        "services",
        "enterprises",
        "solutions",
        "trading",
        "global",
        "the",
    ];
    let all: Vec<String> = name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && *w != "pvt" && *w != "ltd").map(Into::into).collect();
    let own: Vec<String> = all.iter().filter(|w| !PLAIN.contains(&w.as_str())).cloned().collect();
    let own = if own.is_empty() { all } else { own };
    own.into_iter().take(1).collect()
}
fn names(ledger: &str, entity: &str) -> bool {
    let l = ledger.to_lowercase();
    marks(entity).iter().any(|m| l.split(|c: char| !c.is_alphanumeric()).any(|w| w == m))
}

/// Accounts that look like two sides of the same thing and are not paired yet.
fn offers(s: &Stand) -> Vec<Value> {
    let used = |part: i64, l: &str| s.pairs.iter().any(|p| (p.a == part && p.a_ledger == l) || (p.b == part && p.b_ledger == l));
    let kind = |code: &str| {
        Master::find(code).map_or("", |m| {
            if m.is_fund() {
                "fund"
            } else if m.statement == "BS" {
                "BS"
            } else {
                "PL"
            }
        })
    };
    let held = |c: &engine::Cell| s.members.iter().any(|m| m.part.invest.contains(&c.name));
    let cells: Vec<&engine::Cell> = s.outcome.cells.iter().filter(|c| c.inr != [0, 0] && !held(c) && !used(s.members[c.part].part.id, &c.name)).collect();
    let mut out: Vec<(Paise, usize, usize, &str)> = Vec::new();
    for (i, x) in cells.iter().enumerate() {
        for (j, y) in cells.iter().enumerate().filter(|(_, y)| y.part > x.part) {
            let (a, b) = (&s.members[x.part].part, &s.members[y.part].part);
            let y_of = usize::from(x.inr[0] == 0 && y.inr[0] == 0);
            let (p, q) = (x.inr[y_of], y.inr[y_of]);
            if p == 0 || q == 0 || (p > 0) == (q > 0) {
                continue;
            }
            let what = match (kind(&x.code), kind(&y.code)) {
                ("BS", "BS") => "balance",
                ("PL", "PL") => "trade",
                ("PL", "fund") | ("fund", "PL") if x.name.to_lowercase().contains("dividend") && y.name.to_lowercase().contains("dividend") => "dividend",
                _ => continue,
            };
            let (n, m) = (names(&x.name, &b.name), names(&y.name, &a.name));
            let left = (p + q).abs();
            let close = left * 10 <= p.abs().max(q.abs());
            if n && m || (n || m) && (close || what == "dividend") {
                out.push((left + if n && m { 0 } else { 1 << 50 }, i, j, what));
            }
        }
    }
    out.sort();
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    out.into_iter()
        .filter(|(_, i, j, _)| {
            let free = !seen.contains(i) && !seen.contains(j);
            if free {
                seen.extend([*i, *j]);
            }
            free
        })
        .map(|(_, i, j, kind)| {
            let (x, y) = (cells[i], cells[j]);
            json!({"kind": kind, "a": s.members[x.part].part.id, "a_ledger": x.name, "b": s.members[y.part].part.id, "b_ledger": y.name, "amounts": [x.inr[0], y.inr[0]], "left": x.inr[0] + y.inr[0]})
        })
        .collect()
}

/// What the entries of one step come to so far, against what it needs. The rest is drafted.
struct Step<'a> {
    key: String,
    draft: Option<&'a engine::Draft>,
    rest: Vec<EntryLine>,
    posted: bool,
    drafted: bool,
}

fn steps<'a>(y: &Year, s: &'a Stand) -> Vec<Step<'a>> {
    let mut keys: Vec<String> = s.outcome.entries.iter().map(|e| e.key.clone()).collect();
    keys.extend(y.entries.iter().filter(|e| ["draft", "posted"].contains(&e.status.as_str())).filter_map(|e| e.step.clone()));
    let mut seen = BTreeSet::new();
    keys.retain(|k| seen.insert(k.clone()));
    keys.into_iter()
        .map(|key| {
            let draft = s.outcome.entries.iter().find(|e| e.key == key);
            let mut sum: BTreeMap<(String, String), [Paise; 2]> = BTreeMap::new();
            let mut add = |l: &EntryLine, k: i64| {
                let v = sum.entry((l.name.clone(), l.code.clone())).or_default();
                *v = [v[0] + k * l.cy, v[1] + k * l.py];
            };
            draft.iter().flat_map(|d| &d.lines).for_each(|l| add(l, 1));
            let own = |state: &'static str| y.entries.iter().filter(move |e| e.status == state).filter(|e| e.step.as_ref() == Some(&key));
            own("posted").chain(own("draft")).flat_map(|e| &e.lines).for_each(|l| add(l, -1));
            let (posted, drafted) = (own("posted").next().is_some(), own("draft").next().is_some());
            let rest = sum.into_iter().filter(|(_, v)| *v != [0, 0]).map(|((name, code), v)| EntryLine { name, code, cy: v[0], py: v[1] }).collect();
            Step { draft, rest, posted, drafted, key }
        })
        .collect()
}

/// The entity's own year. One that was opened after the group rolled over is found by its client.
fn own_year(c: &Connection, group: &Year, m: &Member) -> Res<Option<i64>> {
    match (m.year, m.client) {
        (None, Some(client)) => c.query_row("SELECT id FROM years WHERE client=?1 AND year_end=?2", params![client, group.year_end], |r| r.get(0)).optional().map_err(dberr),
        (id, _) => Ok(id),
    }
}

/// Whether the entity still has the figures it was added with, and whether it may be signed on.
fn state(c: &Connection, group: &Year, m: &Member) -> Res<(&'static str, String)> {
    let Some(id) = own_year(c, group, m)? else {
        // Only what is taken by the equity method has no trial balance here.
        return Ok(if m.client.is_none() {
            ("typed", String::new())
        } else {
            ("none", format!("No trial balance yet. Its year ended 31 March {} is not started", group.year_end))
        });
    };
    let y = load(c, id)?;
    if m.part.rows.is_empty() {
        return Ok(match cannot_join(&y, group) {
            Some(why) => ("none", format!("{} {why}", m.part.name)),
            None => ("changed", format!("{} is ready. Add up the group to bring its figures in", m.part.name)),
        });
    }
    if fingerprint(&y.books()) != m.print {
        return Ok(("changed", format!("{} changed after it was added. Add the group up again", m.part.name)));
    }
    if y.locked.is_some() {
        return Ok(("signed", String::new()));
    }
    if m.ok.as_ref().is_some_and(|o| o["print"] == json!(m.print)) {
        return Ok(("accepted", String::new()));
    }
    Ok(("open", format!("{} is not signed. The reviewer accepts it as it is, with a reason, or it is signed first", m.part.name)))
}

/// The first thing that keeps the group from being signed. `None` for a year that is no group.
pub fn open(c: &Connection, y: &Year) -> Res<Option<String>> {
    let Some(s) = &y.group else { return Ok(None) };
    let o = &s.outcome;
    let mut out: Vec<String> = o.refused.clone();
    out.extend(o.needs.iter().map(|n| n.says.clone()));
    for m in &s.members {
        let (state, says) = state(c, y, m)?;
        if ["changed", "open"].contains(&state) {
            out.push(says);
        }
    }
    if s.members.len() < 2 {
        out.push("Add the entities of the group".into());
    }
    for p in &o.pairs {
        if p.left != [0, 0] && s.pairs.iter().any(|x| x.id == p.id && x.reason.trim().is_empty()) {
            out.push(format!("{}, ₹ {}, has no explanation", p.into, show(if p.left[0] != 0 { p.left[0] } else { p.left[1] })));
        }
    }
    if !branches::in_step(y, &s.trial_balance()) {
        out.push("The entities changed after they were added up. Add them up again".into());
    }
    // A head that changed after the adding up, here or in an entity's own year, would leave the steps on the old one.
    if let Some(l) =
        y.ledgers.iter().find(|l| o.sums.iter().any(|x| x.name == l.name && !x.code.is_empty()) && !o.sums.iter().any(|x| x.name == l.name && l.code.as_ref() == Some(&x.code)))
    {
        out.push(format!("\"{}\" has another head here than in its entity. Change it in the entity's own year, or add the group up again", l.name));
    }
    for x in steps(y, s).iter().filter(|x| !x.rest.is_empty()) {
        out.push(format!("\"{}\" is not drafted in full. Draft the entries", x.draft.map_or("An entry that no longer fits", |d| d.title.as_str())));
    }
    out.extend(o.proofs.iter().filter(|p| !p.ok).map(|p| format!("{}: {}", p.label, p.says)));
    if y.kind() == finstruct_engine::Format::Div1 && s.answers["smc"].as_str().unwrap_or("").is_empty() {
        out.push("Say whether the parent is a small and medium-sized company, because AS 17 on segments depends on it".into());
    }
    Ok(Some(match out.len() {
        0 => String::new(),
        1 => out.remove(0),
        n => format!("{n} open. First: {}", out[0]),
    }))
}

pub fn view(c: &Connection, y: &Year) -> Res<Value> {
    let Some(s) = &y.group else {
        let of: Option<(i64, String)> = c
            .query_row("SELECT y.id,g.name FROM clients g JOIN years y ON y.client=g.id WHERE g.group_of=?1 AND y.year_end=?2", params![y.client.id, y.year_end], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(dberr)?;
        return Ok(json!({"is": false, "may": y.kind().is_company() && y.client.pack.is_empty(), "of": of}));
    };
    let mut parts = Vec::new();
    for m in &s.members {
        let (state, says) = state(c, y, m)?;
        let mut p = json!(m.part);
        p["ledgers"] = json!(m.part.rows.iter().map(|r| json!([r.name, r.code, r.cy, r.py])).collect::<Vec<_>>());
        p["at_count"] = json!(m.part.at.len());
        // Its ledgers, to choose from: investments of the parent, equity on the day of joining, and what holds a profit.
        p["names"] = json!(m
            .part
            .rows
            .iter()
            .map(|r| {
                let l = Master::find(&r.code);
                let kind = if l.is_some_and(|l| l.is_fund()) {
                    "fund"
                } else if l.is_some_and(|l| l.heading.to_lowercase().contains("investments")) {
                    "invest"
                } else if l.is_some_and(|l| l.statement == "BS") {
                    "bs"
                } else {
                    "pl"
                };
                json!([r.name, r.cy, kind, r.py])
            })
            .collect::<Vec<_>>());
        if let Some(o) = p.as_object_mut() {
            o.remove("rows");
            o.remove("at");
        }
        p["state"] = json!(state);
        p["says"] = json!(says);
        let own = own_year(c, y, m)?;
        p["of_year"] = json!(own);
        // The year before, from which its new year is started.
        if let (None, Some(client)) = (own, m.client) {
            let last: Option<i64> = c.query_row("SELECT id FROM years WHERE client=?1 AND year_end=?2", params![client, y.year_end - 1], |r| r.get(0)).optional().map_err(dberr)?;
            p["last_year"] = json!(last);
        }
        // Ledgers of the day it joined that have no head yet.
        p["at_open"] =
            json!(m.part.at.iter().filter(|r| r.code.is_empty() && r.cy != 0 && !m.part.rows.iter().any(|x| x.name == r.name)).map(|r| json!([r.name, r.cy])).collect::<Vec<_>>());
        p["ok"] = json!(m.ok);
        parts.push(p);
    }
    let taken: Vec<Option<i64>> = s.members.iter().map(|m| m.client).collect();
    let mut more = Vec::new();
    if y.locked.is_none() {
        let ids: Vec<(i64, i64)> = c
            .prepare("SELECT y.id,y.client FROM years y JOIN clients n ON n.id=y.client WHERE y.year_end=?1 AND n.group_of IS NULL AND y.id<>?2 ORDER BY n.name")
            .and_then(|mut q| q.query_map([i64::from(y.year_end), y.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
            .map_err(dberr)?;
        for (id, _) in ids.into_iter().filter(|x| !taken.contains(&Some(x.1))) {
            let other = load(c, id)?;
            if other.kind().is_company() {
                more.push(json!({"year": id, "name": other.client.name, "pack": other.client.pack, "why_not": cannot_join(&other, y)}));
            }
        }
    }
    let steps: Vec<Value> = steps(y, s)
        .iter()
        .map(|x| {
            json!({"key": x.key, "title": x.draft.map_or("No longer needed", |d| d.title.as_str()), "narration": x.draft.map(|d| &d.narration), "lines": x.draft.map(|d| &d.lines), "working": x.draft.map(|d| &d.working),
                "state": if !x.rest.is_empty() { if x.posted || x.drafted { "changed" } else { "open" } } else if x.drafted { "draft" } else { "posted" }})
        })
        .collect();
    let o = &s.outcome;
    let cols: Vec<&str> = s.members.iter().filter(|m| !m.part.rows.is_empty()).map(|m| m.part.name.as_str()).collect();
    Ok(json!({
        "is": true, "parts": parts, "more": more, "answers": s.answers, "offers": offers(s),
        "pairs": s.pairs.iter().map(|p| { let mut v = json!(p); v["off"] = json!(o.pairs.iter().find(|x| x.id == p.id)); v }).collect::<Vec<_>>(),
        "gains": s.gains, "left_out": s.left_out.iter().map(|x| json!({"id": x.0, "name": x.1, "reason": x.2})).collect::<Vec<_>>(),
        "needs": o.needs, "refused": o.refused, "proofs": o.proofs, "unrecognised": o.unrecognised, "steps": steps,
        "in_step": branches::in_step(y, &s.trial_balance()), "cols": cols, "sheet": worksheet(y, s, 0), "sheet_last": worksheet(y, s, 1),
    }))
}

/// One row for each ledger of the group: each entity in rupees, what is between them, the entries, and the total.
fn worksheet(y: &Year, s: &Stand, at: usize) -> Vec<Value> {
    let master = Master::of(y.kind());
    let own: Vec<usize> = s.members.iter().enumerate().filter(|(_, m)| !m.part.rows.is_empty()).map(|(i, _)| i).collect();
    let mut rows: Vec<(String, String, Vec<Paise>)> = Vec::new();
    let n = own.len();
    let mut put = |name: &str, code: &str, col: usize, v: Paise| {
        let i = rows.iter().position(|r| r.0 == name && (r.1 == code || code.is_empty())).unwrap_or_else(|| {
            rows.push((name.into(), code.into(), vec![0; n + 3]));
            rows.len() - 1
        });
        rows[i].2[col] += v;
        rows[i].2[n + 2] += v;
    };
    for c in &s.outcome.cells {
        if let Some(i) = own.iter().position(|o| *o == c.part) {
            put(&c.into, &c.code, i, c.inr[at]);
        }
    }
    let given = |name: &str| y.ledgers.iter().find(|l| l.name == name).and_then(|l| l.code.clone()).unwrap_or_default();
    for x in &s.outcome.sums {
        put(&x.name, &if x.code.is_empty() { given(&x.name) } else { x.code.clone() }, n, x.off[at]);
    }
    for l in y.entries.iter().filter(|e| e.status == "posted").flat_map(|e| &e.lines) {
        put(&l.name, &l.code, n + 1, [l.cy, l.py][at]);
    }
    rows.retain(|r| r.2.iter().any(|v| *v != 0));
    let place =
        |c: &str| master.lines.iter().position(|m| m.code == c).map_or((9, 0), |i| (["BS", "PL", "OCI"].iter().position(|s| *s == master.lines[i].statement).unwrap_or(8), i));
    rows.sort_by_key(|r| place(&r.1));
    rows.into_iter().map(|(name, code, v)| json!({"name": name, "head": master.get(&code).map(model::head), "code": code, "cells": v})).collect()
}

fn word(b: &Value, k: &str, most: usize) -> String {
    b[k].as_str().unwrap_or("").trim().chars().take(most).collect()
}

/// A new client for the group, its year, and the parent as the first entity.
pub fn new(c: &Connection, u: &str, b: &Value) -> Res<(i64, i64, String)> {
    let from = load(c, b["parent_year"].as_i64().ok_or("Choose the year of the parent")?)?;
    if !from.kind().is_company() {
        return Err("Consolidated statements are for a parent that follows Division I or II of Schedule III".into());
    }
    if from.format == "IA118" {
        return Err("A group under Ind AS 118 cannot be prepared yet".into());
    }
    if from.group.is_some() || !from.client.pack.is_empty() {
        return Err("Choose the parent itself".into());
    }
    let name = format!("{} (consolidated)", from.client.name);
    let old: Option<i64> = c.query_row("SELECT id FROM clients WHERE group_of=?1", [from.client.id], |r| r.get(0)).optional().map_err(dberr)?;
    let client = match old {
        Some(id) => id,
        None => {
            let x = &from.client;
            c.execute(
                "INSERT INTO clients(name,cin,entity,division,lending,sample,blanks,changed,print_ratios,group_of) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![name, x.cin, x.entity, x.division, x.lending, x.sample, x.blanks, now(), x.print_ratios, x.id],
            )
            .map_err(|e| if e.to_string().contains("UNIQUE") { format!("There is already a client named \"{name}\"") } else { dberr(e) })?;
            c.last_insert_rowid()
        }
    };
    c.execute("INSERT INTO years(client,year_end,unit,format,changed) VALUES(?1,?2,?3,?4,?5)", params![client, from.year_end, model::unit_name(from.unit), from.format, now()])
        .map_err(|e| if e.to_string().contains("UNIQUE") { "The group of this parent is already open for this year".into() } else { dberr(e) })?;
    let id = c.last_insert_rowid();
    let own: Client = model::clients(c)?.into_iter().find(|x| x.id == client).ok_or("This client does not exist")?;
    files::make(c, &own, Some(from.year_end))?;
    let group = load(c, id)?;
    let joined = match cannot_join(&from, &group) {
        None => join(c, u, &group, &from, Relation::Parent)?,
        Some(why) => return Err(format!("{} {why}", from.client.name)),
    };
    let _ = joined;
    Ok((client, id, format!("{name}, year ended 31 March {}", from.year_end)))
}

/// Puts an entity into the group with the figures it has now.
fn join(c: &Connection, u: &str, group: &Year, y: &Year, relation: Relation) -> Res<i64> {
    let mut p = Part { name: y.client.name.clone(), relation, currency: y.client.pack.clone(), ..Part::default() };
    if y.client.pack.is_empty() {
        p.country = "India".into();
        p.cin = y.client.cin.clone();
    }
    // The parent's ledgers of investments that name this entity.
    if let Some(parent) = group.group.as_ref().and_then(|s| s.members.iter().find(|m| m.part.relation == Relation::Parent)) {
        let invested = |r: &&Row| Master::find(&r.code).is_some_and(|m| m.heading.to_lowercase().contains("investments") && r.cy > 0);
        p.invest = parent.part.rows.iter().filter(invested).filter(|r| names(&r.name, &p.name)).map(|r| r.name.clone()).collect();
    }
    c.execute(
        "INSERT INTO group_parts(year,of_client,of_year,data,rows,print,by_whom,at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![group.id, y.client.id, y.id, json!(p).to_string(), json!(rows(y)).to_string(), fingerprint(&y.books()), u, now()],
    )
    .map_err(dberr)?;
    Ok(c.last_insert_rowid())
}

fn save(c: &Connection, u: &str, id: i64, p: &Part) -> Res<()> {
    let bare = Part { rows: vec![], at: vec![], ..p.clone() };
    c.execute("UPDATE group_parts SET data=?2,by_whom=?3,at=?4 WHERE id=?1", params![id, json!(bare).to_string(), u, now()]).map(|_| ()).map_err(dberr)
}

/// Brings every entity's present figures in. An entity whose year was not open when the group rolled over is looked for.
fn refresh(c: &Connection, y: &Year, s: &Stand) -> Res<()> {
    for m in &s.members {
        let Some(client) = m.client else { continue };
        let id: Option<i64> = c.query_row("SELECT id FROM years WHERE client=?1 AND year_end=?2", params![client, y.year_end], |r| r.get(0)).optional().map_err(dberr)?;
        let of = load(c, id.ok_or_else(|| format!("{}: open its year ended 31 March {} first", m.part.name, y.year_end))?)?;
        if let Some(why) = cannot_join(&of, y) {
            return Err(format!("{} {why}", of.client.name));
        }
        c.execute("UPDATE group_parts SET of_year=?2,rows=?3,print=?4 WHERE id=?1", params![m.part.id, of.id, json!(rows(&of)).to_string(), fingerprint(&of.books())])
            .map_err(dberr)?;
    }
    Ok(())
}

/// Everything that changes a group. Returns what the audit trail says and an answer for the screen.
pub fn act(c: &Connection, u: &str, action: &str, y: &Year, b: &Value) -> Res<(String, String, Value)> {
    let s = y.group.as_ref().ok_or("This year is not a group. Start one from the parent's year")?;
    let id = b["id"].as_i64().unwrap_or(0);
    let member = || s.members.iter().find(|m| m.part.id == id).ok_or_else(|| "That entity is not in this group".to_string());
    let done = |what: &str, detail: String| Ok((what.to_string(), detail, json!({})));
    match action {
        "group_part_add" => {
            if let Some(of) = b["part_year"].as_i64() {
                let part = load(c, of)?;
                if s.members.iter().any(|m| m.client == Some(part.client.id)) {
                    return Err("This entity is already in the group".into());
                }
                if let Some(why) = cannot_join(&part, y) {
                    return Err(format!("{} {why}", part.client.name));
                }
                let new = join(c, u, y, &part, Relation::Subsidiary)?;
                return Ok(("Entity added to the group".into(), part.client.name, json!({"id": new})));
            }
            // An associate gives its result only, so a name is enough.
            let name = word(b, "name", 160);
            if name.is_empty() {
                return Err("The name of the entity is needed".into());
            }
            if s.members.iter().any(|m| m.part.name.eq_ignore_ascii_case(&name)) {
                return Err("This entity is already in the group".into());
            }
            let relation = if b["relation"] == "joint" { Relation::Joint } else { Relation::Associate };
            let parent = s.members.iter().find(|m| m.part.relation == Relation::Parent);
            let invested = |r: &&Row| Master::find(&r.code).is_some_and(|m| m.heading.to_lowercase().contains("investments"));
            let invest = parent.iter().flat_map(|m| m.part.rows.iter().filter(invested)).filter(|r| names(&r.name, &name)).map(|r| r.name.clone()).collect();
            let p = Part { name: name.clone(), relation, country: "India".into(), invest, ..Part::default() };
            c.execute("INSERT INTO group_parts(year,data,by_whom,at) VALUES(?1,?2,?3,?4)", params![y.id, json!(p).to_string(), u, now()]).map_err(dberr)?;
            Ok(("Entity added to the group".into(), name, json!({"id": c.last_insert_rowid()})))
        }
        "group_part_save" => {
            let m = member()?;
            let mut all = json!(m.part);
            // Only the answers change here. The figures come from the entity's own year.
            for (k, v) in b["data"].as_object().ok_or("Nothing was filled in")? {
                if !["id", "name", "rows", "at", "brought"].contains(&k.as_str()) && all.get(k).is_some() {
                    all[k] = v.clone();
                }
            }
            let p: Part = serde_json::from_value(all).map_err(|_| "One of the answers is not in the right form".to_string())?;
            if y.kind() != finstruct_engine::Format::Div2 && (!p.fair.is_empty() || p.nci_fair.is_some()) {
                return Err(
                    "Under the Accounting Standards the cost is set against the equity in the books of the day (AS 21, paragraph 13). Fair values are for a group under Ind AS"
                        .into(),
                );
            }
            if let Some(heads) = b["at_codes"].as_object() {
                let master = Master::of(y.kind());
                let mut at = m.part.at.clone();
                for (name, code) in heads {
                    let code = code.as_str().unwrap_or("");
                    if master.get(code).is_none() {
                        return Err(format!("Choose a head for \"{name}\""));
                    }
                    let r = at.iter_mut().find(|r| r.name == *name).ok_or_else(|| format!("\"{name}\" is not in the trial balance of that day"))?;
                    r.code = code.into();
                }
                c.execute("UPDATE group_parts SET at_rows=?2 WHERE id=?1", params![id, json!(at).to_string()]).map_err(dberr)?;
            }
            if (m.part.relation == Relation::Parent) != (p.relation == Relation::Parent) {
                return Err("The parent stays the parent. Start another group for another parent".into());
            }
            if m.year.is_none() && p.relation == Relation::Subsidiary {
                return Err("A subsidiary needs a trial balance of its own. Open it as a client first".into());
            }
            for (what, t) in [("share", &p.share), ("share last year", &p.share_last)] {
                let ok = t.trim().is_empty() || finstruct_engine::calc::number(t.trim_end_matches('%')).is_ok_and(|n| n > 0 && n <= 100 * finstruct_engine::calc::ONE);
                if !ok {
                    return Err(format!("The {what} is a percentage from 0 to 100, such as 80 or 66.67"));
                }
            }
            for t in [&p.acquired, &p.year_end, &p.audit_date].into_iter().filter(|t| !t.trim().is_empty()) {
                finstruct_engine::calc::day(t)?;
            }
            let r = &p.rates;
            for t in [&r.close, &r.close_last, &r.average, &r.average_last, &r.date, &r.prior, &r.before].into_iter().filter(|t| !t.trim().is_empty()) {
                if !finstruct_engine::calc::number(t).is_ok_and(|n| n > 0) {
                    return Err(format!("\"{t}\" is not a rate. Write rupees for one unit, such as 84.25"));
                }
            }
            save(c, u, id, &p)?;
            let (was, now) = (json!(Part { rows: vec![], at: vec![], ..m.part.clone() }), json!(Part { rows: vec![], at: vec![], ..p.clone() }));
            let changed: Vec<String> =
                now.as_object().into_iter().flatten().filter(|(k, v)| was[k.as_str()] != **v).map(|(k, v)| format!("{k} {} to {v}", was[k.as_str()])).collect();
            let changed: Vec<String> =
                changed.into_iter().chain(b["at_codes"].as_object().into_iter().flatten().map(|(n, c)| format!("head of \"{n}\" on the day it joined: {c}"))).collect();
            done("Entity of the group", format!("{}: {}", p.name, if changed.is_empty() { "no change".into() } else { changed.join(", ") }))
        }
        "group_part_drop" => {
            let m = member()?;
            if m.part.relation == Relation::Parent {
                return Err("The parent cannot be taken out of its group".into());
            }
            for (item, a, x) in s.pairs.iter().map(|p| (p.id, p.a, p.b)).chain(s.gains.iter().map(|g| (g.id, g.seller, g.buyer))) {
                if a == id || x == id {
                    c.execute("DELETE FROM group_items WHERE id=?1", [item]).map_err(dberr)?;
                }
            }
            c.execute("DELETE FROM group_parts WHERE id=?1", [id]).map_err(dberr)?;
            done("Entity taken out of the group", m.part.name.clone())
        }
        "group_item_save" => {
            let kind = word(b, "kind", 10);
            let data = &b["data"];
            let part = |k: &str| s.members.iter().find(|m| Some(m.part.id) == data[k].as_i64()).ok_or_else(|| "Choose two entities of the group".to_string());
            let holds = |m: &Member, l: &str| s.outcome.cells.iter().any(|x| s.members[x.part].part.id == m.part.id && x.name == l);
            let (text, says) = match kind.as_str() {
                "pair" => {
                    let p: Pair = serde_json::from_value(data.clone()).map_err(|_| "Choose a ledger of each entity".to_string())?;
                    let (a, x) = (part("a")?, part("b")?);
                    if p.a == p.b {
                        return Err("Choose two different entities".into());
                    }
                    if !holds(a, &p.a_ledger) || !holds(x, &p.b_ledger) {
                        return Err("Choose a ledger of each entity".into());
                    }
                    if !["balance", "trade", "dividend"].contains(&p.kind.as_str()) {
                        return Err("Say whether these are balances, trade or a dividend".into());
                    }
                    // A ledger may stand in several pairs only when each pair says how much of it is meant.
                    let clash = |of: i64, l: &str, part: bool| {
                        s.pairs
                            .iter()
                            .filter(|q| q.id != id)
                            .any(|q| (q.a == of && q.a_ledger == l && !(part && q.a_part.is_some())) || (q.b == of && q.b_ledger == l && !(part && q.b_part.is_some())))
                    };
                    if clash(p.a, &p.a_ledger, p.a_part.is_some()) || clash(p.b, &p.b_ledger, p.b_part.is_some()) {
                        return Err("One of these ledgers is already in a pair. Give the amount that is with the other entity in each".into());
                    }
                    let says = format!(
                        "\"{}\" of {} with \"{}\" of {}{}",
                        p.a_ledger,
                        a.part.name,
                        p.b_ledger,
                        x.part.name,
                        if p.reason.trim().is_empty() { String::new() } else { format!(". Difference: {}", p.reason) }
                    );
                    (json!(p), says)
                }
                "gain" => {
                    let g: Gain = serde_json::from_value(data.clone()).map_err(|_| "Fill in the profit that is still inside the group".to_string())?;
                    let (a, x) = (part("seller")?, part("buyer")?);
                    if g.seller == g.buyer {
                        return Err("Choose two different entities".into());
                    }
                    if g.title.trim().is_empty() {
                        return Err("Say what was sold".into());
                    }
                    if g.amount.iter().chain([&g.before]).any(|v| *v < 0) {
                        return Err("The profit still inside the group is nil or more. A loss inside the group is not taken out in this version".into());
                    }
                    let rate = finstruct_engine::calc::number(g.tax.trim().trim_end_matches('%'));
                    if !g.tax.trim().is_empty() && !rate.is_ok_and(|n| (0..=100 * finstruct_engine::calc::ONE).contains(&n)) {
                        return Err("The tax rate is a percentage from 0 to 100, such as 25.17".into());
                    }
                    if !a.part.rows.is_empty() && !x.part.rows.is_empty() && !holds(x, &g.ledger) {
                        return Err(format!("Choose the ledger of {} that still holds it", x.part.name));
                    }
                    let says = format!("{}: {} to {}, still inside ₹ {}", g.title, a.part.name, x.part.name, show(g.amount[0]));
                    (json!(Gain { open: false, ..g }), says)
                }
                "out" => {
                    let (name, reason) = (word(data, "name", 160), word(data, "reason", 500));
                    if name.is_empty() || reason.is_empty() {
                        return Err("Name the entity and give the reason why it is not consolidated".into());
                    }
                    (json!({"name": name, "reason": reason}), format!("{name}: {reason}"))
                }
                "answers" => {
                    // One answer at a time comes from a button, the four of Form AOC-1 from a dialog. The others stay.
                    let mut all = s.answers.clone();
                    let mut says = Vec::new();
                    if !data["smc"].is_null() {
                        let smc = word(data, "smc", 3);
                        if !["yes", "no"].contains(&smc.as_str()) {
                            return Err("Answer yes or no".into());
                        }
                        says.push(format!("The parent is a small and medium-sized company: {smc}"));
                        all["smc"] = json!(smc);
                    }
                    for k in ["subs_idle", "subs_sold", "others_idle", "others_sold"].into_iter().filter(|k| !data[*k].is_null()) {
                        let t = word(data, k, 500);
                        says.push(format!("Form AOC-1, {k}: {t}"));
                        all[k] = json!(t);
                    }
                    if says.is_empty() {
                        return Err("Nothing was filled in".into());
                    }
                    (all, says.join(". "))
                }
                _ => return Err("There is no such item".into()),
            };
            if kind == "answers" {
                c.execute("DELETE FROM group_items WHERE year=?1 AND kind='answers'", [y.id]).map_err(dberr)?;
            }
            if id > 0 && kind != "answers" {
                let n = c
                    .execute("UPDATE group_items SET data=?3,by_whom=?4,at=?5 WHERE id=?1 AND year=?2 AND kind=?6", params![id, y.id, text.to_string(), u, now(), kind])
                    .map_err(dberr)?;
                if n == 0 {
                    return Err("That no longer exists in this group".into());
                }
            } else {
                c.execute("INSERT INTO group_items(year,kind,data,by_whom,at) VALUES(?1,?2,?3,?4,?5)", params![y.id, kind, text.to_string(), u, now()]).map_err(dberr)?;
            }
            done(
                match kind.as_str() {
                    "pair" => "Accounts within the group paired",
                    "gain" => "Profit within the group",
                    "out" => "Entity left out of the group",
                    _ => "Answer about the group",
                },
                says,
            )
        }
        "group_item_drop" => {
            if c.execute("DELETE FROM group_items WHERE id=?1 AND year=?2", [id, y.id]).map_err(dberr)? == 0 {
                return Err("That no longer exists in this group".into());
            }
            done("Taken off the group", format!("Item {id}"))
        }
        // The figures of the entities come in as they are now, are added up, and every step is drafted.
        "group_add_up" => {
            refresh(c, y, s)?;
            let y = load(c, y.id)?;
            let s = y.group.as_ref().ok_or("This year is not a group")?;
            if s.members.iter().filter(|m| !m.part.rows.is_empty()).count() + s.outcome.shown.len() < 2 {
                return Err("Add the entities of the group first".into());
            }
            if let Some(why) = s.outcome.refused.first() {
                return Err(why.clone());
            }
            let mut t = s.trial_balance();
            let gap = t.rows.iter().fold([0; 2], |a, r| [a[0] + r.cy, a[1] + r.py]);
            if gap != [0, 0] {
                return Err(format!("The entities together do not sum to zero: ₹ {} this year, ₹ {} last year", show(gap[0]), show(gap[1])));
            }
            let source = format!("Entities: {}", s.members.iter().map(|m| m.part.name.as_str()).collect::<Vec<_>>().join(", "));
            intake::accept(c, y.id, &source, &mut t)?;
            // The heads were confirmed in the entities' own years. The person who adds them up takes them over.
            for x in s.outcome.sums.iter().filter(|x| !x.code.is_empty()) {
                c.execute(
                    "UPDATE ledgers SET code=?3,by_whom=COALESCE(by_whom,?4),at=COALESCE(at,?5) WHERE year=?1 AND name=?2 AND code IS NOT ?3",
                    params![y.id, x.name, x.code, u, now()],
                )
                .map_err(dberr)?;
            }
            let drafted = if s.outcome.needs.is_empty() { draft(c, u, y.id)? } else { 0 };
            Ok((
                "Entities added up".into(),
                format!("{source}. {} ledgers, {drafted} entries drafted", t.rows.len()),
                json!({"ledgers": t.rows.len(), "drafted": drafted, "needs": s.outcome.needs.len()}),
            ))
        }
        "group_draft" => {
            if let Some(n) = s.outcome.needs.first() {
                return Err(format!("{} still missing. First: {}", s.outcome.needs.len(), n.says));
            }
            let n = draft(c, u, y.id)?;
            if n == 0 {
                return Err("Every step is drafted already".into());
            }
            Ok(("Consolidation entries drafted".into(), format!("{n} entries"), json!({"drafted": n})))
        }
        "group_unlocked_ok" => {
            let m = member()?;
            let reason = word(b, "reason", 500);
            if reason.is_empty() {
                return Err("A reason is needed".into());
            }
            c.execute("UPDATE group_parts SET ok=?2 WHERE id=?1", params![id, json!({"by": u, "at": now(), "reason": reason, "print": m.print}).to_string()]).map_err(dberr)?;
            done("Entity accepted without a signature", format!("{}: {reason}", m.part.name))
        }
        _ => Err("There is no such action".into()),
    }
}

fn draft(c: &Connection, u: &str, id: i64) -> Res<usize> {
    let y = load(c, id)?;
    let Some(s) = &y.group else { return Ok(0) };
    let mut n = 0;
    for x in steps(&y, s).into_iter().filter(|x| !x.rest.is_empty()) {
        // A draft that no longer fits gives way. A posted entry stays, and the change to it is drafted.
        c.execute("UPDATE entries SET status='rejected',checker=?3,reason='Replaced by a newer draft' WHERE year=?1 AND step=?2 AND status='draft'", params![id, x.key, u])
            .map_err(dberr)?;
        let y = load(c, id)?;
        let Some(s) = &y.group else { continue };
        let Some(now) = steps(&y, s).into_iter().find(|z| z.key == x.key).filter(|z| !z.rest.is_empty()) else { continue };
        let says = now.draft.map_or_else(|| "An earlier consolidation entry taken back".to_string(), |d| d.narration.clone());
        let narration = if now.posted { format!("Change: {says}") } else { says };
        let mut lines = now.rest;
        if let Some(d) = now.draft.filter(|_| !now.posted) {
            lines = d.lines.clone();
        }
        let no = intake::draft(c, id, u, &Draft { narration, lines, kind: "present".into(), ..Default::default() })?;
        c.execute("UPDATE entries SET step=?3 WHERE year=?1 AND no=?2", params![id, no, x.key]).map_err(dberr)?;
        n += 1;
    }
    Ok(n)
}

/// The trial balance on the day an entity joined, for a day within a year.
pub fn at_day(c: &Connection, y: &Year, id: i64, t: &TbFile) -> Res<String> {
    let s = y.group.as_ref().ok_or("This year is not a group")?;
    let m = s.members.iter().find(|m| m.part.id == id).ok_or("That entity is not in this group")?;
    let known = |r: &TbRow| m.part.rows.iter().find(|x| x.name == r.name).map(|x| x.code.clone());
    let master = Master::of(y.kind());
    let code = |r: &TbRow| known(r).or_else(|| r.code.as_deref().and_then(|c| master.by_ref(c)).map(|l| l.code.clone())).unwrap_or_default();
    let rows: Vec<Row> = t.rows.iter().map(|r| Row { name: r.name.clone(), code: code(r), cy: r.cy, py: 0 }).collect();
    c.execute("UPDATE group_parts SET at_rows=?2 WHERE id=?1", params![id, json!(rows).to_string()]).map_err(dberr)?;
    Ok(m.part.name.clone())
}

/// A foreign entity as a client that only gives a reporting pack, in its own currency.
pub fn pack(c: &Connection, y: &Year, b: &Value) -> Res<(i64, String)> {
    let s = &y.client;
    if y.group.is_none() {
        return Err("A reporting pack belongs to a group. Open the group first".into());
    }
    let (name, currency) = (word(b, "name", 160), word(b, "currency", 3).to_uppercase());
    if name.is_empty() {
        return Err("The name of the entity is needed".into());
    }
    if currency.len() != 3 || !currency.chars().all(|x| x.is_ascii_uppercase()) || currency == "INR" {
        return Err("Write the currency in three letters, such as USD".into());
    }
    c.execute("INSERT INTO clients(name,entity,division,changed,print_ratios,pack) VALUES(?1,'COMPANY',?2,?3,'no',?4)", params![name, s.division, now(), currency])
        .map_err(|e| if e.to_string().contains("UNIQUE") { "There is already a client with this name".into() } else { dberr(e) })?;
    let client = c.last_insert_rowid();
    c.execute("INSERT INTO years(client,year_end,unit,format,changed) VALUES(?1,?2,?3,?4,?5)", params![client, y.year_end, model::unit_name(y.unit), y.format, now()])
        .map_err(dberr)?;
    let id = c.last_insert_rowid();
    let own = model::clients(c)?.into_iter().find(|x| x.id == client).ok_or("This client does not exist")?;
    files::make(c, &own, Some(y.year_end))?;
    Ok((id, format!("{name}, reporting pack in {currency}")))
}

/// The entities of the next year, with what stays true. Rates, results and amounts of the new year are asked for.
pub fn carry(c: &Connection, u: &str, from: &Year, to: i64) -> Res<()> {
    let Some(s) = &from.group else { return Ok(()) };
    let mut ids: BTreeMap<i64, i64> = BTreeMap::new();
    for (i, m) in s.members.iter().enumerate() {
        let old = &m.part;
        let mut p = Part { rows: vec![], at: vec![], ..old.clone() };
        let fund = |x: &&engine::Cell| x.part == i && Master::find(&x.code).is_some_and(|l| l.is_fund());
        if let Some(b) = s.outcome.bought.iter().find(|b| b.0 == old.id) {
            p.equity = b.1.clone();
        }
        p.share_last = old.share.clone();
        p.rates = engine::Rates {
            close: String::new(),
            average: String::new(),
            close_last: old.rates.close.clone(),
            average_last: old.rates.average.clone(),
            before: if old.rates.close_last.is_empty() { old.rates.date.clone() } else { old.rates.close_last.clone() },
            ..old.rates.clone()
        };
        if engine::foreign(old) {
            p.brought = s.outcome.cells.iter().filter(fund).filter(|x| !x.name.starts_with("Exchange differences on translation")).map(|x| (x.name.clone(), x.inr[0])).collect();
            p.fctr_before = Some(-s.outcome.cells.iter().filter(fund).filter(|x| x.name.starts_with("Exchange differences on translation")).map(|x| x.inr[0]).sum::<Paise>());
        }
        if let Some(x) = s.outcome.shown.iter().find(|x| x.name == old.name).filter(|_| old.rows.is_empty()) {
            p.before = if x.carried[3][1] == 0 { 0 } else { x.carried[3][1] - x.carried[0][1] };
        }
        (p.profit, p.oci, p.received, p.pref) = ([None, old.profit[0]], [0, old.oci[0]], [0, old.received[0]], [0, old.pref[0]]);
        (p.events, p.caro, p.audit_date, p.proposed) = (String::new(), String::new(), String::new(), None);
        let next: Option<i64> = match m.client {
            Some(x) => c.query_row("SELECT id FROM years WHERE client=?1 AND year_end=?2", params![x, from.year_end + 1], |r| r.get(0)).optional().map_err(dberr)?,
            None => None,
        };
        c.execute("INSERT INTO group_parts(year,of_client,of_year,data,by_whom,at) VALUES(?1,?2,?3,?4,?5,?6)", params![to, m.client, next, json!(p).to_string(), u, now()])
            .map_err(dberr)?;
        ids.insert(old.id, c.last_insert_rowid());
    }
    let put = |kind: &str, v: Value| {
        c.execute("INSERT INTO group_items(year,kind,data,by_whom,at) VALUES(?1,?2,?3,?4,?5)", params![to, kind, v.to_string(), u, now()]).map(|_| ()).map_err(dberr)
    };
    let moved = |id: i64| ids.get(&id).copied().unwrap_or(0);
    for p in &s.pairs {
        let last = |v: Option<[Paise; 2]>| v.map(|v| [0, v[0]]);
        put("pair", json!(Pair { a: moved(p.a), b: moved(p.b), a_part: last(p.a_part), b_part: last(p.b_part), reason: String::new(), ..p.clone() }))?;
    }
    for g in &s.gains {
        put("gain", json!(Gain { seller: moved(g.seller), buyer: moved(g.buyer), amount: [0, g.amount[0]], before: g.amount[1], open: true, ..g.clone() }))?;
    }
    for x in &s.left_out {
        put("out", json!({"name": x.1, "reason": x.2}))?;
    }
    if !s.answers["smc"].is_null() {
        put("answers", json!({"smc": s.answers["smc"]}))?;
    }
    // Entities whose new year is ready come in at once. For the others, adding up says what is missing.
    let new = load(c, to)?;
    if let Some(s) = &new.group {
        let _ = refresh(c, &new, s);
    }
    Ok(())
}

/// The rows of the worksheet in one list for both years, and the posted entries, for the file.
pub fn for_file(y: &Year, s: &Stand) -> (Vec<finstruct_workbook::GroupRow>, Vec<finstruct_workbook::GroupEntry>) {
    let width = s.members.iter().filter(|m| !m.part.rows.is_empty()).count() + 3;
    let mut rows: Vec<finstruct_workbook::GroupRow> = Vec::new();
    for at in 0..2 {
        for x in worksheet(y, s, at) {
            let t = |k: &str| x[k].as_str().unwrap_or("").to_string();
            let i = rows.iter().position(|r| r.name == t("name") && r.code == t("code")).unwrap_or_else(|| {
                rows.push(finstruct_workbook::GroupRow { name: t("name"), code: t("code"), head: t("head"), cells: [vec![0; width], vec![0; width]] });
                rows.len() - 1
            });
            rows[i].cells[at] = x["cells"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        }
    }
    let line = |no: i64, title: &str, l: &finstruct_engine::EntryLine| finstruct_workbook::GroupEntry {
        no: format!("E-{no:02}"),
        title: title.into(),
        name: l.name.clone(),
        code: l.code.clone(),
        amounts: [l.cy, l.py],
    };
    let entries = y.entries.iter().filter(|e| e.status == "posted").flat_map(|e| e.lines.iter().map(|l| line(e.no, &e.narration, l))).collect();
    (rows, entries)
}

/// The group that a parent's own year stands in, for its Board's report.
pub fn of_parent(c: &Connection, y: &Year) -> Res<Option<finstruct_engine::group::Printed>> {
    let id: Option<i64> = c
        .query_row("SELECT y.id FROM clients g JOIN years y ON y.client=g.id WHERE g.group_of=?1 AND y.year_end=?2", params![y.client.id, y.year_end], |r| r.get(0))
        .optional()
        .map_err(dberr)?;
    Ok(match id {
        Some(id) => load(c, id)?.books().group,
        None => None,
    })
}
