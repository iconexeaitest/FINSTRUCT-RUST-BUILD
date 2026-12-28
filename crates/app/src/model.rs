//! One client year, read from the database, and what the screens see of it.
use crate::db;
use crate::settings::{self, Settings};
use crate::work::{self, Done};
use crate::{assist, branches, files, intake, policies, prepare, ratios};
use finstruct_agents::{self as agents, Proposal, AGREED};
use finstruct_connect::report::Row;
use finstruct_engine::books::{ENTITY, LAYOUT, LAYOUT_NOW};
use finstruct_engine::{
    books::{entry_only, Look, Moves, Signer},
    build, cashflow, checks, facts,
    money::show,
    tb::Hint,
    wtb, Books, Category, Entry, EntryLine, Format, Ledger, Master, Pack, Paise, Reclass, Unit,
};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub type Res<T> = Result<T, String>;
pub fn dberr(e: rusqlite::Error) -> String {
    format!("The database refused this: {e}")
}

#[derive(Clone, Serialize)]
pub struct Client {
    pub id: i64,
    pub name: String,
    pub cin: String,
    pub entity: String,
    pub division: String,
    pub lending: bool,
    pub sample: bool,
    /// The outside AI adviser may be used for this client.
    pub ai: bool,
    /// What a blank placeholder does to signing for this client: stop, warn, or empty to follow the office.
    pub blanks: String,
    /// Where this client's files go. Empty for the usual folder beside the data.
    pub folder: String,
    /// yes, no, or empty while nobody has answered: does the client want the ratios printed?
    pub print_ratios: String,
    /// The parent, when this client is a group.
    pub group_of: Option<i64>,
    /// The name the statements carry: that of the parent for a group.
    pub prints: String,
    /// The currency of a foreign entity that only gives a reporting pack.
    pub pack: String,
    pub changed: String,
    pub category: &'static str,
}

/// Dashboard category. A section 8 company is a company, so its division decides.
pub fn category(entity: &str, division: &str) -> &'static str {
    match entity {
        "COMPANY" | "SECTION8" => {
            if division == "II" {
                "INDAS"
            } else {
                "AS"
            }
        }
        "LLP" => "LLP",
        "PARTNERSHIP" => "FIRM",
        "TRUST" | "NPO" => "TRUST",
        "AOP_BOI" => "AOP",
        _ => "IND",
    }
}
pub const ENTITIES: [&str; 8] = ["COMPANY", "SECTION8", "LLP", "PARTNERSHIP", "TRUST", "NPO", "AOP_BOI", "PROPRIETORSHIP"];

pub fn clients(c: &Connection) -> Res<Vec<Client>> {
    let mut q = c.prepare("SELECT id,name,cin,entity,division,lending,sample,changed,ai,blanks,folder,print_ratios,group_of,pack,COALESCE((SELECT p.name FROM clients p WHERE p.id=clients.group_of),name) FROM clients ORDER BY name COLLATE NOCASE").map_err(dberr)?;
    let rows = q.query_map([], |r| {
        let (entity, division): (String, String) = (r.get(3)?, r.get(4)?);
        Ok(Client {
            id: r.get(0)?,
            name: r.get(1)?,
            cin: r.get(2)?,
            category: category(&entity, &division),
            entity,
            division,
            lending: r.get(5)?,
            sample: r.get(6)?,
            changed: r.get(7)?,
            ai: r.get(8)?,
            blanks: r.get(9)?,
            folder: r.get(10)?,
            print_ratios: r.get(11)?,
            group_of: r.get(12)?,
            pack: r.get(13)?,
            prints: r.get(14)?,
        })
    });
    rows.and_then(Iterator::collect).map_err(dberr)
}

pub struct LedgerRow {
    pub id: i64,
    pub name: String,
    pub group: Option<String>,
    pub file_code: Option<String>,
    pub cy: Paise,
    pub py: Paise,
    pub code: Option<String>,
    pub category: Option<String>,
    pub flow: Option<String>,
    pub by: Option<String>,
    pub proposal: Option<Proposal>,
    /// Opening balance, movements and the adjustments that the file carries.
    pub moves: Moves,
    pub hint: Hint,
    /// The cash flow class in the client's file.
    pub file_flow: Option<String>,
}

impl LedgerRow {
    pub fn item(&self) -> agents::Item {
        agents::Item { id: self.id, name: self.name.clone(), group: self.group.clone(), file_code: self.file_code.clone(), cy: self.cy, py: self.py, hint: self.hint.clone() }
    }
}

#[derive(Serialize)]
pub struct EntryRow {
    pub id: i64,
    pub no: i64,
    pub narration: String,
    pub lines: Vec<EntryLine>,
    pub status: String,
    pub maker: String,
    pub checker: Option<String>,
    pub reason: Option<String>,
    /// books: for the client to pass; present: presentation only; py: last year's figures; reverse: turns round last year's.
    pub kind: String,
    /// The working it came from.
    pub working: Option<i64>,
    pub reverses: Option<i64>,
    pub reverse_next: bool,
    /// A new trial balance came after this entry was posted, and nobody has said yet whether it carries the entry.
    pub asked: Option<String>,
    /// The step of a consolidation it stands for.
    pub step: Option<String>,
}

#[derive(Serialize)]
pub struct ReclassRow {
    pub id: i64,
    #[serde(flatten)]
    pub item: Reclass,
}

