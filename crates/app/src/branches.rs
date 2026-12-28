//! Branches of one legal entity. Each branch brings a trial balance that tallies on its own. Accounts between branches
//! are paired and taken out; what does not cancel stays as a named difference until a person explains it.
use crate::db::now;
use crate::model::{dberr, Res, Year};
use finstruct_engine::{
    money::show,
    tb::{TbFile, TbRow},
    Books, Master, Paise,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub const MODES: [&str; 4] = ["", "combine", "separate", "both"];

pub struct Branch {
    pub id: i64,
    pub name: String,
    pub state: String,
    pub source: String,
    pub rows: Vec<TbRow>,
}

#[derive(Serialize, Clone)]
pub struct Pair {
    pub id: i64,
    /// balance: accounts between branches; trade: goods or services billed from one to the other
    pub kind: String,
    pub a: i64,
    pub a_ledger: String,
    pub b: i64,
    pub b_ledger: String,
    pub reason: String,
    /// The two balances of this year, and what is left of each year.
    pub amounts: [Paise; 2],
    pub left: [Paise; 2],
    /// The ledger that carries what is left.
    pub into: String,
}

pub fn list(c: &Connection, year: i64) -> Res<Vec<Branch>> {
    let rows: Vec<(i64, String, String, String, String)> = c
        .prepare("SELECT id,name,state,source,rows FROM branches WHERE year=?1 ORDER BY id")
        .and_then(|mut q| q.query_map([year], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect())
        .map_err(dberr)?;
    Ok(rows.into_iter().map(|(id, name, state, source, rows)| Branch { id, name, state, source, rows: serde_json::from_str(&rows).unwrap_or_default() }).collect())
}

fn total(b: &Branch, ledger: &str) -> [Paise; 2] {
    b.rows.iter().filter(|r| r.name == ledger).fold([0; 2], |a, r| [a[0] + r.cy, a[1] + r.py])
}

pub fn pairs(c: &Connection, year: i64, all: &[Branch]) -> Res<Vec<Pair>> {
    let rows: Vec<(i64, String, i64, String, i64, String, String)> = c
        .prepare("SELECT id,kind,a,a_ledger,b,b_ledger,reason FROM pairs WHERE year=?1 ORDER BY id")
        .and_then(|mut q| q.query_map([year], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect())
        .map_err(dberr)?;
    let of = |id: i64| all.iter().find(|b| b.id == id);
    Ok(rows
        .into_iter()
        .filter_map(|(id, kind, a, a_ledger, b, b_ledger, reason)| {
            let (x, y) = (of(a)?, of(b)?);
            let (p, q) = (total(x, &a_ledger), total(y, &b_ledger));
            let into = format!("Difference between {} and {}: {a_ledger}", x.name, y.name);
            Some(Pair { id, kind, a, a_ledger, b, b_ledger, reason, amounts: [p[0], q[0]], left: [p[0] + q[0], p[1] + q[1]], into })
        })
        .collect())
}

/// Accounts that look like two sides of the same thing and are not paired yet.
fn offers(all: &[Branch], have: &[Pair]) -> Vec<Value> {
    let between = |n: &str| {
        let n = n.to_lowercase();
        ["branch", "inter unit", "inter-unit", "head office", "stock transfer", "inter office", "inter-office"].iter().any(|w| n.contains(w))
            || n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "ho")
    };
    let used = |b: i64, l: &str| have.iter().any(|p| (p.a == b && p.a_ledger == l) || (p.b == b && p.b_ledger == l));
    let mut out: Vec<(i64, Value)> = Vec::new();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            for x in a.rows.iter().filter(|r| r.cy != 0 && !used(a.id, &r.name)) {
                for y in b.rows.iter().filter(|r| r.cy != 0 && !used(b.id, &r.name)) {
                    if (x.cy > 0) == (y.cy > 0) {
                        continue;
                    }
                    let (nx, ny) = (x.name.to_lowercase(), y.name.to_lowercase());
                    // Each names the other, or both speak of branches.
                    let named = nx.contains(&b.name.to_lowercase()) && ny.contains(&a.name.to_lowercase());
                    if !(named || between(&nx) && between(&ny)) {
                        continue;
                    }
                    let left = (x.cy + y.cy).abs();
                    if left > x.cy.abs().max(y.cy.abs()) / 2 {
                        continue;
                    }
                    let trade = ["sale", "purchase", "transfer in", "transfer out", "stock transfer"].iter().any(|w| nx.contains(w) || ny.contains(w));
                    let rank = if named { 0 } else { 1 << 50 } + left;
                    out.push((rank, json!({"kind": if trade { "trade" } else { "balance" }, "a": a.id, "a_ledger": x.name, "b": b.id, "b_ledger": y.name, "amounts": [x.cy, y.cy], "left": x.cy + y.cy})));
                }
            }
        }
    }
    out.sort_by_key(|x| x.0);
    // A ledger is offered once, with its best partner.
    let mut seen: Vec<(i64, String)> = Vec::new();
    out.retain(|(_, v)| {
        let k = |b: &str, l: &str| (v[b].as_i64().unwrap_or(0), v[l].as_str().unwrap_or("").to_string());
        let (p, q) = (k("a", "a_ledger"), k("b", "b_ledger"));
        let free = !seen.contains(&p) && !seen.contains(&q);
        if free {
            seen.extend([p, q]);
        }
        free
    });
    out.into_iter().map(|x| x.1).collect()
}

