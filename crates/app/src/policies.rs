//! Accounting policies by subject. A subject is offered only while the books hold something it speaks about. The
//! preparer words it, the reviewer accepts it, and the accepted ones together are the policy note.
use crate::db::now;
use crate::model::{dberr, Res, Year};
use finstruct_engine::{Books, Format, Master};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

pub const NOTE: &str = "note.policies";

#[derive(Deserialize)]
struct Policy {
    id: String,
    title: String,
    /// Words of the heads it speaks about. Empty for one that every entity gives.
    when: Vec<String>,
    /// Under Ind AS, and under the Accounting Standards.
    ind: String,
    other: String,
    source_ind: String,
    source_other: String,
}

fn list() -> &'static [Policy] {
    static LIST: OnceLock<Vec<Policy>> = OnceLock::new();
    LIST.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/POLICIES.json")).expect("POLICIES.json is part of the program"))
}

/// Every wording that comes with the program, with its title and source: for Ind AS, or for the Accounting Standards.
pub fn texts(ind: bool) -> Vec<(String, String, String)> {
    let one = |p: &Policy| if ind { (p.title.clone(), p.ind.clone(), p.source_ind.clone()) } else { (p.title.clone(), p.other.clone(), p.source_other.clone()) };
    list().iter().map(one).filter(|p| !p.1.is_empty()).collect()
}

#[derive(Serialize)]
pub struct Row {
    pub subject: String,
    pub title: String,
    /// The office's wording as it comes with the program.
    pub offered: String,
    pub source: String,
    pub text: String,
    /// new, draft, accepted or returned
    pub status: String,
    pub maker: String,
    pub checker: Option<String>,
    pub reason: Option<String>,
    /// The books hold something it speaks about.
    pub live: bool,
}