pub struct Year {
    pub id: i64,
    pub client: Client,
    pub year_end: i32,
    pub format: String,
    pub unit: Unit,
    pub source: String,
    pub tb_notes: Value,
    pub tb_problem: Option<String>,
    pub submitted: Option<(String, String)>,
    pub locked: Option<(String, String)>,
    pub fingerprint: Option<String>,
    pub changed: String,
    pub ledgers: Vec<LedgerRow>,
    pub entries: Vec<EntryRow>,
    pub reclass: Vec<ReclassRow>,
    /// Rolled over, and the trial balance of the year has not come in yet.
    pub awaiting: bool,
    /// How branches are brought together: combine, separate or both. Empty without branches.
    pub branch: String,
    pub facts: BTreeMap<String, String>,
    pub reports: Vec<(String, String, String, Vec<Row>)>,
    /// The office's settings, or the ones the year was signed with.
    pub settings: Settings,
    /// Signed before version 4.1, so it is shown and printed as it was signed.
    pub old_layout: bool,
    pub signer: Signer,
    /// Who entered the UDIN, and when.
    pub udin_by: Option<(String, String)>,
    /// The entities of a group and what their consolidation gives.
    pub group: Option<crate::group::Stand>,
}

/// Who signs as auditor: the answers of this client's year first, then the office's settings.
fn signer(c: &Connection, id: i64, look: &Look) -> Res<(Signer, Option<(String, String)>)> {
    let rows: Vec<(String, String, String, String)> = c
        .prepare("SELECT key,value,by_whom,at FROM answers WHERE year=?1")
        .and_then(|mut q| q.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect())
        .map_err(dberr)?;
    // A year signed before the office filled in its details still gets them: they are no figure.
    let office = settings::get(c).look;
    let from = |key: &str, kept: &str, now: &str| -> String {
        let said = rows.iter().find(|r| r.0 == key).and_then(|r| serde_json::from_str::<Value>(&r.1).ok()?.as_str().map(String::from));
        said.unwrap_or_else(|| if kept.is_empty() { now } else { kept }.into())
    };
    let role = |v: &str| match v {
        "" => String::new(),
        "proprietor" => "Proprietor".into(),
        "individual" => "Individual".into(),
        _ => "Partner".into(),
    };
    let date = finstruct_reports::date(&from("report_date", "", "")).map(|(y, m, d)| format!("{d:02}-{m:02}-{y}")).unwrap_or_default();
    let s = Signer {
        role: from("partner_role", &role(&look.signs_as), &role(&office.signs_as)),
        firm: from("firm_name", &look.firm, &office.firm),
        firm_no: from("firm_frn", &look.firm_no, &office.firm_no),
        name: from("partner_name", &look.signer, &office.signer),
        member_no: from("membership_no", &look.member_no, &office.member_no),
        udin: from("udin", "", ""),
        place: from("place", &look.place, &office.place),
        date,
    };
    Ok((s, rows.into_iter().find(|r| r.0 == "udin").map(|r| (r.2, r.3))))
}

pub fn unit_name(u: Unit) -> String {
    serde_json::to_value(u).ok().and_then(|v| v.as_str().map(Into::into)).unwrap_or_default()
}
pub fn unit(name: &str) -> Res<Unit> {
    serde_json::from_value(json!(name)).map_err(|_| "Choose a unit of presentation".into())
}

/// The format of the statements by kind of entity. An Ind AS company may choose by year, see `formats`.
fn own_format(category: &str) -> Option<&'static str> {
    Some(match category {
        "AS" => "DIV1",
        "LLP" => "LLP",
        "FIRM" => "PART",
        "TRUST" => "NPO",
        "AOP" => "AOP",
        "IND" => "PROP",
        _ => return None,
    })
}

/// The formats an Ind AS company may choose for a year, the usual one first.
/// Ind AS 118 is in force from FY 2027-28. FY 2026-27 is signed under Division II and may be prepared in the new format as its comparatives.
pub fn formats(year_end: i32) -> &'static [&'static str] {
    match year_end {
        ..=2026 => &["DIV2"],
        2027 => &["DIV2", "IA118"],
        _ => &["IA118"],
    }
}
pub fn format(b: &Value, category: &str, year_end: i32) -> Res<&'static str> {
    if let Some(own) = own_format(category) {
        return Ok(own);
    }
    let open = formats(year_end);
    let Some(want) = b["format"].as_str() else { return Ok(open[0]) };
    open.iter().find(|f| **f == want).copied().ok_or_else(|| match want {
        "IA118" => "Ind AS 118 is for FY 2027-28 onwards. It can be prepared from FY 2026-27, as comparatives".into(),
        "DIV2" => "From FY 2027-28 an Ind AS company uses Ind AS 118. Division II is shown for comparison".into(),
        _ => "This version cannot prepare that format".into(),
    })
}

