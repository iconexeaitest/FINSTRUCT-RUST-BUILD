//! Report formats of the office's own: a draft made from a Word file or from last year, the preparer's decision on each
//! paragraph, the reviewer's approval, and which format a client's year uses.
use crate::actions::{bytes, User};
use crate::db::now;
use crate::model::{dberr, Res};
use crate::reports::{work, Work};
use finstruct_reports::{
    self as reports,
    format::{self, Chosen, Extra, Fields, Item, Spec, Std},
    look::Look,
    read_docx, templates, KINDS,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub struct Row {
    pub id: i64,
    code: String,
    version: i64,
    kind: String,
    client: Option<i64>,
    pub title: String,
    source: String,
    pub spec: Spec,
    status: String,
    maker: String,
    checker: Option<String>,
    reason: Option<String>,
}

const COLS: &str = "id,code,version,kind,client,title,source,spec,status,maker,checker,reason";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        code: r.get(1)?,
        version: r.get(2)?,
        kind: r.get(3)?,
        client: r.get(4)?,
        title: r.get(5)?,
        source: r.get(6)?,
        spec: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
        status: r.get(8)?,
        maker: r.get(9)?,
        checker: r.get(10)?,
        reason: r.get(11)?,
    })
}

fn one(c: &Connection, id: i64) -> Res<Row> {
    c.query_row(&format!("SELECT {COLS} FROM report_formats WHERE id=?1"), [id], row).optional().map_err(dberr)?.ok_or_else(|| "That format does not exist".into())
}

/// The format each report of a year uses. Without one the report is in the program's own words.
pub fn chosen(c: &Connection, year: i64) -> Res<BTreeMap<String, Row>> {
    let cols = COLS.split(',').map(|x| format!("f.{x}")).collect::<Vec<_>>().join(",");
    c.prepare(&format!("SELECT {cols} FROM report_choice x JOIN report_formats f ON f.id=x.format WHERE x.year=?1 AND f.status='approved'"))
        .and_then(|mut q| q.query_map([year], |r| row(r).map(|f| (f.kind.clone(), f)))?.collect())
        .map_err(dberr)
}

impl Row {
    pub fn used(&self) -> Chosen {
        Chosen { code: self.code.clone(), spec: self.spec.clone() }
    }
    fn may_use(&self, client: i64) -> bool {
        self.client.is_none_or(|x| x == client)
    }
    fn for_all(&self) -> bool {
        self.client.is_none() || self.spec.office
    }
    fn open(&self) -> bool {
        matches!(self.status.as_str(), "draft" | "returned")
    }
}

/// The program's paragraphs of this year with the names behind them.
struct Now {
    std: Vec<Std>,
    fields: Fields,
}
fn this_year(w: &Work, kind: &str) -> Res<(reports::doc::Doc, Now)> {
    let g = w.given();
    let doc = reports::standard(&g, kind).filter(|d| !d.blocks.is_empty()).ok_or("This client does not need this report")?;
    let fields = Fields::of(&g);
    Ok((doc.clone(), Now { std: format::standards(kind, &doc, &fields), fields }))
}

fn std_of<'a>(now: &'a Now, i: &Item) -> Option<&'a Std> {
    now.std.iter().find(|s| s.part == i.part && s.key == i.key)
}

/// What stands against the words of one row, with what reading the file left unsure.
fn look(now: &Now, i: &Item) -> format::Against {
    let mut a = format::against(&i.words, Some(&format::kept(&i.standard, std_of(now, i))), &now.fields);
    a.asks.splice(0..0, i.warn.iter().cloned());
    a
}

