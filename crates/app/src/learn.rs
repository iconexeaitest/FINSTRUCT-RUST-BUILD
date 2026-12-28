//! What the program has learnt from the corrections of people, and how it unlearns. A lesson is offered, tried on
//! finished years, and used only after the reviewer approves it. It proposes: it never confirms, posts, answers or
//! signs. Misses mark it down and then pause it. The audit trail names a lesson only by its number, so that forgetting
//! one leaves nothing of its words behind.
use crate::actions::User;
use crate::db::{audit, now};
use crate::model::{self, dberr, head, load, LedgerRow, Res, Year};
use crate::{policies, reports};
use finstruct_agents::{
    answer::Passage,
    learner,
    lessons::{self, Case, Replay, Standing},
    rule_for,
    words::words,
    FirmRule, Past,
};
use finstruct_engine::Master;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The kinds of lesson, with the name a person reads.
const KINDS: [(&str, &str); 7] = [
    ("map", "Mapping"),
    ("entry", "Entry"),
    ("working", "Working"),
    ("report", "Report answers"),
    ("policy", "Policy"),
    ("reason", "Reason for a difference"),
    ("answer", "Question to the assistant"),
];

#[derive(Clone, Debug)]
pub struct Lesson {
    pub id: i64,
    pub kind: String,
    /// None for every client.
    pub client: Option<i64>,
    pub cue: Value,
    pub result: Value,
    /// asked (a question without an answer), offered, approved, paused or rejected
    pub status: String,
    pub checker: Option<String>,
    pub reason: Option<String>,
    pub replay: Option<Replay>,
    /// The last use before the approval. Only later uses count for the standing.
    since: i64,
    pub at: String,
}

fn list(c: &Connection) -> Res<Vec<Lesson>> {
    c.prepare("SELECT id,kind,client,cue,result,status,checker,reason,replay,since,at FROM lessons ORDER BY id")
        .and_then(|mut q| {
            q.query_map([], |r| {
                let read = |i| r.get::<_, String>(i).map(|t| serde_json::from_str(&t).unwrap_or(Value::Null));
                Ok(Lesson {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    client: r.get(2)?,
                    cue: read(3)?,
                    result: read(4)?,
                    status: r.get(5)?,
                    checker: r.get(6)?,
                    reason: r.get(7)?,
                    replay: r.get::<_, Option<String>>(8)?.and_then(|t| serde_json::from_str(&t).ok()),
                    since: r.get(9)?,
                    at: r.get(10)?,
                })
            })?
            .collect()
        })
        .map_err(dberr)
}
fn one(c: &Connection, id: i64) -> Res<Lesson> {
    list(c)?.into_iter().find(|l| l.id == id).ok_or_else(|| "That lesson does not exist".into())
}
/// The lessons of one kind that count for a client.
pub fn approved(c: &Connection, client: i64, kind: &str) -> Res<Vec<Lesson>> {
    Ok(list(c)?.into_iter().filter(|l| l.kind == kind && l.status == "approved" && l.client.is_none_or(|x| x == client)).collect())
}
/// The uses of a lesson since it was approved, the oldest first.
fn uses(c: &Connection, l: &Lesson) -> Res<Vec<bool>> {
    c.prepare_cached("SELECT hit FROM lesson_uses WHERE lesson=?1 AND id>?2 ORDER BY id")
        .and_then(|mut q| q.query_map(params![l.id, l.since], |r| r.get(0))?.collect())
        .map_err(dberr)
}

fn rule_of(l: &Lesson, uses: &[bool]) -> FirmRule {
    FirmRule {
        words: l.cue["words"].as_str().unwrap_or("").into(),
        debit: l.cue["debit"].as_bool().unwrap_or(false),
        code: l.result["code"].as_str().unwrap_or("").into(),
        uses: uses.len(),
        hits: uses.iter().filter(|h| **h).count(),
        down: lessons::judge(uses) != Standing::Full,
    }
}
/// The rules that vote when the agents run for a client.
pub fn rules(c: &Connection, client: i64) -> Res<Vec<FirmRule>> {
    approved(c, client, "map")?.iter().map(|l| Ok(rule_of(l, &uses(c, l)?))).collect()
}

