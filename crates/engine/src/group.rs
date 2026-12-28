//! Consolidation. Trial balances of the parent and of each entity become one, accounts between them come off both
//! sides, and every other step is a proposed entry with its working. Nothing here is posted: a person drafts and
//! another posts. What a trial balance cannot hold (dates, shares, cost, rates) is asked for and listed as missing.
use crate::books::{EntryLine, Reclass};
use crate::calc::{day, number, serial, ONE};
use crate::cashflow::{line_for, FX};
use crate::master::{Format, Master, MasterLine};
use crate::money::{show, Paise};
use crate::statements::{nci_of, reserve_for, reserve_for_tax};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const NCI_LINE: &str = "cf.fin.nci";
const BOUGHT: &str = "cf.inv.acquisitions";
const INVESTED: &str = "cf.inv.investments";

/// A ledger of one entity in its own currency, debit positive, this year and last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub name: String,
    pub code: String,
    pub cy: Paise,
    pub py: Paise,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Relation {
    Parent,
    #[default]
    Subsidiary,
    Associate,
    Joint,
}

/// Rupees for one unit of the entity's currency, as a person gives them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rates {
    pub close: String,
    pub close_last: String,
    pub average: String,
    pub average_last: String,
    /// On the day control was gained.
    pub date: String,
    /// For reserves earned between that day and the start of last year.
    pub prior: String,
    /// Closing rate at the start of last year.
    pub before: String,
    pub source: String,
}

/// One entity of the group, with what only a person knows about it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub id: i64,
    pub name: String,
    pub relation: Relation,
    pub country: String,
    pub cin: String,
    pub activity: String,
    /// Empty or INR for rupees.
    pub currency: String,
    /// dd-mm-yyyy; empty when it is that of the group.
    pub year_end: String,
    /// What happened between two different year ends, or "none".
    pub events: String,
    /// On what control or significant influence rests.
    pub control: String,
    pub share: String,
    pub share_last: String,
    pub acquired: String,
    pub cost: Option<Paise>,
    /// Ledgers of the parent that hold the investment.
    pub invest: Vec<String>,
    /// Equity on the day of acquisition, ledger by ledger, own currency, credit positive.
    pub equity: Vec<(String, Paise)>,
    /// What fair value adds to an asset on that day, in rupees: name, head, amount.
    pub fair: Vec<(String, String, Paise)>,
    /// Non-controlling interests at fair value (Ind AS 103 allows it); empty for the share of net assets.
    pub nci_fair: Option<Paise>,
    pub rates: Rates,
    /// Translation reserve at the start of last year, in rupees, credit positive.
    pub fctr_before: Option<Paise>,
    /// Preference dividends to holders outside the group.
    pub pref: [Paise; 2],
    /// Associates and joint ventures: net assets on the day, then their result, in rupees.
    pub net: Option<Paise>,
    pub profit: [Option<Paise>; 2],
    pub oci: [Paise; 2],
    pub received: [Paise; 2],
    /// The parent's ledger that took the dividends of the associate.
    pub received_in: String,
    /// The group's share of results after acquisition, up to the start of last year.
    pub before: Paise,
    /// Differences in accounting policy: "none" with a reason, or what the entry corrects.
    pub policy: String,
    /// ours, other, or unaudited, with the name of the other auditor.
    pub audited: String,
    pub auditor: String,
    /// For Form AOC-1.
    pub proposed: Option<Paise>,
    pub shares_held: String,
    pub audit_date: String,
    /// What the auditor of an Indian component remarks under CARO, by paragraph.
    pub caro: String,
    /// Its equity ledgers in rupees at last year's end, debit positive, as last year's group held them.
    pub brought: Vec<(String, Paise)>,
    pub rows: Vec<Row>,
    /// Trial balance on the day of acquisition, when it lies within a year.
    pub at: Vec<Row>,
}

/// Accounts of two entities that face each other.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pair {
    pub id: i64,
    /// balance, trade or dividend
    pub kind: String,
    pub a: i64,
    pub a_ledger: String,
    pub b: i64,
    pub b_ledger: String,
    /// In rupees, debit positive, when only a part of the ledger is with the other entity.
    pub a_part: Option<[Paise; 2]>,
    pub b_part: Option<[Paise; 2]>,
    pub reason: String,
}

/// Profit on goods or assets that are still inside the group.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Gain {
    pub id: i64,
    pub title: String,
    pub seller: i64,
    pub buyer: i64,
    pub ledger: String,
    /// Still unrealised at the end of this year, of last year, and at the start of last year.
    pub amount: [Paise; 2],
    pub before: Paise,
    pub tax: String,
    /// Carried over from last year, and nobody has said yet how much is still inside.
    pub open: bool,
}

