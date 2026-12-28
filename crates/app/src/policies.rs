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
    /// The same under Ind AS, where that text speaks of less.
    #[serde(default)]
    when_ind: Vec<String>,
    /// The title under the Accounting Standards, where it is another one.
    #[serde(default)]
    title_other: String,
    /// Words of the ledgers it speaks about, for what no head tells.
    #[serde(default)]
    names: Vec<String>,
    /// Only for a client whose result is a "surplus" or a "profit". Empty for both.
    #[serde(default)]
    only: String,
    /// "debt", "benefits", "no benefits", "proprietor", "no tax" or "no tax at all": what the books must hold, or must not provide for, besides.
    #[serde(default)]
    needs: String,
    /// Under Ind AS, and under the Accounting Standards.
    ind: String,
    other: String,
    /// Under the Accounting Standards while the books hold no deferred tax.
    #[serde(default)]
    other_none: String,
    /// Under the Accounting Standards for one that sells services only.
    #[serde(default)]
    other_services: String,
    source_ind: String,
    source_other: String,
    /// "only" for consolidated statements, "never" for one that they do without. Empty for both.
    #[serde(default)]
    group: String,
    /// What consolidated statements say in its place.
    #[serde(default)]
    ind_group: String,
}

impl Policy {
    fn title(&self, ind: bool) -> &str {
        if ind || self.title_other.is_empty() {
            &self.title
        } else {
            &self.title_other
        }
    }
    /// The wording for this client. One that is not for profit has no statement of profit and loss.
    fn offered(&self, books: &Books) -> String {
        let text = match (books.format == Format::Div2, books.group.is_some() && !self.ind_group.is_empty()) {
            (true, true) => &self.ind_group,
            (true, false) => &self.ind,
            _ if !self.other_services.is_empty() && !sells_goods(books) => &self.other_services,
            _ if !self.other_none.is_empty() && !books.has_deferred_tax() => &self.other_none,
            _ => &self.other,
        };
        if books.surplus() {
            text.replace("to profit and loss", "to the income and expenditure account").replace("share is the profit for", "share is the surplus for")
        } else {
            text.clone()
        }
    }
    /// A policy of a group is offered only for the kind of entity it speaks about.
    fn speaks_of(&self, g: &finstruct_engine::group::Printed) -> bool {
        use finstruct_engine::group::Relation;
        match self.id.as_str() {
            "group-equity" => g.parts.iter().any(|p| p.by_equity()),
            "group-goodwill" => g.parts.iter().any(|p| p.relation == Relation::Subsidiary),
            "group-abroad" => g.parts.iter().any(|p| p.relation != Relation::Parent && !p.indian()),
            _ => true,
        }
    }
    /// The books hold something it speaks about.
    fn live(&self, books: &Books, heads: &[String], ledgers: &[String]) -> bool {
        // "income:fees" speaks of a head of income only: bank charges are no fees.
        let has = |h: &String, w: &String| w.strip_prefix("income:").map_or_else(|| h.contains(w.as_str()), |w| h.starts_with(" income") && h.contains(w));
        let held = |words: &[String], all: &[String]| words.iter().any(|w| all.iter().any(|h| has(h, w)));
        let when = if books.format == Format::Div2 && !self.when_ind.is_empty() { &self.when_ind } else { &self.when };
        (when.is_empty() && self.names.is_empty() || held(when, heads) || held(&self.names, ledgers))
            && (self.id != "eps" || books.format.is_company())
            && match self.group.as_str() {
                "only" => books.group.as_ref().is_some_and(|g| self.speaks_of(g)),
                "never" => books.group.is_none(),
                _ => true,
            }
            && (self.only.is_empty() || (self.only == "surplus") == books.surplus())
            && match self.needs.as_str() {
                "debt" => books.has_debt(),
                "benefits" => books.provides_benefits(),
                "no benefits" => !books.provides_benefits(),
                "no tax" => !heads.iter().any(|h| h.contains("current tax") || h.contains("income tax")),
                "proprietor" => books.format == Format::Prop,
                "no tax at all" => books.taxed() && !books.has_deferred_tax() && !heads.iter().any(|h| h.contains("current tax") || h.contains("income tax")),
                _ => true,
            }
    }
}

/// The books hold goods: an inventory, or a purchase or sale of goods.
fn sells_goods(books: &Books) -> bool {
    let master = Master::of(books.format);
    let goods = ["inventor", "stock", "sale of products", "sale of goods", "purchase", "materials consumed"];
    let told = |t: &str| goods.iter().any(|w| t.to_lowercase().contains(w));
    books.by_code().into_iter().filter(|(_, v)| *v != [0, 0]).any(|(c, _)| master.get(c).is_some_and(|l| [&l.group, &l.heading, &l.sub_heading].iter().any(|t| told(t))))
}

fn list() -> &'static [Policy] {
    static LIST: OnceLock<Vec<Policy>> = OnceLock::new();
    LIST.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/POLICIES.json")).expect("POLICIES.json is part of the program"))
}

/// Every wording that comes with the program, with its title and source: for Ind AS, or for the Accounting Standards.
pub fn texts(ind: bool) -> Vec<(String, String, String)> {
    let one = |p: &Policy| if ind { (p.title(ind).into(), p.ind.clone(), p.source_ind.clone()) } else { (p.title(ind).into(), p.other.clone(), p.source_other.clone()) };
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
        .map(|m| format!(" {} {} {}", m.group, m.heading, m.sub_heading).to_lowercase())
        .collect();
    let ledgers: Vec<String> = books.ledgers.iter().filter(|l| l.cy != 0 || l.py != 0).map(|l| format!(" {}", l.name.to_lowercase())).collect();
    type Kept = (String, String, String, String, String, Option<String>, Option<String>);
    let mut kept: Vec<Kept> = c
        .prepare("SELECT subject,title,text,status,maker,checker,reason FROM policies WHERE year=?1 ORDER BY rowid")
        .and_then(|mut q| q.query_map([y.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect())
        .map_err(dberr)?;
    let ind = y.kind() == Format::Div2;
    let mut learnt = crate::learn::wordings(c, y.client.id)?;
    let mut out = Vec::new();
    for p in list() {
        let (offered, source) = (p.offered(books), if ind { &p.source_ind } else { &p.source_other });
        let live = !offered.is_empty() && p.live(books, &heads, &ledgers);
        let own = kept.iter().position(|k| k.0 == p.id).map(|i| kept.remove(i));
        if !live && own.is_none() {
            continue;
        }
        let mut source = source.clone();
        // The wording that the reviewer accepted for this client before comes in place of the program's.
        let own = own.or_else(|| {
            let (title, text) = learnt.remove(&p.id)?;
            source = format!("{source}. In the wording this client had before");
            Some((p.id.clone(), title, text, "new".into(), String::new(), None, None))
        });
        let (title, text, status, maker, checker, reason) =
            own.map_or_else(|| (p.title(ind).into(), offered.clone(), "new".into(), String::new(), None, None), |k| (k.1, k.2, k.3, k.4, k.5, k.6));
        out.push(Row { subject: p.id.clone(), title, offered: offered.clone(), source, text, status, maker, checker, reason, live });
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
