//! The preparation run: everything that needs no person, up to the next gate. It writes one record and nothing else. A
//! proposal names an action that exists; it does nothing until a person takes it, and then the guard decides as always.
use crate::db::{audit, now};
use crate::model::{dberr, fingerprint, load, Res, Year};
use crate::{learn, policies, reports, study, work};
use finstruct_agents as agents;
use finstruct_engine::{build, facts, money::show, Format, Master};
use finstruct_reports::{question, Kind};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Proposal {
    /// Heads, Entries, Workings, Policies, Provisions or Report answers.
    pub kind: String,
    pub agent: String,
    pub title: String,
    pub why: String,
    pub screen: String,
    /// An action of `permit`, and what a person sends with it by pressing Take it.
    pub action: String,
    pub body: Value,
}

#[derive(Serialize, Deserialize, Debug)]
struct Record {
    steps: Vec<Value>,
    proposals: Vec<Proposal>,
    gate: Value,
}

/// A working that is worth opening when the books hold one of these words in a head.
const WORKINGS: [(&str, &[&str]); 9] = [
    ("fa", &["property, plant", "fixed assets", "intangible assets", "depreciation"]),
    ("itdep", &["property, plant", "fixed assets"]),
    ("lease", &["lease liabilit", "right-of-use", "right of use"]),
    ("benefits", &["gratuity", "leave encashment", "employee benefit obligation", "provision for employee"]),
    ("ecl", &["trade receivable", "sundry debtor"]),
    ("nrv", &["inventor", "stock-in-trade", "finished goods"]),
    ("grants", &["grant"]),
    ("msme", &["micro", "msme"]),
    ("dtax", &["deferred tax"]),
];

fn print(y: &Year) -> String {
    let open: Vec<_> = y.ledgers.iter().filter(|l| l.code.is_none()).map(|l| (l.id, l.cy, l.py)).collect();
    format!("{} {}", fingerprint(&y.books()), json!(open))
}

fn drafted(y: &Year, name: &str, code: &str) -> bool {
    y.entries.iter().any(|e| e.status == "draft" && e.lines.iter().any(|x| x.name == name && x.code == code))
}

