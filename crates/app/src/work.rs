//! The workings of a year: what was typed, what follows from it, the entry behind it, and the office's own types.
use crate::db::now;
use crate::intake::{draft, Draft};
use crate::model::{dberr, load, Res, Year};
use finstruct_engine::{
    assets, build,
    calc::{from_paise, Val},
    facts,
    workings::{self, builtin, Data, Env, Spec, Step, Worked},
    Books, EntryLine, Paise,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub struct Working {
    pub id: i64,
    pub spec: Spec,
    pub title: String,
    pub data: Data,
    pub by: String,
    pub at: String,
}

/// A working with its result against the books as they stand now.
pub struct Done {
    pub working: Working,
    pub worked: Worked,
    pub steps: Result<Vec<Step>, Vec<String>>,
    pub others: BTreeMap<String, i128>,
}

impl Done {
    /// Nothing left to post: every ledger stands where the working puts it.
    pub fn settled(&self) -> bool {
        self.worked.problems.is_empty() && self.steps.as_ref().is_ok_and(|s| s.iter().all(|x| x.step == 0))
    }
    pub fn state(&self, y: &Year) -> (&'static str, String) {
        if !self.worked.problems.is_empty() {
            return ("open", format!("To be filled in: {}", self.worked.problems[0]));
        }
        if let Err(e) = &self.steps {
            return ("open", e[0].clone());
        }
        let mine = |status: &str| y.entries.iter().any(|e| e.working == Some(self.working.id) && e.status == status);
        if !self.settled() {
            return if mine("draft") {
                ("draft", "The entry waits for the reviewer".into())
            } else if mine("waived") {
                ("waived", "The reviewer left the difference unadjusted".into())
            } else if mine("posted") {
                ("stale", "The books or the facts changed after the entry was posted. Draft the rest".into())
            } else {
                ("ready", "Draft the entry".into())
            };
        }
        if let Some((what, by)) = self.worked.differences.first().filter(|_| self.working.data.remark.trim().is_empty()) {
            return ("differs", format!("{what}: ₹ {}. Correct it, or explain it in the remark", finstruct_engine::money::show(*by)));
        }
        ("done", if self.working.spec.lines.is_empty() { "Used by other workings".into() } else { "The books agree with it".into() })
    }
}

/// The built-in pages, then the office's own types in their latest approved version.
pub fn specs(c: &Connection) -> Res<Vec<Spec>> {
    let own: Vec<String> = c
        .prepare("SELECT spec FROM adj_types t WHERE status='approved' AND version=(SELECT MAX(version) FROM adj_types WHERE code=t.code AND status='approved') ORDER BY id")
        .and_then(|mut q| q.query_map([], |r| r.get(0))?.collect())
        .map_err(dberr)?;
    Ok(builtin().iter().cloned().chain(own.iter().filter_map(|s| serde_json::from_str(s).ok())).collect())
}

/// The page a working was made with. An own type keeps the version it began with.
fn spec_of(c: &Connection, code: &str, version: i64) -> Res<Spec> {
    if let Some(s) = builtin().iter().find(|s| s.id == code) {
        return Ok(s.clone());
    }
    let text: String = c
        .query_row("SELECT spec FROM adj_types WHERE code=?1 AND version=?2", params![code, version], |r| r.get(0))
        .optional()
        .map_err(dberr)?
        .ok_or("That type of adjustment does not exist")?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub fn list(c: &Connection, year: i64) -> Res<Vec<Working>> {
    let rows: Vec<(i64, String, i64, String, String, String, String)> = c
        .prepare("SELECT id,spec,version,title,data,by_whom,at FROM workings WHERE year=?1 ORDER BY id")
        .and_then(|mut q| q.query_map([year], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect())
        .map_err(dberr)?;
    rows.into_iter()
        .map(|(id, code, version, title, data, by, at)| Ok(Working { id, spec: spec_of(c, &code, version)?, title, data: serde_json::from_str(&data).unwrap_or_default(), by, at }))
        .collect()
}

pub fn env<'a>(books: &'a Books, y: &Year, others: &BTreeMap<String, i128>) -> Env<'a> {
    let mut opening = BTreeMap::new();
    for l in &y.ledgers {
        // Without an opening column, last year's figure of a balance sheet ledger is its opening balance.
        *opening.entry(l.name.clone()).or_default() += l.moves.open.unwrap_or(l.py);
    }
    Env { books: Some(books), opening, others: others.clone(), year_end: y.year_end, format: y.kind() }
}

/// Works out every page. The taxes come last, because they start from the profit and from the other pages.
pub fn run(books: &Books, y: &Year, list: Vec<Working>) -> Vec<Done> {
    let mut others: BTreeMap<String, i128> = BTreeMap::new();
    if y.mapped() {
        let pack = build(books);
        for (k, key) in [("books.pbt", "pl.pbt"), ("books.pat", "pl.pat")] {
            others.insert(
                k.into(),
                match from_paise(pack.cy(key)) {
                    Val::Num(n) => n,
                    Val::Text(_) => 0,
                },
            );
        }
    }
    let (first, last): (Vec<Working>, Vec<Working>) = list.into_iter().partition(|w| !w.spec.last);
    // One tax page may read another, so the order of the built-in list is kept: current tax before deferred tax.
    let place = |w: &Working| builtin().iter().position(|s| s.id == w.spec.id).unwrap_or(usize::MAX);
    let mut last = last;
    last.sort_by_key(|w| (place(w), w.id));
    // A page may read a page that stands further down, so the first round only collects figures.
    for w in &first {
        workings::offer(&w.spec, &workings::work(&w.spec, &w.data, &env(books, y, &others)), &mut others);
    }
    let base: BTreeMap<String, i128> = others.iter().filter(|(k, _)| k.starts_with("books.")).map(|(k, v)| (k.clone(), *v)).collect();
    let known = std::mem::replace(&mut others, base);
    let mut out = Vec::new();
    for w in first.into_iter().chain(last) {
        let seen = if w.spec.last { others.clone() } else { known.clone() };
        let e = env(books, y, &seen);
        let worked = workings::work(&w.spec, &w.data, &e);
        workings::offer(&w.spec, &worked, &mut others);
        let posted: Vec<EntryLine> = y.entries.iter().filter(|x| x.status == "posted" && x.working == Some(w.id)).flat_map(|x| x.lines.clone()).collect();
        let steps = if worked.problems.is_empty() { workings::entry(&worked, books, &w.data, &posted) } else { Err(vec![worked.problems[0].clone()]) };
        out.push(Done { working: w, worked, steps, others: seen });
    }
    out.sort_by_key(|d| (d.working.spec.last, place(&d.working), d.working.id));
    out
}

pub fn view(c: &Connection, y: &Year, books: &Books) -> Res<Value> {
    let done = run(books, y, list(c, y.id)?);
    let papers = papers(c, y.id)?;
    let rows: Vec<Value> = done
        .iter()
        .map(|d| {
            let w = &d.working;
            let (state, says) = d.state(y);
            json!({"id": w.id, "spec": w.spec, "title": w.title, "data": w.data, "by": w.by, "at": w.at, "asks": d.worked.asks, "tables": d.worked.tables, "figures": d.worked.figures,
                "problems": d.worked.problems, "differences": d.worked.differences, "steps": d.steps.as_ref().ok(), "why": d.steps.as_ref().err(), "state": state, "says": says,
                "papers": papers.iter().filter(|p| p["of"] == format!("w{}", w.id)).collect::<Vec<_>>()})
        })
        .collect();
    Ok(
        json!({"list": rows, "offered": specs(c)?.iter().filter(|s| s.offered(y.kind())).map(|s| json!({"id": s.id, "name": s.name, "standard": s.standard, "what": s.what})).collect::<Vec<_>>(), "papers": papers, "fills": fills(y, &done).len()}),
    )
}

fn papers(c: &Connection, year: i64) -> Res<Vec<Value>> {
    c.prepare("SELECT id,of,name,length(data),print,by_whom,at FROM papers WHERE year=?1 ORDER BY id")
        .and_then(|mut q| {
            q.query_map([year], |r| {
                Ok(json!({"id": r.get::<_, i64>(0)?, "of": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)?, "print": r.get::<_, String>(4)?, "by": r.get::<_, String>(5)?, "at": r.get::<_, String>(6)?}))
            })?
            .collect()
        })
        .map_err(dberr)
}

