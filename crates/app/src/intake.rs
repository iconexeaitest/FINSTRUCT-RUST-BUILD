//! From the client's file to the ledgers of a year: the look at the file, acceptance, last year's figures, the
//! roll-over to the next year, and the comparison of opening balances with last year's signed closing.
use crate::db::now;
use crate::model::{self, dberr, load, Res, Year};
use finstruct_agents as agents;
use finstruct_engine::{
    cashflow,
    money::show,
    tb::{self, Layout, TbFile, TbRow},
    wtb, EntryLine, Format, Master, Paise,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;

/// A workbook saved without the results of its formulas is worked out first.
pub fn whole(bytes: Vec<u8>, name: &str) -> Res<Vec<u8>> {
    finstruct_connect::unpacks(&bytes)?;
    let lower = name.to_lowercase();
    Ok(if lower.ends_with(".xlsx") || lower.ends_with(".xlsm") { finstruct_workbook::values(bytes) } else { bytes })
}

fn remembered(c: &Connection, client: i64) -> Option<Layout> {
    let kept: Option<String> = c.query_row("SELECT layout FROM clients WHERE id=?1", [client], |r| r.get(0)).optional().ok().flatten().flatten();
    kept.and_then(|k| serde_json::from_str(&k).ok())
}

/// Keeps how this client's file is laid out, with its headings.
pub fn remember(c: &Connection, client: i64, l: &Layout, bytes: &[u8], name: &str) -> Res<()> {
    let seen = tb::look(bytes, name)?;
    let Some(g) = seen.sheets.iter().find(|g| g.name == l.sheet) else { return Ok(()) };
    let l = l.clone().with_titles(&g.rows);
    c.execute("UPDATE clients SET layout=?2 WHERE id=?1", params![client, json!(l).to_string()]).map(|_| ()).map_err(dberr)
}

/// What the person sees before anything is read: the first rows, and what each column seems to hold. The way the
/// client's last file was read comes first when this file has the same headings.
pub fn look(c: &Connection, client: i64, bytes: &[u8], name: &str, b: &Value) -> Res<Value> {
    let mut seen = tb::look(bytes, name)?;
    let of = |s: &str| seen.sheets.iter().find(|g| g.name == s);
    if let Some(sheet) = b["sheet"].as_str() {
        let g = of(sheet).ok_or("The file has no such sheet")?;
        let head = b["head"].as_u64().map(|h| h as usize).unwrap_or(0).min(g.rows.len().saturating_sub(1));
        let cols = tb::columns_of(&g.rows, head);
        seen.layout = Layout { sheet: sheet.into(), head, cols, ..Default::default() };
        seen.sure = seen.layout.usable();
    } else if let Some(k) = remembered(c, client) {
        if of(&k.sheet).is_some_and(|g| k.fits(&g.rows)) && (k.sheet == seen.layout.sheet || !seen.sure) {
            (seen.layout, seen.sure) = (k, true);
        }
    }
    let mut out = json!(seen);
    out["roles"] = json!(tb::ROLES);
    Ok(out)
}

/// How to read a file: what the person said, or else what `look` would suggest.
pub fn layout(c: &Connection, client: i64, bytes: &[u8], name: &str, b: &Value) -> Res<(Layout, bool)> {
    if !b["layout"].is_null() {
        return serde_json::from_value(b["layout"].clone()).map(|l| (l, true)).map_err(|_| "The choice of columns could not be read".into());
    }
    let seen = look(c, client, bytes, name, &Value::Null)?;
    Ok((serde_json::from_value(seen["layout"].clone()).map_err(|e| e.to_string())?, seen["sure"] == true))
}

/// The head a file names for a ledger, in the codes of this format.
fn head_in_file(format: Format, r: &TbRow) -> Option<String> {
    let m = Master::of(format);
    let by_code = || r.code.as_deref().and_then(|c| m.by_ref(c));
    m.by_name(&r.hint.sub).or_else(by_code).map(|l| l.code.clone()).or_else(|| r.code.clone())
}

/// The class in the file becomes the class of the ledger when the head allows it and it is not the usual one.
pub fn class_from_file(c: &Connection, ledger: i64) -> Res<()> {
    let row: Option<(Option<String>, Option<String>, Option<String>)> =
        c.query_row("SELECT code,flow,file_flow FROM ledgers WHERE id=?1", [ledger], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(dberr)?;
    let Some((Some(code), None, Some(want))) = row else { return Ok(()) };
    let Some(m) = Master::find(&code) else { return Ok(()) };
    let want = want.trim().to_lowercase();
    if cashflow::flow_for(m).class == want {
        return Ok(());
    }
    if let Some((line, _)) = cashflow::choices(m).into_iter().find(|(line, _)| cashflow::class(line) == want) {
        c.execute("UPDATE ledgers SET flow=?2 WHERE id=?1", params![ledger, line]).map_err(dberr)?;
    }
    Ok(())
}

/// The year before of the same client, when it holds confirmed figures.
pub fn year_before(c: &Connection, y: &Year) -> Res<Option<Year>> {
    let id: Option<i64> = c.query_row("SELECT id FROM years WHERE client=?1 AND year_end=?2", params![y.client.id, y.year_end - 1], |r| r.get(0)).optional().map_err(dberr)?;
    Ok(id.map(|i| load(c, i)).transpose()?.filter(Year::mapped))
}

/// The final closing of each ledger with every posted entry, by name.
fn finals(y: &Year) -> Vec<wtb::WtbRow> {
    wtb::rows(&y.books())
}

/// Last year's column for a file that has none: the final closing that this program holds for the year before.
fn fill_previous(before: &Year, t: &mut TbFile) {
    let mut last: Vec<(String, Paise)> = finals(before).into_iter().map(|r| (r.name, r.fin)).collect();
    for r in &mut t.rows {
        if let Some(i) = last.iter().position(|x| x.0 == r.name) {
            r.py = last.remove(i).1;
        }
    }
    for (name, py) in last.into_iter().filter(|x| x.1 != 0) {
        t.rows.push(TbRow { name, py, ..Default::default() });
    }
    t.has_py = true;
    t.notes.retain(|n| !n.starts_with("No last year column"));
    t.notes.push(format!("Last year's figures come from FY {}-{:02} in this program", before.year_end - 1, before.year_end % 100));
}

pub struct Accepted {
    pub kept: usize,
    pub added: usize,
    pub gone: usize,
    pub asked: usize,
}

pub fn accept(c: &Connection, id: i64, source: &str, t: &mut TbFile) -> Res<Accepted> {
    let old = load(c, id)?;
    let format = old.kind();
    if !t.has_py {
        if let Some(b) = year_before(c, &old)? {
            fill_previous(&b, t);
        }
    }
    // A ledger that is still there keeps its row, and so its confirmed head, unless its balance changed side.
    let mut free: Vec<Option<&model::LedgerRow>> = old.ledgers.iter().map(Some).collect();
    let mut done = Accepted { kept: 0, added: 0, gone: 0, asked: 0 };
    let mut moved: HashMap<&str, [Paise; 2]> = HashMap::new();
    // A file with closing balances only does not wipe out the openings that came from last year.
    let keeps = t.rows.iter().all(|r| r.open.is_none()) && old.ledgers.iter().any(|l| l.moves.open.is_some());
    if keeps {
        t.notes.push("The opening balances already in this year are kept, because the file holds none".into());
    }
    for (pos, r) in t.rows.iter().enumerate() {
        // A rolled-over year has no groups of its own yet, so there the name is enough.
        let same = free.iter_mut().find(|l| l.is_some_and(|l| l.name == r.name && (l.group == r.group || old.awaiting || l.group.is_none()))).and_then(Option::take);
        // A new ledger that one of our own entries already used is offered the head of that entry.
        let ours = || old.entries.iter().flat_map(|e| &e.lines).find(|l| l.name == r.name).map(|l| l.code.clone());
        let code = head_in_file(format, r).or_else(ours);
        let hint = json!(r.hint).to_string();
        let open = if keeps { Some(same.as_ref().and_then(|l| l.moves.open).unwrap_or(0)) } else { r.open };
        let row = match same {
            Some(l) => {
                let new = agents::Item { cy: r.cy, py: r.py, ..l.item() };
                let turned = !old.awaiting && new.debit() != l.item().debit();
                moved.insert(&l.name, [r.cy - l.cy, r.py - l.py]);
                c.execute(
                    "UPDATE ledgers SET pos=?2,cy=?3,py=?4,file_code=?5,grp=COALESCE(?6,grp) WHERE id=?1",
                    params![l.id, pos as i64, r.cy, r.py, code.or_else(|| l.file_code.clone()), r.group],
                )
                .map_err(dberr)?;
                if turned {
                    c.execute("UPDATE ledgers SET code=NULL,category=NULL,flow=NULL,by_whom=NULL,at=NULL WHERE id=?1", [l.id]).map_err(dberr)?;
                    c.execute("DELETE FROM facts WHERE year=?1 AND key=?2", params![id, format!("net:{}", l.id)]).map_err(dberr)?;
                } else {
                    done.kept += usize::from(l.code.is_some());
                }
                l.id
            }
            None => {
                done.added += 1;
                moved.insert(&r.name, [r.cy, r.py]);
                c.execute("INSERT INTO ledgers(year,pos,name,grp,file_code,cy,py) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![id, pos as i64, r.name, r.group, code, r.cy, r.py])
                    .map_err(dberr)?;
                c.last_insert_rowid()
            }
        };
        c.execute(
            "UPDATE ledgers SET open=?2,dr=?3,cr=?4,adj_dr=?5,adj_cr=?6,hint=CASE WHEN ?7='{}' THEN hint ELSE ?7 END,file_flow=?8 WHERE id=?1",
            params![row, open, r.dr, r.cr, r.adj_dr, r.adj_cr, hint, r.flow],
        )
        .map_err(dberr)?;
    }
    for l in free.into_iter().flatten() {
        done.gone += 1;
        moved.insert(&l.name, [-l.cy, -l.py]);
        c.execute("DELETE FROM ledgers WHERE id=?1", [l.id]).map_err(dberr)?;
        c.execute("DELETE FROM facts WHERE year=?1 AND key=?2", params![id, format!("net:{}", l.id)]).map_err(dberr)?;
    }
    c.execute(
        "UPDATE years SET source=?2,tb_notes=?3,tb_problem=NULL,awaiting=0 WHERE id=?1",
        params![id, source, json!({"columns": t.columns, "left_out": t.left_out, "notes": t.notes}).to_string()],
    )
    .map_err(dberr)?;
    // An entry may now be inside the new balances. Only a person can say. One that was never meant for the client's
    // books is asked about when its ledgers moved, as they do when our own working trial balance is read back.
    if !old.ledgers.is_empty() {
        for e in old.entries.iter().filter(|e| e.status == "posted" && e.step.is_none()) {
            let year = usize::from(e.kind == "py");
            let lines: Vec<(&str, Paise)> = e.lines.iter().map(|l| (l.name.as_str(), [l.cy, l.py][year])).filter(|l| l.1 != 0).collect();
            let by = |n: &str| moved.get(n).map_or(0, |m| m[year]);
            let same = lines.iter().all(|l| by(l.0) == l.1);
            let some = lines.iter().any(|l| by(l.0) != 0);
            if e.kind != "books" && !some {
                continue;
            }
            let says = if same {
                "Every ledger of this entry moved by its amount, so the client seems to have passed it"
            } else if some {
                "Some ledgers of this entry moved, but not by its amounts. Compare them"
            } else {
                "No ledger of this entry moved, so the client does not seem to have passed it"
            };
            c.execute("UPDATE entries SET asked=?2 WHERE id=?1", params![e.id, says]).map_err(dberr)?;
            done.asked += 1;
        }
    }
    Ok(done)
}

/// Last year's figures for ledgers that are already here, from a second file or as typed. Both must tally.
pub fn previous(c: &Connection, y: &Year, given: Vec<(String, Paise)>, exact: bool) -> Res<(usize, usize)> {
    let total: Paise = given.iter().map(|g| g.1).sum();
    if total.abs() > y.settings.tolerance {
        return Err(format!("Last year does not sum to zero. Difference: ₹ {}", show(total)));
    }
    let mut left: Vec<&model::LedgerRow> = y.ledgers.iter().collect();
    let mut found = Vec::new();
    let mut new = Vec::new();
    for (name, py) in given {
        match left.iter().position(|l| l.name == name) {
            Some(i) => found.push((left.remove(i).id, py)),
            None if py != 0 => new.push((name, py)),
            None => {}
        }
    }
    if exact && !new.is_empty() {
        return Err(format!("\"{}\" is not in the trial balance", new[0].0));
    }
    c.execute("UPDATE ledgers SET py=0 WHERE year=?1", [y.id]).map_err(dberr)?;
    for (id, py) in &found {
        c.execute("UPDATE ledgers SET py=?2 WHERE id=?1", params![id, py]).map_err(dberr)?;
    }
    for (i, (name, py)) in new.iter().enumerate() {
        c.execute("INSERT INTO ledgers(year,pos,name,cy,py) VALUES(?1,?2,?3,0,?4)", params![y.id, (y.ledgers.len() + i) as i64, name, py]).map_err(dberr)?;
    }
    Ok((found.len(), new.len()))
}

/// One ledger as the next year finds it.
struct Carried {
    name: String,
    code: String,
    open: Paise,
    /// The final closing, which is next year's previous year figure.
    fin: Paise,
    id: Option<i64>,
}

fn on_balance_sheet(code: &str) -> bool {
    Master::find(code).is_some_and(|m| m.statement == "BS")
}

/// The head that takes the profit of a finished year.
fn surplus(format: Format) -> &'static str {
    match format {
        Format::Div2 => "IA_EL006",
        f => agents::same_as(f, "IA_EL006").unwrap_or_default(),
    }
}

/// The head that last year's profit goes to: the surplus, or without a ledger for it the largest balance of the
/// owners' funds.
fn profit_to<'a>(format: Format, held: impl Iterator<Item = (&'a str, Paise)> + Clone) -> String {
    let (master, usual) = (Master::of(format), surplus(format).to_string());
    if held.clone().any(|r| r.0 == usual) || master.get(&usual).is_some_and(|m| m.heading == "Other equity") {
        return usual;
    }
    held.filter(|r| master.get(r.0).is_some_and(|m| m.is_fund())).min_by_key(|r| r.1).map_or(usual, |r| r.0.to_string())
}