/// Puts a lesson on the list for the reviewer. One that was offered before, in any state, is not offered again.
fn offer(c: &Connection, kind: &str, client: Option<i64>, cue: Value, result: Value, replay: Option<Replay>) -> Res<Option<i64>> {
    let same: Vec<Lesson> = list(c)?.into_iter().filter(|l| l.kind == kind && l.client == client && l.cue == cue).collect();
    if same.iter().any(|l| l.result == result) {
        return Ok(None);
    }
    for l in same.iter().filter(|l| l.status == "offered" && kind != "map") {
        c.execute("DELETE FROM lessons WHERE id=?1", [l.id]).map_err(dberr)?;
    }
    c.execute(
        "INSERT INTO lessons(kind,client,cue,result,status,replay,at) VALUES(?1,?2,?3,?4,'offered',?5,?6)",
        params![kind, client, cue.to_string(), result.to_string(), replay.map(|r| json!(r).to_string()), now()],
    )
    .map_err(dberr)?;
    Ok(Some(c.last_insert_rowid()))
}

struct Confirmed {
    year: i64,
    client: i64,
    name: String,
    debit: bool,
    code: Option<String>,
}
fn ledgers(c: &Connection) -> Res<Vec<Confirmed>> {
    c.prepare("SELECT l.year,y.client,l.name,CASE WHEN l.cy<>0 THEN l.cy>0 ELSE l.py>=0 END,l.code FROM ledgers l JOIN years y ON y.id=l.year ORDER BY l.id")
        .and_then(|mut q| q.query_map([], |r| Ok(Confirmed { year: r.get(0)?, client: r.get(1)?, name: r.get(2)?, debit: r.get(3)?, code: r.get(4)? }))?.collect())
        .map_err(dberr)
}

/// Tries a rule on every year whose heads are all confirmed, with that year's own answers left out.
fn try_out(c: &Connection, rule: &FirmRule, client: Option<i64>, all: &[Confirmed]) -> Res<Replay> {
    let w: Vec<&str> = rule.words.split(' ').collect();
    let hit = |x: &Confirmed| {
        x.debit == rule.debit && client.is_none_or(|n| n == x.client) && {
            let n = words(&x.name);
            w.iter().all(|a| n.iter().any(|b| b == a))
        }
    };
    let open: HashSet<i64> = all.iter().filter(|x| x.code.is_none()).map(|x| x.year).collect();
    let mut years: Vec<i64> = all.iter().filter(|x| !open.contains(&x.year) && hit(x)).map(|x| x.year).collect();
    years.dedup();
    let mut seen = HashSet::new();
    years.retain(|y| seen.insert(*y));
    let mut cases = Vec::new();
    for id in years {
        let y = load(c, id)?;
        let mine: Vec<&LedgerRow> = y.ledgers.iter().filter(|l| lessons::fits(rule, &l.item())).collect();
        // Only a name that shares a word can have a say, so the rest of the memory is left out.
        let shared: HashSet<String> = mine.iter().flat_map(|l| words(&l.name)).collect();
        let past = all
            .iter()
            .filter(|x| x.year != id && words(&x.name).iter().any(|w| shared.contains(w)))
            .filter_map(|x| Some(Past { name: x.name.clone(), debit: x.debit, code: x.code.clone()?, same_client: x.client == y.client.id }))
            .collect();
        cases.push(Case { format: y.kind(), truth: mine.iter().filter_map(|l| Some((l.id, l.code.clone()?))).collect(), items: mine.iter().map(|l| l.item()).collect(), past });
    }
    let others: Vec<FirmRule> = match client {
        Some(n) => rules(c, n)?,
        None => list(c)?.iter().filter(|l| l.kind == "map" && l.status == "approved" && l.client.is_none()).map(|l| Ok(rule_of(l, &uses(c, l)?))).collect::<Res<_>>()?,
    };
    let others: Vec<FirmRule> = others.into_iter().filter(|r| (&r.words, r.debit, &r.code) != (&rule.words, rule.debit, &rule.code)).collect();
    Ok(lessons::replay(rule, &others, &cases))
}