pub fn load(c: &Connection, id: i64) -> Res<Year> {
    type Head = (
        i64,
        i32,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        String,
        Option<String>,
        bool,
        String,
    );
    let h: Head = c
        .query_row(
            "SELECT client,year_end,unit,source,tb_notes,tb_problem,submitted_by,submitted_at,locked_by,locked_at,fingerprint,changed,format,kept,awaiting,branch FROM years WHERE id=?1",
            [id],
            |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?,
                ))
            },
        )
        .optional()
        .map_err(dberr)?
        .ok_or("This year does not exist")?;
    let client = clients(c)?.into_iter().find(|x| x.id == h.0).ok_or("This client does not exist")?;
    fn all<T>(c: &Connection, sql: &str, id: i64, f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> Res<Vec<T>> {
        c.prepare(sql).and_then(|mut q| q.query_map([id], f)?.collect()).map_err(dberr)
    }
    fn parsed<T: serde::de::DeserializeOwned>(r: &rusqlite::Row, i: usize) -> rusqlite::Result<T> {
        serde_json::from_str(&r.get::<_, String>(i)?).map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e)))
    }
    let ledgers = all(
        c,
        "SELECT id,name,grp,file_code,cy,py,code,category,by_whom,proposal,flow,open,dr,cr,adj_dr,adj_cr,hint,file_flow FROM ledgers WHERE year=?1 ORDER BY pos",
        id,
        |r| {
            Ok(LedgerRow {
                id: r.get(0)?,
                name: r.get(1)?,
                group: r.get(2)?,
                file_code: r.get(3)?,
                cy: r.get(4)?,
                py: r.get(5)?,
                code: r.get(6)?,
                category: r.get(7)?,
                flow: r.get(10)?,
                by: r.get(8)?,
                proposal: r.get::<_, Option<String>>(9)?.and_then(|p| serde_json::from_str(&p).ok()),
                moves: Moves { open: r.get(11)?, dr: r.get(12)?, cr: r.get(13)?, adj_dr: r.get(14)?, adj_cr: r.get(15)? },
                hint: parsed(r, 16)?,
                file_flow: r.get(17)?,
            })
        },
    )?;
    let entries =
        all(c, "SELECT id,no,narration,lines,status,maker,checker,reason,kind,working,reverses,reverse_next,asked,step FROM entries WHERE year=?1 ORDER BY no", id, |r| {
            Ok(EntryRow {
                id: r.get(0)?,
                no: r.get(1)?,
                narration: r.get(2)?,
                lines: parsed(r, 3)?,
                status: r.get(4)?,
                maker: r.get(5)?,
                checker: r.get(6)?,
                reason: r.get(7)?,
                kind: r.get(8)?,
                working: r.get(9)?,
                reverses: r.get(10)?,
                reverse_next: r.get(11)?,
                asked: r.get(12)?,
                step: r.get(13)?,
            })
        })?;
    let reclass = all(c, "SELECT id,description,from_line,to_line,amount,reason FROM reclass WHERE year=?1 ORDER BY id", id, |r| {
        Ok(ReclassRow { id: r.get(0)?, item: Reclass { description: r.get(1)?, from_line: r.get(2)?, to_line: r.get(3)?, amount: r.get(4)?, reason: r.get(5)? } })
    })?;
    let facts = all(c, "SELECT key,value FROM facts WHERE year=?1", id, |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let reports = all(c, "SELECT kind,source,at,rows FROM reports WHERE year=?1 ORDER BY kind", id, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, parsed(r, 3)?)))?;
    // A year signed before version 4.1 keeps the layout it was signed with, until it is unlocked.
    let old_layout = h.8.is_some() && !h.13.as_deref().and_then(|k| serde_json::from_str::<Value>(k).ok()).is_some_and(|k| k[LAYOUT] == LAYOUT_NOW);
    let settings: Settings = h.13.and_then(|k| serde_json::from_str(&k).ok()).unwrap_or_else(|| settings::get(c));
    let (signer, udin_by) = signer(c, id, &settings.look)?;
    let group = if client.group_of.is_some() { Some(crate::group::read(c, id, &h.12, h.1)?) } else { None };
    Ok(Year {
        id,
        group,
        client,
        year_end: h.1,
        format: h.12,
        unit: unit(&h.2)?,
        source: h.3,
        tb_notes: serde_json::from_str(&h.4).unwrap_or(Value::Null),
        tb_problem: h.5,
        submitted: h.6.zip(h.7),
        locked: h.8.zip(h.9),
        fingerprint: h.10,
        changed: h.11,
        ledgers,
        entries,
        reclass,
        awaiting: h.14,
        branch: h.15,
        facts,
        reports,
        settings,
        old_layout,
        signer,
        udin_by,
    })
}

/// What the verifier found when it recalculated the workbook, kept until the books change.
pub type Verified = Result<(usize, Vec<String>), String>;
#[derive(Default)]
pub struct Cache(HashMap<i64, (String, Verified)>);

impl Cache {
    fn verified(&mut self, y: &Year, books: &Books, pack: &Pack, done: &[Done]) -> Verified {
        let id = y.id;
        let pages: Vec<_> = done.iter().map(|d| (&d.working.title, &d.working.data, d.state(y).1)).collect();
        let print = format!("{} {}", fingerprint(books), json!(pages));
        match self.0.get(&id) {
            Some((p, v)) if *p == print => v.clone(),
            _ => {
                let envs: Vec<_> = done.iter().map(|d| work::env(books, y, &d.others)).collect();
                let v = finstruct_workbook::export_with(books, pack, true, &work::for_export(y, done, &envs)).map(|x| (x.compared, x.differences));
                self.0.insert(id, (print, v.clone()));
                v
            }
        }
    }
}

pub fn fingerprint(books: &Books) -> String {
    use sha2::{Digest, Sha256};
    db::hex(&Sha256::digest(serde_json::to_vec(books).unwrap_or_default()))
}