fn paired(pairs: &[Pair], branch: i64, ledger: &str) -> bool {
    pairs.iter().any(|p| (p.a == branch && p.a_ledger == ledger) || (p.b == branch && p.b_ledger == ledger))
}

/// One trial balance for the entity: ledgers of the same name added, paired accounts out, each difference on its own.
pub fn combine(all: &[Branch], pairs: &[Pair]) -> TbFile {
    let mut rows: Vec<TbRow> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let add = |a: Option<Paise>, b: Option<Paise>| a.zip(b).map(|(a, b)| a + b);
    for b in all {
        for r in b.rows.iter().filter(|r| !paired(pairs, b.id, &r.name)) {
            match at.get(&r.name) {
                Some(i) => {
                    let x = &mut rows[*i];
                    x.cy += r.cy;
                    x.py += r.py;
                    x.adj_dr += r.adj_dr;
                    x.adj_cr += r.adj_cr;
                    (x.open, x.dr, x.cr) = (add(x.open, r.open), add(x.dr, r.dr), add(x.cr, r.cr));
                }
                None => {
                    at.insert(r.name.clone(), rows.len());
                    rows.push(r.clone());
                }
            }
        }
    }
    for p in pairs.iter().filter(|p| p.left != [0, 0]) {
        rows.push(TbRow { name: p.into.clone(), cy: p.left[0], py: p.left[1], ..Default::default() });
    }
    let taken = pairs.iter().map(|p| p.amounts[0].abs().min(p.amounts[1].abs())).sum::<Paise>();
    let mut notes = vec![format!("Added from {} branches: {}", all.len(), all.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join(", "))];
    if !pairs.is_empty() {
        notes.push(format!("₹ {} between branches was taken out on both sides", show(taken)));
    }
    let open = pairs.iter().filter(|p| p.left != [0, 0]).count();
    if open > 0 {
        notes.push(format!("{open} accounts between branches do not cancel. Each difference is a ledger of its own"));
    }
    TbFile { has_py: rows.iter().any(|r| r.py != 0), rows, columns: vec![], left_out: vec![], notes }
}

/// The ledgers of the year are the branches added together, no more and no less.
pub(crate) fn in_step(y: &Year, t: &TbFile) -> bool {
    let sums = |it: &mut dyn Iterator<Item = (&str, Paise, Paise)>| {
        let mut m: BTreeMap<String, [Paise; 2]> = BTreeMap::new();
        for (n, cy, py) in it {
            let e = m.entry(n.to_string()).or_default();
            *e = [e[0] + cy, e[1] + py];
        }
        m.retain(|_, v| *v != [0, 0]);
        m
    };
    let mut have = sums(&mut y.ledgers.iter().map(|l| (l.name.as_str(), l.cy, l.py)));
    let mut want = sums(&mut t.rows.iter().map(|r| (r.name.as_str(), r.cy, r.py)));
    if !t.has_py {
        have.values_mut().for_each(|v| v[1] = 0);
        want.values_mut().for_each(|v| v[1] = 0);
        have.retain(|_, v| *v != [0, 0]);
    }
    have == want
}