/// After a person chose a head that the agents had not proposed. Returns what is offered to the reviewer.
pub fn offer_map(c: &Connection, who: &str, y: &Year, l: &LedgerRow, code: &str) -> Res<Option<Value>> {
    let all = ledgers(c)?;
    let confirmed: Vec<(String, bool, String)> = all.iter().filter_map(|x| Some((x.name.clone(), x.debit, x.code.clone()?))).collect();
    let Some(r) = learner::offer(&l.item(), code, l.proposal.as_ref(), &confirmed) else { return Ok(None) };
    let mut with: HashMap<String, HashSet<i64>> = HashMap::new();
    for x in &all {
        for w in words(&x.name).into_iter().filter(|w| r.words.split(' ').any(|a| a == w)) {
            with.entry(w).or_default().insert(x.client);
        }
    }
    let client = (!lessons::for_every_client(&r.words, |w| with.get(w).map_or(0, HashSet::len))).then_some(y.client.id);
    let replay = try_out(c, &r, client, &all)?;
    let Some(id) = offer(c, "map", client, json!({"words": r.words, "debit": r.debit}), json!({"code": r.code}), Some(replay))? else { return Ok(None) };
    audit(c, who, Some(y.id), "Lesson offered", &format!("No. {id}, {}", name("map"))).map_err(dberr)?;
    Ok(Some(json!({"id": id, "words": r.words, "debit": r.debit, "code": r.code, "head": Master::find(code).map(head), "office": client.is_none()})))
}

fn name(kind: &str) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map_or("", |k| k.1)
}

/// Writes down whether a lesson was right, and takes its vote away after misses.
fn used(c: &Connection, l: &Lesson, year: i64, item: &str, hit: bool) -> Res<()> {
    let was: Option<bool> =
        c.query_row("SELECT hit FROM lesson_uses WHERE lesson=?1 AND year=?2 AND item=?3", params![l.id, year, item], |r| r.get(0)).optional().map_err(dberr)?;
    if was == Some(hit) {
        return Ok(());
    }
    c.execute("INSERT OR REPLACE INTO lesson_uses(lesson,year,item,hit,at) VALUES(?1,?2,?3,?4,?5)", params![l.id, year, item, hit, now()]).map_err(dberr)?;
    if lessons::judge(&uses(c, l)?) == Standing::Paused {
        c.execute("UPDATE lessons SET status='paused',reason='Wrong twice in its last ten uses' WHERE id=?1 AND status='approved'", [l.id]).map_err(dberr)?;
        audit(c, "FinStruct", Some(year), "Lesson paused", &format!("No. {}, {}: wrong twice in its last ten uses", l.id, name(&l.kind))).map_err(dberr)?;
    }
    Ok(())
}