/// Works out the record of one year. It only reads.
fn record(c: &Connection, y: &Year) -> Res<Record> {
    let mut steps = Vec::new();
    let mut step = |agent: &str, job: &str, result: String| steps.push(json!({"agent": agent, "job": job, "result": result}));
    let mut list: Vec<Proposal> = Vec::new();
    let of = |kind: &str, agent: &str, title: String, why: String, screen: &str, action: &str, body: Value| Proposal {
        kind: kind.into(),
        agent: agent.into(),
        title,
        why,
        screen: screen.into(),
        action: action.into(),
        body,
    };
    let stage = y.stage(c)?;
    let gate = json!({"text": stage.next, "with": stage.with, "screen": stage.screen});
    if !y.mapped() {
        let open: Vec<_> = y.ledgers.iter().filter(|l| l.code.is_none()).collect();
        let agreed = open.iter().filter(|l| l.proposal.as_ref().is_some_and(|p| p.hold.is_none() && p.code.is_some() && p.score >= agents::AGREED)).count();
        if agreed > 0 {
            let title = format!("Confirm {agreed} {} on which the agents agree", if agreed == 1 { "ledger" } else { "ledgers" });
            list.push(of("Heads", "Evaluator", title, "Read the list first. You confirm it as a person".into(), "M1", "confirm_agreed", json!({})));
        }
        step("Evaluator", "Sort the ledgers by how sure the agents are", format!("{agreed} agreed, {} for a person to look at", open.len() - agreed));
        step("Orchestrator", "Stop at the gate", "The rest of the work starts when every ledger has a confirmed head".into());
        return Ok(Record { steps, proposals: list, gate });
    }
    let (books, master) = (y.books(), Master::of(y.kind()));
    let pack = build(&books);

    let mut n = 0;
    for l in books.wrong_side() {
        let Some(to) = agents::opposite(y.kind(), &l.code).filter(|_| !drafted(y, &l.name, &l.code)) else { continue };
        // As posted entries leave it. Last year moves with it only when it stands on the same side.
        let posted = |f: fn(&finstruct_engine::EntryLine) -> i64| books.entries.iter().flat_map(|e| &e.lines).filter(|x| x.code == l.code && x.name == l.name).map(f).sum::<i64>();
        let (cy, py) = (l.cy + posted(|x| x.cy), l.py + posted(|x| x.py));
        let py = if py.signum() == cy.signum() { py } else { 0 };
        let head = master.get(to).map(crate::model::head).unwrap_or_default();
        let narration = format!("{}: shown under {head}", l.name);
        list.push(of(
            "Entries",
            "Guardrail agent",
            narration.clone(),
            format!("The balance of ₹ {} is on the wrong side. This drafts the entry; the reviewer posts it", show(cy.abs())),
            "M2",
            "entry_save",
            json!({"narration": narration, "kind": "books", "lines": [{"name": l.name, "code": l.code, "cy": -cy, "py": -py}, {"name": l.name, "code": to, "cy": cy, "py": py}]}),
        ));
        n += 1;
    }
    let wrong = n;
    for l in learn::approved(c, y.client.id, "entry")?.iter().filter(|l| !learn::has_entry(y, &l.cue["lines"])) {
        let title = l.result["narration"].as_str().unwrap_or("").to_string();
        list.push(of(
            "Entries",
            "Memory agent",
            title.clone(),
            "Posted for this client two years running. Fill in the amounts; the reviewer posts it".into(),
            "M2",
            "entry_save",
            json!({"narration": title, "kind": "books", "lines": l.result["lines"], "shape": l.cue["lines"]}),
        ));
    }
    step("Memory agent", "Recall entries of earlier years", format!("{} to look at", list.len() - wrong));
    step("Guardrail agent", "Look for balances on the wrong side", if n == 0 { "None that it can propose an entry for".into() } else { format!("{n} with a draft entry to take") });

    let mut heads: Vec<(String, String)> = books
        .by_code()
        .into_iter()
        .filter(|(_, v)| *v != [0, 0])
        .filter_map(|(code, _)| master.get(code))
        .map(|m| (format!("{} {} {}", m.group, m.heading, m.sub_heading).to_lowercase(), crate::model::head(m)))
        .collect();
    heads.sort(); // the same books give the same record
    let there = work::list(c, y.id)?;
    let learnt: Vec<(String, bool)> =
        learn::approved(c, y.client.id, "working")?.iter().map(|l| (l.cue["spec"].as_str().unwrap_or("").to_string(), l.result["offer"] == json!(true))).collect();
    let mut n = 0;
    for s in work::specs(c)?.iter().filter(|s| s.offered(y.kind()) && !there.iter().any(|w| w.spec.id == s.id)) {
        let hit = WORKINGS.iter().find(|w| w.0 == s.id).and_then(|w| w.1.iter().find(|t| heads.iter().any(|h| h.0.contains(*t))));
        let known = learnt.iter().find(|l| l.0 == s.id).map(|l| l.1);
        let why = match (s.id.as_str(), hit) {
            _ if known == Some(false) => continue,
            _ if known == Some(true) => "Opened for this client two years running".into(),
            (_, Some(t)) => format!("The books have a balance under {}", heads.iter().find(|h| h.0.contains(*t)).map_or("", |h| &h.1)),
            ("tax", _) if y.kind().is_company() || y.kind() == Format::Llp => "Tax comes last, after the other entries".into(),
            ("partners", _) => "What the law allows as remuneration and interest of partners".into(),
            _ => continue,
        };
        list.push(of("Workings", "Disclosure agent", format!("Open the working: {}", s.name), why, "W2", "work_open", json!({"spec": s.id})));
        n += 1;
    }
    step("Disclosure agent", "Match workings with the heads in the books", format!("{n} to open"));

    let before = list.len();
    let (choose, ready): (Vec<_>, Vec<_>) =
        policies::view(c, y, &books)?.into_iter().filter(|p| p.status == "new" && p.live).partition(|p| policies::open_words(&p.text).is_some());
    for p in ready {
        list.push(of(
            "Policies",
            "Disclosure agent",
            p.title,
            format!("Offered wording, based on {}. Read it before you send it", p.source),
            "N2",
            "policy_save",
            json!({"subjects": [p.subject]}),
        ));
    }
    step(
        "Disclosure agent",
        "Offer a policy for each subject in the books",
        format!("{} to read and send, {} need the method of this client on N2", list.len() - before, choose.len()),
    );

    let asks = facts::asks(&books, &pack);
    for l in learn::approved(c, y.client.id, "reason")? {
        let Some(a) = asks.iter().find(|a| l.cue["key"] == json!(a.key) && a.value.is_none()) else { continue };
        let t = l.result["text"].as_str().unwrap_or("");
        list.push(of(
            "Reasons",
            "Memory agent",
            format!("{}: {t}", a.label),
            "The reason given two years running. Check that it is still true".into(),
            "N1",
            "fact",
            json!({"key": a.key, "value": t}),
        ));
    }

    let titles: Vec<&str> = pack.notes.iter().map(|n| n.title.as_str()).collect();
    let view = study::view(c, y, &titles)?;
    let quoted = |note: &str| view["quotes"].as_array().into_iter().flatten().any(|q| q["note"] == note);
    let mut used: Vec<String> = Vec::new();
    let before = list.len();
    for note in titles.iter().filter(|n| !quoted(n)) {
        let recalled = view["recalled"][*note][0]["entry"].as_str();
        let Some(e) = recalled.or(view["fits"][*note][0].as_str()).and_then(study::entry).filter(|e| !used.contains(&e.id)) else { continue };
        used.push(e.id.clone());
        let why = if recalled.is_some() { "Quoted before for the same disclosure" } else { "It fits the caption of the note" };
        list.push(of(
            "Provisions",
            "Memory agent",
            format!("Quote beside {note}: {}", e.title),
            format!("{why}. {}", e.provision),
            "N1",
            "quote",
            json!({"note": note, "entry": e.id}),
        ));
        if list.len() - before == 15 {
            break;
        }
    }
    step("Memory agent", "Find a provision for each note", format!("{} to quote as evidence", list.len() - before));

    let before = list.len();
    for o in reports::offered(c, y.id)? {
        let Some(q) = o["key"].as_str().and_then(question) else { continue };
        // An offer holds the stored value. A person's answer is typed, so it goes back in that form.
        let typed = match q.kind {
            Kind::Amount => json!(show(o["value"].as_i64().unwrap_or(0))),
            Kind::Count => json!(o["value"].to_string()),
            _ => o["value"].clone(),
        };
        let from = o["from"].as_str().unwrap_or("").to_string();
        let shown = match (&q.kind, &o["value"]) {
            (Kind::Amount, _) => format!("₹ {}", typed.as_str().unwrap_or("")),
            (_, Value::Bool(b)) => if *b { "Yes" } else { "No" }.into(),
            (Kind::Choice, v) => q.choices.iter().find(|x| v == &x.0).map(|x| x.1.clone()).unwrap_or_default(),
            (Kind::Status, v) => q.choices.iter().find(|x| v["status"] == x.0).map(|x| x.1.clone()).unwrap_or_default(),
            (_, v) => v.as_str().map_or_else(|| v.to_string(), Into::into),
        };
        let screen = if q.key.starts_with("caro") { "R2" } else { "R1" };
        list.push(of(
            "Report answers",
            "Memory agent",
            format!("{}: {shown}", q.label),
            format!("From: {from}"),
            screen,
            "answers",
            json!({"answers": {&q.key: typed}, "source": from}),
        ));
    }
    step("Memory agent", "Offer answers from the books and earlier years", format!("{} to check", list.len() - before));

    let kinds = reports::kinds(c, y.id)?;
    step("Template agent", "Match a report format with the figures", if kinds.is_empty() { "No report is needed".into() } else { kinds.join("; ") });

    let due = reports::due(c, y)?;
    let late = due.iter().filter(|d| d.late.is_some()).count();
    step(
        "Knowledge agent",
        "Work out the dates under the law",
        format!("{} on R1, {}", due.len(), if late == 0 { "none entered late".to_string() } else { format!("{late} entered late") }),
    );
    step("Orchestrator", "Stop at the gate", stage.next);
    Ok(Record { steps, proposals: list, gate })
}

