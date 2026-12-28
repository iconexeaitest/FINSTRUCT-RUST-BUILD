//! The answers behind the reports, the opinion the reviewer confirms, and the signed reports.
use crate::actions::User;
use crate::db::{audit, now};
use crate::formats;
use crate::model::{dberr, fingerprint, load, Res, Year};
use finstruct_engine::{build, Books, Pack};
use finstruct_reports::{
    self as reports, clean, dates, decide,
    doc::Doc,
    look::{self, Look},
    opinion, question, Given, Kind, Report, KINDS,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const OPINION: &str = "opinion";
/// Details of the firm, offered from the last year they were given for, whoever the client is.
const FIRM: [&str; 6] = ["firm_name", "firm_frn", "partner_name", "partner_role", "membership_no", "place"];
/// Answers that say the same every year for one client. They are offered from its nearest other year.
const LASTING: [&str; 38] = [
    "our_role",
    "is_public",
    "is_listed",
    "is_opc",
    "is_dormant",
    "is_startup",
    "is_bank_or_insurance",
    "special_act",
    "holding_or_subsidiary",
    "holding_or_subsidiary_of_public",
    "holding_or_subsidiary_of_larger",
    "report_on_standalone",
    "board_place",
    "cin",
    "registered_office",
    "agm_venue",
    "agm_mode",
    "venue_route",
    "annual_return_url",
    "chairman_name",
    "chairman_designation",
    "chairman_din",
    "board_signing",
    "second_director_name",
    "second_director_designation",
    "second_director_din",
    "remuneration_policy",
    "vigil_mechanism",
    "risk_management",
    "insider_trading_code",
    "notice_signatory",
    "notice_signatory_designation",
    "notice_signatory_membership",
    "company_email",
    "company_website",
    "rta_name",
    "evoting_agency",
    "evoting_process",
];

struct Answer {
    value: Value,
    by: String,
    at: String,
    source: String,
}

pub(crate) struct Work {
    /// For clause 3(xix), when the client wants ratios printed.
    ratios: Vec<crate::ratios::Ratio>,
    pub(crate) year: Year,
    books: Books,
    pack: Pack,
    answers: BTreeMap<String, Answer>,
    pub(crate) values: BTreeMap<String, Value>,
    opinion: Option<opinion::Decision>,
    /// The opinion was given on other figures than these.
    stale: bool,
    signed: BTreeMap<String, (String, String, String)>,
    /// The office's own format of a report, where this year uses one.
    pub(crate) formats: BTreeMap<String, formats::Row>,
    looks: BTreeMap<String, Look>,
    /// The group this parent stands in.
    family: Option<finstruct_engine::group::Printed>,
}

pub(crate) fn work(c: &Connection, id: i64) -> Res<Work> {
    let year = load(c, id)?;
    if !year.mapped() {
        return Err("Confirm the mapping first".into());
    }
    let books = year.books();
    let pack = build(&books);
    let mut answers: BTreeMap<String, Answer> = c
        .prepare("SELECT key,value,by_whom,at,source FROM answers WHERE year=?1")
        .and_then(|mut q| {
            q.query_map([id], |r| {
                Ok((r.get(0)?, Answer { value: serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or(Value::Null), by: r.get(2)?, at: r.get(3)?, source: r.get(4)? }))
            })?
            .collect()
        })
        .map_err(dberr)?;
    // The signing details come from the office's settings until this client's year is given others.
    let by = &books.signer;
    for (key, v) in FIRM.iter().zip([&by.firm, &by.firm_no, &by.name, &by.role, &by.member_no, &by.place]) {
        if !v.is_empty() && !answers.contains_key(*key) {
            answers.insert((*key).into(), Answer { value: json!(v), by: "Settings".into(), at: "S1".into(), source: String::new() });
        }
    }
    let opinion: Option<opinion::Decision> = answers.remove(OPINION).and_then(|a| serde_json::from_value(a.value).ok());
    let stale = opinion.as_ref().is_some_and(|o| o.print != fingerprint(&books));
    let signed = c
        .prepare("SELECT kind,by_whom,at,doc FROM signed WHERE year=?1")
        .and_then(|mut q| q.query_map([id], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.collect())
        .map_err(dberr)?;
    let values = answers.iter().map(|(k, a)| (k.clone(), a.value.clone())).collect();
    let ratios = if year.client.print_ratios == "yes" { crate::ratios::view(c, &year, &books)?.into_iter().filter(|r| r.caro || r.set == "own").collect() } else { vec![] };
    let looks = KINDS.iter().map(|k| (k.0.to_string(), formats::look_of(c, year.client.id, k.0))).filter(|l| !l.1.plain()).collect();
    let family = crate::group::of_parent(c, &year)?;
    Ok(Work { family, ratios, looks, year, books, pack, answers, values, opinion, stale, signed, formats: formats::chosen(c, id)? })
}

impl Work {
    pub(crate) fn given(&self) -> Given<'_> {
        Given {
            books: &self.books,
            pack: &self.pack,
            entity: &self.year.client.entity,
            answers: &self.values,
            opinion: self.opinion.as_ref().filter(|_| !self.stale),
            family: self.family.as_ref(),
        }
    }
    fn report(&self, kind: &str) -> Res<Report> {
        let g = self.given();
        let mut r = reports::build_with(&g, kind, self.formats.get(kind).map(formats::Row::used).as_ref()).ok_or("There is no such report")?;
        // Until version 4.1 the ratios stood behind the report on clause 3(xix). Now they stay in the working papers, on F5.
        if kind == "auditor"
            && !self.books.new_layout()
            && self.books.group.is_none()
            && !self.ratios.is_empty()
            && decide::decide(&g).iter().any(|d| d.name == "caro" && d.yes == Some(true))
        {
            r.doc.annexure("Ratios considered for clause 3(xix) of the Order");
            r.doc.blocks.push(crate::out::ratio_table(&self.ratios));
        }
        if let Some(l) = self.looks.get(kind) {
            look::arrange(&mut r.doc, &l.order);
            r.doc.look = Some(l.clone());
        }
        Ok(r)
    }
    /// The report as it was signed, or as it stands.
    pub(crate) fn printed(&self, kind: &str) -> Res<Doc> {
        match self.signed.get(kind) {
            Some(s) => serde_json::from_str(&s.2).map_err(|_| "The signed report could not be read".into()),
            None => self.report(kind).map(|r| r.doc),
        }
    }
    /// Why the reviewer cannot sign this report yet.
    fn open(&self, r: &Report) -> Vec<String> {
        let mut v = Vec::new();
        if let Some(why) = &r.not_needed {
            return vec![why.clone()];
        }
        if !r.gaps.is_empty() {
            v.push(format!("{} not answered. First: {}", r.gaps.len(), r.gaps[0].label));
        }
        let left = r.conflicts.iter().filter(|c| c.open()).count();
        if left > 0 {
            v.push(format!("{left} of the answers {} against the figures or the dates", if left == 1 { "speaks" } else { "speak" }));
        }
        if self.year.locked.is_none() {
            v.push("The year is signed and locked first".into());
        }
        v
    }
}

fn today() -> dates::Day {
    use chrono::Datelike;
    let t = chrono::Local::now();
    (t.year(), t.month(), t.day())
}

/// The dates under the law for one year.
pub fn due(c: &Connection, y: &Year) -> Res<Vec<dates::Due>> {
    Ok(dates::with_own(&work(c, y.id)?.given(), today(), &crate::duedates::of(c, y.client.id)?))
}

/// The answers that a person may take, with where each comes from.
pub fn offered(c: &Connection, id: i64) -> Res<Vec<Value>> {
    let w = work(c, id)?;
    let mut keys: Vec<String> = decide::profile(&w.year.client.entity).iter().map(|k| k.to_string()).collect();
    for (kind, _) in KINDS {
        keys.extend(w.report(kind)?.asked.into_iter().map(|a| a.0));
    }
    keys.sort();
    keys.dedup();
    keys.retain(|k| !w.answers.contains_key(k));
    offers(c, &w, &keys)
}

/// What the screens show.
pub fn view(c: &Connection, id: i64) -> Res<Value> {
    let w = work(c, id)?;
    let g = w.given();
    let list = KINDS
        .iter()
        .map(|(kind, _)| {
            let r = w.report(kind)?;
            let open = w.open(&r);
            let signed = w.signed.get(*kind);
            let mut v = json!(r);
            v["open"] = json!(open);
            v["signed"] = json!(signed.map(|s| json!({"by": s.0, "at": s.1})));
            if let Some(d) = signed.and_then(|s| serde_json::from_str::<Doc>(&s.2).ok()) {
                v["doc"] = json!(with_udin(d, &w.books.signer.udin));
            }
            Ok(v)
        })
        .collect::<Res<Vec<Value>>>()?;
    let mut keys: Vec<&str> = decide::profile(g.entity).to_vec();
    for r in &list {
        keys.extend(r["asked"].as_array().into_iter().flatten().filter_map(|a| a[0].as_str()));
    }
    let mut seen = std::collections::HashSet::new();
    let questions: Vec<Value> = keys
        .into_iter()
        .filter(|k| seen.insert(*k))
        .filter_map(question)
        .map(|q| {
            let mut v = json!(q);
            if let Some(a) = w.answers.get(&q.key) {
                v["answer"] = json!({"value": a.value, "by": a.by, "at": a.at, "source": a.source});
            }
            v
        })
        .collect();
    let mut asked: Vec<String> = questions.iter().filter(|q| q["answer"].is_null()).filter_map(|q| q["key"].as_str().map(Into::into)).collect();
    asked.sort();
    let own = crate::duedates::of(c, w.year.client.id)?;
    Ok(json!({
        "reports": list, "profile": decide::profile(g.entity), "decisions": decide::decide(&g), "questions": questions, "offers": offers(c, &w, &asked)?,
        "opinion": w.opinion, "stale": w.stale, "proposal": opinion::propose(&g), "formats": formats::view(c, &w)?, "templates": formats::suggested(c, &w)?, "looks": w.looks, "sections": reports::standard(&g, "board").map(|d| look::titles(&d)).unwrap_or_default(), "fonts": look::FONTS,
        "dates": dates::with_own(&g, today(), &own), "own_dates": own, "date_pages": finstruct_connect::pages::pages(), "dates_not_listed": dates::not_listed(&g),
    }))
}

/// The kind of format the template agent suggests for each report this client needs.
pub fn kinds(c: &Connection, id: i64) -> Res<Vec<String>> {
    let w = work(c, id)?;
    let g = w.given();
    Ok(KINDS
        .iter()
        .filter(|k| reports::standard(&g, k.0).is_some_and(|d| !d.blocks.is_empty()))
        .filter_map(|k| reports::templates::suggest(&g, k.0).template)
        .map(|t| t.title)
        .collect())
}

/// Whether last year's answer is offered without a lesson.
pub(crate) fn offered_anyway(key: &str) -> bool {
    FIRM.contains(&key) || LASTING.contains(&key)
}

/// Answers from the statements, the client file and earlier years that a person may take. None is taken by itself.
fn offers(c: &Connection, w: &Work, open: &[String]) -> Res<Vec<Value>> {
    let mut out: Vec<Value> =
        decide::suggestions(&w.given()).into_iter().filter(|s| open.iter().any(|k| k == s.key)).map(|s| json!({"key": s.key, "value": s.value, "from": s.why})).collect();
    if open.iter().any(|k| k == "cin") && !w.year.client.cin.is_empty() {
        out.push(json!({"key": "cin", "value": w.year.client.cin, "from": "The client file"}));
    }
    let learnt = crate::learn::report_keys(c, w.year.client.id)?;
    for k in open.iter().filter(|k| !out.iter().any(|o| o["key"] == k.as_str())).cloned().collect::<Vec<_>>() {
        let firm = FIRM.contains(&k.as_str());
        if !firm && !LASTING.contains(&k.as_str()) && !learnt.contains(&k) {
            continue;
        }
        let found: Option<(String, i32, String)> = c
            .query_row(
                "SELECT a.value,y.year_end,n.name FROM answers a JOIN years y ON y.id=a.year JOIN clients n ON n.id=y.client \
                 WHERE a.key=?1 AND a.year<>?2 AND (?3 OR y.client=?4) ORDER BY y.client=?4 DESC, ABS(y.year_end-?5), a.rowid DESC LIMIT 1",
                params![k, w.year.id, firm, w.year.client.id, w.year.year_end],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(dberr)?;
        if let Some((v, end, name)) = found {
            out.push(json!({"key": k, "value": serde_json::from_str::<Value>(&v).unwrap_or(Value::Null), "from": format!("{}FY {}-{:02}", if firm { format!("{name}, ") } else { String::new() }, end - 1, end % 100)}));
        }
    }
    Ok(out)
}

pub(crate) fn put(c: &Connection, id: i64, key: &str, value: Option<&Value>, u: &User, source: &str) -> Res<()> {
    match value {
        None => c.execute("DELETE FROM answers WHERE year=?1 AND key=?2", params![id, key]),
        Some(v) => c.execute(
            "INSERT INTO answers(year,key,value,by_whom,at,source) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(year,key) DO UPDATE SET value=?3,by_whom=?4,at=?5,source=?6",
            params![id, key, v.to_string(), u.name, now(), source],
        ),
    }
    .map(|_| ())
    .map_err(dberr)
}

fn short(t: &str) -> String {
    let one = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 160 {
        one.chars().take(160).collect::<String>() + "…"
    } else {
        one
    }
}

/// An answer in words, for the audit trail.
fn said(q: &reports::Question, v: &Value) -> String {
    let choice = |k: &str| q.choices.iter().find(|c| c.0 == k).map_or(k.to_string(), |c| c.1.clone());
    match q.kind {
        Kind::Yes => if v == &json!(true) { "Yes" } else { "No" }.into(),
        Kind::Amount => format!("₹ {}", finstruct_engine::money::show(v.as_i64().unwrap_or(0))),
        Kind::Choice => choice(v.as_str().unwrap_or("")),
        Kind::Status => short(&format!("{} {}", choice(v["status"].as_str().unwrap_or("")), v["words"].as_str().unwrap_or(""))),
        _ => v.as_str().map_or_else(|| v.to_string(), short),
    }
}

pub fn act(c: &Connection, u: &User, id: i64, action: &str, b: &Value) -> Res<Value> {
    let w = work(c, id)?;
    let log = |what: &str, detail: String| audit(c, &u.name, Some(id), what, &detail).map_err(dberr);
    let words = |k: &str, max: usize| -> Res<String> {
        let t = b[k].as_str().unwrap_or("").replace("\r\n", "\n").trim().to_string();
        if t.chars().count() > max {
            return Err("That is too long".into());
        }
        Ok(t)
    };
    // A signed report says what was signed. An answer it rests on changes only after the reviewer takes the signature back.
    let not_signed = |uses: &dyn Fn(&Report) -> bool| -> Res<()> {
        for (kind, title) in KINDS.iter().filter(|k| w.signed.contains_key(k.0)) {
            if uses(&w.report(kind)?) {
                return Err(format!("The {title} is signed. The reviewer can take the signature back with a reason"));
            }
        }
        Ok(())
    };
    match action {
        "answers" => {
            let given = b["answers"].as_object().filter(|m| !m.is_empty()).ok_or("Nothing was changed")?;
            let source = words("source", 300)?;
            let mut done = Vec::new();
            for (key, v) in given {
                let q = question(key).ok_or("There is no such question")?;
                let fixed = decide::profile(&w.year.client.entity).contains(&key.as_str());
                not_signed(&|r| fixed || r.asked.iter().any(|a| a.0 == *key))?;
                let v = if v.is_null() { None } else { Some(clean(q, v).map_err(|e| format!("{}: {e}", q.label))?) };
                put(c, id, key, v.as_ref(), u, &source)?;
                done.push(format!("{}: {}", short(&q.label), v.map_or("taken out".into(), |v| said(q, &v))));
            }
            let from = if source.is_empty() { String::new() } else { format!(". From: {source}") };
            log("Report answers", format!("{}{from}", done.join("; ")))?;
            Ok(json!({"saved": done.len()}))
        }
        "conflict_why" => {
            let key = b["conflict"].as_str().unwrap_or("");
            let mut found = None;
            for (kind, _) in KINDS {
                found = found.or(w.report(kind)?.conflicts.into_iter().find(|x| x.id == key));
            }
            let x = found.ok_or("This is no longer open")?;
            not_signed(&|r| r.conflicts.iter().any(|y| y.id == x.id))?;
            let why = words("reason", 1000)?;
            // Two signed papers that contradict each other are put right, or the reader is told why both stand.
            if !why.is_empty() && x.rule == "fix" {
                return Err("No reason closes this one. Correct the answer".into());
            }
            if !why.is_empty() && x.rule == "print" && why.chars().count() < 40 {
                return Err("This explanation is printed in the report. Write it as a full sentence".into());
            }
            put(c, id, &format!("why.{key}"), (!why.is_empty()).then(|| json!(why)).as_ref(), u, "")?;
            log(if why.is_empty() { "Report answer: reason taken out" } else { "Report answer kept" }, format!("{}. {why}", x.text))?;
            Ok(json!({}))
        }
        "udin" => {
            let given = words("udin", 40)?;
            let old = &w.books.signer.udin;
            if given.is_empty() {
                put(c, id, "udin", None, u, "")?;
                log("UDIN taken out", old.clone())?;
                return Ok(json!({"udin": ""}));
            }
            let udin = reports::udin(&given, &w.books.signer.member_no, if w.year.client.sample { 0 } else { w.year.year_end })?;
            // One number belongs to one document, so it cannot stand on another client or year.
            let other: Option<(String, i32)> = c
                .query_row(
                    "SELECT n.name,y.year_end FROM answers a JOIN years y ON y.id=a.year JOIN clients n ON n.id=y.client WHERE a.key='udin' AND a.value=?1 AND a.year<>?2",
                    params![json!(udin).to_string(), id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(dberr)?;
            if let Some((name, end)) = other {
                return Err(format!("This UDIN is already used for {name}, FY {}-{:02}", end - 1, end % 100));
            }
            put(c, id, "udin", Some(&json!(udin)), u, "")?;
            log("UDIN entered", if old.is_empty() || *old == udin { udin.clone() } else { format!("{udin}, in place of {old}") })?;
            Ok(json!({"udin": udin}))
        }
        "own_words" => {
            let (kind, title) = KINDS.iter().find(|k| b["kind"] == k.0).ok_or("There is no such report")?;
            not_signed(&|r| r.kind == *kind)?;
            let standard = b["standard"].as_str().unwrap_or("");
            let known = w.report(kind)?.doc;
            let there = known.own.iter().chain(&known.formed).any(|o| o.standard == standard)
                || known.blocks.iter().any(|x| matches!(x, reports::doc::Block::Para { text, .. } | reports::doc::Block::Item { text, .. } if text == standard));
            if !there || standard.is_empty() {
                return Err("This paragraph has changed since. Open it again".into());
            }
            if standard.contains(reports::GAP) {
                return Err("Answer the question first, then change the words".into());
            }
            let text = words("words", 20_000)?;
            // Where a format is used, the program's words are a choice too. Emptied, the words of the format come back.
            let chosen = w.formats.contains_key(*kind) && known.own.iter().chain(&known.formed).any(|o| o.standard == standard);
            put(c, id, &reports::doc::own_key(kind, standard), (!text.is_empty() && (text != standard || chosen)).then(|| json!(text)).as_ref(), u, "")?;
            log(
                if text.is_empty() || text == standard { "Standard words put back" } else { "Own words in a report" },
                format!("{title}: {}", short(if text.is_empty() { standard } else { &text })),
            )?;
            Ok(json!({}))
        }
        _ if action.starts_with("format_") || action.starts_with("template_") || action == "report_look" => {
            if matches!(action, "format_use" | "format_extra" | "report_look") {
                not_signed(&|r| b["kind"] == r.kind)?;
            }
            let (what, detail, out) = formats::act(c, u, &w, action, b)?;
            log(&what, detail)?;
            Ok(out)
        }
        "opinion" => {
            not_signed(&|r| r.kind != "notice")?;
            let mut d: opinion::Decision = serde_json::from_value(b["decision"].clone()).map_err(|_| "The opinion could not be read")?;
            for t in [&mut d.basis, &mut d.emphasis, &mut d.going_concern, &mut d.other, &mut d.board] {
                *t = t.replace("\r\n", "\n").trim().into();
            }
            d.check()?;
            (d.by, d.at, d.print) = (u.name.clone(), now(), fingerprint(&w.books));
            put(c, id, OPINION, Some(&json!(d)), u, "")?;
            log("Audit opinion confirmed", format!("{}. {}", d.opinion, short(&d.basis)))?;
            Ok(json!({}))
        }
        "report_sign" => {
            let kind = b["kind"].as_str().unwrap_or("");
            let r = w.report(kind)?;
            if w.signed.contains_key(kind) {
                return Err("It is signed already".into());
            }
            let open = w.open(&r);
            if !open.is_empty() {
                return Err(open.join(". "));
            }
            // The trail has no key of its own. Its last fingerprint, kept with the signature on G2 and in the file of the
            // trail that the reviewer stores, shows later whether it was written anew. It is no part of the report.
            let (line, print) = crate::db::last_line(c).map_err(dberr)?;
            let doc = json!(r.doc).to_string();
            c.execute("INSERT INTO signed(year,kind,by_whom,at,doc) VALUES(?1,?2,?3,?4,?5)", params![id, kind, u.name, now(), doc]).map_err(dberr)?;
            log("Report signed", format!("{}. Audit trail when signed: line {line}, fingerprint {print}", r.title))?;
            Ok(json!({}))
        }
        "report_unsign" => {
            let (kind, title) = KINDS.iter().find(|k| b["kind"] == k.0).ok_or("There is no such report")?;
            let why = words("reason", 500)?;
            if why.is_empty() {
                return Err("A reason is needed".into());
            }
            if c.execute("DELETE FROM signed WHERE year=?1 AND kind=?2", params![id, kind]).map_err(dberr)? == 0 {
                return Err("It is not signed".into());
            }
            log("Report signature taken back", format!("{title}. {why}"))?;
            Ok(json!({}))
        }
        _ => Err("There is no such action".into()),
    }
}

/// A report as it is given out: the signed one, or the draft. Title, signed or not, and the text.
pub fn doc(c: &Connection, id: i64, kind: &str) -> Res<(&'static str, bool, Doc)> {
    let w = work(c, id)?;
    let r = w.report(kind)?;
    match (w.signed.get(kind), r.not_needed) {
        (Some(s), _) => Ok((r.title, true, with_udin(serde_json::from_str(&s.2).map_err(|_| "The signed report could not be read")?, &w.books.signer.udin))),
        (None, Some(why)) => Err(why),
        (None, None) => Ok((r.title, false, r.doc)),
    }
}

/// A UDIN is often made after the report is signed. It stands on the signed report as soon as it is entered.
fn with_udin(mut d: Doc, udin: &str) -> Doc {
    for b in &mut d.blocks {
        if let reports::doc::Block::Sign { left, right } = b {
            for line in left.iter_mut().chain(right).filter(|l| l.starts_with(reports::UDIN)) {
                *line = format!("{} {udin}", reports::UDIN).trim_end().into();
            }
        }
    }
    d
}

/// Unlocking the year opens the figures, so no report stays signed on them.
pub fn withdraw(c: &Connection, id: i64) -> Res<usize> {
    c.execute("DELETE FROM signed WHERE year=?1", [id]).map_err(dberr)
}