/// Opening balances and net movements for a trial balance that came without them, at a person's word. Openings are last
/// year's closing: from the year before in this program, else from the last year column. What was brought in stays.
pub fn fill_moves(c: &Connection, u: &str, y: &Year) -> Res<String> {
    if y.awaiting || !y.mapped() {
        return Err("Bring in the trial balance and confirm the mapping first".into());
    }
    let [no_open, no_moves] = wtb::lacks(&wtb::rows(&y.books()));
    if !no_open && !no_moves {
        return Err("The trial balance already holds opening balances and transactions".into());
    }
    let mut opens: Vec<Paise> = y.ledgers.iter().map(|l| l.moves.open.unwrap_or(0)).collect();
    if no_open {
        if let Some(before) = year_before(c, y)? {
            let mut last: Vec<(String, Paise)> = carried(&before).into_iter().map(|r| (r.name, r.open)).collect();
            for (l, open) in y.ledgers.iter().zip(&mut opens) {
                *open = last.iter().position(|x| x.0 == l.name).map_or(0, |i| last.swap_remove(i).1);
            }
        } else if y.ledgers.iter().any(|l| l.py != 0) {
            let code = |l: &model::LedgerRow| l.code.clone().unwrap_or_default();
            for (l, open) in y.ledgers.iter().zip(&mut opens) {
                *open = if on_balance_sheet(&code(l)) { l.py } else { 0 };
            }
            let left: Paise = y.ledgers.iter().map(|l| l.py).sum::<Paise>() - opens.iter().sum::<Paise>();
            let codes: Vec<String> = y.ledgers.iter().map(code).collect();
            let to = profit_to(y.kind(), codes.iter().zip(&y.ledgers).map(|(c, l)| (c.as_str(), l.py)));
            if left != 0 {
                let at = (0..codes.len())
                    .filter(|i| codes[*i] == to)
                    .min_by_key(|i| y.ledgers[*i].py)
                    .ok_or("No ledger takes last year's profit. Bring in a trial balance with its opening balances")?;
                opens[at] += left;
            }
        } else {
            return Err("There are no figures of last year to take the openings from. Bring in a trial balance with its opening balances, or read last year on C2".into());
        }
    }
    for (l, open) in y.ledgers.iter().zip(&opens) {
        let net = l.cy - l.moves.adj_dr + l.moves.adj_cr - open;
        let (dr, cr) = if no_moves { (Some(net.max(0)), Some((-net).max(0))) } else { (l.moves.dr, l.moves.cr) };
        c.execute("UPDATE ledgers SET open=?2,dr=?3,cr=?4 WHERE id=?1", params![l.id, open, dr, cr]).map_err(dberr)?;
    }
    let what = match (no_open, no_moves) {
        (true, true) => "Opening balances are last year's closing, and debit and credit show the net movement of the year",
        (true, false) => "Opening balances are last year's closing",
        _ => "Debit and credit show the net movement of the year",
    };
    let day = now();
    let note = format!("{what}. Filled in by {u} on {}-{}-{}, because the trial balance brought in did not hold them", &day[8..10], &day[5..7], &day[..4]);
    let mut notes = y.tb_notes.clone();
    if !notes.is_object() {
        notes = json!({});
    }
    notes["filled"] = json!(note);
    c.execute("UPDATE years SET tb_notes=?2 WHERE id=?1", params![y.id, notes.to_string()]).map_err(dberr)?;
    Ok(note)
}