pub fn paper(c: &Connection, year: i64, id: i64) -> Res<(String, Vec<u8>)> {
    c.query_row("SELECT name,data FROM papers WHERE id=?1 AND year=?2", [id, year], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(dberr)?
        .ok_or("That paper is not here".into())
}

/// Cells of the notes that a finished working answers for this year: the fact, its value and the page it comes from.
fn fills(y: &Year, done: &[Done]) -> Vec<(String, String, String)> {
    if !y.mapped() {
        return vec![];
    }
    let mut sums: BTreeMap<String, (Paise, String)> = BTreeMap::new();
    let mut put = |key: String, v: Paise, from: &str| {
        let e = sums.entry(key).or_insert((0, from.into()));
        e.0 += v;
    };
    let code = |name: &str| y.ledgers.iter().find(|l| l.name == name).and_then(|l| l.code.clone());
    for d in done.iter().filter(|d| d.worked.problems.is_empty()) {
        let title = d.working.title.as_str();
        for t in &d.worked.tables {
            for r in &t.rows {
                let money = |k: &str| r.get(k).map_or(0, |s| s.val.paise());
                match (d.working.spec.id.as_str(), t.key.as_str()) {
                    ("fa", "register") => {
                        let Some(code) = r.get("cost_ledger").and_then(|s| code(workings::ledger_name(&s.text).0)) else { continue };
                        let id = if r.get("kind").is_some_and(|k| k.text == "Intangible") { "intangible" } else { "ppe" };
                        put(format!("t.{id}.add2.{code}"), money("add"), title);
                        put(format!("t.{id}.less2.{code}"), money("sale"), title);
                        put(format!("t.{id}.charge2.{code}"), money("charge"), title);
                        put(format!("t.{id}.back2.{code}"), money("sale_dep") + money("charge_sold"), title);
                    }
                    ("lease", "leases") => {
                        for (k, from) in [("leasemove.new", "new"), ("leasemove.paid", "paid"), ("leasedue.one", "due1"), ("leasedue.five", "due5"), ("leasedue.later", "due9")] {
                            put(format!("t.{k}.0"), money(from), title);
                        }
                    }
                    ("benefits", "rows") if r.get("name").is_some_and(|n| n.text.to_lowercase().contains("gratuity")) => {
                        for (k, from) in [("service", "service"), ("interest", "interest"), ("events", "actuarial"), ("paid", "paid")] {
                            put(format!("t.gratuity.{k}.0"), money(from), title);
                        }
                    }
                    ("msme", "bills") => put("t.msmed.interest.0".into(), money("interest"), title),
                    _ => {}
                }
            }
        }
    }
    let books = y.books();
    let pack = build(&books);
    sums.into_iter()
        .filter(|(k, _)| y.facts.get(k).is_none_or(|v| v.trim().is_empty()))
        .filter_map(|(k, (v, from))| Some((k.clone(), facts::table_fact(&pack, &k)?.clean(&finstruct_engine::money::show(v)).ok()?, from)))
        .collect()
}

fn text(b: &Value, key: &str, what: &str, max: usize) -> Res<String> {
    let t = b[key].as_str().unwrap_or("").trim().to_string();
    if t.is_empty() {
        return Err(format!("{what} is needed"));
    }
    if t.chars().count() > max {
        return Err(format!("{what} is longer than {max} characters"));
    }
    Ok(t)
}

/// Carries out one action on the workings and returns what goes into the audit trail.
pub fn act(c: &Connection, u: &str, action: &str, y: &Year, b: &Value) -> Res<(String, String, Value)> {
    let done = |what: &str, detail: String, v: Value| Ok((what.to_string(), detail, v));
    let find = |id: i64| -> Res<Working> { list(c, y.id)?.into_iter().find(|w| w.id == id).ok_or_else(|| "That working is not in this year".to_string()) };
    let id = b["id"].as_i64().unwrap_or(0);
    let save = |id: i64, title: &str, data: &Data| -> Res<()> {
        c.execute("UPDATE workings SET title=?2,data=?3,by_whom=?4,at=?5 WHERE id=?1", params![id, title, json!(data).to_string(), u, now()]).map(|_| ()).map_err(dberr)
    };
    match action {
        "work_open" => {
            if !y.mapped() {
                return Err("Confirm the mapping first".into());
            }
            let code = b["spec"].as_str().unwrap_or("");
            let spec = specs(c)?.into_iter().find(|s| s.id == code && s.offered(y.kind())).ok_or("Choose a working from the list")?;
            let version: i64 = c.query_row("SELECT COALESCE(MAX(version),0) FROM adj_types WHERE code=?1 AND status='approved'", [code], |r| r.get(0)).map_err(dberr)?;
            let mut data = Data::default();
            // Taxes that start from other pages begin with those figures.
            if code == "dtax" && list(c, y.id)?.iter().any(|w| w.spec.id == "itdep") {
                data.rows.insert("rows".into(), vec![BTreeMap::from([("name".into(), "Fixed assets".into()), ("base".into(), "=itdep.wdv".into())])]);
            }
            c.execute(
                "INSERT INTO workings(year,spec,version,title,data,by_whom,at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![y.id, code, version, spec.name, json!(data).to_string(), u, now()],
            )
            .map_err(dberr)?;
            done("Working opened", spec.name, json!({"id": c.last_insert_rowid()}))
        }
        "work_save" => {
            let w = find(id)?;
            let title = text(b, "title", "A title", 120)?;
            let data: Data = serde_json::from_value(b["data"].clone()).map_err(|_| "The working could not be read")?;
            let cells = data.asks.values().chain(data.rows.values().flatten().flat_map(|r| r.values()));
            if data.rows.values().any(|r| r.len() > 2000) || cells.into_iter().any(|t| t.chars().count() > 2000) {
                return Err("The working is too large".into());
            }
            save(w.id, &title, &data)?;
            done("Working saved", title, json!({}))
        }
        "work_drop" => {
            let w = find(id)?;
            if y.entries.iter().any(|e| e.working == Some(w.id) && e.status == "posted") {
                return Err("An entry from this working is posted. Post a correcting entry first, or change the working and draft the difference".into());
            }
            c.execute("UPDATE entries SET status='rejected',reason='The working was removed',checker=?2 WHERE working=?1 AND status='draft'", params![w.id, u]).map_err(dberr)?;
            c.execute("DELETE FROM papers WHERE year=?1 AND of=?2", params![y.id, format!("w{}", w.id)]).map_err(dberr)?;
            c.execute("DELETE FROM workings WHERE id=?1", [w.id]).map_err(dberr)?;
            done("Working removed", w.title, json!({}))
        }
        "work_draft" => {
            let books = y.books();
            let d = run(&books, y, list(c, y.id)?).into_iter().find(|d| d.working.id == id).ok_or("That working is not in this year")?;
            let steps = d.steps.map_err(|e| e.join(". "))?;
            let lines: Vec<EntryLine> = steps.into_iter().filter(|s| s.step != 0).map(|s| EntryLine { name: s.name, code: s.code, cy: s.step, py: 0 }).collect();
            if lines.is_empty() {
                return Err("The books already agree with this working, so there is no entry to make".into());
            }
            let sum: Paise = lines.iter().map(|l| l.cy).sum();
            if sum != 0 {
                return Err(format!("The two sides differ by ₹ {}", finstruct_engine::money::show(sum)));
            }
            // A new draft takes the place of the one that was not posted yet.
            c.execute("UPDATE entries SET status='rejected',reason='A later draft took its place',checker=?2 WHERE working=?1 AND status='draft'", params![id, u])
                .map_err(dberr)?;
            let spec = &d.working.spec;
            let narration = if spec.narration.is_empty() { d.working.data.asks.get("why").cloned().unwrap_or_else(|| d.working.title.clone()) } else { spec.narration.clone() };
            let kind = if b["present"] == true { "present" } else { "books" }.to_string();
            let no = draft(c, y.id, u, &Draft { narration, lines, kind, working: Some(id), reverse_next: spec.reversing || b["reverse_next"] == true, ..Default::default() })?;
            done("Entry drafted from a working", format!("E-{no:02}: {}", d.working.title), json!({"no": no}))
        }
        "work_assets" => {
            let w = find(id)?;
            if !["fa", "itdep"].contains(&w.spec.id.as_str()) {
                return Err("A register is read into the fixed asset working".into());
            }
            let name = text(b, "name", "The file name", 260)?;
            use base64::Engine;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b["data"].as_str().unwrap_or("")).map_err(|_| "The file did not arrive whole. Try again")?;
            let r = assets::read(&crate::intake::whole(bytes, &name), &name, y.year_end)?;
            // One reading fills both pages, so that the same assets stand behind the books and the tax.
            for (code, table, rows) in [("fa", "register", &r.assets), ("itdep", "blocks", &r.blocks)] {
                if rows.is_empty() {
                    continue;
                }
                let have = if w.spec.id == code { Some(find(id)?) } else { list(c, y.id)?.into_iter().find(|x| x.spec.id == code) };
                let own = match have {
                    Some(x) => x,
                    None => {
                        let v = act(c, u, "work_open", y, &json!({"spec": code}))?.2;
                        find(v["id"].as_i64().unwrap_or(0))?
                    }
                };
                let mut data = own.data;
                let mut rows = rows.clone();
                // Ledgers chosen for a category stay chosen when the register is read again.
                for row in &mut rows {
                    let before = data.rows.get(table).into_iter().flatten().find(|x| x.get("category").is_some_and(|c| Some(c) == row.get("category")));
                    for k in ["cost_ledger", "dep_ledger"] {
                        if let Some(v) = before.and_then(|x| x.get(k)) {
                            row.insert(k.into(), v.clone());
                        }
                    }
                }
                data.rows.insert(table.into(), rows);
                save(own.id, &own.title, &data)?;
            }
            done(
                "Asset register read",
                format!("File: {name}. {} assets, {} tax blocks", r.assets.len(), r.blocks.len()),
                json!({"assets": r.assets.len(), "blocks": r.blocks.len(), "notes": r.notes}),
            )
        }
        "work_notes" => {
            let books = y.books();
            let list = fills(y, &run(&books, y, list(c, y.id)?));
            for (k, v, _) in &list {
                c.execute(
                    "INSERT INTO facts(year,key,value,by_whom,at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(year,key) DO UPDATE SET value=?3,by_whom=?4,at=?5",
                    params![y.id, k, v, u, now()],
                )
                .map_err(dberr)?;
            }
            let mut from: Vec<&str> = list.iter().map(|x| x.2.as_str()).collect();
            from.dedup();
            done("Notes filled from workings", format!("{} cells from {}", list.len(), from.join(", ")), json!({"cells": list.len()}))
        }
        "paper_add" => {
            let name = text(b, "name", "The file name", 260)?;
            let of = b["of"].as_str().unwrap_or("");
            let known = match of.split_at_checked(1) {
                Some(("w", n)) => n.parse().is_ok_and(|n| find(n).is_ok()),
                Some(("e", n)) => n.parse().is_ok_and(|n: i64| y.entries.iter().any(|e| e.id == n)),
                _ => false,
            };
            if !known {
                return Err("Choose the working or the entry this paper belongs to".into());
            }
            use base64::Engine;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b["data"].as_str().unwrap_or("")).map_err(|_| "The file did not arrive whole. Try again")?;
            if bytes.is_empty() {
                return Err("The file is empty".into());
            }
            use sha2::{Digest, Sha256};
            let print = crate::db::hex(&Sha256::digest(&bytes));
            c.execute("INSERT INTO papers(year,of,name,data,print,by_whom,at) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![y.id, of, name, bytes, print, u, now()]).map_err(dberr)?;
            done("Paper attached", format!("{name}, fingerprint {}", &print[..16]), json!({"id": c.last_insert_rowid()}))
        }
        "paper_drop" => {
            let (name, _) = paper(c, y.id, id)?;
            c.execute("DELETE FROM papers WHERE id=?1", [id]).map_err(dberr)?;
            done("Paper removed", name, json!({}))
        }
        _ => Err("There is no such action".into()),
    }
}