/// A ledger of one entity as it enters the sum.
#[derive(Clone, Debug, Serialize)]
pub struct Cell {
    pub part: usize,
    pub name: String,
    pub code: String,
    /// In the currency of the entity, after the results before acquisition went to reserves.
    pub own: [Paise; 2],
    pub inr: [Paise; 2],
    /// Which rate each year took: close, average, date, or empty where several did.
    pub rate: [&'static str; 2],
    /// Its name in the consolidated trial balance.
    pub into: String,
}

/// One ledger of the consolidated trial balance before entries.
#[derive(Clone, Debug, Serialize)]
pub struct Sum {
    pub name: String,
    pub code: String,
    pub cy: Paise,
    pub py: Paise,
    /// What came off because it is between entities of the group.
    pub off: [Paise; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct Off {
    pub id: i64,
    pub amounts: [[Paise; 2]; 2],
    pub taken: [Paise; 2],
    pub left: [Paise; 2],
    pub into: String,
}

/// A proposed entry and how it was worked out.
#[derive(Clone, Debug, Serialize)]
pub struct Draft {
    pub key: String,
    pub title: String,
    pub narration: String,
    pub lines: Vec<EntryLine>,
    pub working: Vec<(String, [Paise; 2])>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Need {
    pub part: i64,
    pub field: &'static str,
    pub says: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Proof {
    pub label: String,
    pub ok: bool,
    pub says: String,
}

/// What the notes print about each entity. It stands with the books, so a change shows in their fingerprint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub name: String,
    pub relation: Relation,
    pub country: String,
    pub share: String,
    pub share_last: String,
    pub net: [Paise; 2],
    pub profit: [Paise; 2],
    pub oci: [Paise; 2],
    /// For the auditor's report: who audited it, and what its auditor remarks under CARO.
    #[serde(default)]
    pub cin: String,
    #[serde(default)]
    pub audited: String,
    #[serde(default)]
    pub auditor: String,
    #[serde(default)]
    pub caro: String,
    /// Total assets, total income and the movement in cash, before anything is taken out.
    #[serde(default)]
    pub size: [Paise; 3],
    #[serde(default)]
    pub activity: String,
    /// On what control or significant influence rests.
    #[serde(default)]
    pub control: String,
    /// Its own balance sheet and result, before anything between the entities is taken out: current assets, other
    /// assets, current liabilities, other liabilities, income, profit, other comprehensive income.
    #[serde(default)]
    pub own: [[Paise; 2]; 7],
    /// What others hold in it, in percent, then their share of the net assets, of the profit and of other comprehensive income.
    #[serde(default)]
    pub others: String,
    #[serde(default)]
    pub nci: [[Paise; 2]; 3],
    /// Goodwill at the start, bought, and moved with the exchange rate.
    #[serde(default)]
    pub goodwill: [[Paise; 2]; 3],
    /// Equity method: cost, goodwill inside it, dividends received, amount carried.
    #[serde(default)]
    pub carried: [[Paise; 2]; 4],
}
impl Shown {
    pub fn indian(&self) -> bool {
        self.country.trim().eq_ignore_ascii_case("india")
    }
    pub fn by_equity(&self) -> bool {
        matches!(self.relation, Relation::Associate | Relation::Joint)
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Printed {
    pub parts: Vec<Shown>,
    /// Entities that are not consolidated, each with the reason.
    pub left_out: Vec<(String, String)>,
    /// AS 17 is asked of a company that is no small or medium-sized one. Ind AS 108 is asked of every group.
    pub segments: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Outcome {
    pub cells: Vec<Cell>,
    pub sums: Vec<Sum>,
    pub pairs: Vec<Off>,
    pub entries: Vec<Draft>,
    pub flows: Vec<Reclass>,
    pub needs: Vec<Need>,
    /// Cases this version does not consolidate.
    pub refused: Vec<String>,
    pub proofs: Vec<Proof>,
    pub shown: Vec<Shown>,
    pub unrecognised: Vec<(String, [Paise; 2])>,
    /// Equity on the day of acquisition by ledger, in own currency, for the years that follow.
    pub bought: Vec<(i64, Vec<(String, Paise)>)>,
}

/// Heads that differ between the two divisions.
struct Heads {
    goodwill: &'static str,
    reserve: &'static str,
    surplus: &'static str,
    nci: &'static str,
    nci_profit: &'static str,
    equity: &'static str,
    share: &'static str,
    fctr: &'static str,
    stock: [&'static str; 2],
    sale: &'static str,
    wear: &'static str,
    deferred: [&'static str; 2],
}
const DIV1: Heads = Heads {
    goodwill: "CO_GA001",
    reserve: "CO_EL003",
    surplus: "CO_EL007",
    nci: "CO_GE002",
    nci_profit: "CO_GP002",
    equity: "CO_GA002",
    share: "CO_GP001",
    fctr: "CO_GE001",
    stock: ["CO_PL020", "CO_PL017"],
    sale: "CO_PL007",
    wear: "CO_PL033",
    deferred: ["CO_AS021", "CO_PL059"],
};
const DIV2: Heads = Heads {
    goodwill: "IA_AS014",
    reserve: "IA_EL004",
    surplus: "IA_EL006",
    nci: "IA_GE001",
    nci_profit: "IA_GP002",
    equity: "IA_GA001",
    share: "IA_GP001",
    fctr: "IA_EL012",
    stock: ["IA_PL013", "IA_PL012"],
    sale: "IA_PL007",
    wear: "IA_PL023",
    deferred: ["IA_AS030", "IA_PL043"],
};
const OCI_FCTR: &str = "IA_OC008";
const CAPITAL: [&str; 4] = ["CO_EL001", "CO_EL002", "IA_EL001", "IA_EL052"];

/// `v` times a number of billionths, half away from zero.
fn times(v: Paise, by: i128) -> Paise {
    let p = i128::from(v) * by;
    ((p.abs() + ONE / 2) / ONE * p.signum()) as Paise
}

/// Where a year stands to the day of acquisition.
#[derive(Clone, Copy, PartialEq, Debug)]
enum When {
    Whole,
    Within,
    Out,
}

/// The rate of a share or of a currency. A share is written in percent.
fn percent(t: &str) -> Option<i128> {
    number(t.trim().trim_end_matches('%')).ok().map(|n| n / 100).filter(|n| (0..=ONE).contains(n))
}
fn rate(t: &str) -> Option<i128> {
    number(t).ok().filter(|n| *n > 0)
}

pub fn foreign(p: &Part) -> bool {
    !p.currency.trim().is_empty() && !p.currency.trim().eq_ignore_ascii_case("INR")
}

struct Unit<'a> {
    p: &'a Part,
    i: usize,
    when: [When; 2],
    /// What the group holds and what others hold.
    held: i128,
    nci: i128,
    /// Lines in own currency and rupees, then the balances the group first took over, in rupees.
    cells: Vec<Cell>,
    start: Vec<(String, String, [Paise; 2])>,
    /// Equity on the day, by ledger, credit positive, own currency and rupees.
    acquired: Vec<(String, String, [Paise; 2])>,
}

impl Unit<'_> {
    fn line(&self, c: &Cell, cy: Paise, py: Paise) -> EntryLine {
        EntryLine { name: c.into.clone(), code: c.code.clone(), cy, py }
    }
    fn at(&self, name: &str) -> [Paise; 2] {
        self.acquired.iter().filter(|a| a.0 == name).fold([0; 2], |s, a| [s[0] + a.2[0], s[1] + a.2[1]])
    }
    fn result(&self, y: usize, what: &str) -> Paise {
        let m = |c: &Cell| Master::find(&c.code).is_some_and(|m| m.statement == what);
        -self.cells.iter().filter(|c| m(c)).map(|c| c.inr[y]).sum::<Paise>()
    }
    fn equity(&self, y: usize) -> Paise {
        let own = |c: &Cell| Master::find(&c.code).is_some_and(|m| m.is_fund() || m.statement != "BS");
        -self.cells.iter().filter(|c| own(c)).map(|c| c.inr[y]).sum::<Paise>()
    }
}

fn push(lines: &mut Vec<EntryLine>, name: &str, code: &str, v: [Paise; 2]) {
    if v == [0, 0] {
        return;
    }
    match lines.iter_mut().find(|l| l.name == name && l.code == code) {
        Some(l) => (l.cy, l.py) = (l.cy + v[0], l.py + v[1]),
        None => lines.push(EntryLine { name: name.into(), code: code.into(), cy: v[0], py: v[1] }),
    }
}
fn less(v: [Paise; 2]) -> [Paise; 2] {
    [-v[0], -v[1]]
}

/// AS 21 (paragraph 13) sets the cost against the equity in the books. Only Ind AS 103 measures at fair value.
fn fair_of(p: &Part, ind_as: bool) -> &[(String, String, Paise)] {
    if ind_as {
        &p.fair
    } else {
        &[]
    }
}

/// Months between two dates, the later part of a month counted as a whole one.
fn months(a: i64, b: i64) -> i64 {
    ((a - b).abs() + 30) / 31
}

pub fn consolidate(format: Format, year_end: i32, parts: &[Part], pairs: &[Pair], gains: &[Gain]) -> Outcome {
    let master = Master::of(format);
    let ind_as = format == Format::Div2;
    let h = if ind_as { &DIV2 } else { &DIV1 };
    let mut out = Outcome::default();
    let ends = [year_end, year_end - 1, year_end - 2].map(|y| serial(i64::from(y), 3, 31));
    let head = |c: &str| master.get(c);
    let is = |c: &str, s: &str| head(c).is_some_and(|m| m.statement == s);
    let fund = |c: &str| head(c).is_some_and(MasterLine::is_fund);
    let mut needs: Vec<Need> = Vec::new();
    let mut need = |p: &Part, field: &'static str, says: &str| needs.push(Need { part: p.id, field, says: format!("{}: {says}", p.name) });
    let mut units: Vec<Unit> = Vec::new();

    let Some(parent) = parts.iter().position(|p| p.relation == Relation::Parent) else {
        out.needs.push(Need { part: 0, field: "parent", says: "Choose the year of the parent".into() });
        return out;
    };

    // ---- what each entity brings, in its own currency and in rupees
    for (i, p) in parts.iter().enumerate() {
        let equity_method = p.relation == Relation::Associate || p.relation == Relation::Joint && ind_as;
        let is_parent = i == parent;
        let share = if is_parent { Some(ONE) } else { percent(&p.share) };
        if share.is_none() {
            need(p, "share", "the share the group holds, in percent");
        }
        let share = share.unwrap_or(ONE);
        if !p.share_last.trim().is_empty() && percent(&p.share_last) != Some(share) {
            out.refused.push(format!("{}: the share changed while control stayed. This version cannot consolidate that", p.name));
        }
        if !is_parent && p.control.trim().is_empty() {
            need(p, "control", if equity_method { "on what the significant influence or joint control rests" } else { "on what the control rests" });
        }
        if !is_parent && p.country.trim().is_empty() {
            need(p, "country", "the country it is set up in");
        }
        if p.relation == Relation::Subsidiary && share * 2 <= ONE && p.control.trim().is_empty() {
            need(p, "control", "half or less is held, so say how it is controlled");
        }
        if !p.year_end.trim().is_empty() {
            match day(&p.year_end) {
                Err(e) => need(p, "year_end", &e),
                Ok(d) if d != ends[0] => {
                    let most = if ind_as { 3 } else { 6 };
                    if months(d, ends[0]) > most {
                        out.refused.push(format!(
                            "{}: its year ends more than {} months from that of the group. Ask for statements to 31 March {year_end}",
                            p.name,
                            ["", "", "", "three", "", "", "six"][most as usize]
                        ));
                    } else if p.events.trim().is_empty() {
                        need(p, "events", "what of weight happened between the two year ends, or none");
                    }
                }
                Ok(_) => {}
            }
        }
        if !is_parent && p.policy.trim().is_empty() {
            need(p, "policy", "whether its accounting policies differ from the group's: none and why, or what the entry corrects");
        }
        let day_of = if is_parent { Some(0) } else { day(&p.acquired).ok() };
        if day_of.is_none() {
            need(p, "acquired", "the day it joined the group");
        }
        let d = day_of.unwrap_or(0);
        let when = [0, 1].map(|y| {
            if d > ends[y] {
                When::Out
            } else if d > ends[y + 1] + 1 {
                When::Within
            } else {
                When::Whole
            }
        });
        if when[0] == When::Out {
            out.refused.push(format!("{}: it joined the group after this year ended", p.name));
        }
        let mut u =
            Unit { p, i, when, held: share, nci: if equity_method || p.relation == Relation::Joint { 0 } else { ONE - share }, cells: vec![], start: vec![], acquired: vec![] };
        if equity_method {
            for (v, field, says) in [(p.net, "net", "its net assets on the day it joined"), (p.profit[0], "profit", "its profit or loss after tax this year")] {
                if v.is_none() {
                    need(p, field, says);
                }
            }
            if when[1] != When::Out && d != ends[1] && p.profit[1].is_none() {
                need(p, "profit_last", "its profit or loss after tax last year");
            }
            units.push(u);
            continue;
        }
        if p.rows.is_empty() {
            need(p, "rows", "its trial balance for this year");
        }
        // Under AS 27 a venturer takes its share of every line.
        let scale = if p.relation == Relation::Joint { share } else { ONE };
        let abroad = foreign(p);
        let r = &p.rates;
        let mut say = |t: &str, field: &'static str, says: &str, on: bool| match rate(t) {
            Some(v) => v,
            None => {
                if on && abroad {
                    need(p, field, says);
                }
                ONE
            }
        };
        let had = when[1] != When::Out;
        let close = [say(&r.close, "close", "the closing rate this year", true), say(&r.close_last, "close_last", "the closing rate last year", had)];
        let average =
            [say(&r.average, "average", "the average rate this year", d != ends[0]), say(&r.average_last, "average_last", "the average rate last year", had && d != ends[1])];
        let date = say(&r.date, "date", "the rate on the day it joined the group", !is_parent);
        if abroad && r.source.trim().is_empty() {
            need(p, "source", "where the rates come from");
        }

        // Balances on the day of acquisition: a file of that day, or the year end when it fell on one.
        let name_code = |n: &str| p.rows.iter().find(|r| r.name == n).map(|r| r.code.clone());
        let day_rows: Vec<(String, String, Paise)> = if is_parent {
            vec![]
        } else if d == ends[0] {
            p.rows.iter().map(|r| (r.name.clone(), r.code.clone(), r.cy)).collect()
        } else if d == ends[1] || d == ends[1] + 1 {
            p.rows.iter().map(|r| (r.name.clone(), r.code.clone(), r.py)).collect()
        } else {
            p.at.iter().map(|r| (r.name.clone(), if r.code.is_empty() { name_code(&r.name).unwrap_or_default() } else { r.code.clone() }, r.cy)).collect()
        };
        if !is_parent && day_rows.is_empty() && when.contains(&When::Within) {
            need(p, "at", "its trial balance on the day it joined, because income counts from that day only");
        }
        if let Some(x) = day_rows.iter().find(|r| r.1.is_empty() && r.2 != 0) {
            need(p, "at", &format!("the head of \"{}\", which only the trial balance of that day has", x.0));
        }
        let takes = p.rows.iter().find(|r| r.code == h.surplus).map_or_else(|| format!("Surplus of {}", p.name), |r| r.name.clone());
        let flow = |c: &str| is(c, "PL") || is(c, "OCI");
        let mut own: Vec<(String, String, [Paise; 2])> = p.rows.iter().map(|r| (r.name.clone(), r.code.clone(), [r.cy, r.py])).collect();
        if !own.iter().any(|o| o.0 == takes) {
            own.push((takes.clone(), h.surplus.into(), [0, 0]));
        }
        for (n, c, _) in &day_rows {
            if !c.is_empty() && !own.iter().any(|o| o.0 == *n && o.1 == *c) {
                own.push((n.clone(), c.clone(), [0, 0]));
            }
        }
        for (y, w) in when.into_iter().enumerate() {
            if w == When::Out {
                own.iter_mut().for_each(|o| o.2[y] = 0);
            } else if w == When::Within {
                // Results before the day are part of what was bought.
                let before: Paise = day_rows.iter().filter(|r| flow(&r.1)).map(|r| r.2).sum();
                for (n, c, v) in day_rows.iter().filter(|r| flow(&r.1)) {
                    if let Some(o) = own.iter_mut().find(|o| o.0 == *n && o.1 == *c) {
                        o.2[y] -= v;
                    }
                }
                if let Some(o) = own.iter_mut().find(|o| o.0 == takes) {
                    o.2[y] += before;
                }
            }
        }
        own.iter_mut().for_each(|o| o.2 = o.2.map(|v| times(v, scale)));
        // Equity on the day, by ledger.
        if !is_parent {
            let mut on_day: Vec<(String, String, Paise)> = day_rows.iter().filter(|r| fund(&r.1)).map(|r| (r.0.clone(), r.1.clone(), -r.2)).collect();
            let result: Paise = day_rows.iter().filter(|r| flow(&r.1)).map(|r| -r.2).sum();
            match on_day.iter_mut().find(|e| e.0 == takes) {
                Some(e) => e.2 += result,
                None if result != 0 => on_day.push((takes.clone(), h.surplus.into(), result)),
                None => {}
            }
            if !p.equity.is_empty() {
                on_day = p.equity.iter().map(|(n, v)| (n.clone(), name_code(n).unwrap_or_else(|| h.surplus.into()), *v)).collect();
            }
            if on_day.is_empty() && !p.rows.is_empty() {
                need(p, "equity", "its equity on the day it joined, ledger by ledger");
            }
            out.bought.push((p.id, on_day.iter().map(|e| (e.0.clone(), e.2)).collect()));
            u.acquired = on_day.into_iter().map(|(n, c, v)| (n, c, times(v, scale))).map(|(n, c, v)| (n, c, [v, if abroad { times(v, date) } else { v }])).collect();
            u.start = day_rows
                .iter()
                .filter(|r| is(&r.1, "BS") && !fund(&r.1))
                .map(|r| (r.0.clone(), r.1.clone(), times(r.2, scale)))
                .map(|(n, c, v)| (n, c, [v, if abroad { times(v, date) } else { v }]))
                .collect();
        }
        // Rupees: income at the average rate, assets and debts at the closing rate, equity as it came in.
        let sums = |y: usize, own: &[(String, String, [Paise; 2])], f: &dyn Fn(&str) -> bool| own.iter().filter(|o| f(&o.1)).map(|o| o.2[y]).sum::<Paise>();
        let last_result = sums(1, &own, &flow);
        let last_inr: Paise = own.iter().filter(|o| flow(&o.1)).map(|o| times(o.2[1], average[1])).sum();
        for (n, c, v) in &own {
            let mut cell = Cell { part: i, name: n.clone(), code: c.clone(), own: *v, inr: *v, rate: [""; 2], into: String::new() };
            if abroad && fund(c) {
                let on = less(u.at(n));
                let rest = v[1] - on[0];
                let known = p.brought.iter().find(|b| b.0 == *n).map(|b| b.1);
                let by = if known.is_some() || rest == 0 || when[1] == When::Out {
                    ONE
                } else if when[1] == When::Within {
                    average[1]
                } else {
                    rate(&r.prior).unwrap_or_else(|| {
                        need(p, "prior", "the rate for reserves earned between that day and the start of last year");
                        ONE
                    })
                };
                let last = if let Some(v) = known.filter(|_| had) {
                    v
                } else if had {
                    on[1] + times(rest, by)
                } else {
                    0
                };
                let (closed, closed_inr) = if *n == takes { (last_result, last_inr) } else { (0, 0) };
                let now = if had { last + closed_inr + times(v[0] - v[1] - closed, average[0]) } else { on[1] + times(v[0] - on[0], average[0]) };
                cell.inr = [now, last];
                cell.rate = ["", ""];
                if [v[0], v[1]].iter().zip(when).all(|(v, w)| *v == on[0] || w == When::Out) {
                    cell.rate = ["date"; 2];
                }
            } else if abroad {
                let (by, word) = if flow(c) { (average, "average") } else { (close, "close") };
                cell.inr = [times(v[0], by[0]), times(v[1], by[1])];
                cell.rate = [word; 2];
            }
            u.cells.push(cell);
        }
        if abroad && !is_parent {
            let left = [0, 1].map(|y| -u.cells.iter().map(|c| c.inr[y]).sum::<Paise>());
            let mut add = |name: &str, code: &str, inr: [Paise; 2]| {
                u.cells.push(Cell { part: i, name: name.into(), code: code.into(), own: [0, 0], inr, rate: [""; 2], into: String::new() });
            };
            if ind_as {
                // Nothing had come up yet when it joined on the last day before.
                let before = if when[1] == When::Whole && d != ends[2] {
                    p.fctr_before.unwrap_or_else(|| {
                        need(p, "fctr_before", "the exchange difference in equity at the start of last year");
                        0
                    })
                } else {
                    0
                };
                add("Exchange differences on translation, brought forward", h.fctr, [left[1], if had { -before } else { 0 }]);
                add("Exchange differences on translation, for the year", OCI_FCTR, [left[0] - left[1], left[1] + before]);
            } else {
                add("Foreign currency translation reserve", h.fctr, left);
            }
            // The same difference a second way: from the opening net assets and the movement since.
            let net = |y: usize| -sums(y, &own, &|c| fund(c) || flow(c));
            let opening = if had { net(1) } else { u.acquired.iter().map(|a| a.2[0]).sum() };
            let from = if had { close[1] } else { date };
            let second = times(opening, close[0] - from) + times(net(0) - opening, close[0] - average[0]);
            let first = -(left[0] - if had { left[1] } else { 0 });
            let ok = (first - second).abs() <= u.cells.len() as i64 + 4;
            out.proofs.push(Proof {
                label: format!("{}: exchange difference of the year", p.name),
                ok,
                says: if ok {
                    format!("₹ {} both from the balances and from the rates", show(first))
                } else {
                    format!("₹ {} from the balances, ₹ {} from the rates", show(first), show(second))
                },
            });
        }
        for y in 0..2 {
            let gap: Paise = u.cells.iter().map(|c| c.inr[y]).sum();
            if gap != 0 && scale == ONE {
                need(p, "rows", &format!("its trial balance is out by {} {}", show(gap), ["this year", "last year"][y]));
            }
        }
        if let Some(x) = u.cells.iter().find(|c| head(&c.code).is_none() && c.inr != [0, 0]) {
            need(p, "rows", &format!("\"{}\" has no head in the format of the group", x.name));
        }
        units.push(u);
    }

    // ---- one name for each ledger of the group
    let mut names: HashMap<String, String> = HashMap::new();
    for u in &mut units {
        for c in &mut u.cells {
            let other = names.get(&c.name).is_some_and(|k| *k != c.code);
            c.into = if other { format!("{} ({})", c.name, u.p.name) } else { c.name.clone() };
            names.entry(c.into.clone()).or_insert_with(|| c.code.clone());
        }
    }
    for c in units.iter().flat_map(|u| &u.cells) {
        match out.sums.iter_mut().find(|s| s.name == c.into && s.code == c.code) {
            Some(s) => (s.cy, s.py) = (s.cy + c.inr[0], s.py + c.inr[1]),
            None => out.sums.push(Sum { name: c.into.clone(), code: c.code.clone(), cy: c.inr[0], py: c.inr[1], off: [0, 0] }),
        }
    }

    // ---- accounts between entities
    for x in pairs {
        let of = |id: i64, ledger: &str| units.iter().find(|u| u.p.id == id).and_then(|u| u.cells.iter().find(|c| c.name == ledger).map(|c| (u, c)));
        let (Some((ua, a)), Some((ub, b))) = (of(x.a, &x.a_ledger), of(x.b, &x.b_ledger)) else {
            out.needs.push(Need { part: x.a, field: "pair", says: format!("\"{}\" and \"{}\" no longer face each other. Pair them again", x.a_ledger, x.b_ledger) });
            continue;
        };
        let joint = |u: &Unit| if u.p.relation == Relation::Joint { u.held } else { ONE };
        let sides = [(a, x.a_part, joint(ub)), (b, x.b_part, joint(ua))].map(|(c, part, k)| part.unwrap_or(c.inr).map(|v| times(v, k)));
        let mut off = [[0; 2]; 2];
        let mut left = [0; 2];
        for y in 0..2 {
            let (p, q) = (sides[0][y], sides[1][y]);
            // Each side loses what the other matches. What one of them has more becomes a difference of its own.
            let most = if (p > 0) == (q > 0) { 0 } else { p.abs().min(q.abs()) };
            if x.kind == "dividend" {
                off[0][y] = most * p.signum();
                off[1][y] = most * q.signum();
            } else {
                (off[0][y], off[1][y]) = (p, q);
                left[y] = p + q;
            }
        }
        let into = format!("Difference between {} and {}: {}", ua.p.name, ub.p.name, x.a_ledger);
        for (c, v) in [(a, off[0]), (b, off[1])] {
            if let Some(s) = out.sums.iter_mut().find(|s| s.name == c.into && s.code == c.code) {
                (s.cy, s.py) = (s.cy - v[0], s.py - v[1]);
                s.off = [s.off[0] - v[0], s.off[1] - v[1]];
            }
        }
        if left != [0, 0] {
            out.sums.push(Sum { name: into.clone(), code: String::new(), cy: left[0], py: left[1], off: left });
        }
        out.pairs.push(Off { id: x.id, amounts: sides, taken: [0, 1].map(|y| off[0][y].abs().min(off[1][y].abs())), left, into });
    }

    // ---- entries
    let p0 = &units[parent];
    let own_surplus =
        p0.cells.iter().find(|c| c.code == h.surplus).map_or_else(|| ("Retained earnings of the group".to_string(), h.surplus.to_string()), |c| (c.into.clone(), c.code.clone()));
    let surplus_of = |u: &Unit| u.cells.iter().find(|c| c.code == h.surplus).map_or(own_surplus.clone(), |c| (c.into.clone(), c.code.clone()));
    let live = |c: &str| units.iter().flat_map(|u| &u.cells).any(|x| x.code == c && x.inr != [0, 0]);
    let mut entry = |key: String, title: String, narration: String, lines: Vec<EntryLine>, working: Vec<(String, [Paise; 2])>| {
        if !lines.is_empty() {
            out.entries.push(Draft { key, title, narration, lines, working });
        }
    };
    let mut flows: Vec<Reclass> = Vec::new();
    let mut by_rate: std::collections::BTreeMap<String, Paise> = Default::default();
    let mut move_cash = |to: &str, from: &str, amount: Paise, what: &str, why: &str| {
        if amount != 0 && to != from {
            match flows.iter_mut().find(|f| f.to_line == to && f.from_line == from && f.description == what) {
                Some(f) => f.amount += amount,
                None => flows.push(Reclass { description: what.into(), to_line: to.into(), from_line: from.into(), amount, reason: why.into() }),
            }
        }
    };
    let cash_line = |c: &str| head(c).and_then(line_for).map(|l| l.0);
    // Profit inside the group, by seller, after tax: at each year end and at the start of last year.
    let mut inside: HashMap<i64, [Paise; 3]> = HashMap::new();
    let mut proofs = Vec::new();

    for g in gains {
        let (Some(s), Some(b)) = (units.iter().find(|u| u.p.id == g.seller), units.iter().find(|u| u.p.id == g.buyer)) else { continue };
        if g.open {
            out.needs.push(Need { part: g.buyer, field: "gain", says: format!("How much profit on {} is still inside the group at the end of this year", g.title) });
        }
        let was = [g.amount[1], g.before];
        let moved = [g.amount[0] - was[0], g.amount[1] - was[1]];
        let mut l = Vec::new();
        if s.cells.is_empty() || b.cells.is_empty() {
            let by = if s.cells.is_empty() { s.held } else { b.held };
            let k = |v: [Paise; 2]| v.map(|x| times(x, by));
            push(&mut l, "Share of profit of associates and joint ventures", h.share, [0, 1].map(|y| k(g.amount)[y] - k(was)[y]));
            push(&mut l, &own_surplus.0, &own_surplus.1, k(was));
            push(&mut l, "Investments accounted for using the equity method", h.equity, less(k(g.amount)));
        } else {
            let Some(asset) = b.cells.iter().find(|c| c.name == g.ledger) else {
                out.needs.push(Need { part: g.buyer, field: "gain", says: format!("{}: the ledger that still holds \"{}\"", b.p.name, g.title) });
                continue;
            };
            if head(&asset.code).is_some_and(|m| m.heading == "Inventories") {
                push(&mut l, "Unrealised profit in closing stock", h.stock[0], g.amount);
                push(&mut l, "Unrealised profit in opening stock", h.stock[1], less(was));
            } else {
                push(&mut l, "Profit on assets sold within the group", h.sale, moved.map(|v| v.max(0)));
                push(&mut l, "Depreciation on profit within the group", h.wear, moved.map(|v| v.min(0)));
            }
            let to = surplus_of(s);
            push(&mut l, &to.0, &to.1, was);
            push(&mut l, &asset.into, &asset.code, less(g.amount));
            let mut net = [g.amount[0], g.amount[1], g.before];
            if ind_as {
                let Some(t) = percent(&g.tax) else {
                    out.needs.push(Need { part: g.buyer, field: "gain", says: format!("{}: the tax rate for \"{}\"", b.p.name, g.title) });
                    continue;
                };
                let tax = net.map(|v| times(v, t));
                push(&mut l, "Deferred tax on profit within the group", h.deferred[0], [tax[0], tax[1]]);
                push(&mut l, "Deferred tax on profit within the group", h.deferred[1], [tax[1] - tax[0], tax[2] - tax[1]]);
                push(&mut l, &to.0, &to.1, [-tax[1], -tax[2]]);
                net = [net[0] - tax[0], net[1] - tax[1], net[2] - tax[2]];
            }
            let e = inside.entry(g.seller).or_default();
            *e = [e[0] + net[0], e[1] + net[1], e[2] + net[2]];
        }
        entry(
            format!("gain:{}", g.id),
            format!("Profit within the group: {}", g.title),
            format!("Profit of {} on {} still held by {} taken out until it is sold outside", s.p.name, g.title, b.p.name),
            l,
            vec![("Profit still inside at the end".into(), g.amount), ("Profit inside at the start".into(), was)],
        );
    }

    for u in units.iter().filter(|u| u.i != parent) {
        let p = u.p;
        let in_year = |y: usize, v: Paise| if u.when[y] == When::Out { 0 } else { v };
        // The parent's ledgers that hold the investment.
        let held: Vec<&Cell> = p0.cells.iter().filter(|c| p.invest.contains(&c.name)).collect();
        let on_books: Paise = held.iter().map(|c| c.inr[0]).sum();
        if held.is_empty() {
            out.needs.push(Need { part: p.id, field: "invest", says: format!("{}: the ledger of the parent that holds the investment", p.name) });
            continue;
        }
        let cost = p.cost.unwrap_or(on_books);
        if cost != on_books {
            out.needs.push(Need {
                part: p.id,
                field: "cost",
                says: format!("{}: the cost given, {}, is not what the parent's ledger holds, {}", p.name, show(cost), show(on_books)),
            });
        }
        if in_year(1, 1) == 1 && held.iter().map(|c| c.inr[1]).sum::<Paise>() != cost {
            out.refused.push(format!("{}: the investment changed since last year. Buying in steps is not consolidated in this version", p.name));
        }
        let off_cost = |l: &mut Vec<EntryLine>| held.iter().for_each(|c| push(l, &c.into, &c.code, [-in_year(0, c.inr[0]), -in_year(1, c.inr[1])]));

        if u.cells.is_empty() {
            // Equity method.
            let share = |v: Paise| times(v, u.held);
            let goodwill = cost - share(p.net.unwrap_or(cost));
            let early = u.when[1] != When::Out;
            let mut carried = [0; 2];
            let mut l = Vec::new();
            off_cost(&mut l);
            let name = "Investments accounted for using the equity method";
            // A surplus over cost is income of the period of purchase under Ind AS 28; AS 23 keeps it inside the amount.
            let gain = if ind_as { (-goodwill).max(0) } else { 0 };
            let bought_in = usize::from(early);
            let bought_here = |y: usize| u.when[y] != When::Out && (y == bought_in && u.when[y] == When::Within);
            let mut opening = if early { p.before + if u.when[1] == When::Whole { gain } else { 0 } } else { 0 };
            let mut lost = [0; 2];
            for y in [1, 0] {
                if u.when[y] == When::Out {
                    continue;
                }
                let base = cost + opening;
                let mut profit = share(p.profit[y].unwrap_or(0)) + if bought_here(y) { gain } else { 0 };
                let oci = if ind_as { share(p.oci[y]) } else { 0 };
                let end = base + profit + oci - p.received[y];
                if end < 0 {
                    // Losses stop at nil; the rest is told and not booked.
                    lost[y] = -end;
                    profit -= end;
                }
                carried[y] = base + profit + oci - p.received[y];
                let at = |v: Paise| if y == 0 { [v, 0] } else { [0, v] };
                push(&mut l, name, h.equity, at(carried[y]));
                push(&mut l, &own_surplus.0, &own_surplus.1, at(-opening));
                push(&mut l, "Share of profit of associates and joint ventures", h.share, at(-profit));
                push(&mut l, "Share of other comprehensive income of associates", "IA_GC002", at(-oci));
                if p.received[y] != 0 {
                    match p0.cells.iter().find(|c| c.name == p.received_in) {
                        Some(c) => push(&mut l, &c.into, &c.code, at(p.received[y])),
                        None => out.needs.push(Need { part: p.id, field: "received_in", says: format!("{}: the ledger of the parent with its dividend", p.name) }),
                    }
                }
                opening = carried[y] - cost;
            }
            move_cash("cf.inv.interest", INVESTED, p.received[0], "Dividends from associates", "They reduce the investment under the equity method");
            if lost != [0, 0] {
                out.unrecognised.push((p.name.clone(), lost));
            }
            let mut s = shown(
                p,
                carried,
                [0, 1].map(|y| -l.iter().filter(|x| x.code == h.share).map(|x| if y == 0 { x.cy } else { x.py }).sum::<Paise>()),
                [0, 1].map(|y| if ind_as { in_year(y, share(p.oci[y])) } else { 0 }),
            );
            s.carried = [[0, 1].map(|y| in_year(y, cost)), [0, 1].map(|y| in_year(y, goodwill)), p.received, carried];
            (s.own[5], s.own[6]) = ([0, 1].map(|y| in_year(y, p.profit[y].unwrap_or(0))), [0, 1].map(|y| if ind_as { in_year(y, p.oci[y]) } else { 0 }));
            out.shown.push(s);
            entry(
                format!("equity:{}", p.id),
                format!("Equity method: {}", p.name),
                format!("Share of {}% in {} taken up under the equity method", p.share.trim_end_matches('%'), p.name),
                l,
                vec![
                    ("Cost".into(), [cost, in_year(1, cost)]),
                    ("Share of net assets on the day it joined".into(), [cost - goodwill, in_year(1, cost - goodwill)]),
                    ("Goodwill inside the amount".into(), [goodwill, in_year(1, goodwill)]),
                    ("Losses not taken up".into(), lost),
                    ("Amount carried".into(), carried),
                ],
            );
            continue;
        }

        // ---- the investment against the equity bought
        let bought: Paise = u.acquired.iter().map(|a| a.2[1]).sum::<Paise>() + fair_of(p, ind_as).iter().map(|f| f.2).sum::<Paise>();
        let nci_day = if u.nci == 0 { 0 } else { p.nci_fair.filter(|_| ind_as).unwrap_or_else(|| times(bought, u.nci)) };
        let goodwill = cost + nci_day - bought;
        let both = |v: Paise| [in_year(0, v), in_year(1, v)];
        let mut l = Vec::new();
        for (n, c, v) in &u.acquired {
            let name = u.cells.iter().find(|x| x.name == *n && x.code == *c).map_or(n.as_str(), |x| x.into.as_str());
            push(&mut l, name, c, both(v[1]));
        }
        for (n, c, v) in fair_of(p, ind_as) {
            push(&mut l, n, c, both(*v));
        }
        if goodwill > 0 {
            push(&mut l, "Goodwill on consolidation", h.goodwill, both(goodwill));
        } else {
            push(&mut l, "Capital reserve on consolidation", h.reserve, both(goodwill));
        }
        push(&mut l, "Non-controlling interests", h.nci, both(-nci_day));
        off_cost(&mut l);
        let tied = l.iter().map(|x| x.cy).sum::<Paise>() == 0;
        proofs.push(Proof {
            label: format!("{}: goodwill", p.name),
            ok: tied,
            says: format!("Cost {} and the share of others {} less net assets {} give {}", show(cost), show(nci_day), show(bought), show(goodwill)),
        });
        entry(
            format!("buy:{}", p.id),
            format!("Investment in {} against its equity", p.name),
            format!("Equity of {} on {} set against the cost of the investment", p.name, p.acquired),
            l,
            vec![
                ("Cost of the investment".into(), both(cost)),
                ("Net assets on the day it joined".into(), both(bought)),
                ("Share of others in them".into(), both(nci_day)),
                (if goodwill >= 0 { "Goodwill" } else { "Capital reserve" }.into(), both(goodwill.abs())),
            ],
        );

        // For the notes: goodwill at the start of each year, bought in it, and moved with the rate.
        let joined_in = |y: usize| day(&p.acquired).is_ok_and(|d| d <= ends[y] && d > ends[y + 1]);
        let mut gw = [[0; 2]; 3];
        if goodwill > 0 {
            gw[1] = [0, 1].map(|y| if joined_in(y) { goodwill } else { 0 });
            gw[0] = [0, 1].map(|y| if joined_in(y) { 0 } else { in_year(y, goodwill) });
        }
        let mut theirs = [[0; 2]; 3];

        // ---- goodwill of a foreign entity follows the closing rate (Ind AS 21, paragraph 47)
        if ind_as && foreign(p) && goodwill > 0 {
            if let (Some(then), Some(now)) = (rate(&p.rates.date), rate(&p.rates.close)) {
                let to = |r: i128| ((i128::from(goodwill) * r + then / 2) / then) as Paise - goodwill;
                let last = rate(&p.rates.close_last).unwrap_or(then);
                let first = if u.when[1] == When::Whole && day(&p.acquired) != Ok(ends[2]) { rate(&p.rates.before) } else { Some(then) };
                if first.is_none() {
                    out.needs.push(Need { part: p.id, field: "before", says: format!("{}: the closing rate at the start of last year, for its goodwill", p.name) });
                }
                let lifted = [to(now), in_year(1, to(last))];
                let open = [lifted[1], in_year(1, to(first.unwrap_or(then)))];
                for y in 0..2 {
                    gw[2][y] = lifted[y] - open[y];
                    gw[0][y] += if gw[0][y] == 0 { 0 } else { open[y] };
                }
                let mut l = Vec::new();
                push(&mut l, "Goodwill on consolidation", h.goodwill, lifted);
                push(&mut l, "Exchange differences on translation, brought forward", h.fctr, less(open));
                push(&mut l, "Exchange differences on translation, for the year", OCI_FCTR, [open[0] - lifted[0], open[1] - lifted[1]]);
                entry(
                    format!("rate:{}", p.id),
                    format!("Goodwill of {} at the closing rate", p.name),
                    format!("Goodwill on {} is an asset of the foreign entity and follows its currency", p.name),
                    l,
                    vec![("Goodwill at the closing rate".into(), [goodwill + lifted[0], in_year(1, goodwill + lifted[1])])],
                );
                move_cash(cash_line(h.goodwill).unwrap_or(BOUGHT), "cf.oci", lifted[0] - lifted[1], "Goodwill abroad at the closing rate", "A change in the rate moves no cash");
            }
        }

        // ---- the share of others in what came after
        let kept = inside.get(&p.id).copied().unwrap_or_default();
        if u.nci > 0 {
            let part = |v: Paise| times(v, u.nci);
            let mut l = Vec::new();
            let mut work: Vec<(String, [Paise; 2])> = vec![("Share on the day it joined".into(), both(nci_day))];
            let mut open = both(nci_day);
            for c in u.cells.iter().filter(|c| fund(&c.code)) {
                let since = [0, 1].map(|y| in_year(y, -c.inr[y] - u.at(&c.name)[1]));
                if !u.acquired.is_empty() && CAPITAL.contains(&c.code.as_str()) && since.iter().zip(u.when).any(|(v, w)| *v != 0 && w != When::Out) {
                    out.refused.push(format!("{}: its share capital changed after it joined the group. That is not consolidated in this version", p.name));
                }
                let v = since.map(part);
                l.push(u.line(c, v[0], v[1]));
                open = [open[0] + v[0], open[1] + v[1]];
            }
            let to = surplus_of(u);
            let held_back = [part(kept[1]), part(kept[2])];
            push(&mut l, &to.0, &to.1, less(held_back));
            open = [open[0] - held_back[0], open[1] - held_back[1]];
            let result = [0, 1].map(|y| u.result(y, "PL") - (kept[y] - kept[y + 1]));
            let mut profit = [0, 1].map(|y| if u.when[y] == When::Out { 0 } else { p.pref[y] + part(result[y] - p.pref[y]) });
            let mut others = [0; 2];
            for c in u.cells.iter().filter(|c| is(&c.code, "OCI")) {
                let to = if head(&c.code).is_some_and(|m| m.cf_class == "TAX") { reserve_for_tax(&c.code, &live) } else { reserve_for(&c.code) };
                let v = [part(-c.inr[0]), part(-c.inr[1])];
                push(&mut l, &format!("Share of others in {}", head(to).map_or("other comprehensive income".into(), |m| m.sub_heading.to_lowercase())), nci_of(to), v);
                others = [others[0] + v[0], others[1] + v[1]];
            }
            if !ind_as {
                // AS 21: losses beyond the interest of the minority are borne by the owners.
                for y in 0..2 {
                    let start = open[y].max(0);
                    let v = if y == 0 { [start - open[0], 0] } else { [0, start - open[1]] };
                    push(&mut l, &to.0, &to.1, v);
                    let end = (open[y] + profit[y]).max(0);
                    profit[y] = end - start;
                    open[y] = start;
                }
            }
            push(&mut l, "Share of others in the profit for the year", h.nci_profit, profit);
            let nci_close = [0, 1].map(|y| open[y] + profit[y] + others[y]);
            theirs = [nci_close, profit, others];
            let total = [l.iter().map(|x| x.cy).sum::<Paise>(), l.iter().map(|x| x.py).sum::<Paise>()];
            push(&mut l, "Non-controlling interests", h.nci, less(total));
            l.retain(|x| (x.cy, x.py) != (0, 0));
            work.push(("Share of reserves since then, at the start".into(), [0, 1].map(|y| open[y] - both(nci_day)[y])));
            work.push(("Share of the profit for the year".into(), profit));
            work.push(("Share of other comprehensive income".into(), others));
            work.push(("Share of others at the end".into(), nci_close));
            let whole = u.equity(0) + fair_of(p, ind_as).iter().map(|f| f.2).sum::<Paise>() - kept[0];
            let want = part(whole) + (nci_day - part(bought)) + p.pref[0] - part(p.pref[0]);
            let slack = u.cells.len() as i64 + 3;
            let ok = (want - nci_close[0]).abs() <= slack || !ind_as && want <= 0 && nci_close[0] == 0;
            proofs.push(Proof {
                label: format!("{}: share of others", p.name),
                ok,
                says: if ok {
                    format!("{} is their share of the net assets at the end", show(nci_close[0]))
                } else {
                    format!("The ledger holds {}, their share of the net assets is {}", show(nci_close[0]), show(want))
                },
            });
            entry(
                format!("nci:{}", p.id),
                format!("Share of others in {}", p.name),
                format!("Share of non-controlling interests in reserves and result of {} since it joined", p.name),
                l,
                work,
            );
        }

        // ---- cash flow: a business bought this year, and exchange rates
        let early = u.when[1] != When::Out;
        let joined = "Business bought this year";
        if !early {
            for (_, c, v) in &u.start {
                if let Some(line) = cash_line(c) {
                    move_cash(line, BOUGHT, v[1], joined, "Its balances came with the purchase and were not paid one by one");
                }
            }
            for (_, c, v) in fair_of(p, ind_as) {
                if let Some(line) = cash_line(c) {
                    move_cash(line, BOUGHT, *v, joined, "Its balances came with the purchase and were not paid one by one");
                }
            }
            move_cash(BOUGHT, NCI_LINE, nci_day, joined, "The share of others came with the purchase");
            let line = cash_line(if goodwill > 0 { h.goodwill } else { h.reserve }).unwrap_or(BOUGHT);
            move_cash(line, BOUGHT, goodwill, joined, "Goodwill is part of the price");
        }
        if foreign(p) {
            let (what, why) = ("Exchange rates", "A change in the rate moves no cash (Ind AS 7, paragraph 25; AS 3, paragraph 25)");
            let average = rate(&p.rates.average).unwrap_or(ONE);
            for c in u.cells.iter().filter(|c| is(&c.code, "BS") && !fund(&c.code)) {
                let first = if early { [c.own[1], c.inr[1]] } else { u.start.iter().find(|s| s.0 == c.name && s.1 == c.code).map_or([0, 0], |s| s.2) };
                let moved = c.inr[0] - first[1] - times(c.own[0] - first[0], average);
                if Master::find(&c.code).is_some_and(is_cash) {
                    *by_rate.entry(p.name.clone()).or_insert(0) += moved;
                }
                if let Some(line) = cash_line(&c.code) {
                    move_cash(line, FX, moved, what, why);
                }
            }
            // The other side is the reserve, or other comprehensive income under Ind AS.
            let bal = |c: &str, y: usize| u.cells.iter().filter(|x| x.code == c).map(|x| x.inr[y]).sum::<Paise>();
            let gain = if ind_as { -bal(OCI_FCTR, 0) } else { bal(h.fctr, 1) - bal(h.fctr, 0) };
            let theirs = if ind_as { 0 } else { times(-bal(h.fctr, 0), u.nci) - times(-bal(h.fctr, 1), u.nci) };
            move_cash(FX, if ind_as { "cf.oci" } else { "cf.fin.dividends" }, gain - theirs, what, why);
            move_cash(FX, NCI_LINE, theirs, what, why);
        }
        let own = |v: Paise| v - times(v, u.nci);
        let mut s = shown(p, [0, 1].map(|y| own(u.equity(y))), [0, 1].map(|y| own(u.result(y, "PL"))), [0, 1].map(|y| own(u.result(y, "OCI"))));
        if u.nci > 0 {
            s.others = percent_text(u.nci);
            s.nci = theirs;
        }
        s.goodwill = gw;
        out.shown.push(s);
    }
    out.shown.insert(0, shown(p0.p, [0, 1].map(|y| p0.equity(y)), [0, 1].map(|y| p0.result(y, "PL")), [0, 1].map(|y| p0.result(y, "OCI"))));
    for e in &out.entries {
        let t = e.lines.iter().fold([0; 2], |a, l| [a[0] + l.cy, a[1] + l.py]);
        if t != [0, 0] {
            out.needs.push(Need {
                part: 0,
                field: "entry",
                says: format!("\"{}\" does not balance: {} this year, {} last year. Look at the cost and the equity on the day", e.title, show(t[0]), show(t[1])),
            });
        }
    }
    out.proofs.extend(proofs);
    out.needs.splice(0..0, needs);
    // Several ledgers can wait for the same fact. It is asked for once.
    let mut asked = std::collections::BTreeSet::new();
    out.needs.retain(|n| asked.insert(n.says.clone()));
    out.flows = flows;
    out.sums.retain(|s| (s.cy, s.py) != (0, 0) || s.off != [0, 0]);
    out.cells = units.into_iter().flat_map(|u| u.cells).filter(|c| c.inr != [0, 0] || c.own != [0, 0]).collect();
    for s in &mut out.shown {
        let of: Vec<&Cell> = out.cells.iter().filter(|c| parts[c.part].name == s.name).collect();
        s.size = size(&of);
        // What the rate alone changed is no cash flow.
        s.size[2] -= by_rate.get(&s.name).copied().unwrap_or(0);
        if !of.is_empty() {
            s.own = own_sheet(&of);
        }
    }
    out
}

fn shown(p: &Part, net: [Paise; 2], profit: [Paise; 2], oci: [Paise; 2]) -> Shown {
    let last = if p.share_last.trim().is_empty() { &p.share } else { &p.share_last };
    Shown {
        name: p.name.clone(),
        relation: p.relation,
        country: p.country.clone(),
        share: p.share.trim_end_matches('%').trim().into(),
        share_last: last.trim_end_matches('%').trim().into(),
        net,
        profit,
        oci,
        cin: p.cin.trim().into(),
        audited: p.audited.clone(),
        auditor: p.auditor.trim().into(),
        caro: p.caro.trim().into(),
        activity: p.activity.trim().into(),
        control: p.control.trim().into(),
        ..Shown::default()
    }
}

/// Billionths as a percentage: 20, or 33.33.
fn percent_text(v: i128) -> String {
    let one = ONE;
    let n = (v * 1_000_000 + one / 2) / one;
    let t = format!("{}.{:04}", n / 10_000, n % 10_000);
    t.trim_end_matches('0').trim_end_matches('.').into()
}

/// The balance sheet and the result of one entity in rupees, as `Shown::own` keeps them.
fn own_sheet(cells: &[&Cell]) -> [[Paise; 2]; 7] {
    let line = |c: &Cell| Master::find(&c.code);
    let sum = |f: &dyn Fn(&crate::master::MasterLine) -> bool, k: i64| [0, 1].map(|y| k * cells.iter().filter(|c| line(c).is_some_and(f)).map(|c| c.inr[y]).sum::<Paise>());
    let now = |m: &crate::master::MasterLine| m.current == Some(true) || m.group.to_lowercase().starts_with("current");
    let asset = |m: &crate::master::MasterLine| m.statement == "BS" && m.side.as_deref() == Some("ASSETS");
    let debt = |m: &crate::master::MasterLine| m.statement == "BS" && !asset(m) && !m.is_fund();
    let income = |m: &crate::master::MasterLine| m.statement == "PL" && ["revenue from operations", "other income"].iter().any(|h| m.heading.to_lowercase().contains(h));
    [
        sum(&|m| asset(m) && now(m), 1),
        sum(&|m| asset(m) && !now(m), 1),
        sum(&|m| debt(m) && now(m), -1),
        sum(&|m| debt(m) && !now(m), -1),
        sum(&income, -1),
        sum(&|m| m.statement == "PL", -1),
        sum(&|m| m.statement == "OCI", -1),
    ]
}

fn is_cash(m: &crate::master::MasterLine) -> bool {
    m.statement == "BS" && m.code.contains("_AS") && m.heading.to_lowercase().starts_with("cash and")
}

/// Assets, income and the movement in cash of one entity in rupees, as it comes into the group.
fn size(cells: &[&Cell]) -> [Paise; 3] {
    let line = |c: &Cell| Master::find(&c.code);
    let sum = |f: &dyn Fn(&crate::master::MasterLine) -> bool, y: usize| cells.iter().filter(|c| line(c).is_some_and(f)).map(|c| c.inr[y]).sum::<Paise>();
    let income = |m: &crate::master::MasterLine| m.statement == "PL" && ["revenue from operations", "other income"].iter().any(|h| m.heading.to_lowercase().contains(h));
    [sum(&|m| m.statement == "BS" && m.code.contains("_AS"), 0), -sum(&income, 0), sum(&is_cash, 0) - sum(&is_cash, 1)]
}