/// Opening balances that follow from a finished year. Balance sheet ledgers carry their closing; income and expense
/// open at nil, and their result is added to the reserves in the way the statements of the year show it.
fn carried(y: &Year) -> Vec<Carried> {
    let books = y.books();
    let master = Master::of(y.kind());
    let mut out: Vec<Carried> =
        wtb::rows(&books).into_iter().map(|r| Carried { open: if on_balance_sheet(&r.code) { r.fin } else { 0 }, name: r.name, code: r.code, fin: r.fin, id: r.id }).collect();
    let mut left: Paise = out.iter().map(|r| r.fin - r.open).sum();
    let mut to: Vec<(String, Paise)> = Vec::new();
    if y.kind() == Format::Div2 {
        let pack = finstruct_engine::build(&books);
        for l in &pack.soce.lines {
            let Some(code) = l.key.strip_prefix("soce.").and_then(|k| k.strip_suffix(".close")).filter(|c| *c != surplus(Format::Div2) && *c != "total") else { continue };
            let step = -l.cy.unwrap_or(0) - out.iter().filter(|r| r.code == code).map(|r| r.fin).sum::<Paise>();
            if step != 0 {
                left -= step;
                to.push((code.into(), step));
            }
        }
    }
    to.push((profit_to(y.kind(), out.iter().map(|r| (r.code.as_str(), r.fin))), left));
    for (code, step) in to.into_iter().filter(|x| x.1 != 0) {
        match out.iter_mut().filter(|r| r.code == code).min_by_key(|r| r.fin) {
            Some(r) => r.open += step,
            None => {
                let name = master.get(&code).map_or("Profit of earlier years".into(), |m| m.sub_heading.clone());
                out.push(Carried { name, code, open: step, fin: 0, id: None });
            }
        }
    }
    out
}