pub fn view(c: &Connection, y: &Year, books: &Books) -> Res<Vec<Row>> {
    let master = Master::of(y.kind());
    let heads: Vec<String> = books
        .by_code()
        .into_iter()
        .filter(|(_, v)| *v != [0, 0])
        .filter_map(|(code, _)| master.get(code))
        .map(|m| format!("{} {} {}", m.group, m.heading, m.sub_heading).to_lowercase())
        .collect();
    type Kept = (String, String, String, String, String, Option<String>, Option<String>);
    let mut kept: Vec<Kept> = c
        .prepare("SELECT subject,title,text,status,maker,checker,reason FROM policies WHERE year=?1 ORDER BY rowid")
        .and_then(|mut q| q.query_map([y.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect())
        .map_err(dberr)?;
    let ind = y.kind() == Format::Div2;
    let mut out = Vec::new();
    for p in list() {
        let (offered, source) = if ind { (&p.ind, &p.source_ind) } else { (&p.other, &p.source_other) };
        let live = !offered.is_empty() && (p.when.is_empty() || p.when.iter().any(|w| heads.iter().any(|h| h.contains(w.as_str())))) && (p.id != "eps" || y.kind().is_company());
        let own = kept.iter().position(|k| k.0 == p.id).map(|i| kept.remove(i));
        if !live && own.is_none() {
            continue;
        }
        let (title, text, status, maker, checker, reason) =
            own.map_or_else(|| (p.title.clone(), offered.clone(), "new".into(), String::new(), None, None), |k| (k.1, k.2, k.3, k.4, k.5, k.6));
        out.push(Row { subject: p.id.clone(), title, offered: offered.clone(), source: source.clone(), text, status, maker, checker, reason, live });
    }
    // What the office added in its own words.
    out.extend(kept.into_iter().map(|k| Row {
        subject: k.0,
        title: k.1,
        offered: String::new(),
        source: String::new(),
        text: k.2,
        status: k.3,
        maker: k.4,
        checker: k.5,
        reason: k.6,
        live: true,
    }));
    Ok(out)
}

/// Whether note 2 is made from policies in this year. Otherwise a person words it on N1.
pub fn any(c: &Connection, year: i64) -> Res<bool> {
    c.query_row("SELECT EXISTS(SELECT 1 FROM policies WHERE year=?1)", [year], |r| r.get(0)).map_err(dberr)
}

/// Policies that wait for the reviewer, and those that came back to the preparer.
pub fn waiting(c: &Connection, year: i64) -> Res<(usize, usize)> {
    c.query_row("SELECT COALESCE(SUM(status='draft'),0),COALESCE(SUM(status='returned'),0) FROM policies WHERE year=?1", [year], |r| Ok((r.get(0)?, r.get(1)?))).map_err(dberr)
}

fn write_note(c: &Connection, u: &str, y: &Year, books: &Books) -> Res<()> {
    let texts: Vec<String> = view(c, y, books)?.into_iter().filter(|r| r.status == "accepted").map(|r| format!("**{}**\n{}", r.title, r.text)).collect();
    if texts.is_empty() {
        c.execute("DELETE FROM facts WHERE year=?1 AND key=?2", params![y.id, NOTE]).map_err(dberr)?;
    } else {
        c.execute("INSERT OR REPLACE INTO facts(year,key,value,by_whom,at) VALUES(?1,?2,?3,?4,?5)", params![y.id, NOTE, texts.join("\n"), u, now()]).map_err(dberr)?;
    }
    Ok(())
}

/// What the reviewer worded needs no second look by the reviewer. The record shows who changed it and why.
pub fn by_reviewer(c: &Connection, u: &str, y: &Year) -> Res<()> {
    c.execute("UPDATE policies SET status='accepted',checker=?2 WHERE year=?1 AND status='draft' AND maker=?2", params![y.id, u]).map_err(dberr)?;
    write_note(c, u, y, &y.books())
}

/// The words in square brackets that a person still has to choose or write.
pub fn open_words(text: &str) -> Option<&str> {
    let from = text.find('[')?;
    text[from..].find(']').map(|to| &text[from..=from + to])
}
const CHOOSE: &str = "Put the client's own method in place of the words in square brackets";

pub fn act(c: &Connection, u: &str, action: &str, y: &Year, b: &Value) -> Res<(String, String)> {
    let word = |k: &str, what: &str, max: usize| -> Res<String> {
        let t = b[k].as_str().unwrap_or("").trim().to_string();
        if t.is_empty() || t.chars().count() > max {
            return Err(format!("{what} is needed, in at most {max} characters"));
        }
        Ok(t)
    };
    let books = y.books();
    let subject = b["subject"].as_str().unwrap_or("").to_string();
    match action {
        "policy_save" => {
            // Several at once: the wording that is offered, taken as it is.
            let many: Vec<String> = serde_json::from_value(b["subjects"].clone()).unwrap_or_default();
            if !many.is_empty() {
                let rows = view(c, y, &books)?;
                let mut n = 0;
                let (open, ready): (Vec<&Row>, Vec<&Row>) = rows.iter().filter(|r| r.status == "new" && many.contains(&r.subject)).partition(|r| open_words(&r.text).is_some());
                if ready.is_empty() {
                    return Err(format!("{CHOOSE}: {}", open.iter().map(|r| r.title.as_str()).collect::<Vec<_>>().join(", ")));
                }
                for r in ready {
                    c.execute(
                        "INSERT INTO policies(year,subject,title,text,status,maker,at) VALUES(?1,?2,?3,?4,'draft',?5,?6)",
                        params![y.id, r.subject, r.title, r.text, u, now()],
                    )
                    .map_err(dberr)?;
                    n += 1;
                }
                return Ok(("Accounting policies sent to the reviewer".into(), format!("{n} in the office's wording")));
            }
            let (title, text) = (word("title", "A title", 120)?, word("text", "The policy", 4000)?);
            if let Some(w) = open_words(&text) {
                return Err(format!("{CHOOSE}: {w}"));
            }
            let subject = if subject.is_empty() {
                let n: i64 = c.query_row("SELECT COUNT(*)+1 FROM policies WHERE year=?1", [y.id], |r| r.get(0)).map_err(dberr)?;
                format!("own{n}_{}", chrono::Local::now().format("%H%M%S"))
            } else {
                subject
            };
            c.execute(
                "INSERT INTO policies(year,subject,title,text,status,maker,at) VALUES(?1,?2,?3,?4,'draft',?5,?6) \
                 ON CONFLICT(year,subject) DO UPDATE SET title=?3,text=?4,status='draft',maker=?5,checker=NULL,reason=NULL,at=?6",
                params![y.id, subject, title, text, u, now()],
            )
            .map_err(dberr)?;
            write_note(c, u, y, &books)?;
            Ok(("Accounting policy worded".into(), title))
        }
        "policy_drop" => {
            let title: String = c
                .query_row("SELECT title FROM policies WHERE year=?1 AND subject=?2", params![y.id, subject], |r| r.get(0))
                .optional()
                .map_err(dberr)?
                .ok_or("That policy is not in this year")?;
            c.execute("DELETE FROM policies WHERE year=?1 AND subject=?2", params![y.id, subject]).map_err(dberr)?;
            write_note(c, u, y, &books)?;
            Ok(("Accounting policy taken out".into(), title))
        }
        _ => {
            let yes = b["accept"].as_bool().ok_or("Accept it or send it back")?;
            let reason = if yes { None } else { Some(word("reason", "A reason", 500)?) };
            let subjects: Vec<String> = if subject.is_empty() { serde_json::from_value(b["subjects"].clone()).unwrap_or_default() } else { vec![subject] };
            let mut titles = Vec::new();
            for s in &subjects {
                let (title, maker): (String, String) = c
                    .query_row("SELECT title,maker FROM policies WHERE year=?1 AND subject=?2 AND status='draft'", params![y.id, s], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()
                    .map_err(dberr)?
                    .ok_or("That policy is not waiting for the reviewer")?;
                if maker == u {
                    return Err("The person who worded a policy cannot accept it".into());
                }
                c.execute(
                    "UPDATE policies SET status=?3,checker=?4,reason=?5 WHERE year=?1 AND subject=?2",
                    params![y.id, s, if yes { "accepted" } else { "returned" }, u, reason],
                )
                .map_err(dberr)?;
                titles.push(title);
            }
            if titles.is_empty() {
                return Err("Choose a policy".into());
            }
            write_note(c, u, y, &books)?;
            Ok((
                if yes { "Accounting policy accepted" } else { "Accounting policy returned" }.into(),
                format!("{}{}", titles.join(", "), reason.map(|r| format!(": {r}")).unwrap_or_default()),
            ))
        }
    }
}