/// Something the preparer or the reviewer still has to do before the year can be signed.
struct Open {
    label: &'static str,
    /// Empty when nothing is left.
    left: String,
    good: String,
    with: &'static str,
    screen: &'static str,
}

pub struct Stage {
    pub key: &'static str,
    pub next: String,
    /// preparer, reviewer or nobody
    pub with: &'static str,
    pub screen: &'static str,
}

/// A row on the review screen.
#[derive(Serialize)]
pub struct Gate {
    pub label: String,
    pub result: String,
    pub ok: bool,
    /// Allowed by the settings, but the reviewer has to give a reason.
    pub warn: bool,
    pub screen: &'static str,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

impl Year {
    pub fn confirmed(&self) -> usize {
        self.ledgers.iter().filter(|l| l.code.is_some()).count()
    }
    pub fn mapped(&self) -> bool {
        !self.ledgers.is_empty() && self.confirmed() == self.ledgers.len()
    }
    /// Ind AS 118 is the format from FY 2027-28, and is only a preview here.
    pub fn new_format_applies(&self) -> bool {
        self.kind() == Format::Div2 && self.year_end >= 2028
    }
    /// The master behind this year's format.
    pub fn kind(&self) -> Format {
        Self::kind_of(&self.format)
    }
    pub fn kind_of(format: &str) -> Format {
        match format {
            "DIV1" => Format::Div1,
            "LLP" => Format::Llp,
            "PROP" => Format::Prop,
            "PART" => Format::Part,
            "AOP" => Format::Aop,
            "NPO" => Format::Npo,
            _ => Format::Div2,
        }
    }
    /// The books as confirmed so far. Drafts and rejected entries are never part of them.
    pub fn books(&self) -> Books {
        Books {
            company: self.client.prints.clone(),
            format: self.kind(),
            year_end: self.year_end,
            unit: self.unit,
            ledgers: self
                .ledgers
                .iter()
                .filter_map(|l| {
                    Some(Ledger {
                        id: l.id,
                        name: l.name.clone(),
                        code: l.code.clone()?,
                        category: l.category.as_deref().and_then(Category::parse),
                        flow: l.flow.clone(),
                        cy: l.cy,
                        py: l.py,
                        moves: l.moves,
                    })
                })
                .collect(),
            entries: self.entries.iter().filter(|e| e.status == "posted").map(|e| Entry { no: e.no, narration: e.narration.clone(), lines: e.lines.clone() }).collect(),
            reclass: self.reclass.iter().map(|r| r.item.clone()).chain(self.group.iter().flat_map(|g| g.outcome.flows.clone())).collect(),
            facts: self.facts.iter().map(|(k, v)| (k.clone(), v.clone())).chain(self.no_ratios()).chain(self.marks()).collect(),
            tolerance: self.settings.tolerance,
            // Exact figures add up, so nothing is said about rounding.
            look: Look { footnote: self.settings.look.footnote && (self.unit != Unit::Rupee || self.settings.look.decimals < 2), ..self.settings.look.clone() },
            moves_note: self.tb_notes["filled"].as_str().unwrap_or_default().to_string(),
            group: self.group.as_ref().map(crate::group::Stand::printed),
            signer: self.signer.clone(),
        }
    }
    /// The client's answer about printing ratios stands with the facts of the year, because the notes follow it.
    fn no_ratios(&self) -> Option<(String, String)> {
        (self.client.print_ratios == "no").then(|| ("ratios.print".into(), "no".into()))
    }
    /// The layout of the statements, and what the format alone does not say about the client.
    fn marks(&self) -> Vec<(String, String)> {
        if self.old_layout {
            return Vec::new();
        }
        [(LAYOUT, LAYOUT_NOW), (ENTITY, self.client.entity.as_str())].map(|(k, v)| (k.to_string(), v.to_string())).into()
    }
    pub fn drafts(&self) -> usize {
        self.entries.iter().filter(|e| e.status == "draft").count()
    }

    /// What the workings, the policies, the branches and last year's closing still ask for.
    fn open_work(&self, c: &Connection, done: &[Done]) -> Res<Vec<Open>> {
        let mut v = Vec::new();
        let asked = self.entries.iter().filter(|e| e.asked.is_some()).count();
        let mut add = |label, left: String, good: String, with, screen| v.push(Open { label, left, good, with, screen });
        if self.entries.iter().any(|e| e.status == "posted" || e.status == "booked") {
            let left = if asked > 0 { format!("{}: say whether the client passed it in the books", plural(asked, "entry", "entries")) } else { String::new() };
            add("Entries and the client's books", left, "The program knows which entries the books carry".into(), "preparer", "M2");
        }
        if let Some((n, open)) = branches::open(c, self)? {
            add("Branches", open.first().cloned().unwrap_or_default(), format!("{n} branches, added together in full"), "preparer", "C3");
        }
        if let Some(left) = crate::group::open(c, self)? {
            add("Consolidation", left, "Every entity is added up, every step is posted and proved".into(), "preparer", "C4");
        }
        if let Some(o) = intake::openings(c, self)? {
            let why = self.facts.contains_key("openings.why");
            let left = if o.left == 0 || why {
                String::new()
            } else {
                format!("{} from last year's closing. Bring last year's entry forward, or give a reason", plural(o.left, "opening balance differs", "opening balances differ"))
            };
            add("Opening balances", left, if o.left == 0 { "They agree with last year's closing".into() } else { "The differences are explained".into() }, "preparer", "C2");
        }
        if !done.is_empty() {
            let open: Vec<String> = done
                .iter()
                .map(|d| (d, d.state(self)))
                .filter(|(_, s)| !matches!(s.0, "done" | "waived" | "draft"))
                .map(|(d, s)| format!("{}: {}", d.working.title, s.1))
                .collect();
            let left = open.first().map(|f| format!("{} open. First: {f}", open.len())).unwrap_or_default();
            add("Workings", left, format!("{} agree with the books", plural(done.len(), "working", "workings")), "preparer", "W2");
        }
        let (sent, back) = policies::waiting(c, self.id)?;
        if sent + back > 0 {
            let with = if back > 0 { "preparer" } else { "reviewer" };
            add("Accounting policies", format!("{} not accepted yet", plural(sent + back, "policy is", "policies are")), String::new(), with, "N2");
        }
        Ok(v)
    }