/// Opens the next year with the ledgers, heads and classes of this one. The final closing becomes the previous year
/// figure of every ledger and the opening balance of the balance sheet; income and expense open at nil, and their
/// result goes to the reserves.
pub fn roll(c: &Connection, u: &str, y: &Year, format: &str) -> Res<i64> {
    if !y.mapped() {
        return Err("Confirm the mapping of this year first".into());
    }
    if y.awaiting {
        return Err("Bring in the trial balance of this year first".into());
    }
    let end = y.year_end + 1;
    if c.query_row("SELECT 1 FROM years WHERE client=?1 AND year_end=?2", params![y.client.id, end], |_| Ok(())).optional().map_err(dberr)?.is_some() {
        return Err("The next year is already open for this client".into());
    }
    c.execute(
        "INSERT INTO years(client,year_end,unit,format,changed,rolled,awaiting,source,branch) VALUES(?1,?2,?3,?4,?5,?6,1,?7,?8)",
        params![y.client.id, end, model::unit_name(y.unit), format, now(), y.id, format!("Rolled over from FY {}-{:02}", y.year_end - 1, y.year_end % 100), y.branch],
    )
    .map_err(dberr)?;
    let new = c.last_insert_rowid();
    let same_master = Year::kind_of(format) == y.kind();
    let put = |pos: usize, name: &str, code: &str, open: Paise, py: Paise, from: Option<&model::LedgerRow>| -> Res<()> {
        c.execute(
            "INSERT INTO ledgers(year,pos,name,grp,file_code,cy,py,code,category,flow,by_whom,at,open,dr,cr,hint,file_flow) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?6,0,0,?13,?14)",
            params![
                new,
                pos as i64,
                name,
                from.and_then(|l| l.group.clone()),
                from.and_then(|l| l.file_code.clone()),
                open,
                py,
                same_master.then_some(code),
                from.and_then(|l| l.category.clone()),
                from.and_then(|l| l.flow.clone()),
                same_master.then(|| from.and_then(|l| l.by.clone()).unwrap_or_else(|| u.into())),
                same_master.then(now),
                from.map_or("{}".into(), |l| json!(l.hint).to_string()),
                from.and_then(|l| l.file_flow.clone()),
            ],
        )
        .map(|_| ())
        .map_err(dberr)
    };
    for (pos, r) in carried(y).iter().enumerate() {
        put(pos, &r.name, &r.code, r.open, r.fin, r.id.and_then(|i| y.ledgers.iter().find(|l| l.id == i)))?;
    }
    // Answers about the client stay true from year to year; amounts and dates do not.
    for (k, v) in y.facts.iter().filter(|(k, _)| k.starts_with("note.") || k.as_str() == "cf.omit") {
        c.execute("INSERT INTO facts(year,key,value,by_whom,at) VALUES(?1,?2,?3,?4,?5)", params![new, k, v, u, now()]).map_err(dberr)?;
    }
    c.execute("INSERT INTO policies(year,subject,title,text,status,maker,at) SELECT ?1,subject,title,text,'draft',?3,?4 FROM policies WHERE year=?2", params![new, y.id, u, now()])
        .map_err(dberr)?;
    // An entry that is to be turned round next year waits there as a draft.
    for e in y.entries.iter().filter(|e| e.status == "posted" && e.reverse_next) {
        let lines: Vec<EntryLine> = e.lines.iter().filter(|l| l.cy != 0).map(|l| EntryLine { cy: -l.cy, py: 0, ..l.clone() }).collect();
        draft(
            c,
            new,
            u,
            &Draft { narration: format!("Reversal of E-{:02} of last year: {}", e.no, e.narration), lines, kind: "reverse".into(), reverses: Some(e.id), ..Default::default() },
        )?;
    }
    crate::formats::carry(c, y.id, new, u)?;
    crate::work::carry(c, u, y, new)?;
    crate::group::carry(c, u, y, new)?;
    Ok(new)
}