/// Looks at what a person just did. Called for every action, inside its transaction.
pub fn watch(c: &Connection, u: &User, action: &str, year: Option<i64>, b: &Value) -> Res<()> {
    let Some(id) = year else { return Ok(()) };
    match action {
        "confirm" | "confirm_agreed" => {
            let y = load(c, id)?;
            let known = approved(c, y.client.id, "map")?;
            for l in y.ledgers.iter().filter(|_| !known.is_empty()) {
                let Some((code, vote)) = l.code.as_ref().zip(l.proposal.as_ref().and_then(|p| p.votes.iter().find(|v| v.agent == 'R'))) else { continue };
                // The lesson behind the vote: the same head, and words that fit this ledger.
                let mine: Vec<FirmRule> = known.iter().map(|k| rule_of(k, &[])).filter(|r| r.code == vote.code).collect();
                let Some(r) = rule_for(&l.item(), &mine) else { continue };
                if let Some(k) = known.iter().find(|k| k.cue["words"] == json!(r.words) && k.cue["debit"] == json!(r.debit) && k.result["code"] == json!(r.code)) {
                    used(c, k, id, &l.name, *code == vote.code)?;
                }
            }
        }
        "policy_accept" | "policy_save" => {
            let y = load(c, id)?;
            let known = approved(c, y.client.id, "policy")?;
            for p in policies::view(c, &y, &y.books())?.into_iter().filter(|p| p.status == "accepted" && !p.offered.is_empty()) {
                if let Some(k) = known.iter().find(|k| k.cue["subject"] == json!(p.subject)) {
                    used(c, k, id, &p.subject, k.result["text"] == json!(p.text))?;
                }
                if p.text != p.offered && !known.iter().any(|k| k.result["text"] == json!(p.text)) {
                    told(c, u, id, "policy", offer(c, "policy", Some(y.client.id), json!({"subject": p.subject}), json!({"title": p.title, "text": p.text}), None)?)?;
                }
            }
        }
        "answers" => {
            let client: i64 = c.query_row("SELECT client FROM years WHERE id=?1", [id], |r| r.get(0)).map_err(dberr)?;
            let last = last_year(c, id)?;
            for k in approved(c, client, "report")? {
                for key in b["answers"].as_object().into_iter().flatten().map(|x| x.0).filter(|key| k.cue["keys"].as_array().is_some_and(|l| l.contains(&json!(key)))) {
                    if let Some((now, was)) = answer(c, id, key)?.zip(last.map_or(Ok(None), |y| answer(c, y, key))?) {
                        used(c, &k, id, key, now == was)?;
                    }
                }
            }
        }
        "lock" => at_lock(c, u, &load(c, id)?)?,
        _ => {}
    }
    Ok(())
}
fn told(c: &Connection, u: &User, year: i64, kind: &str, id: Option<i64>) -> Res<()> {
    id.map_or(Ok(()), |id| audit(c, &u.name, Some(year), "Lesson offered", &format!("No. {id}, {}", name(kind))).map_err(dberr))
}
fn answer(c: &Connection, year: i64, key: &str) -> Res<Option<String>> {
    c.query_row("SELECT value FROM answers WHERE year=?1 AND key=?2", params![year, key], |r| r.get(0)).optional().map_err(dberr)
}
fn last_year(c: &Connection, id: i64) -> Res<Option<i64>> {
    c.query_row("SELECT o.id FROM years y JOIN years o ON o.client=y.client AND o.year_end=y.year_end-1 WHERE y.id=?1", [id], |r| r.get(0)).optional().map_err(dberr)
}