#[derive(Serialize)]
pub struct Row {
    pub label: String,
    /// group, line or total
    pub kind: &'static str,
    pub cells: Vec<Paise>,
}

/// The statements of each branch side by side, then what is taken out, the entity's own entries and the total.
#[derive(Serialize)]
pub struct Side {
    pub cols: Vec<String>,
    pub bs: Vec<Row>,
    pub pl: Vec<Row>,
    /// Ledgers of a branch that have no confirmed head in the entity's mapping.
    pub unmapped: Vec<String>,
}

pub fn side_by_side(y: &Year, books: &Books, all: &[Branch], pairs: &[Pair]) -> Side {
    let master = Master::of(y.kind());
    let n = all.len();
    let (out, own, sum) = (n, n + 1, n + 2);
    let mut cols: Vec<String> = all.iter().map(|b| b.name.clone()).collect();
    cols.extend(["Taken out".into(), "Entries of the entity".into(), "Total".into()]);
    let head: HashMap<&str, &str> = books.ledgers.iter().map(|l| (l.name.as_str(), l.code.as_str())).collect();
    let mut cells: BTreeMap<String, Vec<Paise>> = BTreeMap::new();
    let mut between = vec![0; n + 3];
    let mut unmapped = Vec::new();
    let mut put = |code: &str, col: usize, v: Paise| cells.entry(code.to_string()).or_insert_with(|| vec![0; n + 3])[col] += v;
    // Goods billed between branches stay in the statements of each branch, on a line of their own.
    let mut billed = [vec![0; n + 3], vec![0; n + 3]];
    let trade = |b: i64, l: &str| pairs.iter().any(|p| p.kind == "trade" && ((p.a == b && p.a_ledger == l) || (p.b == b && p.b_ledger == l)));
    for (i, b) in all.iter().enumerate() {
        for r in &b.rows {
            if trade(b.id, &r.name) {
                let to = &mut billed[usize::from(r.cy > 0)];
                to[i] += r.cy;
                to[out] -= r.cy;
            } else if paired(pairs, b.id, &r.name) {
                between[i] += r.cy;
                between[out] -= r.cy;
            } else if let Some(code) = head.get(r.name.as_str()) {
                put(code, i, r.cy);
            } else if r.cy != 0 {
                unmapped.push(format!("{} ({})", r.name, b.name));
            }
        }
    }
    for p in pairs.iter().filter(|p| p.left[0] != 0) {
        match head.get(p.into.as_str()) {
            Some(code) => put(code, out, p.left[0]),
            None => unmapped.push(p.into.clone()),
        }
    }
    for l in books.entries.iter().flat_map(|e| &e.lines) {
        put(&l.code, own, l.cy);
    }
    let close = |v: &mut Vec<Paise>| v[sum] = v[..sum].iter().sum();
    cells.values_mut().for_each(close);
    close(&mut between);
    billed.iter_mut().for_each(close);
    let page = |keep: &dyn Fn(&finstruct_engine::master::MasterLine) -> bool, title: &str, more: Option<(&str, &Vec<Paise>)>, rows: &mut Vec<Row>| -> Vec<Paise> {
        let mut all = vec![0; n + 3];
        let mut last = (String::new(), String::new());
        for m in master.lines.iter().filter(|m| m.mappable() && keep(m)) {
            let Some(v) = cells.get(&m.code) else { continue };
            if last.0 != m.group {
                rows.push(Row { label: m.group.clone(), kind: "group", cells: vec![] });
            }
            let same = (m.group.clone(), m.heading.clone());
            if same != last {
                rows.push(Row { label: m.heading.clone(), kind: "line", cells: vec![0; n + 3] });
                last = same;
            }
            if let Some(r) = rows.last_mut() {
                for (i, x) in v.iter().enumerate() {
                    r.cells[i] += m.sign() * x;
                    all[i] += x;
                }
            }
        }
        if !title.is_empty() {
            let k = if title == "Total assets" || title == "Total expenses" { 1 } else { -1 };
            if let Some((label, v)) = more.filter(|m| m.1.iter().any(|x| *x != 0)) {
                rows.push(Row { label: label.into(), kind: "line", cells: v.iter().map(|x| k * x).collect() });
                all.iter_mut().zip(v).for_each(|(a, x)| *a += x);
            }
            rows.push(Row { label: title.into(), kind: "total", cells: all.iter().map(|x| k * x).collect() });
        }
        all
    };
    let (mut bs, mut pl) = (Vec::new(), Vec::new());
    let income = page(&|m| m.statement == "PL" && m.sign() < 0, "Total income", Some(("Billed to other branches", &billed[0])), &mut pl);
    let costs = page(&|m| m.statement == "PL" && m.sign() > 0, "Total expenses", Some(("Billed by other branches", &billed[1])), &mut pl);
    let oci = page(&|m| m.statement == "OCI", "", None, &mut pl);
    let result: Vec<Paise> = (0..n + 3).map(|i| -(income[i] + costs[i] + oci[i])).collect();
    pl.push(Row { label: "Result of the year".into(), kind: "total", cells: result.clone() });
    page(&|m| m.statement == "BS" && m.side.as_deref() == Some("ASSETS"), "Total assets", None, &mut bs);
    let mut owed = page(&|m| m.statement == "BS" && m.side.as_deref() != Some("ASSETS"), "", None, &mut bs);
    bs.push(Row { label: "Result of the year".into(), kind: "line", cells: result.clone() });
    bs.push(Row { label: "Accounts with the head office and other branches".into(), kind: "line", cells: between.iter().map(|x| -x).collect() });
    owed.iter_mut().enumerate().for_each(|(i, x)| *x = -*x + result[i] - between[i]);
    bs.push(Row { label: "Total funds and liabilities".into(), kind: "total", cells: owed });
    Side { cols, bs, pl, unmapped }
}