/// Runs and keeps the record in place of the one before.
pub fn make(c: &Connection, u: &str, id: i64) -> Res<()> {
    let y = load(c, id)?;
    if y.ledgers.is_empty() {
        return Err("Import a trial balance first".into());
    }
    let r = record(c, &y)?;
    c.execute(
        "INSERT INTO prepared(year,print,record,by_whom,at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(year) DO UPDATE SET print=?2,record=?3,by_whom=?4,at=?5",
        params![id, print(&y), json!(r).to_string(), u, now()],
    )
    .map(|_| ())
    .map_err(dberr)
}

/// The run that follows a person's step. A problem in it goes on record and never undoes that step.
pub fn by_itself(c: &Connection, u: &str, id: i64) -> Res<()> {
    make(c, u, id).or_else(|e| audit(c, u, Some(id), "Preparation run did not finish", &e).map_err(dberr))
}
/// After a confirmation: only when no ledger is open any more.
pub fn when_mapped(c: &Connection, u: &str, id: i64) -> Res<()> {
    let open: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM ledgers WHERE year=?1 AND code IS NULL)", [id], |r| r.get(0)).map_err(dberr)?;
    if open {
        Ok(())
    } else {
        by_itself(c, u, id)
    }
}

/// Whether somebody did it since, here or on its own screen.
fn done(c: &Connection, y: &Year, p: &Proposal) -> Res<bool> {
    let has = |sql: &str, key: &str| c.query_row(sql, params![y.id, key], |r| r.get::<_, bool>(0)).map_err(dberr);
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    match p.action.as_str() {
        "confirm_agreed" => Ok(y.mapped()),
        "entry_save" if !p.body["shape"].is_null() => Ok(learn::has_entry(y, &p.body["shape"])),
        "fact" => has("SELECT EXISTS(SELECT 1 FROM facts WHERE year=?1 AND key=?2)", &text(&p.body["key"])),
        "entry_save" => {
            let l = &p.body["lines"][0];
            let (name, code) = (text(&l["name"]), text(&l["code"]));
            Ok(drafted(y, &name, &code) || !y.books().wrong_side().iter().any(|w| w.name == name && w.code == code))
        }
        "work_open" => has("SELECT EXISTS(SELECT 1 FROM workings WHERE year=?1 AND spec=?2)", &text(&p.body["spec"])),
        "policy_save" => has("SELECT EXISTS(SELECT 1 FROM policies WHERE year=?1 AND subject=?2)", &text(&p.body["subjects"][0])),
        // One quote beside the note is enough, whichever entry a person chose.
        "quote" => has("SELECT EXISTS(SELECT 1 FROM quotes WHERE year=?1 AND note=?2)", &text(&p.body["note"])),
        "answers" => match p.body["answers"].as_object().and_then(|m| m.keys().next()) {
            Some(k) => has("SELECT EXISTS(SELECT 1 FROM answers WHERE year=?1 AND key=?2)", k),
            None => Ok(true),
        },
        _ => Ok(false),
    }
}

/// What G1 shows. Proposals that somebody took are gone, and the record says when the figures changed after it.
pub fn view(c: &Connection, y: &Year) -> Res<Value> {
    let row: Option<(String, String, String, String)> =
        c.query_row("SELECT print,record,by_whom,at FROM prepared WHERE year=?1", [y.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional().map_err(dberr)?;
    let Some((was, text, by, at)) = row else { return Ok(Value::Null) };
    let r: Record = serde_json::from_str(&text).map_err(|_| "The preparation record could not be read")?;
    let all = r.proposals.len();
    let mut left = Vec::new();
    for p in r.proposals {
        if !done(c, y, &p)? {
            left.push(p);
        }
    }
    let stage = y.stage(c)?;
    Ok(
        json!({"steps": r.steps, "proposals": left, "taken": all - left.len(), "gate": {"text": stage.next, "with": stage.with, "screen": stage.screen}, "stale": was != print(y), "by": by, "at": at}),
    )
}