/// The rows of a format in the order of the report: yours, only yours, and only the program's.
fn rows(f: &Row, now: &Now, answers: &BTreeMap<String, Value>) -> Vec<Value> {
    let mut out: Vec<(usize, Value)> = Vec::new();
    let at = |part: &str, key: &str| now.std.iter().position(|s| s.part == part && s.key == key);
    for i in &f.spec.items {
        let (a, std) = (look(now, i), std_of(now, i));
        let state = match () {
            _ if i.used => "used",
            _ if a.old => "old",
            _ => "check",
        };
        let split = format::kept(&i.standard, std);
        out.push((
            at(&i.part, &i.key).unwrap_or(usize::MAX),
            json!({"id": format!("i:{}:{}", i.part, i.key), "state": state, "here": std.is_some(), "program": std.map_or(i.standard.clone(), |s| s.text.clone()),
                "mine": format::preview(&i.words, Some(&split), &now.fields), "words": i.words, "standard": i.standard, "use": i.used, "stops": a.stops, "asks": a.asks}),
        ));
    }
    let place = |e: &Extra| at(&e.part, &e.after).or_else(|| now.std.iter().rposition(|s| s.part == e.part && s.section == e.section)).unwrap_or(usize::MAX);
    for e in &f.spec.extras {
        let a = format::against(&e.words, None, &now.fields);
        out.push((
            place(e),
            json!({"id": format!("x:{}", e.id), "state": "extra", "here": true, "program": "", "mine": format::preview(&e.words, None, &now.fields), "words": e.words, "under": format::preview(&e.under, None, &now.fields),
                "use": e.used, "stops": a.stops, "asks": if e.note.is_empty() { vec![] } else { vec![&e.note] }, "answer": answers.get(&format::extra_key(&f.code, &e.id))}),
        ));
    }
    // What the program needs stays, whatever the format holds.
    let mut seen = std::collections::BTreeSet::new();
    for (n, s) in now.std.iter().enumerate() {
        let id = format!("{}:{}", s.part, s.key);
        let known = f.spec.items.iter().any(|i| i.part == s.part && i.key == s.key) || f.spec.same.contains(&id);
        if f.spec.parts.iter().any(|p| p == s.part) && !s.answer && !known && seen.insert(id.clone()) {
            out.push((n, json!({"id": format!("p:{id}"), "state": "program", "here": true, "program": s.text, "use": false, "stops": [], "asks": []})));
        }
    }
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// For the Format tab: the formats this client may use, and every paragraph of those that are not settled or are in use.
pub(crate) fn view(c: &Connection, w: &Work) -> Res<Value> {
    let using = chosen(c, w.year.id)?;
    let list: Vec<Row> = c
        .prepare(&format!("SELECT {COLS} FROM report_formats WHERE client IS NULL OR client=?1 ORDER BY id DESC"))
        .and_then(|mut q| q.query_map([w.year.client.id], row)?.collect())
        .map_err(dberr)?;
    let mut now: BTreeMap<&str, Option<Now>> = BTreeMap::new();
    let mut out = Vec::new();
    for f in &list {
        let in_use = using.get(&f.kind).is_some_and(|x| x.id == f.id);
        let mut v = json!({"id": f.id, "version": f.version, "kind": f.kind, "office": f.for_all(), "title": f.title, "source": f.source, "status": f.status,
            "checker": f.checker, "reason": f.reason, "chosen": in_use, "warnings": f.spec.warnings, "not_taken": f.spec.not_taken, "read_as": f.spec.read_as,
            "items": f.spec.items.iter().filter(|i| i.used).count(), "extras": f.spec.extras.iter().filter(|e| e.used).count()});
        if in_use || f.status != "approved" {
            let now = now.entry(f.kind.as_str()).or_insert_with(|| this_year(w, &f.kind).ok().map(|x| x.1));
            if let Some(now) = now {
                v["rows"] = json!(rows(f, now, &w.values));
            }
        }
        out.push(v);
    }
    Ok(json!(out))
}

/// Formats that wait for the reviewer or came back to the preparer, by report, for the numbers beside the screens.
pub fn waiting(c: &Connection, client: i64) -> Res<Value> {
    let mut out = json!({"sent": {}, "returned": {}});
    let rows: Vec<(String, String, i64)> = c
        .prepare("SELECT status,kind,COUNT(*) FROM report_formats WHERE status IN('sent','returned') AND (client IS NULL OR client=?1) GROUP BY status,kind")
        .and_then(|mut q| q.query_map([client], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect())
        .map_err(dberr)?;
    for (status, kind, n) in rows {
        out[status][kind] = json!(n);
    }
    Ok(out)
}

/// The next year starts with the formats of this one. Its extra paragraphs are asked about again.
pub fn carry(c: &Connection, from: i64, to: i64, u: &str) -> Res<()> {
    c.execute("INSERT INTO report_choice(year,kind,format,by_whom,at) SELECT ?2,kind,format,?3,?4 FROM report_choice WHERE year=?1", params![from, to, u, now()])
        .map(|_| ())
        .map_err(dberr)
}

/// The auditor's letterhead is the office's own. The Board's report and the notice go out under the company's.
fn look_key(client: i64, kind: &str) -> String {
    if kind == "auditor" {
        "look.auditor".into()
    } else {
        format!("look.{client}.{kind}")
    }
}
pub(crate) fn look_of(c: &Connection, client: i64, kind: &str) -> Look {
    serde_json::from_str(&crate::db::setting(c, &look_key(client, kind))).unwrap_or_default()
}

/// The office's reference files, with what each one is.
fn files(c: &Connection) -> Res<Vec<(i64, String, BTreeSet<String>, String, String)>> {
    c.prepare("SELECT id,name,has,by_whom,at FROM templates ORDER BY name COLLATE NOCASE")
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(), r.get(3)?, r.get(4)?)))?.collect())
        .map_err(dberr)
}