    /// The stage comes from the gates, never from a typed status.
    pub fn stage(&self, c: &Connection) -> Res<Stage> {
        Ok(match self.first_stage() {
            Some(s) => s,
            None => {
                let books = self.books();
                let done = work::run(&books, self, work::list(c, self.id)?);
                match self.open_work(c, &done)?.into_iter().find(|o| !o.left.is_empty()) {
                    Some(o) => Stage { key: "notes", next: format!("{}: {}", o.label, o.left), with: o.with, screen: o.screen },
                    None => self.last_stage(&books),
                }
            }
        })
    }

    fn first_stage(&self) -> Option<Stage> {
        let s = |key, next: String, with, screen| Stage { key, next, with, screen };
        if self.locked.is_some() {
            return Some(s("locked", "Locked".into(), "nobody", "F1"));
        }
        if self.ledgers.is_empty() {
            return Some(match &self.tb_problem {
                Some(p) => s("tb", p.clone(), "preparer", "C2"),
                None if self.group.is_some() => s("none", "Add the entities of the group".into(), "preparer", "C4"),
                None => s("none", "Import the trial balance".into(), "preparer", "C2"),
            });
        }
        if self.awaiting {
            let (says, at) = if self.group.is_some() { ("Add the entities of the group up again", "C4") } else { ("Import this year's trial balance", "C2") };
            return Some(s("tb", says.into(), "preparer", at));
        }
        let left = self.ledgers.len() - self.confirmed();
        if left > 0 {
            return Some(s("mapping", format!("{} to confirm", plural(left, "ledger", "ledgers")), "preparer", "M1"));
        }
        if self.submitted.is_some() {
            return Some(s("review", "Waiting for the reviewer to sign".into(), "reviewer", "G2"));
        }
        None
    }

    /// The UDIN as the review screen shows it, with the last day on which ICAI's portal makes one for this signature.
    fn udin(&self) -> Value {
        let day = |t: &str| finstruct_reports::date(t.split(' ').next().unwrap_or("")).and_then(|(y, m, d)| chrono::NaiveDate::from_ymd_opt(y, m, d));
        let signed = day(&self.signer.date).or_else(|| self.locked.as_ref().and_then(|l| day(&l.1)));
        let last = signed.and_then(|d| d.checked_add_days(chrono::Days::new(60)));
        json!({"value": self.signer.udin, "by": self.udin_by, "member_no": self.signer.member_no, "last_day": last.map(|d| d.format("%d-%m-%Y").to_string()), "late": last.is_some_and(|d| d < chrono::Local::now().date_naive())})
    }

    /// The name of a ledger by its id: from the trial balance, or one that only our entries hold.
    pub fn held(&self, id: i64) -> Option<&str> {
        let made = self.entries.iter().flat_map(|e| &e.lines).filter(|x| entry_only(&x.name, &x.code) == id).map(|x| x.name.as_str());
        self.ledgers.iter().filter(|l| l.id == id).map(|l| l.name.as_str()).chain(made).next()
    }

    fn last_stage(&self, books: &Books) -> Stage {
        let s = |key, next: String, with, screen| Stage { key, next, with, screen };
        let wrong = books.wrong_side();
        let undrafted = wrong.iter().filter(|w| !self.entries.iter().any(|e| e.status == "draft" && e.lines.iter().any(|x| x.name == w.name && x.code == w.code))).count();
        if undrafted > 0 {
            return s("notes", format!("{} on the wrong side", plural(undrafted, "balance", "balances")), "preparer", "M2");
        }
        if self.drafts() > 0 {
            return s("notes", format!("{} to check", plural(self.drafts(), "entry", "entries")), "reviewer", "M2");
        }
        let pack = build(books);
        let open = self.unfinished(&facts::asks(books, &pack), &pack).len();
        if open > 0 {
            return s("notes", format!("{} to complete", plural(open, "fact or note", "facts and notes")), "preparer", "N1");
        }
        s("notes", "Send to the reviewer".into(), "preparer", "G2")
    }

    pub fn blanks_allowed(&self) -> bool {
        (if self.client.blanks.is_empty() { &self.settings.blanks } else { &self.client.blanks }) == "warn"
    }
    /// The facts and notes that stop a signature under the settings of the office and the client.
    fn unfinished(&self, asks: &[facts::Ask], pack: &Pack) -> Vec<String> {
        if self.blanks_allowed() {
            facts::must_close(asks, pack)
        } else {
            facts::still_open(asks, pack)
        }
    }