#[derive(Default)]
pub struct Draft {
    pub narration: String,
    pub lines: Vec<EntryLine>,
    pub kind: String,
    pub working: Option<i64>,
    pub reverses: Option<i64>,
    pub reverse_next: bool,
}

pub fn draft(c: &Connection, year: i64, u: &str, d: &Draft) -> Res<i64> {
    let no: i64 = c.query_row("SELECT COALESCE(MAX(no),0)+1 FROM entries WHERE year=?1", [year], |r| r.get(0)).map_err(dberr)?;
    c.execute(
        "INSERT INTO entries(year,no,narration,lines,status,maker,kind,working,reverses,reverse_next) VALUES(?1,?2,?3,?4,'draft',?5,?6,?7,?8,?9)",
        params![year, no, d.narration.chars().take(500).collect::<String>(), json!(d.lines).to_string(), u, d.kind, d.working, d.reverses, d.reverse_next],
    )
    .map_err(dberr)?;
    Ok(no)
}

/// One ledger whose opening balance is not last year's closing.
#[derive(Clone, Serialize)]
pub struct Gap {
    pub name: String,
    pub open: Paise,
    pub closed: Paise,
}

/// Opening balances in the new books against last year's closing. A posted entry of last year that explains gaps is named.
#[derive(Serialize)]
pub struct Openings {
    pub gaps: Vec<Gap>,
    /// Gaps that last year's entries, brought forward, do not close.
    pub left: usize,
    pub entries: Vec<Value>,
}