/// What the template agent says for each report: the kind of format, why, and which reference files come closest.
pub(crate) fn suggested(c: &Connection, w: &Work) -> Res<Value> {
    let (g, files) = (w.given(), files(c)?);
    let mut out = json!({});
    for (kind, _) in KINDS {
        let s = templates::suggest(&g, kind);
        let mut list: Vec<(i32, Value)> = files
            .iter()
            .map(|(id, name, has, by, at)| {
                let f = templates::fit(&s.wants, kind, has);
                (f.score, json!({"id": id, "name": name, "by": by, "at": at, "fits": f.fits, "against": f.against, "near": f.score > 0}))
            })
            .collect();
        list.sort_by_key(|x| -x.0);
        out[kind] = json!(s);
        out[kind]["set"] = json!(templates::set(&s.wants, kind, &files.iter().map(|f| (f.0, &f.2)).collect::<Vec<_>>()));
        out[kind]["files"] = list.into_iter().map(|x| x.1).collect();
    }
    Ok(out)
}

/// A reference file as text, to read on the screen.
pub fn reference(c: &Connection, id: i64) -> Res<Value> {
    let (name, file) = reference_file(c, id)?;
    let read = read_docx::read(&name, &file)?;
    Ok(json!({"name": name, "text": read.pieces.iter().map(|p| json!([p.head, p.text])).collect::<Vec<_>>(), "tables": read.tables}))
}
fn reference_file(c: &Connection, id: i64) -> Res<(String, Vec<u8>)> {
    c.query_row("SELECT name,file FROM templates WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(dberr)?
        .ok_or_else(|| "That reference file is no longer there".into())
}

fn text(b: &Value, key: &str, max: usize) -> Res<String> {
    let t = b[key].as_str().unwrap_or("").replace("\r\n", "\n").trim().to_string();
    if t.chars().count() > max {
        return Err("That is too long".into());
    }
    Ok(t)
}

fn last_year(c: &Connection, w: &Work) -> Res<Option<Work>> {
    let id: Option<i64> = c
        .query_row("SELECT id FROM years WHERE client=?1 AND year_end<?2 ORDER BY year_end DESC LIMIT 1", params![w.year.client.id, w.year.year_end], |r| r.get(0))
        .optional()
        .map_err(dberr)?;
    // A year without its mapping has no report to read.
    Ok(id.and_then(|id| work(c, id).ok()))
}

pub(crate) fn act(c: &Connection, u: &User, w: &Work, action: &str, b: &Value) -> Res<(String, String, Value)> {
    let save = |f: &Row, spec: &Spec, status: &str| -> Res<()> {
        c.execute("UPDATE report_formats SET spec=?2,status=?3,maker=?4,at=?5 WHERE id=?1", params![f.id, json!(spec).to_string(), status, u.name, now()])
            .map(|_| ())
            .map_err(dberr)
    };
    let client = w.year.client.id;
    let kind = || -> Res<(&'static str, &'static str)> { KINDS.into_iter().find(|k| b["kind"] == k.0).ok_or_else(|| "There is no such report".into()) };
    let draft = |id: &Value| -> Res<Row> {
        let f = one(c, id.as_i64().unwrap_or(0))?;
        if !f.may_use(client) || !f.open() {
            return Err("This version cannot be changed. Start a new version from it".into());
        }
        Ok(f)
    };
    match action {
        "format_read" => {
            let (kind, title) = kind()?;
            let (doc, now_) = this_year(w, kind)?;
            let before = last_year(c, w)?;
            let (mut spec, source, name) = match b["source"].as_str().unwrap_or("") {
                source @ ("file" | "template") => {
                    let (name, bytes) = if source == "file" { (text(b, "name", 300)?, bytes(b)?) } else { reference_file(c, b["template"].as_i64().unwrap_or(0))? };
                    let read = read_docx::read(&name, &bytes)?;
                    let (mut names, end) = format::found_in(&read.pieces);
                    let given = text(b, "company", 200)?;
                    if !given.is_empty() {
                        names.insert(0, given);
                    }
                    let mut f = now_.fields.clone();
                    f.year_end = end.unwrap_or(f.year_end);
                    f.company.extend(names.iter().cloned());
                    if let Some(p) = &before {
                        f.add_answers(&p.values);
                    }
                    let mut s = format::compare(kind, read.pieces, &doc, &f, &now_.fields);
                    // An address line, or one or two likenesses that are not close, is chance: the file is another report.
                    let near: Vec<&Item> = s.items.iter().filter(|i| i.words.split_whitespace().count() > 8).collect();
                    if s.same.is_empty() && near.len() < 3 && !near.iter().any(|i| i.used) {
                        return Err(format!("No paragraph of this file is like one of the {title}. Choose the file of that report"));
                    }
                    s.not_taken.extend(read.tables.iter().map(|t| format!("A table that begins “{t}”. The program prints its own")));
                    s.read_as.extend(names);
                    s.read_as.extend(end.map(|y| format!("year ended 31 March {y}")));
                    (s, name.clone(), name.rsplit_once('.').map_or(name.clone(), |x| x.0.to_string()))
                }
                "last" => {
                    let p = before.ok_or("There is no earlier year of this client with a report. Choose its Word file")?;
                    let fy = format!("FY {}-{:02}", p.year.year_end - 1, p.year.year_end % 100);
                    let mut s = p.formats.get(kind).map(|f| f.spec.clone()).unwrap_or_default();
                    let fields = Fields::of(&p.given());
                    s.add(format::from_own(kind, &p.printed(kind)?, &fields));
                    if s.items.is_empty() && s.extras.is_empty() {
                        return Err(format!(
                            "The {title} of {fy} is in the program's own words, so there is nothing to take over. If you have it in other words, choose its Word file"
                        ));
                    }
                    (s, format!("The report of {fy}"), format!("{title}, as in {fy}"))
                }
                "copy" => {
                    let f = one(c, b["id"].as_i64().unwrap_or(0))?;
                    if !f.may_use(client) || f.kind != kind || f.status != "approved" {
                        return Err("Only an approved format of this report can be taken further".into());
                    }
                    if c.query_row("SELECT 1 FROM report_formats WHERE code=?1 AND status<>'approved'", [&f.code], |_| Ok(())).optional().map_err(dberr)?.is_some() {
                        return Err("A newer version of this format is already being worked on, here or under the client where it was begun".into());
                    }
                    let version: i64 = c.query_row("SELECT MAX(version)+1 FROM report_formats WHERE code=?1", [&f.code], |r| r.get(0)).map_err(dberr)?;
                    let spec = Spec { office: f.client.is_none(), ..f.spec.clone() };
                    c.execute(
                        "INSERT INTO report_formats(code,version,kind,client,title,source,spec,status,maker,at) VALUES(?1,?2,?3,?4,?5,?6,?7,'draft',?8,?9)",
                        params![f.code, version, kind, client, f.title, format!("Version {}", f.version), json!(spec).to_string(), u.name, now()],
                    )
                    .map_err(dberr)?;
                    return Ok(("Report format: new version begun".into(), format!("{title}: {}, version {version}", f.title), json!({"id": c.last_insert_rowid()})));
                }
                _ => return Err("Choose where the wording comes from".into()),
            };
            if let Some(id) = b.get("id").filter(|v| !v.is_null()) {
                let f = draft(id)?;
                if f.kind != kind {
                    return Err("That draft is for another report".into());
                }
                let new = (spec.items.len(), spec.same.len());
                let mut all = f.spec.clone();
                all.add(spec);
                save(&f, &all, "draft")?;
                c.execute("UPDATE report_formats SET source=?2 WHERE id=?1", params![f.id, format!("{}; {source}", f.source)]).map_err(dberr)?;
                return Ok(("Report format: file added".into(), format!("{title}: {}, {source}", f.title), json!({"id": f.id, "read": new.0, "same": new.1})));
            }
            if spec.items.is_empty() && spec.extras.is_empty() {
                return Ok(("Report format read".into(), format!("{title}: {source}. It says the same as the program"), json!({"id": null, "same": spec.same.len()})));
            }
            spec.not_taken.truncate(200);
            let n: i64 = c.query_row("SELECT COUNT(DISTINCT code)+1 FROM report_formats", [], |r| r.get(0)).map_err(dberr)?;
            // A code is never used again: the yearly answers on extra paragraphs are kept under it.
            let code = format!("{kind}{n}_{}", chrono::Local::now().format("%Y%m%d%H%M%S%3f"));
            c.execute(
                "INSERT INTO report_formats(code,version,kind,client,title,source,spec,status,maker,at) VALUES(?1,1,?2,?3,?4,?5,?6,'draft',?7,?8)",
                params![code, kind, client, name.chars().take(120).collect::<String>(), source, json!(spec).to_string(), u.name, now()],
            )
            .map_err(dberr)?;
            Ok((
                "Report format read".into(),
                format!("{title}: {source}. {} paragraphs in other words, {} only in this format", spec.items.len(), spec.extras.len()),
                json!({"id": c.last_insert_rowid(), "read": spec.items.len(), "same": spec.same.len()}),
            ))
        }
        "template_add" => {
            let (name, file) = (text(b, "name", 200)?, bytes(b)?);
            let read = read_docx::read(&name, &file)?;
            let has = templates::traits(&read.pieces);
            if !["main", "caro", "controls", "board", "notice"].iter().any(|t| has.contains(*t)) {
                return Err(format!("{name} does not read like an auditor's report, one of its annexures, a Board's report or an AGM notice"));
            }
            c.execute(
                "INSERT INTO templates(name,has,file,by_whom,at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(name) DO UPDATE SET has=?2,file=?3,by_whom=?4,at=?5",
                params![name, json!(has).to_string(), file, u.name, now()],
            )
            .map_err(dberr)?;
            Ok(("Reference file added".into(), name, json!({"has": has})))
        }
        "template_drop" => {
            let id = b["id"].as_i64().unwrap_or(0);
            let (name, _) = reference_file(c, id)?;
            c.execute("DELETE FROM templates WHERE id=?1", [id]).map_err(dberr)?;
            Ok(("Reference file taken out".into(), name, json!({})))
        }
        "report_look" => {
            let (kind, title) = kind()?;
            let look: Look = serde_json::from_value::<Look>(b["look"].clone()).map_err(|_| "The look could not be read")?.clean(kind)?;
            crate::db::set_setting(c, &look_key(client, kind), &json!(look).to_string()).map_err(dberr)?;
            let detail = if look.plain() {
                "the program's".into()
            } else {
                let font = if look.font.is_empty() { "Arial" } else { &look.font };
                format!("{font}; letterhead of {} lines; {}", look.letterhead.len(), if look.order.is_empty() { "the program's order" } else { "own order of sections" })
            };
            Ok(("Look of a report changed".into(), format!("{title}: {detail}"), json!({})))
        }
        "format_save" => {
            let f = draft(&b["id"])?;
            let now_ = this_year(w, &f.kind)?.1;
            let mut spec = f.spec.clone();
            if let Some(row) = b["row"].as_str() {
                let used = b["use"].as_bool().ok_or("Choose whose words are used")?;
                let given = b["words"].as_str().map(|_| text(b, "words", 20_000)).transpose()?;
                let stops = if let Some(id) = row.strip_prefix("x:") {
                    let e = spec.extras.iter_mut().find(|e| e.id == id).ok_or("That paragraph is not in this format")?;
                    if let Some(t) = given {
                        e.words = format::typed(&t, None, &now_.fields);
                    }
                    e.used = used;
                    format::against(&e.words, None, &now_.fields).stops
                } else {
                    let (part, key) = row.strip_prefix("i:").and_then(|r| r.split_once(':')).ok_or("That paragraph is not in this format")?;
                    let i = spec.items.iter_mut().find(|i| i.part == part && i.key == key).ok_or("That paragraph is not in this format")?;
                    let split = format::kept(&i.standard, now_.std.iter().find(|s| s.part == part && s.key == key));
                    if let Some(t) = given {
                        i.words = format::typed(&t, Some(&split), &now_.fields);
                        i.warn.clear();
                    }
                    i.used = used;
                    format::against(&i.words, Some(&split), &now_.fields).stops
                };
                if used && !stops.is_empty() {
                    return Err(stops.join(". "));
                }
                save(&f, &spec, "draft")?;
                return Ok((
                    "Report format: paragraph decided".into(),
                    format!("{}: {row}, {}", f.title, if used { "own words" } else { "the program's words" }),
                    json!({"id": f.id}),
                ));
            }
            if b["send"] != true {
                return Err("Nothing was changed".into());
            }
            let title = text(b, "title", 120)?;
            if title.is_empty() {
                return Err("Give the format a name".into());
            }
            if !spec.items.iter().any(|i| i.used) && !spec.extras.iter().any(|e| e.used) {
                return Err("No paragraph of this format is used yet".into());
            }
            let wrong = spec.items.iter().filter(|i| i.used && !look(&now_, i).stops.is_empty()).count()
                + spec.extras.iter().filter(|e| e.used && !format::against(&e.words, None, &now_.fields).stops.is_empty()).count();
            if wrong > 0 {
                return Err(format!("{wrong} of the paragraphs to be used still {} a name, a number or an old phrase", if wrong == 1 { "holds" } else { "hold" }));
            }
            // A second version stays where the first one is used.
            let office = if f.version > 1 { f.for_all() } else { b["office"] == true };
            spec.office = office;
            save(&f, &spec, "sent")?;
            c.execute("UPDATE report_formats SET title=?2,reason=NULL,checker=NULL WHERE id=?1", params![f.id, title]).map_err(dberr)?;
            Ok((
                "Report format sent for approval".into(),
                format!("{title}, version {}, for {}", f.version, if office { "every client" } else { "this client" }),
                json!({"id": f.id}),
            ))
        }
        "format_drop" => {
            let f = draft(&b["id"])?;
            c.execute("DELETE FROM report_formats WHERE id=?1", [f.id]).map_err(dberr)?;
            Ok(("Report format draft thrown away".into(), format!("{}, version {}", f.title, f.version), json!({})))
        }
        "format_approve" => {
            let f = one(c, b["id"].as_i64().unwrap_or(0))?;
            let yes = b["approve"].as_bool().ok_or("Approve it or send it back")?;
            if f.status != "sent" || !f.may_use(client) {
                return Err("This version is not waiting for approval".into());
            }
            if f.maker == u.name {
                return Err("The person who made a format cannot approve it".into());
            }
            let reason = if yes { None } else { Some(text(b, "reason", 500)?) };
            if reason.as_deref() == Some("") {
                return Err("A reason is needed".into());
            }
            c.execute("UPDATE report_formats SET status=?2,checker=?3,reason=?4 WHERE id=?1", params![f.id, if yes { "approved" } else { "returned" }, u.name, reason])
                .map_err(dberr)?;
            if yes && f.for_all() {
                // Only the approved words go to the other clients. What was left out, and the file it came from, may name the first one.
                let mut spec = f.spec;
                spec.items.retain(|i| i.used);
                spec.extras.retain(|e| e.used);
                for list in [&mut spec.not_taken, &mut spec.warnings, &mut spec.read_as] {
                    list.clear();
                }
                c.execute("UPDATE report_formats SET client=NULL,source='The office',spec=?2 WHERE id=?1", params![f.id, json!(spec).to_string()]).map_err(dberr)?;
            }
            Ok((
                if yes { "Report format approved" } else { "Report format sent back" }.into(),
                format!("{}, version {}{}", f.title, f.version, reason.map(|r| format!(": {r}")).unwrap_or_default()),
                json!({}),
            ))
        }
        "format_use" => {
            let (kind, title) = kind()?;
            let Some(id) = b["id"].as_i64() else {
                c.execute("DELETE FROM report_choice WHERE year=?1 AND kind=?2", params![w.year.id, kind]).map_err(dberr)?;
                return Ok(("Report format chosen".into(), format!("{title}: the program's own words"), json!({})));
            };
            let f = one(c, id)?;
            if f.status != "approved" || f.kind != kind || !f.may_use(client) {
                return Err("Only a format that the reviewer approved can be used, and only for its own report and client".into());
            }
            // Another version may say something else, so "true this year" is asked again.
            if w.formats.get(kind).is_none_or(|x| x.id != f.id) {
                let start = format::extra_key(&f.code, "");
                c.execute("DELETE FROM answers WHERE year=?1 AND substr(key,1,?3)=?2", params![w.year.id, start, start.len() as i64]).map_err(dberr)?;
            }
            c.execute(
                "INSERT INTO report_choice(year,kind,format,by_whom,at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(year,kind) DO UPDATE SET format=?3,by_whom=?4,at=?5",
                params![w.year.id, kind, f.id, u.name, now()],
            )
            .map_err(dberr)?;
            Ok(("Report format chosen".into(), format!("{title}: {}, version {}", f.title, f.version), json!({})))
        }
        "format_extra" => {
            let (kind, title) = kind()?;
            let f = w.formats.get(kind).ok_or("This report uses no format of your own")?;
            let e = f.spec.extras.iter().find(|e| e.used && b["extra"] == json!(e.id)).ok_or("That paragraph is not in this format")?;
            let said = match b["answer"].as_str() {
                Some("true") => Some("true"),
                Some("out") => Some("out"),
                None => None,
                _ => return Err("Say that it is true this year, or leave it out".into()),
            };
            crate::reports::put(c, w.year.id, &format::extra_key(&f.code, &e.id), said.map(|s| json!(s)).as_ref(), u, "")?;
            let short: String = e.words.chars().take(120).collect();
            Ok((
                "Paragraph of the own format".into(),
                format!(
                    "{title}: {}. {short}",
                    match said {
                        Some("true") => "true this year",
                        Some(_) => "left out this year",
                        None => "asked again",
                    }
                ),
                json!({}),
            ))
        }
        _ => Err("There is no such action".into()),
    }
}