/// The heads of an entry and their sides, without a name or an amount.
fn shape(lines: &[finstruct_engine::EntryLine]) -> Vec<String> {
    let mut v: Vec<String> = lines.iter().map(|l| format!("{} {}", l.code, if l.cy > 0 || (l.cy == 0 && l.py > 0) { "debit" } else { "credit" })).collect();
    v.sort();
    v.dedup();
    v
}
fn passed(y: &Year) -> BTreeMap<Vec<String>, &model::EntryRow> {
    y.entries
        .iter()
        .filter(|e| ["posted", "booked"].contains(&e.status.as_str()) && e.working.is_none() && e.reverses.is_none() && e.kind == "books")
        .map(|e| (shape(&e.lines), e))
        .collect()
}
/// Whether the year has an entry of this shape already, posted or waiting.
pub fn has_entry(y: &Year, shape_of: &Value) -> bool {
    y.entries.iter().any(|e| e.status != "rejected" && json!(shape(&e.lines)) == *shape_of)
}
fn specs(c: &Connection, year: i64) -> Res<HashSet<String>> {
    c.prepare("SELECT spec FROM workings WHERE year=?1").and_then(|mut q| q.query_map([year], |r| r.get(0))?.collect()).map_err(dberr)
}
fn facts(c: &Connection, year: i64) -> Res<BTreeMap<String, String>> {
    c.prepare("SELECT key,value FROM facts WHERE year=?1 AND key LIKE 'why.%'").and_then(|mut q| q.query_map([year], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).map_err(dberr)
}

/// The workings that the preparation run offered in a year.
fn proposed(c: &Connection, year: i64) -> Res<HashSet<String>> {
    let t: Option<String> = c.query_row("SELECT record FROM prepared WHERE year=?1", [year], |r| r.get(0)).optional().map_err(dberr)?;
    let v: Value = t.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    Ok(v["proposals"].as_array().into_iter().flatten().filter(|p| p["action"] == "work_open").filter_map(|p| p["body"]["spec"].as_str().map(Into::into)).collect())
}

/// A signed year is compared with the year before: what was done twice is offered for the next one.
fn at_lock(c: &Connection, u: &User, y: &Year) -> Res<()> {
    let (client, now_specs, now_facts, entries) = (y.client.id, specs(c, y.id)?, facts(c, y.id)?, passed(y));
    for k in approved(c, client, "entry")? {
        let hit = entries.keys().any(|s| json!(s) == k.cue["lines"]);
        used(c, &k, y.id, "entry", hit)?;
    }
    for k in approved(c, client, "working")? {
        let there = now_specs.contains(k.cue["spec"].as_str().unwrap_or(""));
        used(c, &k, y.id, "working", there == (k.result["offer"] == json!(true)))?;
    }
    for k in approved(c, client, "reason")? {
        if let Some(t) = k.cue["key"].as_str().and_then(|x| now_facts.get(x)) {
            used(c, &k, y.id, "reason", json!(t) == k.result["text"])?;
        }
    }
    let Some(before) = last_year(c, y.id)? else { return Ok(()) };
    let last = load(c, before)?;
    let years = json!([y.year_end - 1, y.year_end]);
    let old = passed(&last);
    for (s, e) in entries.iter().filter(|(s, _)| old.contains_key(*s)) {
        let lines: Vec<Value> = e.lines.iter().map(|l| json!({"name": l.name, "code": l.code, "debit": l.cy > 0 || (l.cy == 0 && l.py > 0)})).collect();
        if !list(c)?.iter().any(|l| l.kind == "entry" && l.client == Some(client) && l.cue["lines"] == json!(s)) {
            told(c, u, y.id, "entry", offer(c, "entry", Some(client), json!({"lines": s}), json!({"narration": e.narration, "lines": lines, "years": years}), None)?)?;
        }
    }
    let old = specs(c, before)?;
    let (proposed, before_that) = (proposed(c, y.id)?, proposed(c, before)?);
    let twice = now_specs.intersection(&old).filter(|s| !proposed.contains(*s)).map(|s| (s, true));
    let never = proposed.iter().filter(|s| before_that.contains(*s) && !now_specs.contains(*s) && !old.contains(*s)).map(|s| (s, false));
    let mut both: Vec<(String, bool)> = twice.chain(never).map(|(s, o)| (s.clone(), o)).collect();
    both.sort();
    for (s, o) in both {
        if !list(c)?.iter().any(|l| l.kind == "working" && l.client == Some(client) && l.cue["spec"] == json!(s) && l.result["offer"] == json!(o)) {
            told(c, u, y.id, "working", offer(c, "working", Some(client), json!({"spec": s}), json!({"offer": o, "years": years}), None)?)?;
        }
    }
    let books = y.books();
    let labels: HashMap<String, String> = finstruct_engine::facts::asks(&books, &finstruct_engine::build(&books)).into_iter().map(|a| (a.key, a.label)).collect();
    for (key, text) in facts(c, before)?.into_iter().filter(|(k, v)| now_facts.get(k) == Some(v)) {
        told(c, u, y.id, "reason", offer(c, "reason", Some(client), json!({"key": key}), json!({"text": text, "label": labels.get(&key)}), None)?)?;
    }
    let same: Vec<String> = c
        .prepare("SELECT a.key FROM answers a JOIN answers b ON b.key=a.key AND b.value=a.value AND b.year=?2 WHERE a.year=?1 AND a.key NOT LIKE 'why.%' ORDER BY a.key")
        .and_then(|mut q| q.query_map([y.id, before], |r| r.get(0))?.collect())
        .map_err(dberr)?;
    let there: HashSet<String> = list(c)?.iter().filter(|l| l.kind == "report" && l.client == Some(client)).flat_map(|l| keys(l)).collect();
    let new: Vec<String> = same.into_iter().filter(|k| !there.contains(k) && !reports::offered_anyway(k) && finstruct_reports::question(k).is_some()).collect();
    if !new.is_empty() {
        told(c, u, y.id, "report", offer(c, "report", Some(client), json!({"keys": new}), json!({"years": years}), None)?)?;
    }
    Ok(())
}
fn keys(l: &Lesson) -> Vec<String> {
    serde_json::from_value(l.cue["keys"].clone()).unwrap_or_default()
}
/// The questions whose answer of last year is shown first for this client.
pub fn report_keys(c: &Connection, client: i64) -> Res<HashSet<String>> {
    Ok(approved(c, client, "report")?.iter().flat_map(keys).collect())
}
/// The policy wordings that the reviewer approved for this client, by subject.
pub fn wordings(c: &Connection, client: i64) -> Res<HashMap<String, (String, String)>> {
    let t = |v: &Value| v.as_str().unwrap_or("").to_string();
    Ok(approved(c, client, "policy")?.iter().map(|l| (t(&l.cue["subject"]), (t(&l.result["title"]), t(&l.result["text"])))).collect())
}

/// Answers that the office wrote for the assistant.
pub fn passages(c: &Connection, client: Option<i64>) -> Res<Vec<Passage>> {
    Ok(approved(c, client.unwrap_or(0), "answer")?
        .into_iter()
        .map(|l| Passage {
            kind: "office",
            title: l.cue["question"].as_str().unwrap_or("").into(),
            text: l.result["answer"].as_str().unwrap_or("").into(),
            source: format!("Written by this office, approved by {}", l.checker.unwrap_or_default()),
            words: l.cue["question"].as_str().unwrap_or("").into(),
            weight: 122,
            ..Default::default()
        })
        .collect())
}

fn text(b: &Value, key: &str, what: &str, max: usize) -> Res<String> {
    let t = b[key].as_str().unwrap_or("").trim().to_string();
    if t.is_empty() || t.chars().count() > max {
        return Err(format!("{what} is needed, in at most {max} characters"));
    }
    Ok(t)
}

pub fn act(c: &Connection, u: &User, action: &str, b: &Value) -> Res<Value> {
    let id = b["id"].as_i64().unwrap_or(0);
    let log = |what: &str, id: i64, kind: &str| audit(c, &u.name, None, what, &format!("No. {id}, {}", name(kind))).map_err(dberr);
    let set =
        |status: &str, reason: &str| c.execute("UPDATE lessons SET status=?2,checker=?3,reason=?4 WHERE id=?1", params![id, status, u.name, reason]).map(|_| ()).map_err(dberr);
    match action {
        "lesson_ask" => {
            let q = text(b, "question", "The question", 300)?;
            let client: Option<i64> = match b["year"].as_i64() {
                Some(y) => c.query_row("SELECT client FROM years WHERE id=?1", [y], |r| r.get(0)).optional().map_err(dberr)?,
                None => None,
            };
            if client.is_none() {
                no_client(c, &q)?;
            }
            if list(c)?.iter().any(|l| l.kind == "answer" && l.client == client && l.cue["question"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(&q))) {
                return Err("This question is on the list already".into());
            }
            c.execute("INSERT INTO lessons(kind,client,cue,result,status,at) VALUES('answer',?1,?2,'{}','asked',?3)", params![client, json!({"question": q}).to_string(), now()])
                .map_err(dberr)?;
            let id = c.last_insert_rowid();
            log("Question kept for the office", id, "answer")?;
            return Ok(json!({"id": id}));
        }
        "lesson_answer" => {
            let l = one(c, id)?;
            if l.kind != "answer" || !["asked", "offered", "rejected"].contains(&l.status.as_str()) {
                return Err("This is not a question that waits for an answer".into());
            }
            let answer = text(b, "answer", "The answer", 1500)?;
            let office = b["office"].as_bool().unwrap_or(false);
            // Words of one client reach the others only when a person types them again without the client.
            let question = if office { text(b, "question", "The question in general words", 300)? } else { l.cue["question"].as_str().unwrap_or("").into() };
            if office {
                no_client(c, &format!("{question} {answer}"))?;
            }
            c.execute(
                "UPDATE lessons SET client=?2,cue=?3,result=?4,status='offered',checker=NULL,reason=NULL WHERE id=?1",
                params![id, l.client.filter(|_| !office), json!({"question": question}).to_string(), json!({"answer": answer, "by": u.name}).to_string()],
            )
            .map_err(dberr)?;
            log("Question answered", id, "answer")?;
        }
        "lesson_approve" => {
            let l = one(c, id)?;
            if !["offered", "paused", "rejected"].contains(&l.status.as_str()) || l.result == json!({}) {
                return Err("This lesson does not wait for an approval".into());
            }
            let mut replay = None;
            let same = |x: &&Lesson| x.id != id && x.kind == l.kind && x.client == l.client && x.cue == l.cue && x.status == "approved";
            if l.kind == "map" {
                if list(c)?.iter().any(|x| same(&x)) {
                    return Err("Another lesson in use puts the same words under another head. Pause or forget it first".into());
                }
                let r = try_out(c, &rule_of(&l, &[]), l.client, &ledgers(c)?)?;
                if r.broken > 0 {
                    return Err(format!(
                        "Tried on {} finished {}, this lesson puts {} {} under a head that no person chose. It cannot be used",
                        r.years,
                        if r.years == 1 { "year" } else { "years" },
                        r.broken,
                        if r.broken == 1 { "ledger" } else { "ledgers" }
                    ));
                }
                replay = Some(json!(r).to_string());
            } else {
                // The newer wording takes the place of the older one.
                for x in list(c)?.iter().filter(same) {
                    c.execute("DELETE FROM lessons WHERE id=?1", [x.id]).map_err(dberr)?;
                }
            }
            c.execute(
                "UPDATE lessons SET status='approved',checker=?2,reason=NULL,replay=?3,since=(SELECT COALESCE(MAX(id),0) FROM lesson_uses) WHERE id=?1",
                params![id, u.name, replay],
            )
            .map_err(dberr)?;
            log("Lesson approved", id, &l.kind)?;
        }
        "lesson_reject" => {
            let l = one(c, id)?;
            if !["asked", "offered"].contains(&l.status.as_str()) {
                return Err("This lesson does not wait for the reviewer".into());
            }
            set("rejected", "")?;
            log("Lesson turned down", id, &l.kind)?;
        }
        "lesson_pause" => {
            let l = one(c, id)?;
            if l.status != "approved" {
                return Err("This lesson is not in use".into());
            }
            set("paused", "By the reviewer")?;
            log("Lesson paused", id, &l.kind)?;
        }
        "lesson_forget" => {
            let l = one(c, id)?;
            c.execute("DELETE FROM lesson_uses WHERE lesson=?1", [id]).map_err(dberr)?;
            c.execute("DELETE FROM lessons WHERE id=?1", [id]).map_err(dberr)?;
            log("Lesson forgotten", id, &l.kind)?;
        }
        _ => return Err("There is no such action".into()),
    }
    Ok(json!({}))
}

fn no_client(c: &Connection, t: &str) -> Res<()> {
    let t = t.to_lowercase();
    match model::clients(c)?.into_iter().find(|x| t.contains(&x.name.to_lowercase())) {
        Some(x) => Err(format!("This is for every client, so write it without the name {}", x.name)),
        None => Ok(()),
    }
}

/// What the tab "What it has learnt" shows.
pub fn view(c: &Connection) -> Res<Vec<Value>> {
    let clients: HashMap<i64, String> = model::clients(c)?.into_iter().map(|x| (x.id, x.name)).collect();
    let specs: HashMap<String, String> = crate::work::specs(c)?.into_iter().map(|s| (s.id, s.name)).collect();
    list(c)?
        .into_iter()
        .rev()
        .map(|l| {
            let t = |v: &Value| v.as_str().unwrap_or("").to_string();
            let u = uses(c, &l)?;
            let (what, then) = match l.kind.as_str() {
                "map" => (format!("A {} ledger with the words \"{}\"", if l.cue["debit"] == json!(true) { "debit" } else { "credit" }, t(&l.cue["words"])), format!("Propose {}", Master::find(&t(&l.result["code"])).map(head).unwrap_or_default())),
                "entry" => (format!("Posted two years running: {}", t(&l.result["narration"])), "Propose the entry again, with the amounts blank".into()),
                "working" => {
                    let s = specs.get(&t(&l.cue["spec"])).cloned().unwrap_or_default();
                    if l.result["offer"] == json!(true) { (format!("Opened two years running: {s}"), "Offer this working".into()) } else { (format!("Offered but not used for two years: {s}"), "Stop offering this working".into()) }
                }
                "report" => {
                    let k: Vec<String> = keys(&l).iter().filter_map(|k| finstruct_reports::question(k)).map(|q| q.label.clone()).collect();
                    (format!("The same {} two years running: {}{}", if k.len() == 1 { "answer" } else { "answers" }, k.iter().take(3).cloned().collect::<Vec<_>>().join("; "), if k.len() > 3 { format!(" and {} more", k.len() - 3) } else { String::new() }), "Show last year's answer beside the question. A person takes it".into())
                }
                "policy" => (format!("Own wording: {}", t(&l.result["title"])), t(&l.result["text"])),
                "reason" => (format!("The same reason two years running: {}", t(&l.result["label"])), t(&l.result["text"])),
                _ => (t(&l.cue["question"]), t(&l.result["answer"])),
            };
            Ok(json!({"id": l.id, "kind": l.kind, "kind_name": name(&l.kind), "client": l.client.and_then(|n| clients.get(&n)), "what": what, "then": then, "status": l.status, "checker": l.checker, "reason": l.reason,
                "replay": l.replay, "uses": u.len(), "hits": u.iter().filter(|h| **h).count(), "down": l.status == "approved" && lessons::judge(&u) == Standing::Down, "at": l.at}))
        })
        .collect()
}

/// Rules that an earlier version accepted come over once. Each is tried like a new one, and one that breaks something is paused.
pub fn bring_over(c: &Connection) -> Res<()> {
    type Old = (i64, String, bool, String, String, Option<String>);
    let old: Vec<Old> = c
        .prepare("SELECT id,words,debit,code,status,by_whom FROM rules ORDER BY id")
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect())
        .map_err(dberr)?;
    if old.is_empty() {
        return Ok(());
    }
    let all = ledgers(c)?;
    let (n, mut paused) = (old.len(), 0);
    for (id, words, debit, code, status, by) in old {
        let r = FirmRule { words, debit, code, ..Default::default() };
        let replay = try_out(c, &r, None, &all)?;
        let (status, reason) = match status.as_str() {
            "accepted" if replay.broken > 0 => ("paused", "It puts ledgers of finished years under another head"),
            "accepted" => ("approved", ""),
            "offered" => ("offered", ""),
            _ => ("rejected", ""),
        };
        paused += usize::from(status == "paused");
        c.execute(
            "INSERT INTO lessons(kind,cue,result,status,checker,reason,replay,at) VALUES('map',?1,?2,?3,?4,?5,?6,?7)",
            params![json!({"words": r.words, "debit": r.debit}).to_string(), json!({"code": r.code}).to_string(), status, by, reason, json!(replay).to_string(), now()],
        )
        .map_err(dberr)?;
        c.execute("DELETE FROM rules WHERE id=?1", [id]).map_err(dberr)?;
    }
    audit(c, "FinStruct", None, "Firm rules became lessons", &format!("{n} brought over, {paused} paused")).map_err(dberr)
}