/// The pages of last year, ready for the next: closing figures open the year, and what happened in the year is empty.
pub fn carry(c: &Connection, u: &str, from: &Year, to: i64) -> Res<usize> {
    let books = from.books();
    let mut n = 0;
    for d in run(&books, from, list(c, from.id)?).iter().filter(|d| d.working.spec.id != "common") {
        let w = &d.working;
        let data = workings::carry(&w.spec, &w.data, &d.worked);
        let version: i64 = c.query_row("SELECT version FROM workings WHERE id=?1", [w.id], |r| r.get(0)).map_err(dberr)?;
        c.execute(
            "INSERT INTO workings(year,spec,version,title,data,by_whom,at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![to, w.spec.id, version, w.title, json!(data).to_string(), u, now()],
        )
        .map_err(dberr)?;
        n += 1;
    }
    Ok(n)
}

/// The office's own types of adjustment, every version, newest first.
pub fn types(c: &Connection) -> Res<Vec<Value>> {
    c.prepare("SELECT id,code,version,spec,status,maker,checker,reason,at FROM adj_types ORDER BY code,version DESC")
        .and_then(|mut q| {
            q.query_map([], |r| {
                Ok(json!({"id": r.get::<_, i64>(0)?, "code": r.get::<_, String>(1)?, "version": r.get::<_, i64>(2)?, "spec": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or_default(),
                    "status": r.get::<_, String>(4)?, "maker": r.get::<_, String>(5)?, "checker": r.get::<_, Option<String>>(6)?, "reason": r.get::<_, Option<String>>(7)?, "at": r.get::<_, String>(8)?}))
            })?
            .collect()
        })
        .map_err(dberr)
}