pub fn openings(c: &Connection, y: &Year) -> Res<Option<Openings>> {
    if y.awaiting || !y.ledgers.iter().any(|l| l.moves.open.is_some()) {
        return Ok(None);
    }
    let Some(before) = year_before(c, y)? else { return Ok(None) };
    let mut want: HashMap<String, Paise> = HashMap::new();
    for r in carried(&before) {
        *want.entry(r.name).or_default() += r.open;
    }
    let mut gaps = Vec::new();
    for l in &y.ledgers {
        let closed = want.remove(&l.name).unwrap_or(0);
        let open = l.moves.open.unwrap_or(0);
        if open != closed {
            gaps.push(Gap { name: l.name.clone(), open, closed });
        }
    }
    let mut rest: Vec<(String, Paise)> = want.into_iter().filter(|w| w.1 != 0).collect();
    rest.sort();
    gaps.extend(rest.into_iter().map(|(name, closed)| Gap { name, open: 0, closed }));
    let gap: HashMap<&str, Paise> = gaps.iter().map(|g| (g.name.as_str(), g.closed - g.open)).collect();
    let taken: Vec<i64> = y.entries.iter().filter(|e| e.status != "rejected" && e.kind == "books").filter_map(|e| e.reverses).collect();
    let entries = before
        .entries
        .iter()
        .filter(|e| e.status == "posted" && !taken.contains(&e.id))
        .filter(|e| e.lines.iter().any(|l| l.cy != 0 && on_balance_sheet(&l.code) && gap.contains_key(l.name.as_str())))
        .map(|e| {
            let exact = e.lines.iter().filter(|l| l.cy != 0 && on_balance_sheet(&l.code)).all(|l| gap.get(l.name.as_str()) == Some(&l.cy));
            json!({"id": e.id, "no": e.no, "narration": e.narration, "exact": exact})
        })
        .collect();
    let mut brought: HashMap<&str, Paise> = HashMap::new();
    for l in y.entries.iter().filter(|e| e.status != "rejected" && e.kind == "books" && e.reverses.is_some()).flat_map(|e| &e.lines) {
        *brought.entry(l.name.as_str()).or_default() += l.cy;
    }
    let left = gaps.iter().filter(|g| g.closed - g.open != brought.get(g.name.as_str()).copied().unwrap_or(0)).count();
    Ok(Some(Openings { gaps, left, entries }))
}