    /// Everything that must be true before the year can be signed.
    pub fn gates(&self, c: &Connection, cache: &mut Cache) -> Res<Vec<Gate>> {
        let mut v = Vec::new();
        let mut warned = false;
        let mut add = |label: &str, ok: bool, good: String, bad: String, screen| v.push(Gate { label: label.into(), result: if ok { good } else { bad }, ok, warn: false, screen });
        let n = self.ledgers.len();
        add(
            "Mapping",
            self.mapped(),
            format!("{n} of {n} confirmed by a person"),
            if n == 0 { "No trial balance yet".into() } else { format!("{} of {n} confirmed by a person", self.confirmed()) },
            "M1",
        );
        if self.awaiting {
            add("Trial balance", false, String::new(), "The figures are last year's closing. Import this year's trial balance".into(), "C2");
        }
        if self.mapped() {
            let books = self.books();
            let pack = build(&books);
            for k in checks::run(&books, &pack) {
                let screen = match k.id.as_str() {
                    "tb" => "C2",
                    "entries" => "M2",
                    "cash" | "cash_py" => "F3",
                    "equity" | "equity_py" => "F4",
                    "profit" => "F2",
                    "unit" => "C1",
                    _ => "F1",
                };
                add(&k.label, k.ok, k.result.clone(), k.result, screen);
            }
            let side = books.wrong_side().len();
            add("Balances on the wrong side", side == 0, "None left".into(), format!("{} an entry or a reason", plural(side, "ledger needs", "ledgers need")), "M2");
            add("Draft entries", self.drafts() == 0, "None waiting".into(), format!("{} for the reviewer to post or reject", plural(self.drafts(), "entry", "entries")), "M2");
            let asks = facts::asks(&books, &pack);
            let open = self.unfinished(&asks, &pack);
            let blank = facts::blank_tables(&pack);
            add(
                "Notes and facts",
                open.is_empty(),
                if blank > 0 {
                    format!("{} blank. The settings allow signing, and each is printed as To be filled", plural(blank, "placeholder is", "placeholders are"))
                } else {
                    format!("All {} answered, and every note is complete", asks.iter().filter(|a| !a.optional).count())
                },
                open.first().map(|a| format!("{} open. First: {a}", open.len())).unwrap_or_default(),
                "N1",
            );
            warned = blank > 0 && open.is_empty();
            let done = work::run(&books, self, work::list(c, self.id)?);
            for o in self.open_work(c, &done)? {
                add(o.label, o.left.is_empty(), o.good, o.left, o.screen);
            }
            let x = cache.verified(self, &books, &pack, &done);
            let (ok, text) = match &x {
                Ok((n, d)) if d.is_empty() => (true, format!("{n} cells recalculated and compared: no difference")),
                Ok((n, d)) => (false, format!("{} of {n} cells differ: {}", d.len(), d.iter().take(3).cloned().collect::<Vec<_>>().join("; "))),
                Err(e) => (false, e.clone()),
            };
            add("Linked Excel", ok, text.clone(), text, "F1");
        }
        let broken = db::audit_break(c).map_err(dberr)?;
        add("Audit trail", broken.is_none(), "Every row follows from the one before it".into(), format!("Row {} was changed after it was written", broken.unwrap_or(0)), "G2");
        if !self.client.pack.is_empty() {
            add("Reporting pack", false, String::new(), "These figures only go into a group. The reviewer accepts them there, on C4".into(), "C4");
        }
        if self.new_format_applies() {
            add("Format", false, String::new(), "Ind AS 118 applies to this year. This version prepares a draft in the new format, so the year cannot be signed yet".into(), "F2");
        }
        if let Some(g) = v.iter_mut().find(|g| warned && g.label == "Notes and facts") {
            g.warn = true;
        }
        Ok(v)
    }