pub fn view(c: &Connection, y: &Year, books: &Books) -> Res<Value> {
    let all = list(c, y.id)?;
    let pairs = pairs(c, y.id, &all)?;
    let t = combine(&all, &pairs);
    let ledgers = |b: &Branch| b.rows.iter().map(|r| json!([r.name, r.cy, r.py])).collect::<Vec<_>>();
    Ok(json!({
        "mode": y.branch,
        "list": all.iter().map(|b| json!({"id": b.id, "name": b.name, "state": b.state, "source": b.source, "ledgers": ledgers(b)})).collect::<Vec<_>>(),
        "pairs": pairs, "offers": offers(&all, &pairs), "in_step": !all.is_empty() && in_step(y, &t),
        "sides": if y.mapped() && !all.is_empty() && y.branch != "combine" { json!(side_by_side(y, books, &all, &pairs)) } else { Value::Null },
    }))
}

/// What stops a signature: branches changed after they were added together, or a difference nobody has explained.
pub fn open(c: &Connection, y: &Year) -> Res<Option<(usize, Vec<String>)>> {
    let all = list(c, y.id)?;
    if all.is_empty() {
        return Ok(None);
    }
    let pairs = pairs(c, y.id, &all)?;
    let mut out: Vec<String> =
        pairs.iter().filter(|p| p.left != [0, 0] && p.reason.trim().is_empty()).map(|p| format!("{}, ₹ {}, has no explanation", p.into, show(p.left[0]))).collect();
    if !in_step(y, &combine(&all, &pairs)) {
        out.push("The branches changed after they were added together. Add them again on C3".into());
    }
    Ok(Some((all.len(), out)))
}

