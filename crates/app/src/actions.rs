//! Every change to the data. `permit` is the one guard: who may do it, and whether the year is still open.
use crate::db::{self, audit, now};
use crate::model::{self, category, dberr, head, load, signed, Cache, Res, Year, ENTITIES};
use crate::settings::{self, Settings};
use crate::study;
use crate::{ai, branches, duedates, erase, files, group, intake, learn, policies, prepare, ratios, reports, secrets, work};
use finstruct_agents::{self as agents, Knowledge, Past};
use finstruct_connect::{
    report,
    tally::{is_here, Tally},
    two_years, zoho,
};
use finstruct_engine::{
    build, cashflow, facts,
    money::{parse_amount, show},
    statements::RowKind,
    tb, Category, EntryLine, Format, Master,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::PoisonError;

pub struct User {
    pub name: String,
    pub role: String,
}

pub enum Need {
    Preparer,
    Reviewer,
    Either,
    /// The preparer's work, which the reviewer may change with a reason. What it was and what it became goes on record.
    Override,
}

/// The Ind AS 118 category a person chose for the same ledger and head in this client's nearest other year is carried over.
fn carry_category(c: &Connection, ledger: i64) -> Res<()> {
    c.execute(
        "UPDATE ledgers SET category=(SELECT o.category FROM ledgers o JOIN years a ON a.id=o.year JOIN years b ON b.id=ledgers.year AND b.client=a.client \
         WHERE a.id<>b.id AND o.name=ledgers.name AND o.code=ledgers.code AND o.category IS NOT NULL ORDER BY ABS(a.year_end-b.year_end) LIMIT 1) \
         WHERE id=?1 AND category IS NULL",
        [ledger],
    )
    .map_err(dberr)?;
    Ok(())
}

/// The largest amount of an entry line in paise, the same as in a trial balance.
const MOST: u64 = 900_000_000_000_000;

/// Who may do what. An action that is not listed is refused.
pub fn permit(action: &str) -> Option<(Need, bool)> {
    use Need::*;
    Some(match action {
        "client_save" | "year_new" | "year_next" | "sample" | "type_save" => (Preparer, false),
        "zoho_connect" | "zoho_forget" | "tally_companies" | "zoho_orgs" | "ai_preview" | "trial" => (Either, false),
        "settings_save" | "ai_key" | "ai_key_drop" | "ai_test" | "backup_now" | "backup_test" | "backups_drop" | "recovery_key" | "key_change" | "client_erase"
        | "type_approve" => (Reviewer, false),
        "unit" | "format" | "tb_look" | "tb_file" | "tb_accept" | "tb_drop" | "py_file" | "py_typed" | "bring_forward" | "fill_moves" | "tally_tb" | "zoho_tb" | "zoho_reports"
        | "report_file" | "report_drop" | "run" | "confirm" | "confirm_agreed" | "unconfirm" | "category" | "flow" | "entry_save" | "entry_drop" | "entry_passed" | "keep_side"
        | "reclass_add" | "reclass_drop" | "submit" | "withdraw" | "ai_suggest" | "openings_why" | "work_draft" | "branch_mode" | "branch_add" | "branch_drop"
        | "branch_combine" | "pair_save" | "pair_drop" | "prepare" => (Preparer, true),
        "fact" | "quote" | "unquote" | "quote_aside" | "work_open" | "work_save" | "work_drop" | "work_assets" | "work_notes" | "paper_add" | "paper_drop" | "policy_save"
        | "policy_drop" => (Override, true),
        "entry_post" | "entry_reject" | "entry_waive" | "return" | "lock" | "policy_accept" | "ratio_save" | "ratio_drop" => (Reviewer, true),
        "unlock" | "udin" | "opinion" | "report_sign" | "report_unsign" => (Reviewer, false),
        "group_new" => (Preparer, false),
        "group_part_add" | "group_part_save" | "group_part_drop" | "group_at" | "group_item_save" | "group_item_drop" | "group_add_up" | "group_draft" | "group_pack_new" => {
            (Preparer, true)
        }
        "group_unlocked_ok" => (Reviewer, true),
        // They change no figure, so they stay open after the year is locked.
        "answers" | "conflict_why" | "own_words" => (Preparer, false),
        "format_read" | "format_save" | "format_drop" | "format_use" | "format_extra" | "template_add" | "template_drop" | "report_look" => (Preparer, false),
        "format_approve" => (Reviewer, false),
        "date_save" => (Preparer, false),
        "date_approve" => (Reviewer, false),
        "date_drop" | "dates_look" | "dates_read" | "lesson_ask" | "lesson_answer" => (Either, false),
        "lesson_approve" | "lesson_reject" | "lesson_pause" | "lesson_forget" => (Reviewer, false),
        _ => return None,
    })
}

pub fn guard(c: &Connection, u: &User, action: &str, b: &Value) -> Res<Option<i64>> {
    let (need, open_year) = permit(action).ok_or("There is no such action")?;
    let role = match need {
        Need::Preparer => Some("preparer"),
        Need::Reviewer => Some("reviewer"),
        Need::Either => None,
        Need::Override if u.role == "reviewer" && b["why"].as_str().is_none_or(|t| t.trim().is_empty()) => {
            return Err("This is the preparer's work. Give a reason to change it as the reviewer".into());
        }
        Need::Override => None,
    };
    if let Some(role) = role.filter(|r| u.role != *r) {
        return Err(format!("Only the {role} can do this"));
    }
    if !open_year {
        return Ok(b["year"].as_i64());
    }
    let id = b["year"].as_i64().ok_or("Open a client year first")?;
    let row: Option<Option<String>> = c.query_row("SELECT locked_by FROM years WHERE id=?1", [id], |r| r.get(0)).optional().map_err(dberr)?;
    let locked = row.ok_or("This year does not exist")?;
    if locked.is_some() {
        return Err("This year is locked. The reviewer can unlock it with a reason".into());
    }
    Ok(Some(id))
}

/// Trial balances and reports read but not yet accepted. The screen shows them; it cannot send them back changed.
pub type Pending = HashMap<i64, Waiting>;
pub struct Waiting {
    pub source: String,
    pub tb: tb::TbFile,
    /// The client's own file, kept in the client's folder once the figures are accepted.
    pub file: Option<(String, Vec<u8>)>,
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

/// A file that the screen sent.
pub(crate) fn bytes(b: &Value) -> Res<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(b["data"].as_str().unwrap_or("")).map_err(|_| "The file did not arrive whole. Try again".into())
}

/// A head of this year's own format. A code of another format is refused.
fn code_of(format: Format, b: &Value, key: &str) -> Res<String> {
    let c = b[key].as_str().unwrap_or("");
    Master::of(format).get(c).filter(|l| l.mappable()).map(|l| l.code.clone()).ok_or_else(|| "Choose a head from the list".into())
}

fn touch(c: &Connection, year: i64) -> Res<()> {
    // Any change by the preparer takes the year back from review: the reviewer signs what they saw.
    c.execute("UPDATE years SET changed=?2, submitted_by=NULL, submitted_at=NULL WHERE id=?1", params![year, now()]).map(|_| ()).map_err(dberr)
}

/// Work on another program, done before the database is locked for the change.
pub fn outside(c: &std::sync::Mutex<Connection>, u: &User, action: &str, b: &Value) -> Res<Option<Value>> {
    let office = || settings::get(&c.lock().unwrap_or_else(PoisonError::into_inner));
    let year_end =
        |id: i64| -> Res<i32> { c.lock().unwrap_or_else(PoisonError::into_inner).query_row("SELECT year_end FROM years WHERE id=?1", [id], |r| r.get(0)).map_err(dberr) };
    // The lock is let go before anything else asks for it.
    let stored = || -> Res<ZohoKey> {
        let c = c.lock().unwrap_or_else(PoisonError::into_inner);
        zoho_open(&c)
    };
    // The address is the reviewer's, never one that comes with the request.
    let tally = || -> Res<Tally> {
        let s = office();
        if !is_here(&s.tally_host) && !s.tally_lan {
            return Err(
                "Tally is set to another computer, and what it sends is not encrypted on the network. The reviewer can allow it with a reason on S1, Data protection".into()
            );
        }
        Tally::new(&s.tally_host, s.tally_port)
    };
    let packed = |r: Result<tb::TbFile, Vec<String>>, source: String| -> Value {
        match r {
            Ok(t) => json!({"source": source, "tb": t}),
            Err(e) => json!({"source": source, "errors": e}),
        }
    };
    let one = |e: String| vec![e];
    Ok(Some(match action {
        "tally_companies" => json!(tally()?.companies()?),
        "tally_tb" => {
            let (t, company, y) = (tally()?, text(b, "company", "The company", 200)?, year_end(b["year"].as_i64().unwrap_or(0))?);
            let source = format!("Tally: {company}");
            let from = t.companies()?.into_iter().find(|x| x.name == company).ok_or("That company is not open in Tally")?.books_from;
            let this = t.trial_balance(&company, y)?;
            // A company whose books begin this year has no last year to read.
            let last = if from.as_deref().is_some_and(|f| f >= finstruct_connect::year_dates(y).0.as_str()) { None } else { Some(t.trial_balance(&company, y - 1)?) };
            let mut r = two_years(this, last, "Tally", office().tolerance);
            if let Ok(t) = &mut r {
                t.notes.push("Tally's trial balance carries opening stock. Check that closing stock is in the books or posted as an entry".into());
            }
            packed(r, source)
        }
        "zoho_connect" => {
            let region = b["region"].as_str().unwrap_or("in");
            let (id, secret, code) = (text(b, "client_id", "The client ID", 200)?, text(b, "client_secret", "The client secret", 200)?, text(b, "code", "The code", 300)?);
            let refresh = zoho::first_sign_in(&bases(region)?, &id, &secret, &code)?;
            secrets::put("zoho_client_secret", &secret)?;
            secrets::put("zoho_refresh_token", &refresh)?;
            json!({"client_id": id, "region": region})
        }
        "zoho_orgs" => json!(stored()?.sign_in()?.organisations()?),
        "zoho_tb" => {
            let (key, y, org) = (stored()?, year_end(b["year"].as_i64().unwrap_or(0))?, text(b, "org", "The organisation", 40)?);
            let z = key.sign_in()?;
            let name = z.organisations()?.into_iter().find(|o| o.id == org).ok_or("That organisation is not in this Zoho account")?.name;
            let source = format!("Zoho Books: {name}");
            match z.trial_balance(&org, y).map_err(one) {
                Err(e) => packed(Err(e), source),
                Ok(this) => packed(z.trial_balance(&org, y - 1).map_err(one).and_then(|last| two_years(this, Some(last), "Zoho Books", office().tolerance)), source),
            }
        }
        "zoho_reports" => {
            let (key, y, org) = (stored()?, year_end(b["year"].as_i64().unwrap_or(0))?, text(b, "org", "The organisation", 40)?);
            let z = key.sign_in()?;
            let mut out = Vec::new();
            for (kind, name) in
                [("bs", "balancesheet"), ("pl", "profitandloss"), ("bs_sch3", b["bs_sch3"].as_str().unwrap_or("").trim()), ("pl_sch3", b["pl_sch3"].as_str().unwrap_or("").trim())]
            {
                if name.is_empty() {
                    continue;
                }
                out.push(match z.statement(&org, name, y) {
                    Ok(rows) => json!({"kind": kind, "rows": rows}),
                    Err(e) => json!({"kind": kind, "error": e}),
                });
            }
            json!(out)
        }
        "ai_test" => {
            ai::test(&open_ai(&office())?)?;
            json!({})
        }
        "ai_suggest" => suggest(c, u, b["year"].as_i64().unwrap_or(0))?,
        "dates_look" => duedates::look(&office(), b)?,
        "backup_now" => json!({"file": settings::back_up(&c.lock().unwrap_or_else(PoisonError::into_inner), "by hand")?}),
        _ => return Ok(None),
    }))
}

/// The AI settings, if the office has turned AI on and it can be used.
fn open_ai(s: &Settings) -> Res<settings::Ai> {
    match s.ai.mode.as_str() {
        "off" => Err("AI is off. The reviewer can turn it on in Settings".into()),
        "cloud" if secrets::get(ai::KEY).is_none() => Err("Save the API key in Settings first".into()),
        _ => Ok(s.ai.clone()),
    }
}

/// Asks the outside model about the ledgers the agents could not settle. The text is on record before it is sent.
fn suggest(db: &std::sync::Mutex<Connection>, u: &User, year: i64) -> Res<Value> {
    let lock = || db.lock().unwrap_or_else(PoisonError::into_inner);
    let (y, office) = {
        let c = lock();
        (load(&c, year)?, settings::get(&c))
    };
    let ai = open_ai(&office)?;
    if !y.client.ai {
        return Err("AI is not turned on for this client. The preparer can turn it on under C1".into());
    }
    let unsure = |l: &&model::LedgerRow| l.code.is_none() && l.proposal.as_ref().is_none_or(|p| p.hold.is_some() || p.score < agents::AGREED);
    let items: Vec<agents::Item> = y.ledgers.iter().filter(unsure).map(|l| l.item()).filter(|i| agents::security::unsafe_text(i).is_none()).collect();
    if items.is_empty() {
        return Err("The agents are sure of every open ledger, so there is nothing to ask".into());
    }
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (mut votes, mut asked, mut problem) = (HashMap::new(), 0, None);
    for part in items.chunks(ai::BATCH).take(ai.per_run as usize) {
        let part: Vec<&agents::Item> = part.iter().collect();
        let text = ai::message(&part, &y.client.name);
        let row = {
            let c = lock();
            let used: i64 = c.query_row("SELECT COUNT(*) FROM ai_log WHERE day=?1", [&day], |r| r.get(0)).map_err(dberr)?;
            if used >= i64::from(ai.per_day) {
                problem = Some("The office's limit of AI calls for today is reached".to_string());
                break;
            }
            c.execute("INSERT INTO ai_log(day,at,who,year,model,sent,result) VALUES(?1,?2,?3,?4,?5,?6,'Sent')", params![day, now(), u.name, year, ai.model, text])
                .map_err(dberr)?;
            c.last_insert_rowid()
        };
        let got = ai::ask(&ai, y.kind(), &part, &text);
        let result = match &got {
            Ok(v) => format!("{} of {} answered", v.len(), part.len()),
            Err(e) => e.clone(),
        };
        lock().execute("UPDATE ai_log SET result=?2 WHERE id=?1", params![row, result]).map_err(dberr)?;
        match got {
            Ok(v) => {
                asked += part.len();
                votes.extend(v);
            }
            Err(e) => {
                problem = Some(e);
                break;
            }
        }
    }
    if asked == 0 {
        return Err(problem.unwrap_or_else(|| "Nothing was asked".into()));
    }
    Ok(json!({"votes": votes, "asked": asked, "left": items.len() - asked, "problem": problem, "model": ai.model}))
}

/// The stand-in for tests is read in a debug build only. In the program for users it would send the sign-in elsewhere.
pub(crate) fn bases(region: &str) -> Res<zoho::Bases> {
    match std::env::var("FINSTRUCT_ZOHO_STANDIN").map_err(|_| ()).and_then(|a| if cfg!(debug_assertions) { Ok(a) } else { Err(()) }) {
        Ok(a) => zoho::Bases::stand_in(&a),
        Err(_) => zoho::Bases::region(region),
    }
}

struct ZohoKey {
    bases: zoho::Bases,
    id: String,
    secret: String,
    refresh: String,
}
impl ZohoKey {
    fn sign_in(&self) -> Res<zoho::Zoho> {
        zoho::Zoho::sign_in(&self.bases, &self.id, &self.secret, &self.refresh)
    }
}
fn zoho_open(c: &Connection) -> Res<ZohoKey> {
    let (secret, refresh) = secrets::get("zoho_client_secret").zip(secrets::get("zoho_refresh_token")).ok_or("Connect Zoho Books first")?;
    Ok(ZohoKey { bases: bases(&db::setting(c, "zoho_region"))?, id: db::setting(c, "zoho_client_id"), secret, refresh })
}

/// Carries out one action inside a transaction, and lets the learner look at what was done.
pub fn act(c: &Connection, u: &User, action: &str, b: &Value, out: Option<Value>, pending: &mut Pending, cache: &mut Cache) -> Res<Value> {
    let v = decide(c, u, action, b, out, pending, cache)?;
    learn::watch(c, u, action, b["year"].as_i64(), b)?;
    Ok(v)
}

/// `out` is what `outside` brought back.
fn decide(c: &Connection, u: &User, action: &str, b: &Value, out: Option<Value>, pending: &mut Pending, cache: &mut Cache) -> Res<Value> {
    let year = guard(c, u, action, b)?;
    // The figures of a group are those of its entities. No file and no connector puts others in their place.
    const FIGURES: [&str; 9] = ["tb_file", "tb_accept", "tally_tb", "zoho_tb", "py_file", "py_typed", "branch_add", "branch_combine", "branch_mode"];
    if let Some(id) = year.filter(|_| FIGURES.contains(&action)) {
        if load(c, id)?.group.is_some() {
            return Err("The figures of a group come from its entities. Add them up on C4".into());
        }
    }
    let (Some(id), "reviewer", Some((Need::Override, _))) = (year, u.role.as_str(), permit(action)) else {
        return carry_out(c, u, action, b, out, pending, cache, year);
    };
    // The reviewer changes the preparer's work. The year stays with the reviewer, and both versions go on record.
    let why = text(b, "why", "A reason", 500)?;
    let was = work_of(c, id)?;
    let sent: (Option<String>, Option<String>) = c.query_row("SELECT submitted_by,submitted_at FROM years WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(dberr)?;
    let v = carry_out(c, u, action, b, out, pending, cache, year)?;
    if action == "policy_save" {
        policies::by_reviewer(c, &u.name, &load(c, id)?)?;
    }
    c.execute("UPDATE years SET submitted_by=?2,submitted_at=?3 WHERE id=?1", params![id, sent.0, sent.1]).map_err(dberr)?;
    let mut now = work_of(c, id)?;
    let mut was = was;
    if was != now {
        let names = fact_names(&load(c, id)?);
        (was, now) = (named(was, &names), named(now, &names));
    }
    let changes = differences(&was, &now);
    if !changes.is_empty() {
        audit(c, &u.name, year, "Changed by the reviewer", &format!("Reason: {why}. {}", changes.join("; "))).map_err(dberr)?;
    }
    Ok(v)
}

/// How a person reads a fact: its label on N1, and whether it is an amount kept in paise.
fn fact_names(y: &Year) -> BTreeMap<String, (String, bool)> {
    let books = y.books();
    let pack = build(&books);
    let mut out: BTreeMap<String, (String, bool)> =
        facts::asks(&books, &pack).into_iter().map(|a| (a.key, (format!("{}, {}", a.group, a.label), matches!(a.kind, facts::Kind::Amount)))).collect();
    for t in pack.notes.iter().flat_map(|n| &n.tables) {
        for r in &t.rows {
            for (i, cell) in r.cells.iter().enumerate() {
                let (fact, money) = match cell {
                    finstruct_engine::notes::Cell::Figure { fact: Some(f), count, .. } => (f, !count),
                    finstruct_engine::notes::Cell::Words { fact, .. } => (fact, false),
                    _ => continue,
                };
                let col = t.cols.get(i).map_or(String::new(), |c| format!(", {c}"));
                out.entry(fact.clone()).or_insert((format!("{}, {}{col}", t.title, r.label), money));
            }
        }
    }
    out
}
fn named(work: BTreeMap<String, String>, names: &BTreeMap<String, (String, bool)>) -> BTreeMap<String, String> {
    work.into_iter()
        .map(|(k, v)| match k.strip_prefix("Fact ").and_then(|f| names.get(f)) {
            Some((label, true)) => (label.clone(), v.parse().map_or(v, |p| format!("₹ {}", show(p)))),
            Some((label, false)) => (label.clone(), v),
            None => (k, v),
        })
        .collect()
}

/// Every cell of the preparer's work in workings, notes, policies, quotes and papers, by name.
fn work_of(c: &Connection, id: i64) -> Res<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for sql in [
        "SELECT 'Fact '||key,value FROM facts WHERE year=?1",
        "SELECT 'Policy '||title,text FROM policies WHERE year=?1",
        "SELECT 'Quote beside '||note,entry FROM quotes WHERE year=?1 AND used=1",
        "SELECT 'Paper '||id,name FROM papers WHERE year=?1",
    ] {
        let rows: Vec<(String, String)> = c.prepare(sql).and_then(|mut q| q.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).map_err(dberr)?;
        out.extend(rows);
    }
    let pages: Vec<(i64, String, String)> =
        c.prepare("SELECT id,title,data FROM workings WHERE year=?1").and_then(|mut q| q.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()).map_err(dberr)?;
    for (n, title, data) in pages {
        let page = format!("Working {n}, {title}");
        cells(&page, &serde_json::from_str(&data).unwrap_or(Value::Null), &mut out);
        out.insert(page, "open".into());
    }
    Ok(out)
}
fn cells(at: &str, v: &Value, out: &mut BTreeMap<String, String>) {
    match v {
        Value::Object(m) => m.iter().for_each(|(k, v)| cells(&format!("{at}, {k}"), v, out)),
        Value::Array(l) => l.iter().enumerate().for_each(|(i, v)| cells(&format!("{at}, row {}", i + 1), v, out)),
        Value::Null => {}
        v => {
            let t = v.as_str().map_or_else(|| v.to_string(), Into::into);
            if !t.is_empty() {
                out.insert(at.into(), t);
            }
        }
    }
}
fn differences(was: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> Vec<String> {
    let names: std::collections::BTreeSet<&String> = was.keys().chain(now.keys()).collect();
    let show = |v: Option<&String>| v.map_or("empty".into(), |t| format!("\u{201c}{t}\u{201d}"));
    names.into_iter().filter(|k| was.get(*k) != now.get(*k)).map(|k| format!("{k}: was {}, now {}", show(was.get(k)), show(now.get(k)))).collect()
}

#[allow(clippy::too_many_arguments)]
fn carry_out(c: &Connection, u: &User, action: &str, b: &Value, out: Option<Value>, pending: &mut Pending, cache: &mut Cache, year: Option<i64>) -> Res<Value> {
    let id = year.unwrap_or(0);
    let log = |what: &str, detail: String| audit(c, &u.name, year, what, &detail).map_err(dberr);
    let ledger = |y: &Year, id: i64| y.ledgers.iter().position(|l| l.id == id).ok_or_else(|| "That ledger is not in this year".to_string());
    match action {
        "client_save" => {
            let name = text(b, "name", "The name", 200)?;
            let cin = b["cin"].as_str().unwrap_or("").trim().to_uppercase();
            let entity = b["entity"].as_str().filter(|e| ENTITIES.contains(e)).ok_or("Choose an entity type")?;
            let company = matches!(entity, "COMPANY" | "SECTION8");
            let division = if company { b["division"].as_str().filter(|d| ["I", "II"].contains(d)).ok_or("Choose the framework")? } else { "" };
            if !cin.is_empty() && !(company && cin.len() == 21 || !company && cin.len() <= 21) {
                return Err("A CIN has 21 characters".into());
            }
            let ai = b["ai"].as_bool().unwrap_or(false);
            let blanks = b["blanks"].as_str().unwrap_or("");
            if !["", "stop", "warn"].contains(&blanks) {
                return Err("Choose what a blank placeholder does".into());
            }
            let print_ratios = b["print_ratios"].as_str().unwrap_or("");
            if !["", "yes", "no"].contains(&print_ratios) {
                return Err("Say yes or no to printing the ratios".into());
            }
            let folder = b["folder"].as_str().unwrap_or("").trim();
            if !folder.is_empty() && !std::path::Path::new(folder).is_absolute() {
                return Err("Enter the full path of the client's folder, or leave it empty".into());
            }
            // Two clients never share a folder, or their files would lie side by side.
            let at = |folder: &str, name: &str| {
                if folder.is_empty() { files::usual(c, name) } else { Some(folder.into()) }.map(|p: std::path::PathBuf| p.display().to_string().to_lowercase())
            };
            let own = at(folder, &name);
            if let Some(x) = model::clients(c)?.into_iter().find(|x| Some(x.id) != b["id"].as_i64() && own.is_some() && at(&x.folder, &x.name) == own) {
                return Err(format!("The folder of this client is already used for {}. Choose another folder", x.name));
            }
            let lending = b["lending"].as_bool().unwrap_or(false);
            let twin = |e: rusqlite::Error| if e.to_string().contains("UNIQUE") { "A client with this name is already here".into() } else { dberr(e) };
            let client = match b["id"].as_i64() {
                Some(cid) => {
                    let locked: i64 = c.query_row("SELECT COUNT(*) FROM years WHERE client=?1 AND locked_by IS NOT NULL", [cid], |r| r.get(0)).map_err(dberr)?;
                    if locked > 0 {
                        return Err("A locked year uses these details. Unlock it first".into());
                    }
                    let began: i64 = c.query_row("SELECT COUNT(*) FROM ledgers l JOIN years y ON y.id=l.year WHERE y.client=?1", [cid], |r| r.get(0)).map_err(dberr)?;
                    let was = model::clients(c)?.into_iter().find(|x| x.id == cid).ok_or("This client does not exist")?;
                    let kind = category(entity, division);
                    if was.category != kind {
                        if began > 0 {
                            return Err("This client has a trial balance in another format. The entity type and framework cannot change now".into());
                        }
                        // An empty year follows the client into its new format.
                        for (y, end) in c
                            .prepare("SELECT id,year_end FROM years WHERE client=?1")
                            .and_then(|mut q| q.query_map([cid], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i32>(1)?)))?.collect::<Result<Vec<_>, _>>())
                            .map_err(dberr)?
                        {
                            c.execute("UPDATE years SET format=?2 WHERE id=?1", params![y, model::format(&Value::Null, kind, end)?]).map_err(dberr)?;
                        }
                    }
                    if c.execute(
                        "UPDATE clients SET name=?2,cin=?3,entity=?4,division=?5,lending=?6,changed=?7,ai=?8,blanks=?9,folder=?10,print_ratios=?11 WHERE id=?1",
                        params![cid, name, cin, entity, division, lending, now(), ai, blanks, folder, print_ratios],
                    )
                    .map_err(twin)?
                        == 0
                    {
                        return Err("This client does not exist".into());
                    }
                    c.execute("UPDATE years SET submitted_by=NULL, submitted_at=NULL WHERE client=?1", [cid]).map_err(dberr)?;
                    cid
                }
                None => {
                    c.execute(
                        "INSERT INTO clients(name,cin,entity,division,lending,changed,ai,blanks,folder,print_ratios) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                        params![name, cin, entity, division, lending, now(), ai, blanks, folder, print_ratios],
                    )
                    .map_err(twin)?;
                    c.last_insert_rowid()
                }
            };
            let own = match blanks {
                "stop" => ", blank placeholders stop signing",
                "warn" => ", blank placeholders only warn",
                _ => "",
            };
            log("Client saved", format!("{name}, {entity} {division}{}{own}, client no. {client}", if ai { ", AI suggestions on" } else { "" }))?;
            let saved = model::clients(c)?.into_iter().find(|x| x.id == client).ok_or("This client does not exist")?;
            files::make(c, &saved, None)?;
            Ok(json!({"client": client, "folder": files::of(c, &saved).map(|p| p.display().to_string())}))
        }
        "year_new" => {
            let client = b["client"].as_i64().ok_or("Choose a client")?;
            let who = model::clients(c)?.into_iter().find(|x| x.id == client).ok_or("This client does not exist")?;
            let end = b["year_end"].as_i64().filter(|y| (2017..=2035).contains(y)).ok_or("Choose a financial year")?;
            let usual = settings::get(c).unit;
            let unit = b["unit"].as_str().unwrap_or(&usual);
            model::unit(unit)?;
            let format = model::format(b, who.category, end as i32)?;
            c.execute("INSERT INTO years(client,year_end,unit,format,changed) VALUES(?1,?2,?3,?4,?5)", params![client, end, unit, format, now()]).map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    "This year is already open for this client".into()
                } else {
                    dberr(e)
                }
            })?;
            let y = c.last_insert_rowid();
            files::make(c, &who, Some(end as i32))?;
            audit(c, &u.name, Some(y), "Year opened", &format!("{}, year ended 31 March {end}, in {unit}, format {format}", who.name)).map_err(dberr)?;
            Ok(json!({"year": y}))
        }
        "year_next" => {
            let from = b["from"].as_i64().ok_or("Choose the year to continue from")?;
            let y = load(c, from)?;
            let usual = if y.format == "IA118" { "IA118" } else { model::format(&Value::Null, y.client.category, y.year_end + 1)? };
            let new = intake::roll(c, &u.name, &y, usual)?;
            files::make(c, &y.client, Some(y.year_end + 1))?;
            audit(
                c,
                &u.name,
                Some(new),
                "Year rolled over",
                &format!("{}, from the year ended 31 March {}{}", y.client.name, y.year_end, if y.locked.is_some() { "" } else { ", which is not signed yet" }),
            )
            .map_err(dberr)?;
            Ok(json!({"year": new}))
        }
        "tb_look" => {
            let name = text(b, "name", "The file name", 260)?;
            intake::look(c, load(c, id)?.client.id, &intake::whole(bytes(b)?, &name)?, &name, b)
        }
        "py_file" => {
            let y = load(c, id)?;
            if y.ledgers.is_empty() {
                return Err("Accept the trial balance of this year first".into());
            }
            let name = text(b, "name", "The file name", 260)?;
            let data = intake::whole(bytes(b)?, &name)?;
            let (layout, _) = intake::layout(c, y.client.id, &data, &name, b)?;
            let t = tb::read_as(&data, &name, &layout, y.settings.tolerance).map_err(|e| e.join(". ").replace("This year does not", "The file of last year does not"))?;
            let (found, new) = intake::previous(c, &y, t.rows.into_iter().map(|r| (r.name, r.cy)).collect(), false)?;
            touch(c, id)?;
            log("Last year's figures read", format!("File: {name}. {found} ledgers found, {new} only in last year"))?;
            run_agents(c, u, id)?;
            let copy = keep_file(c, id, &format!("Last year - {name}"), &bytes(b)?).err();
            Ok(json!({"found": found, "new": new, "copy_problem": copy}))
        }
        "py_typed" => {
            let y = load(c, id)?;
            let mut given = Vec::new();
            for l in &y.ledgers {
                let v =
                    b["cells"][l.id.to_string()].as_str().map(|t| if t.trim().is_empty() { Ok(0) } else { parse_amount(t).map_err(|e| format!("{}: {e}", l.name)) }).transpose()?;
                given.push((l.name.clone(), v.unwrap_or(l.py)));
            }
            intake::previous(c, &y, given, true)?;
            touch(c, id)?;
            log("Last year's figures typed", format!("{} ledgers", y.ledgers.len()))?;
            Ok(json!({}))
        }
        "bring_forward" => {
            let y = load(c, id)?;
            let no = intake::bring_forward(c, &u.name, &y, b["entry"].as_i64().unwrap_or(0))?;
            touch(c, id)?;
            log("Entry drafted", format!("E-{no:02}, last year's entry that the client did not pass"))?;
            Ok(json!({"no": no}))
        }
        "fill_moves" => {
            let note = intake::fill_moves(c, &u.name, &load(c, id)?)?;
            touch(c, id)?;
            log("Opening balances and movements filled in", note)?;
            Ok(json!({}))
        }
        "openings_why" => {
            let y = load(c, id)?;
            if intake::openings(c, &y)?.is_none_or(|o| o.left == 0) {
                return Err("The opening balances agree with last year's closing".into());
            }
            let reason = text(b, "reason", "A reason", 500)?;
            c.execute("INSERT OR REPLACE INTO facts(year,key,value,by_whom,at) VALUES(?1,'openings.why',?2,?3,?4)", params![id, reason, u.name, now()]).map_err(dberr)?;
            touch(c, id)?;
            log("Opening balances explained", reason)?;
            Ok(json!({}))
        }
        "work_open" | "work_save" | "work_drop" | "work_draft" | "work_assets" | "work_notes" | "paper_add" | "paper_drop" => {
            let (what, detail, out) = work::act(c, &u.name, action, &load(c, id)?, b)?;
            touch(c, id)?;
            log(&what, detail)?;
            Ok(out)
        }
        "type_save" | "type_approve" => {
            let (what, detail, out) = work::act_type(c, &u.name, action, b)?;
            audit(c, &u.name, None, &what, &detail).map_err(dberr)?;
            Ok(out)
        }
        "policy_save" | "policy_drop" | "policy_accept" | "ratio_save" | "ratio_drop" => {
            let y = load(c, id)?;
            if !y.mapped() {
                return Err("Confirm the mapping first".into());
            }
            let (what, detail) = if action.starts_with("policy") { policies::act(c, &u.name, action, &y, b)? } else { ratios::act(c, &u.name, action, &y, b)? };
            if u.role == "preparer" {
                touch(c, id)?;
            }
            log(&what, detail)?;
            Ok(json!({}))
        }
        "branch_add" => {
            let y = load(c, id)?;
            let (name, file) = (text(b, "branch", "The branch", 80)?, text(b, "name", "The file name", 260)?);
            let state: String = b["state"].as_str().unwrap_or("").trim().chars().take(60).collect();
            let given = bytes(b)?;
            let data = intake::whole(given.clone(), &file)?;
            let (layout, _) = intake::layout(c, y.client.id, &data, &file, b)?;
            let t = tb::read_as(&data, &file, &layout, y.settings.tolerance).map_err(|e| format!("{name}: {}", e.join(". ")))?;
            let out_by = t.rows.iter().map(|r| r.cy).sum::<i64>();
            intake::remember(c, y.client.id, &layout, &data, &file)?;
            branches::keep(c, &y, &name, &state, &file, &t)?;
            touch(c, id)?;
            log("Branch trial balance read", format!("{name}. File: {file}. {} ledgers, difference ₹ {}", t.rows.len(), show(out_by)))?;
            let copy = keep_file(c, id, &format!("{name} - {file}"), &given).err();
            Ok(json!({"ledgers": t.rows.len(), "left_out": t.left_out, "copy_problem": copy}))
        }
        "branch_combine" => {
            let y = load(c, id)?;
            let all = branches::list(c, id)?;
            if all.len() < 2 {
                return Err("Add at least two branches".into());
            }
            let t = branches::combine(&all, &branches::pairs(c, id, &all)?);
            let out_by = [t.rows.iter().map(|r| r.cy).sum::<i64>(), t.rows.iter().map(|r| r.py).sum::<i64>()];
            if out_by.iter().any(|d| d.abs() > y.settings.tolerance) {
                return Err(format!("The branches together do not sum to zero. Difference: ₹ {} this year, ₹ {} last year", show(out_by[0]), show(out_by[1])));
            }
            let source = format!("Branches: {}", all.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join(", "));
            pending.insert(id, Waiting { source, tb: t, file: None });
            Ok(json!({}))
        }
        "branch_mode" | "branch_drop" | "pair_save" | "pair_drop" => {
            let (what, detail) = branches::act(c, action, &load(c, id)?, b)?;
            touch(c, id)?;
            log(&what, detail)?;
            Ok(json!({}))
        }
        "group_new" => {
            let (client, new, says) = group::new(c, &u.name, b)?;
            audit(c, &u.name, Some(new), "Year opened", &says).map_err(dberr)?;
            Ok(json!({"client": client, "year": new}))
        }
        "group_pack_new" => {
            let (new, says) = group::pack(c, &load(c, id)?, b)?;
            audit(c, &u.name, Some(new), "Year opened", &says).map_err(dberr)?;
            Ok(json!({"year": new}))
        }
        "group_at" => {
            let y = load(c, id)?;
            let file = text(b, "name", "The file name", 260)?;
            let data = intake::whole(bytes(b)?, &file)?;
            let (layout, _) = intake::layout(c, y.client.id, &data, &file, b)?;
            let t = tb::read_as(&data, &file, &layout, y.settings.tolerance).map_err(|e| e.join(". "))?;
            let name = group::at_day(c, &y, b["id"].as_i64().unwrap_or(0), &t)?;
            touch(c, id)?;
            log("Trial balance on the day of acquisition", format!("{name}. File: {file}. {} ledgers", t.rows.len()))?;
            Ok(json!({"ledgers": t.rows.len()}))
        }
        "group_part_add" | "group_part_save" | "group_part_drop" | "group_item_save" | "group_item_drop" | "group_add_up" | "group_draft" | "group_unlocked_ok" => {
            let (what, detail, out) = group::act(c, &u.name, action, &load(c, id)?, b)?;
            if action != "group_unlocked_ok" {
                touch(c, id)?;
            }
            log(&what, detail)?;
            if action == "group_add_up" {
                run_agents(c, u, id)?;
            }
            Ok(out)
        }
        "unit" => {
            let unit = b["unit"].as_str().unwrap_or("");
            model::unit(unit)?;
            c.execute("UPDATE years SET unit=?2 WHERE id=?1", params![id, unit]).map_err(dberr)?;
            touch(c, id)?;
            log("Unit of presentation", unit.into())?;
            Ok(json!({}))
        }
        "format" => {
            let y = load(c, id)?;
            let format = model::format(b, y.client.category, y.year_end)?;
            c.execute("UPDATE years SET format=?2 WHERE id=?1", params![id, format]).map_err(dberr)?;
            touch(c, id)?;
            log("Format of the statements", format.into())?;
            Ok(json!({}))
        }
        "sample" => {
            let name = "Meridian Home Appliances Limited (sample)";
            if let Some(y) = c.query_row("SELECT y.id FROM years y JOIN clients c ON c.id=y.client WHERE c.name=?1", [name], |r| r.get::<_, i64>(0)).optional().map_err(dberr)? {
                return Ok(json!({"year": y}));
            }
            c.execute("INSERT INTO clients(name,entity,division,sample,changed) VALUES(?1,'COMPANY','II',1,?2)", params![name, now()]).map_err(dberr)?;
            c.execute("INSERT INTO years(client,year_end,unit,changed) VALUES(?1,2026,'lakh',?2)", params![c.last_insert_rowid(), now()]).map_err(dberr)?;
            let y = c.last_insert_rowid();
            let mut t = tb::read(include_bytes!("../../../tests/data/meridian.csv"), "sample.csv").map_err(|e| e.join(". "))?;
            // Without its codes, so that the agents do the work.
            t.rows.iter_mut().for_each(|r| r.code = None);
            t.columns.retain(|c| c.0 != "Code in the file");
            audit(c, &u.name, Some(y), "Year opened", "Sample company with synthetic figures").map_err(dberr)?;
            pending.insert(y, Waiting { source: "Sample file".into(), tb: t, file: None });
            Ok(json!({"year": y}))
        }
        "tb_file" | "tally_tb" | "zoho_tb" => {
            let mut file = None;
            let (source, read) = if action == "tb_file" {
                let name = text(b, "name", "The file name", 260)?;
                let given = bytes(b)?;
                file = Some((name.clone(), given.clone()));
                let data = intake::whole(given, &name)?;
                let client = load(c, id)?.client.id;
                let (layout, sure) = intake::layout(c, client, &data, &name, b)?;
                let read = if sure { tb::read_as(&data, &name, &layout, settings::get(c).tolerance) } else { tb::read_within(&data, &name, 0) };
                if read.is_ok() {
                    intake::remember(c, client, &layout, &data, &name)?;
                }
                (format!("File: {name}{}", if layout.sheet.is_empty() { String::new() } else { format!(", sheet {}", layout.sheet) }), read)
            } else {
                let mut o = out.ok_or("Nothing was read")?;
                let t = if o["tb"].is_null() {
                    Err(serde_json::from_value(o["errors"].take()).unwrap_or_default())
                } else {
                    serde_json::from_value::<TbIn>(o["tb"].take()).map(TbIn::into).map_err(|e| vec![e.to_string()])
                };
                (o["source"].as_str().unwrap_or("").to_string(), t)
            };
            match read {
                Ok(t) => {
                    c.execute("UPDATE years SET tb_problem=NULL WHERE id=?1", [id]).map_err(dberr)?;
                    let preview = json!({"source": source, "tb": t});
                    pending.insert(id, Waiting { source, tb: t, file });
                    Ok(preview)
                }
                Err(errors) => {
                    pending.remove(&id);
                    c.execute(
                        "UPDATE years SET tb_problem=?2, changed=?3 WHERE id=?1",
                        params![id, if errors.iter().any(|e| e.contains("sum to zero")) { "Trial balance is out of balance" } else { "Trial balance could not be read" }, now()],
                    )
                    .map_err(dberr)?;
                    log("Trial balance refused", format!("{source}. {}", errors.first().cloned().unwrap_or_default()))?;
                    Ok(json!({"source": source, "errors": errors}))
                }
            }
        }
        "tb_drop" => {
            pending.remove(&id);
            Ok(json!({}))
        }
        "tb_accept" => {
            let Waiting { source, tb: mut t, file } = pending.remove(&id).ok_or("Read a trial balance first")?;
            let done = intake::accept(c, id, &source, &mut t)?;
            touch(c, id)?;
            let out_by = [t.rows.iter().map(|r| r.cy).sum::<i64>(), t.rows.iter().map(|r| r.py).sum()];
            let known = if out_by == [0, 0] {
                String::new()
            } else {
                format!(". Accepted although out by ₹ {} this year and ₹ {} last year, within the limit", show(out_by[0]), show(out_by[1]))
            };
            log("Trial balance accepted", format!("{source}. {} ledgers, {} new, {} gone, {} keep their head{known}", t.rows.len(), done.added, done.gone, done.kept))?;
            run_agents(c, u, id)?;
            prepare::by_itself(c, &u.name, id)?;
            // The figures are in either way. The screen says so when the copy could not be made.
            let mut out = json!({"kept": done.kept, "asked": done.asked});
            if let Some((name, data)) = file {
                if let Err(e) = keep_file(c, id, &name, &data) {
                    out["copy_problem"] = json!(e);
                }
            }
            Ok(out)
        }
        // It writes its own record and nothing else, so a year with the reviewer stays there.
        "prepare" => {
            if !load(c, id)?.mapped() {
                run_agents(c, u, id)?;
            }
            prepare::make(c, &u.name, id)?;
            Ok(json!({}))
        }
        "run" => {
            run_agents(c, u, id)?;
            Ok(json!({}))
        }
        "confirm_agreed" => {
            // Held ledgers are left out here whatever the screen asked for.
            let y = load(c, id)?;
            let mut n = 0;
            for l in y.ledgers.iter().filter(|l| l.code.is_none()) {
                if let Some(code) = l.proposal.as_ref().filter(|p| p.hold.is_none() && p.score >= agents::AGREED).and_then(|p| p.code.as_deref()) {
                    c.execute("UPDATE ledgers SET code=?2,by_whom=?3,at=?4 WHERE id=?1", params![l.id, code, u.name, now()]).map_err(dberr)?;
                    carry_category(c, l.id)?;
                    intake::class_from_file(c, l.id)?;
                    n += 1;
                }
            }
            touch(c, id)?;
            log("Mapping confirmed", format!("{n} ledgers on which the agents agreed"))?;
            prepare::when_mapped(c, &u.name, id)?;
            Ok(json!({"confirmed": n}))
        }
        "confirm" => {
            let y = load(c, id)?;
            let ids: Vec<i64> = serde_json::from_value(b["ids"].clone()).map_err(|_| "Choose a ledger")?;
            let chosen = if b["code"].is_null() { None } else { Some(code_of(y.kind(), b, "code")?) };
            if ids.is_empty() {
                return Err("Choose a ledger".into());
            }
            let mut offered = None;
            for i in &ids {
                let l = &y.ledgers[ledger(&y, *i)?];
                let p = l.proposal.as_ref();
                let code = match &chosen {
                    Some(c) => c.clone(),
                    None if ids.len() > 1 && p.is_some_and(|p| p.hold.is_some()) => return Err(format!("\"{}\" is held. Confirm it on its own", l.name)),
                    None => p.and_then(|p| p.code.clone()).ok_or_else(|| format!("Choose a head for \"{}\"", l.name))?,
                };
                c.execute(
                    "UPDATE ledgers SET code=?2,category=CASE WHEN code=?2 THEN category END,flow=CASE WHEN code=?2 THEN flow END,by_whom=?3,at=?4 WHERE id=?1",
                    params![l.id, code, u.name, now()],
                )
                .map_err(dberr)?;
                carry_category(c, l.id)?;
                intake::class_from_file(c, l.id)?;
                let m = Master::find(&code).map(head).unwrap_or_default();
                log(
                    "Mapping confirmed",
                    format!(
                        "\"{}\" {} to {m} ({code}){}",
                        l.name,
                        signed(l.cy),
                        if p.and_then(|p| p.code.as_deref()) != Some(&code) { ". Not what the agents proposed" } else { "" }
                    ),
                )?;
                if ids.len() == 1 {
                    offered = learn::offer_map(c, &u.name, &y, l, &code)?;
                }
            }
            touch(c, id)?;
            prepare::when_mapped(c, &u.name, id)?;
            Ok(json!({"rule": offered}))
        }
        "unconfirm" => {
            let y = load(c, id)?;
            let l = &y.ledgers[ledger(&y, b["id"].as_i64().unwrap_or(0))?];
            c.execute("UPDATE ledgers SET code=NULL,category=NULL,flow=NULL,by_whom=NULL,at=NULL WHERE id=?1", [l.id]).map_err(dberr)?;
            c.execute("DELETE FROM facts WHERE year=?1 AND key=?2", params![id, format!("net:{}", l.id)]).map_err(dberr)?;
            touch(c, id)?;
            log("Mapping reopened", format!("\"{}\"", l.name))?;
            Ok(json!({}))
        }
        "category" => {
            let y = load(c, id)?;
            let l = &y.ledgers[ledger(&y, b["id"].as_i64().unwrap_or(0))?];
            if !l.code.as_deref().and_then(Master::find).filter(|_| y.kind() == Format::Div2).is_some_and(|m| m.statement == "PL") {
                return Err("Only a confirmed income or expense ledger has a category".into());
            }
            let cat = b["category"].as_str().and_then(Category::parse).ok_or("Choose a category")?;
            c.execute("UPDATE ledgers SET category=?2 WHERE id=?1", params![l.id, json!(cat).as_str()]).map_err(dberr)?;
            touch(c, id)?;
            log("Ind AS 118 category", format!("\"{}\" to {}", l.name, json!(cat).as_str().unwrap_or("")))?;
            Ok(json!({}))
        }
        "flow" => {
            let y = load(c, id)?;
            let l = &y.ledgers[ledger(&y, b["id"].as_i64().unwrap_or(0))?];
            let m = l.code.as_deref().and_then(Master::find).ok_or("Confirm the head of this ledger first")?;
            let own = cashflow::flow_for(m);
            if let Some(why) = own.fixed {
                return Err(format!("This ledger has no class to choose. {why}"));
            }
            let line = b["line"].as_str().unwrap_or("");
            let (key, label) = cashflow::choices(m).into_iter().find(|x| x.0 == line).ok_or("Choose a line of the cash flow")?;
            // The line its head gives is stored as no choice, so a later change of head is followed.
            c.execute("UPDATE ledgers SET flow=?2 WHERE id=?1", params![l.id, (key != own.line).then_some(key)]).map_err(dberr)?;
            touch(c, id)?;
            log("Cash flow class", format!("\"{}\" to {}: {label}", l.name, cashflow::class(key)))?;
            Ok(json!({}))
        }
        "date_save" | "date_approve" | "date_drop" | "dates_look" | "dates_read" => duedates::act(c, u, action, b, out),
        "trial" => {
            let test = b["test"].as_str().unwrap_or("");
            let title = crate::trial::title(test).ok_or("That test is not on the list")?;
            let result = b["result"].as_str().unwrap_or("");
            match result {
                "" => c.execute("DELETE FROM trials WHERE test=?1", [test]).map_err(dberr)?,
                "passed" | "failed" => {
                    let note =
                        if result == "failed" || b["note"].as_str().is_some_and(|n| !n.trim().is_empty()) { text(b, "note", "What went wrong", 1000)? } else { String::new() };
                    c.execute("INSERT OR REPLACE INTO trials(test,result,note,by_whom,at) VALUES(?1,?2,?3,?4,?5)", params![test, result, note, u.name, now()]).map_err(dberr)?
                }
                _ => return Err("Choose passed or failed".into()),
            };
            log("Test recorded", format!("{test} {title}: {}", if result.is_empty() { "not tested" } else { result }))?;
            Ok(json!({}))
        }
        "lesson_ask" | "lesson_answer" | "lesson_approve" | "lesson_reject" | "lesson_pause" | "lesson_forget" => learn::act(c, u, action, b),
        "fact" => {
            let y = load(c, id)?;
            if !y.mapped() {
                return Err("Confirm the mapping first".into());
            }
            // The ratios are shown whatever the client prints, so a reason for a change can always be given.
            let books = ratios::all(&y.books());
            let pack = build(&books);
            let asks = facts::asks(&books, &pack);
            // One fact, or every cell of a note table together. Nothing is saved unless all of them can be.
            let one;
            let given: Vec<(&str, &Value)> = match b["cells"].as_object() {
                Some(m) => m.iter().map(|(k, v)| (k.as_str(), v)).collect(),
                None => {
                    one = b["key"].as_str().unwrap_or("");
                    vec![(one, &b["value"])]
                }
            };
            let mut ready = Vec::new();
            let mut labels = Vec::new();
            for (key, value) in given {
                let own = |l: &str| l.trim_start().to_lowercase().starts_with("not allocated, and between segments");
                if key.starts_with("list.group-seg") && value.as_str().unwrap_or("").lines().any(own) {
                    return Err("What is not allocated is worked out by the program. Give the segment its own name".into());
                }
                let ask = asks.iter().find(|a| a.key == key);
                let cell = facts::table_fact(&pack, key);
                // Words typed here would replace policies that the reviewer has accepted.
                if key == policies::NOTE && policies::any(c, id)? {
                    return Err("Change the policies on N2, where the reviewer accepts each one. Note 2 follows them".into());
                }
                // A small entity may leave out the cash flow. An Ind AS company may not.
                if key == "cf.omit" && y.kind() != Format::Div2 {
                    labels.push("Cash flow statement left out".into());
                    ready.push((key, if value.is_null() { None } else { Some(facts::clean(facts::Kind::Text, value.as_str().unwrap_or(""))?) }));
                    continue;
                }
                labels.push(match (ask, key.split('.').nth(1).or(key.strip_prefix("skip:"))) {
                    (Some(a), _) => a.label.clone(),
                    (None, _) if cell.is_some() && key.starts_with("custom.") => format!("A table of its own: {}", value.as_str().unwrap_or("removed").trim()),
                    (None, Some(id)) if cell.is_some() => {
                        let (n, t) = pack.notes.iter().flat_map(|n| n.tables.iter().map(move |t| (n, t))).find(|(_, t)| t.id == id).ok_or("That fact is not asked for")?;
                        format!("Note {}, {}{}", n.title, t.title, if key.starts_with("skip:") { ": left out" } else { "" })
                    }
                    _ => return Err("That fact is not asked for".into()),
                });
                let text = value.as_str().unwrap_or("");
                ready.push((
                    key,
                    match (ask, &cell) {
                        _ if value.is_null() => None,
                        (Some(a), _) => Some(facts::clean(a.kind, text)?),
                        (None, Some(c)) => Some(c.clean(text)?),
                        (None, None) => return Err("That fact is not asked for".into()),
                    },
                ));
            }
            for (key, value) in &ready {
                match value {
                    None => c.execute("DELETE FROM facts WHERE year=?1 AND key=?2", params![id, key]).map_err(dberr)?,
                    Some(v) => c
                        .execute(
                            "INSERT INTO facts(year,key,value,by_whom,at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(year,key) DO UPDATE SET value=?3,by_whom=?4,at=?5",
                            params![id, key, v, u.name, now()],
                        )
                        .map_err(dberr)?,
                };
            }
            touch(c, id)?;
            labels.dedup();
            let what = if ready.len() > 1 { format!("{}: {} cells", labels.join("; "), ready.len()) } else { labels.join("; ") };
            log(if ready.iter().all(|r| r.1.is_none()) { "Fact taken out" } else { "Fact entered" }, what)?;
            Ok(json!({}))
        }
        "entry_save" => {
            let y = load(c, id)?;
            if !y.mapped() {
                return Err("Confirm the mapping first".into());
            }
            let narration = text(b, "narration", "A narration", 500)?;
            let mut lines = Vec::new();
            for l in b["lines"].as_array().into_iter().flatten() {
                let amount = |k: &str| match &l[k] {
                    Value::String(s) => parse_amount(s),
                    Value::Number(n) => n.as_i64().filter(|v| v.unsigned_abs() <= MOST).ok_or_else(|| "An amount is not whole paise, or it is too large".to_string()),
                    _ => Ok(0),
                };
                let line = EntryLine { name: text(l, "name", "A ledger name", 200)?, code: code_of(y.kind(), l, "code")?, cy: amount("cy")?, py: amount("py")? };
                if (line.cy, line.py) != (0, 0) {
                    lines.push(line);
                }
            }
            if lines.len() < 2 {
                return Err("An entry needs at least two lines with an amount".into());
            }
            for (what, sum) in [("This year", lines.iter().map(|l| l.cy).sum::<i64>()), ("Last year", lines.iter().map(|l| l.py).sum())] {
                if sum != 0 {
                    return Err(format!("{what} does not balance. Difference: ₹ {}", show(sum)));
                }
            }
            let wanted = b["kind"].as_str().filter(|k| ["books", "present", "py"].contains(k)).unwrap_or("books");
            // An entry without an amount for this year only regroups last year's figures.
            let kind = if lines.iter().all(|l| l.cy == 0) { "py" } else { wanted }.to_string();
            if kind == "py" && lines.iter().any(|l| l.cy != 0) {
                return Err("A regrouping of last year's figures has no amount for this year".into());
            }
            let reverse_next = b["reverse_next"] == true;
            touch(c, id)?;
            let no = intake::draft(c, id, &u.name, &intake::Draft { narration: narration.clone(), lines, kind, reverse_next, ..Default::default() })?;
            log("Entry drafted", format!("E-{no:02}: {narration}"))?;
            Ok(json!({"no": no}))
        }
        // The preparer says whether a new trial balance already carries an entry that was posted before it came.
        "entry_passed" => {
            let y = load(c, id)?;
            let e = y.entries.iter().find(|e| Some(e.id) == b["id"].as_i64() && e.asked.is_some()).ok_or("That entry is not waiting for an answer")?;
            let yes = b["passed"].as_bool().ok_or("Say whether the client passed it")?;
            c.execute(
                "UPDATE entries SET asked=NULL,status=?2,reason=?3 WHERE id=?1",
                params![e.id, if yes { "booked" } else { "posted" }, yes.then(|| format!("In the client's books, {}", y.source))],
            )
            .map_err(dberr)?;
            touch(c, id)?;
            log(if yes { "Entry is in the client's books" } else { "Entry is not in the client's books" }, format!("E-{:02}. {}", e.no, e.asked.clone().unwrap_or_default()))?;
            Ok(json!({}))
        }
        "entry_drop" | "entry_post" | "entry_reject" | "entry_waive" => {
            let eid = b["id"].as_i64().unwrap_or(0);
            let (no, status, maker): (i64, String, String) = c
                .query_row("SELECT no,status,maker FROM entries WHERE id=?1 AND year=?2", params![eid, id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()
                .map_err(dberr)?
                .ok_or("That entry does not exist")?;
            if status != "draft" {
                return Err(format!("E-{no:02} is already {status}"));
            }
            match action {
                "entry_drop" => {
                    c.execute("UPDATE entries SET status='rejected',checker=?2,reason='Withdrawn by the preparer' WHERE id=?1", params![eid, u.name]).map_err(dberr)?;
                    log("Entry withdrawn", format!("E-{no:02}"))?;
                }
                _ if maker == u.name => return Err("The person who made an entry cannot check it".into()),
                "entry_post" => {
                    c.execute("UPDATE entries SET status='posted',checker=?2 WHERE id=?1", params![eid, u.name]).map_err(dberr)?;
                    log("Entry posted", format!("E-{no:02}, made by {maker}"))?;
                }
                _ => {
                    let reason = text(b, "reason", "A reason", 500)?;
                    let (to, what) = if action == "entry_waive" { ("waived", "Difference left unadjusted") } else { ("rejected", "Entry rejected") };
                    c.execute("UPDATE entries SET status=?4,checker=?2,reason=?3 WHERE id=?1", params![eid, u.name, reason, to]).map_err(dberr)?;
                    log(what, format!("E-{no:02}: {reason}"))?;
                }
            }
            c.execute("UPDATE years SET changed=?2 WHERE id=?1", params![id, now()]).map_err(dberr)?;
            Ok(json!({}))
        }
        "keep_side" => {
            let y = load(c, id)?;
            let which = b["id"].as_i64().unwrap_or(0);
            let l = y.held(which).ok_or("That ledger is not in this year")?;
            let key = format!("net:{which}");
            if b["undo"].as_bool().unwrap_or(false) {
                c.execute("DELETE FROM facts WHERE year=?1 AND key=?2", params![id, key]).map_err(dberr)?;
                log("Wrong side reopened", format!("\"{l}\""))?;
            } else {
                if !y.books().wrong_side().iter().any(|w| w.id == which) {
                    return Err("That ledger is not on the wrong side".into());
                }
                let reason = text(b, "reason", "A reason", 500)?;
                c.execute("INSERT OR REPLACE INTO facts(year,key,value,by_whom,at) VALUES(?1,?2,?3,?4,?5)", params![id, key, reason, u.name, now()]).map_err(dberr)?;
                log("Wrong side kept", format!("\"{l}\": {reason}"))?;
            }
            touch(c, id)?;
            Ok(json!({}))
        }
        "reclass_add" => {
            let y = load(c, id)?;
            if !y.mapped() {
                return Err("Confirm the mapping first".into());
            }
            let pack = build(&y.books());
            let line = |k: &str| {
                let v = b[k].as_str().unwrap_or("");
                pack.cfs
                    .get(v)
                    .filter(|l| l.kind == RowKind::Line && l.terms.iter().any(|t| matches!(t, finstruct_engine::Term::Reclass)))
                    .map(|l| (l.key.clone(), l.label.clone()))
                    .ok_or_else(|| "Choose both lines of the cash flow".to_string())
            };
            let (from, to) = (line("from")?, line("to")?);
            if from.0 == to.0 {
                return Err("Choose two different lines".into());
            }
            let amount = parse_amount(b["amount"].as_str().unwrap_or(""))?;
            if amount <= 0 {
                return Err("Enter an amount above zero".into());
            }
            let (what, why) = (text(b, "description", "A description", 200)?, text(b, "reason", "A reason", 500)?);
            c.execute("INSERT INTO reclass(year,description,from_line,to_line,amount,reason) VALUES(?1,?2,?3,?4,?5,?6)", params![id, what, from.0, to.0, amount, why])
                .map_err(dberr)?;
            touch(c, id)?;
            log("Cash flow moved", format!("₹ {} from {} to {}: {why}", show(amount), from.1, to.1))?;
            Ok(json!({}))
        }
        "reclass_drop" => {
            if c.execute("DELETE FROM reclass WHERE id=?1 AND year=?2", params![b["id"].as_i64().unwrap_or(0), id]).map_err(dberr)? == 0 {
                return Err("That move does not exist".into());
            }
            touch(c, id)?;
            log("Cash flow move removed", String::new())?;
            Ok(json!({}))
        }
        "submit" => {
            let y = load(c, id)?;
            let open: Vec<String> = y.gates(c, cache)?.into_iter().filter(|g| !g.ok).map(|g| g.label).collect();
            if !open.is_empty() {
                return Err(format!("Still open: {}", open.join(", ")));
            }
            c.execute("UPDATE years SET submitted_by=?2,submitted_at=?3,changed=?3 WHERE id=?1", params![id, u.name, now()]).map_err(dberr)?;
            log("Sent to the reviewer", String::new())?;
            Ok(json!({}))
        }
        "withdraw" => {
            touch(c, id)?;
            log("Taken back from the reviewer", String::new())?;
            Ok(json!({}))
        }
        "quote" | "unquote" | "quote_aside" => {
            let y = load(c, id)?;
            if !y.mapped() {
                return Err("Confirm the mapping first".into());
            }
            let pack = finstruct_engine::build(&y.books());
            let notes: Vec<&str> = pack.notes.iter().map(|n| n.title.as_str()).collect();
            let (what, detail) = study::act(c, u, action, &y, &notes, b)?;
            if action != "quote_aside" {
                touch(c, id)?;
            }
            log(what, detail)?;
            Ok(json!({}))
        }
        "return" => {
            let t = text(b, "comment", "A comment", 2000)?;
            c.execute("INSERT INTO comments(year,by_whom,at,text) VALUES(?1,?2,?3,?4)", params![id, u.name, now(), t]).map_err(dberr)?;
            touch(c, id)?;
            log("Returned to the preparer", t)?;
            Ok(json!({}))
        }
        "lock" => {
            let y = load(c, id)?;
            let Some((by, _)) = &y.submitted else { return Err("The preparer has not sent this year for review".into()) };
            if *by == u.name {
                return Err("The person who prepared the year cannot sign it".into());
            }
            let open: Vec<String> = y.gates(c, cache)?.into_iter().filter(|g| !g.ok).map(|g| g.label).collect();
            if !open.is_empty() {
                return Err(format!("Still open: {}", open.join(", ")));
            }
            let books = y.books();
            let print = model::fingerprint(&books);
            let blank = facts::blank_tables(&build(&books));
            // Only reached with blanks when the settings allow it. The reviewer says why.
            let reason = if blank > 0 { text(b, "reason", "A reason for signing with blank placeholders", 500)? } else { String::new() };
            // The office's own ratios are kept too: a later change must not reach a signed year.
            let mut kept = json!(y.settings);
            kept[ratios::KEPT] = json!(ratios::own(c, &y)?);
            kept[finstruct_engine::books::LAYOUT] = json!(finstruct_engine::books::LAYOUT_NOW);
            c.execute("UPDATE years SET locked_by=?2,locked_at=?3,fingerprint=?4,kept=?5,changed=?3 WHERE id=?1", params![id, u.name, now(), print, kept.to_string()])
                .map_err(dberr)?;
            log(
                "Year signed and locked",
                format!("Fingerprint of the books {}{}", &print[..16], if blank > 0 { format!(". Signed with {blank} placeholders blank: {reason}") } else { String::new() }),
            )?;
            Ok(json!({}))
        }
        "unlock" => {
            let reason = text(b, "reason", "A reason", 500)?;
            if c.execute(
                "UPDATE years SET locked_by=NULL,locked_at=NULL,fingerprint=NULL,kept=NULL,submitted_by=NULL,submitted_at=NULL,changed=?2 WHERE id=?1 AND locked_by IS NOT NULL",
                params![id, now()],
            )
            .map_err(dberr)?
                == 0
            {
                return Err("This year is not locked".into());
            }
            let reports = reports::withdraw(c, id)?;
            log("Year unlocked", if reports > 0 { format!("{reason}. {reports} signed reports are drafts again") } else { reason })?;
            Ok(json!({}))
        }
        "answers" | "conflict_why" | "own_words" | "udin" | "opinion" | "report_sign" | "report_unsign" | "format_read" | "format_save" | "format_drop" | "format_use"
        | "format_extra" | "format_approve" | "template_add" | "template_drop" | "report_look" => reports::act(c, u, year.ok_or("Open a client year first")?, action, b),
        "zoho_connect" => {
            let o = out.unwrap_or_default();
            db::set_setting(c, "zoho_client_id", o["client_id"].as_str().unwrap_or("")).map_err(dberr)?;
            db::set_setting(c, "zoho_region", o["region"].as_str().unwrap_or("")).map_err(dberr)?;
            log("Zoho Books connected", "Read-only sign-in stored on this computer".into())?;
            Ok(json!({}))
        }
        "zoho_forget" => {
            secrets::delete("zoho_client_secret");
            secrets::delete("zoho_refresh_token");
            log("Zoho Books disconnected", "The stored sign-in was deleted".into())?;
            Ok(json!({}))
        }
        "zoho_reports" => {
            let list = out.unwrap_or_default();
            let mut problems = Vec::new();
            for r in list.as_array().into_iter().flatten() {
                let kind = r["kind"].as_str().unwrap_or("");
                match r["error"].as_str() {
                    Some(e) => problems.push(json!({"kind": kind, "error": e})),
                    None => save_report(c, id, kind, "Zoho Books", &r["rows"])?,
                }
            }
            log("Reports read from Zoho Books", format!("{} read, {} refused", list.as_array().map_or(0, Vec::len) - problems.len(), problems.len()))?;
            Ok(json!({"problems": problems}))
        }
        "report_file" => {
            let kind = b["kind"].as_str().filter(|k| ["bs", "pl", "bs_sch3", "pl_sch3"].contains(k)).ok_or("Choose which report this is")?;
            let name = text(b, "name", "The file name", 260)?;
            let rows = report::from_file(&bytes(b)?, &name)?;
            save_report(c, id, kind, &format!("File: {name}"), &json!(rows))?;
            log("Report opened to compare", name)?;
            Ok(json!({}))
        }
        "report_drop" => {
            let kind = b["kind"].as_str().unwrap_or("");
            if c.execute("DELETE FROM reports WHERE year=?1 AND kind=?2", params![id, kind]).map_err(dberr)? == 0 {
                return Err("That report does not exist".into());
            }
            log("Report to compare removed", kind.into())?;
            Ok(json!({}))
        }
        "settings_save" => {
            let old = settings::get(c);
            let new = settings::clean(serde_json::from_value(b["settings"].clone()).map_err(|_| "The settings could not be read")?)?;
            let changed = settings::changes(&old, &new);
            // One saved key must not go to another service.
            let to = |s: &Settings| (s.ai.mode.clone(), s.ai.provider.clone(), s.ai.address.clone());
            let key_removed = to(&old) != to(&new) && secrets::get(ai::KEY).is_some();
            if key_removed {
                secrets::delete(ai::KEY);
                audit(c, &u.name, None, "AI key removed", "The AI service was changed").map_err(dberr)?;
            }
            if !changed.is_empty() {
                db::set_setting(c, "office", &json!(new).to_string()).map_err(dberr)?;
                audit(c, &u.name, None, "Settings changed", &changed.join("; ")).map_err(dberr)?;
            }
            Ok(json!({"changed": changed.len(), "key_removed": key_removed}))
        }
        "ai_key" => {
            let key = b["key"].as_str().unwrap_or("").trim();
            if key.len() < 8 || key.len() > 500 || !key.chars().all(|c| c.is_ascii_graphic()) {
                return Err("That does not look like an API key".into());
            }
            secrets::put(ai::KEY, key)?;
            audit(c, &u.name, None, "AI key saved", "Kept outside the database").map_err(dberr)?;
            Ok(json!({}))
        }
        "recovery_key" => {
            let key = db::key().ok_or("The key is not on this computer")?;
            audit(c, &u.name, None, "Recovery key shown", "").map_err(dberr)?;
            Ok(json!({"key": key}))
        }
        "client_erase" => {
            let (years, out) = erase::client(c, &u.name, b)?;
            pending.retain(|y, _| !years.contains(y));
            *cache = Cache::default();
            Ok(out)
        }
        "backup_test" => {
            let file = b["file"].as_str().unwrap_or("");
            let out = settings::test_backup(c, file);
            audit(c, &u.name, None, "Backup tested", &format!("{file}. {}", out.as_ref().err().map_or("It is whole", String::as_str))).map_err(dberr)?;
            out
        }
        "backups_drop" => {
            let gone = settings::drop_backups(c, &b["files"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>())?;
            audit(c, &u.name, None, "Backups deleted", &gone).map_err(dberr)?;
            Ok(json!({"gone": gone}))
        }
        "ai_key_drop" => {
            secrets::delete(ai::KEY);
            audit(c, &u.name, None, "AI key removed", "").map_err(dberr)?;
            Ok(json!({}))
        }
        "ai_preview" => {
            let client = b["client"].as_str().unwrap_or("");
            Ok(json!({"text": agents::mask(b["text"].as_str().unwrap_or(""), client)}))
        }
        "ai_suggest" => {
            let o = out.unwrap_or_default();
            let votes: HashMap<i64, agents::Vote> = serde_json::from_value(o["votes"].clone()).map_err(|e| e.to_string())?;
            let y = load(c, id)?;
            for l in &y.ledgers {
                let (Some(vote), Some(mut p)) = (votes.get(&l.id), l.proposal.clone()) else { continue };
                p.votes.retain(|v| v.agent != 'A');
                p.votes.push(vote.clone());
                c.execute("UPDATE ledgers SET proposal=?2 WHERE id=?1", params![l.id, json!(p).to_string()]).map_err(dberr)?;
            }
            let said = format!("{} asked, {} answered. Names were masked and no head was changed", o["asked"], votes.len());
            if let Some((run, record)) = c
                .query_row("SELECT id,record FROM runs WHERE year=?1 ORDER BY id DESC LIMIT 1", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                .optional()
                .map_err(dberr)?
            {
                let mut steps: Vec<agents::Step> = serde_json::from_str(&record).unwrap_or_default();
                let at = steps.len().saturating_sub(1);
                steps.insert(
                    at,
                    agents::Step { agent: "AI adviser".into(), job: "Give an outside opinion on the ledgers still open".into(), result: said.clone(), state: "done".into() },
                );
                c.execute("UPDATE runs SET record=?2 WHERE id=?1", params![run, json!(steps).to_string()]).map_err(dberr)?;
            }
            log("AI suggestions", format!("{}. {said}", o["model"].as_str().unwrap_or("")))?;
            Ok(json!({"answered": votes.len(), "asked": o["asked"], "left": o["left"], "problem": o["problem"]}))
        }
        "tally_companies" | "zoho_orgs" | "ai_test" | "backup_now" => Ok(out.unwrap_or_default()),
        _ => Err("There is no such action".into()),
    }
}

/// Puts a copy of the client's file into the client's folder.
fn keep_file(c: &Connection, year: i64, name: &str, data: &[u8]) -> Res<()> {
    let y = load(c, year)?;
    let office = settings::get(c);
    let Some(folder) = files::year(c, &y.client, y.year_end, files::Kind::TrialBalance).filter(|_| office.keep_copy) else { return Ok(()) };
    let file = files::keep(&folder, &files::safe_file(name), data).map_err(|e| format!("The file could not be copied to {}: {e}", folder.display()))?;
    if office.encrypt_files {
        files::protect(&file)?;
    }
    Ok(())
}

/// The checked trial balance as it crosses from the connector to the database step.
#[derive(Deserialize)]
struct TbIn {
    rows: Vec<tb::TbRow>,
    columns: Vec<(String, String)>,
    left_out: Vec<String>,
    notes: Vec<String>,
    has_py: bool,
}
impl From<TbIn> for tb::TbFile {
    fn from(t: TbIn) -> Self {
        tb::TbFile { rows: t.rows, columns: t.columns, left_out: t.left_out, notes: t.notes, has_py: t.has_py }
    }
}

fn save_report(c: &Connection, year: i64, kind: &str, source: &str, rows: &Value) -> Res<()> {
    c.execute("INSERT OR REPLACE INTO reports(year,kind,source,at,rows) VALUES(?1,?2,?3,?4,?5)", params![year, kind, source, now(), rows.to_string()]).map(|_| ()).map_err(dberr)
}

fn run_agents(c: &Connection, u: &User, id: i64) -> Res<()> {
    let y = load(c, id)?;
    if y.ledgers.is_empty() {
        return Err("Import a trial balance first".into());
    }
    let rules = learn::rules(c, y.client.id)?;
    // Other years and other clients. This year's own confirmations are left out, so the agents are not told the answer.
    let past = c
        .prepare("SELECT l.name, CASE WHEN l.cy<>0 THEN l.cy>0 ELSE l.py>=0 END, l.code, y.client=?2 FROM ledgers l JOIN years y ON y.id=l.year WHERE l.code IS NOT NULL AND l.year<>?1 ORDER BY l.id")
        .and_then(|mut q| q.query_map([id, y.client.id], |r| Ok(Past { name: r.get(0)?, debit: r.get(1)?, code: r.get(2)?, same_client: r.get(3)? }))?.collect::<Result<_, _>>())
        .map_err(dberr)?;
    let items: Vec<agents::Item> = y.ledgers.iter().map(|l| l.item()).collect();
    let run = agents::map_ledgers(&items, &Knowledge { format: y.kind(), rules, past, tolerance: y.settings.tolerance });
    for p in &run.proposals {
        c.execute("UPDATE ledgers SET proposal=?2 WHERE id=?1", params![p.id, json!(p).to_string()]).map_err(dberr)?;
    }
    c.execute("INSERT INTO runs(year,at,by_whom,record) VALUES(?1,?2,?3,?4)", params![id, now(), u.name, json!(run.steps).to_string()]).map_err(dberr)?;
    let held = run.proposals.iter().filter(|p| p.hold.is_some()).count();
    audit(c, &u.name, Some(id), "Agents ran", &format!("{} ledgers, {held} held for a person", items.len())).map_err(dberr)
}