    pub fn bundle(&self, c: &Connection, cache: &mut Cache) -> Res<Value> {
        let master = Master::of(self.kind());
        let label = |code: &str| master.get(code).map(head).unwrap_or_default();
        let books = self.books();
        let flows: HashMap<i64, Value> = books
            .ledgers
            .iter()
            .filter_map(|l| {
                let f = cashflow::flow_in(&books, l)?;
                Some((l.id, json!({"line": f.line, "class": f.class, "fixed": f.fixed, "chosen": l.flow.is_some()})))
            })
            .collect();
        let ledgers: Vec<Value> = self
            .ledgers
            .iter()
            .map(|l| {
                let p = l.proposal.as_ref();
                let status = if l.code.is_some() { "confirmed" } else if p.is_none_or(|p| p.hold.is_some()) { "held" } else if p.is_some_and(|p| p.score >= AGREED) { "agreed" } else { "check" };
                let code = l.code.as_deref().or(p.and_then(|p| p.code.as_deref()));
                let pl = code.filter(|c| self.kind() == Format::Div2 && master.get(c).is_some_and(|m| m.statement == "PL")).map(|c| master.category(c));
                json!({"id": l.id, "name": l.name, "group": l.group, "cy": l.cy, "py": l.py, "moves": l.moves, "code": l.code, "head": code.map(label), "by": l.by, "status": status, "proposal": p,
                    "category": l.category.clone().map(Value::from).or(pl.as_ref().map(|r| json!(r.cat))), "category_why": pl.as_ref().map(|r| r.why.clone()), "category_ask": pl.as_ref().filter(|_| l.category.is_none()).and_then(|r| r.ask.clone()), "category_chosen": l.category.is_some(), "flow": flows.get(&l.id)})
            })
            .collect();
        let run: Option<(i64, String, String, String)> = c
            .query_row("SELECT id,at,by_whom,record FROM runs WHERE year=?1 ORDER BY id DESC LIMIT 1", [self.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()
            .map_err(dberr)?;
        let runs: i64 = c.query_row("SELECT COUNT(*) FROM runs WHERE year=?1", [self.id], |r| r.get(0)).map_err(dberr)?;
        let mut steps: Vec<Value> = run.as_ref().and_then(|r| serde_json::from_str(&r.3).ok()).unwrap_or_default();
        let mapped = self.mapped();
        if let Some(gate) = steps.last_mut().filter(|_| mapped) {
            gate["state"] = json!("done");
            gate["result"] = json!(format!("{} ledgers confirmed", self.ledgers.len()));
        }
        let mut out = json!({
            "id": self.id, "client": self.client, "year_end": self.year_end, "format": self.format, "kind": self.kind(), "format_name": self.kind().name(), "result_title": books.result_title(), "heads": heads(self.kind()), "flow_lines": {"BS": flow_lines(self.kind(), "BS"), "PL": flow_lines(self.kind(), "PL")}, "cash_flow_left_out": books.cash_flow_left_out(), "unit": unit_name(self.unit), "unit_label": self.unit.label(), "unit_rupees": self.unit.rupees(),
            "blanks_allowed": self.blanks_allowed(), "look": self.settings.look, "tolerance": self.settings.tolerance, "udin": self.udin(), "footnotes": if self.mapped() { self.books().footnotes() } else { Vec::new() }, "source": self.source, "tb_notes": self.tb_notes, "submitted": self.submitted, "locked": self.locked, "changed": self.changed,
            "new_format_applies": self.new_format_applies(), "awaiting": self.awaiting, "openings_why": self.facts.get("openings.why"), "wtb": wtb::rows(&books), "wtb_lacks": wtb::lacks(&wtb::rows(&books)), "wtb_note": books.moves_note, "wtb_totals": wtb::totals(&wtb::rows(&books)), "folder": files::of(c, &self.client).map(|p| p.display().to_string()), "ledgers": ledgers, "entries": self.entries, "reclass": self.reclass,
            "run": run.map(|r| json!({"no": runs, "at": r.1, "by": r.2})),
            "agreed": AGREED,
        });
        if mapped {
            let pack = build(&books);
            let asks = facts::asks(&books, &pack);
            let wrong: Vec<Value> = books
                .wrong_side()
                .iter()
                .map(|l| {
                    let to = agents::opposite(self.kind(), &l.code);
                    // As the posted entries leave it, which is what makes it wrong.
                    let posted = |year: fn(&EntryLine) -> i64| books.entries.iter().flat_map(|e| &e.lines).filter(|x| x.code == l.code && x.name == l.name).map(year).sum::<i64>();
                    json!({"id": l.id, "name": l.name, "code": l.code, "head": label(&l.code), "cy": l.cy + posted(|x| x.cy), "py": l.py + posted(|x| x.py), "to": to, "to_head": to.map(label)})
                })
                .collect();
            let kept: Vec<Value> = self
                .facts
                .iter()
                .filter_map(|(k, v)| {
                    let id: i64 = k.strip_prefix("net:")?.parse().ok()?;
                    let name = self.held(id)?;
                    let from_tb: i64 = self.ledgers.iter().filter(|l| l.id == id).map(|l| l.cy).sum();
                    let code = self.ledgers.iter().find(|l| l.id == id).and_then(|l| l.code.clone());
                    let posted = books.entries.iter().flat_map(|e| &e.lines).filter(|x| entry_only(&x.name, &x.code) == id || (x.name == name && Some(&x.code) == code.as_ref()));
                    Some(json!({"id": id, "name": name, "cy": from_tb + posted.map(|x| x.cy).sum::<i64>(), "reason": v}))
                })
                .collect();
            let done = work::run(&books, self, work::list(c, self.id)?);
            let x = cache.verified(self, &books, &pack, &done);
            out["work"] = work::view(c, self, &done)?;
            out["policies"] = json!(policies::view(c, self, &books)?);
            out["ratios"] = json!(ratios::view(c, self, &books)?);
            out["ratio_lines"] = json!(ratios::choices(&pack));
            steps.extend(agents::finish(&books, &pack, &x).into_iter().map(|s| json!(s)));
            out["reports"] = json!(self.reports.iter().map(|r| compare(r, self, &pack)).collect::<Vec<_>>());
            out["pack"] = json!(pack);
            let mut parts: BTreeMap<&str, Value> = [&pack.bs, &pack.pl, &pack.oci, &pack.pl118]
                .into_iter()
                .flat_map(|s| &s.lines)
                .filter(|l| l.kind == finstruct_engine::RowKind::Line)
                .map(|l| (l.key.as_str(), json!(finstruct_engine::behind(&books, &pack, l))))
                .collect();
            // A movement needs the year before, so the parts of the cash flow are shown for this year only.
            for l in pack.cfs.lines.iter().filter(|l| l.kind == finstruct_engine::RowKind::Line) {
                let list = finstruct_engine::cash_behind(&books, &pack, l).into_iter().map(|(label, cy)| json!({"label": label, "cy": cy, "py": null}));
                parts.insert(l.key.as_str(), list.collect());
            }
            out["ties"] = json!(checks::ties(&books, &pack));
            out["behind"] = json!(parts);
            out["asks"] = json!(asks);
            let titles: Vec<&str> = pack.notes.iter().map(|n| n.title.as_str()).collect();
            let study = crate::study::view(c, self, &titles)?;
            steps.push(crate::study::step(&study));
            out["study"] = study;
            out["wrong_side"] = json!(wrong);
            out["kept"] = json!(kept);
        } else {
            out["reports"] = json!(self.reports.iter().map(|r| json!({"kind": r.0, "source": r.1, "at": r.2, "rows": []})).collect::<Vec<_>>());
        }
        out["branches"] = branches::view(c, self, &books)?;
        out["group"] = crate::group::view(c, self)?;
        out["types"] = json!(work::types(c)?);
        out["report_formats"] = crate::formats::waiting(c, self.client.id)?;
        out["openings"] = json!(intake::openings(c, self)?);
        out["steps"] = json!(steps);
        let (gates, s) = (self.gates(c, cache)?, self.stage(c)?);
        out["hints"] = assist::hints(self, &gates, &s);
        out["prepared"] = prepare::view(c, self)?;
        out["gates"] = json!(gates);
        out["stage"] = json!({"key": s.key, "next": s.next, "with": s.with, "screen": s.screen});
        let list = |sql: &str| -> Res<Vec<Value>> {
            c.prepare(sql)
                .and_then(|mut q| q.query_map([self.id], |r| Ok(json!([r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?])))?.collect())
                .map_err(dberr)
        };
        out["comments"] = json!(list("SELECT at,by_whom,text FROM comments WHERE year=?1 ORDER BY id DESC")?);
        Ok(out)
    }
}

/// A head with its place on the balance sheet: "Other financial assets: Security deposits (non-current)".
pub fn head(l: &finstruct_engine::master::MasterLine) -> String {
    match l.current {
        Some(now) if l.statement == "BS" => format!("{} ({})", l.label(), if now { "current" } else { "non-current" }),
        _ => l.label(),
    }
}

fn heads(format: Format) -> Vec<Value> {
    Master::of(format).lines.iter().filter(|l| l.mappable()).map(|l| json!({"code": l.code, "head": head(l), "statement": l.statement, "group": l.group})).collect()
}

/// The cash flow lines a person may choose for a balance, and for an income or an expense.
fn flow_lines(format: Format, statement: &str) -> Vec<Value> {
    Master::of(format)
        .statement(statement)
        .map(cashflow::choices)
        .find(|c| !c.is_empty())
        .unwrap_or_default()
        .into_iter()
        .map(|(key, label)| json!({"line": key, "label": label, "class": cashflow::class(key)}))
        .collect()
}

/// Puts another program's statement beside this one. It only compares; it never changes a figure.
fn compare(r: &(String, String, String, Vec<Row>), y: &Year, pack: &Pack) -> Value {
    use agents::words::key;
    let (kind, source, at, rows) = r;
    let mut ours: HashMap<String, Vec<Paise>> = HashMap::new();
    let schedule = kind.ends_with("_sch3");
    if schedule {
        let sheets = if kind.starts_with("bs") { vec![&pack.bs] } else { vec![&pack.pl, &pack.oci] };
        for l in sheets.iter().flat_map(|s| &s.lines) {
            if let Some(v) = l.cy {
                ours.entry(key(&l.label)).or_default().push(v);
            }
        }
    } else {
        for l in &y.ledgers {
            ours.entry(key(&l.name)).or_default().push(l.cy);
        }
        let result: Paise = -y.ledgers.iter().filter(|l| l.code.as_deref().and_then(Master::find).is_some_and(|m| m.statement != "BS")).map(|l| l.cy).sum::<Paise>();
        for name in ["Current Year Earnings", "Net Profit/Loss", "Net Profit", "Net Profit Loss"] {
            ours.entry(key(name)).or_insert_with(|| vec![result]);
        }
    }
    let (mut same, mut differ, mut unmatched) = (0, 0, 0);
    let out: Vec<Value> = rows
        .iter()
        .map(|r| {
            // A ledger's balance is signed, and a statement shows it on its own side; either sign agrees.
            let found = ours.get(&key(&r.label));
            let hit = found.and_then(|v| v.iter().find(|x| **x == r.amount || (!schedule && **x == -r.amount)));
            let mine = hit.or(found.and_then(|v| v.first())).copied();
            let state = if hit.is_some() {
                same += 1;
                "same"
            } else if mine.is_some() {
                differ += 1;
                "differs"
            } else {
                unmatched += 1;
                "unmatched"
            };
            let mine = mine.map(|m| if m == -r.amount { r.amount } else { m });
            json!({"label": r.label, "depth": r.depth, "total": r.total, "theirs": r.amount, "ours": mine, "state": state})
        })
        .collect();
    json!({"kind": kind, "source": source, "at": at, "rows": out, "same": same, "differs": differ, "unmatched": unmatched})
}

/// "₹ 20,00,000.00 Cr" for the audit trail.
pub fn signed(v: Paise) -> String {
    format!("₹ {} {}", show(v.abs()), if v < 0 { "Cr" } else { "Dr" })
}