pub fn act(c: &Connection, action: &str, y: &Year, b: &Value) -> Res<(String, String)> {
    let word = |k: &str| b[k].as_str().unwrap_or("").trim().to_string();
    let id = b["id"].as_i64().unwrap_or(0);
    match action {
        "branch_mode" => {
            let mode = word("mode");
            if !MODES.contains(&mode.as_str()) {
                return Err("Choose how the branches are brought together".into());
            }
            c.execute("UPDATE years SET branch=?2 WHERE id=?1", params![y.id, mode]).map_err(dberr)?;
            Ok(("Branches".into(), if mode.is_empty() { "None".into() } else { mode }))
        }
        "branch_drop" => {
            let name: String =
                c.query_row("SELECT name FROM branches WHERE id=?1 AND year=?2", [id, y.id], |r| r.get(0)).optional().map_err(dberr)?.ok_or("That branch is not in this year")?;
            c.execute("DELETE FROM pairs WHERE year=?1 AND (a=?2 OR b=?2)", [y.id, id]).map_err(dberr)?;
            c.execute("DELETE FROM branches WHERE id=?1", [id]).map_err(dberr)?;
            Ok(("Branch removed".into(), name))
        }
        "pair_save" => {
            let all = list(c, y.id)?;
            let one = |b_key: &str, l_key: &str| -> Res<(i64, String)> {
                let b = all.iter().find(|x| Some(x.id) == b[b_key].as_i64()).ok_or("Choose two branches")?;
                let l = word(l_key);
                b.rows.iter().any(|r| r.name == l).then_some((b.id, l)).ok_or_else(|| "Choose a ledger of each branch".to_string())
            };
            let (p, q) = (one("a", "a_ledger")?, one("b", "b_ledger")?);
            if p.0 == q.0 {
                return Err("Choose two different branches".into());
            }
            let have = pairs(c, y.id, &all)?;
            if have.iter().any(|x| x.id != id && [&p, &q].iter().any(|s| (x.a == s.0 && x.a_ledger == s.1) || (x.b == s.0 && x.b_ledger == s.1))) {
                return Err("One of these ledgers is already in a pair".into());
            }
            let kind = Some(word("kind")).filter(|k| ["balance", "trade"].contains(&k.as_str())).ok_or("Say whether these are balances or billing between branches")?;
            let reason: String = word("reason").chars().take(500).collect();
            if id > 0 {
                c.execute("UPDATE pairs SET kind=?3,a=?4,a_ledger=?5,b=?6,b_ledger=?7,reason=?8 WHERE id=?1 AND year=?2", params![id, y.id, kind, p.0, p.1, q.0, q.1, reason])
                    .map_err(dberr)?;
            } else {
                c.execute("INSERT INTO pairs(year,kind,a,a_ledger,b,b_ledger,reason) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![y.id, kind, p.0, p.1, q.0, q.1, reason])
                    .map_err(dberr)?;
            }
            Ok(("Branch accounts paired".into(), format!("\"{}\" with \"{}\"{}", p.1, q.1, if reason.is_empty() { String::new() } else { format!(". Difference: {reason}") })))
        }
        _ => {
            if c.execute("DELETE FROM pairs WHERE id=?1 AND year=?2", [id, y.id]).map_err(dberr)? == 0 {
                return Err("That pair does not exist".into());
            }
            Ok(("Branch pair removed".into(), String::new()))
        }
    }
}

/// Keeps the trial balance of a branch. The same name again replaces it and keeps its pairs.
pub fn keep(c: &Connection, y: &Year, name: &str, state: &str, source: &str, t: &TbFile) -> Res<i64> {
    let rows = json!(t.rows).to_string();
    c.execute(
        "INSERT INTO branches(year,name,state,source,rows,at) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(year,name) DO UPDATE SET state=?3,source=?4,rows=?5,at=?6",
        params![y.id, name, state, source, rows, now()],
    )
    .map_err(dberr)?;
    let id: i64 = c.query_row("SELECT id FROM branches WHERE year=?1 AND name=?2", params![y.id, name], |r| r.get(0)).map_err(dberr)?;
    // A pair whose ledger is no longer there cannot stand.
    let names: Vec<&str> = t.rows.iter().map(|r| r.name.as_str()).collect();
    for p in pairs(c, y.id, &list(c, y.id)?)? {
        if (p.a == id && !names.contains(&p.a_ledger.as_str())) || (p.b == id && !names.contains(&p.b_ledger.as_str())) {
            c.execute("DELETE FROM pairs WHERE id=?1", [p.id]).map_err(dberr)?;
        }
    }
    Ok(id)
}