/// A type is written by the preparer and used only after the reviewer approves it. A change makes a new version.
pub fn act_type(c: &Connection, u: &str, action: &str, b: &Value) -> Res<(String, String, Value)> {
    if action == "type_save" {
        let mut spec: Spec = serde_json::from_value(b["spec"].clone()).map_err(|e| format!("The type could not be read: {e}"))?;
        let code = match b["code"].as_str().filter(|c| !c.is_empty()) {
            Some(c) => c.to_string(),
            None => {
                let plain: String = spec.name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect();
                let n: i64 = c.query_row("SELECT COUNT(DISTINCT code)+1 FROM adj_types", [], |r| r.get(0)).map_err(dberr)?;
                format!("own{n}_{plain}")
            }
        };
        if builtin().iter().any(|s| s.id == code) {
            return Err("A built-in working cannot be changed. Copy it under a name of your own".into());
        }
        spec.id = code.clone();
        let wrong = spec.check();
        if !wrong.is_empty() {
            return Err(wrong.join(". "));
        }
        c.execute("DELETE FROM adj_types WHERE code=?1 AND status IN('sent','rejected')", [&code]).map_err(dberr)?;
        let version: i64 = c.query_row("SELECT COALESCE(MAX(version),0)+1 FROM adj_types WHERE code=?1", [&code], |r| r.get(0)).map_err(dberr)?;
        c.execute("INSERT INTO adj_types(code,version,spec,status,maker,at) VALUES(?1,?2,?3,'sent',?4,?5)", params![code, version, json!(spec).to_string(), u, now()])
            .map_err(dberr)?;
        return Ok(("Own adjustment type sent for approval".into(), format!("{}, version {version}", spec.name), json!({"code": code, "version": version})));
    }
    let id = b["id"].as_i64().unwrap_or(0);
    let (spec, maker, status, version): (String, String, String, i64) = c
        .query_row("SELECT spec,maker,status,version FROM adj_types WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()
        .map_err(dberr)?
        .ok_or("That type does not exist")?;
    let name = serde_json::from_str::<Spec>(&spec).map(|s| s.name).unwrap_or_default();
    let yes = b["approve"].as_bool().ok_or("Approve it or send it back")?;
    if status != "sent" {
        return Err("This version is not waiting for approval".into());
    }
    if maker == u {
        return Err("The person who made a type cannot approve it".into());
    }
    let reason = if yes { None } else { Some(text(b, "reason", "A reason", 500)?) };
    c.execute("UPDATE adj_types SET status=?2,checker=?3,reason=?4 WHERE id=?1", params![id, if yes { "approved" } else { "rejected" }, u, reason]).map_err(dberr)?;
    Ok((
        if yes { "Own adjustment type approved" } else { "Own adjustment type sent back" }.into(),
        format!("{name}, version {version}{}", reason.map(|r| format!(": {r}")).unwrap_or_default()),
        json!({}),
    ))
}

/// The workings as sheets of the linked workbook.
pub fn for_export<'a>(y: &Year, done: &'a [Done], envs: &'a [Env<'a>]) -> Vec<finstruct_workbook::Paper<'a>> {
    done.iter()
        .zip(envs)
        .map(|(d, env)| finstruct_workbook::Paper {
            spec: &d.working.spec,
            title: d.working.title.clone(),
            typed: &d.working.data,
            worked: &d.worked,
            env,
            steps: d.steps.clone().unwrap_or_default(),
            state: d.state(y).1,
        })
        .collect()
}

/// A year with its workings, for a caller that has only the number of the year.
pub fn of(c: &Connection, id: i64) -> Res<(Year, Books, Vec<Done>)> {
    let y = load(c, id)?;
    let books = y.books();
    let done = run(&books, &y, list(c, id)?);
    Ok((y, books, done))
}