/// Last year's entry that the client never passed, brought into this year: its income and expense go to the reserves.
pub fn bring_forward(c: &Connection, u: &str, y: &Year, entry: i64) -> Res<i64> {
    let before = year_before(c, y)?.ok_or("There is no year before this one")?;
    let e = before.entries.iter().find(|e| e.id == entry && e.status == "posted").ok_or("That entry was not posted last year")?;
    let into_code = surplus(before.kind()).to_string();
    let into = carried(&before).into_iter().filter(|r| r.code == into_code).min_by_key(|r| r.open).map_or("Profit of earlier years".to_string(), |r| r.name);
    let mut lines: Vec<EntryLine> = Vec::new();
    for l in e.lines.iter().filter(|l| l.cy != 0) {
        let own = on_balance_sheet(&l.code);
        let (name, code) = if own { (l.name.clone(), l.code.clone()) } else { (into.clone(), into_code.clone()) };
        match lines.iter_mut().find(|x| x.name == name) {
            Some(x) => x.cy += l.cy,
            None => lines.push(EntryLine { name, code, cy: l.cy, py: 0 }),
        }
    }
    lines.retain(|l| l.cy != 0);
    if lines.len() < 2 {
        return Err("This entry moved nothing in the balance sheet, so there is nothing to bring forward".into());
    }
    draft(
        c,
        y.id,
        u,
        &Draft {
            narration: format!("Last year's E-{:02}, not passed in the client's books: {}", e.no, e.narration),
            lines,
            kind: "books".into(),
            reverses: Some(e.id),
            ..Default::default()
        },
    )
}
