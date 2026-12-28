//! Note tables in the layouts that listed companies publish: movements, ageing, share capital and the like.
//! A cell is built from the trial balance where it can be. A cell the trial balance cannot fill is asked for and
//! stays marked as needed. Where the parts must add up to a balance, a tie says so; nothing is worked backwards.
use crate::books::Books;
use crate::disclosures;
use crate::master::{Master, MasterLine};
use crate::money::Paise;
use crate::statements::{code, code_prev, line, line_prev, Line, RowKind, Sheet, Term};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Cell {
    Blank,
    /// Words from a list a person wrote.
    Text {
        text: String,
    },
    /// Words a person enters in this cell. `need` keeps the table open while they are missing.
    Words {
        fact: String,
        text: Option<String>,
        need: bool,
    },
    /// A percentage or a ratio worked out from other cells: `–` while they are unknown, `n/a` over nil.
    Calc {
        #[serde(skip)]
        how: How,
        text: String,
    },
    /// `count` is a number of shares, not an amount. `fact` is set when a person enters it.
    Figure {
        line: Line,
        count: bool,
        fact: Option<String>,
    },
}

/// How a `Calc` cell is worked out. The names are keys of other cells.
#[derive(Clone, Debug)]
pub enum How {
    /// A part of a whole, in percent.
    Share { over: String, under: String },
    /// One amount over another, as a number of times.
    Times { over: String, under: String },
    /// Rupees for each share. A loss is not made smaller by shares that may still be issued: then it is what `basic` gives.
    Each { over: String, under: String, basic: Option<String> },
    /// The change from one amount to another, in percent of the earlier one.
    Change { now: String, was: String },
    /// The change between the first two ratios of the row, in percent of the second.
    Drift,
}

/// What a column of a list holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Col {
    Amount,
    Count,
    Text,
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub label: String,
    pub kind: RowKind,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Table {
    /// Stays the same when note numbers change, because facts are kept under it.
    pub id: String,
    pub title: String,
    pub cols: Vec<String>,
    pub rows: Vec<Row>,
    /// Each must come to nil once everything is entered.
    #[serde(skip)]
    pub ties: Vec<Line>,
    /// The columns of a list a person writes, such as shareholders: a name, then figures.
    pub list: Option<List>,
    /// Why a person left the table out.
    pub left_out: Option<String>,
    pub problem: Option<String>,
    /// A tie that is out by no more than the last printed digit. Shown, and it does not stop signing.
    pub rounding: Option<String>,
    pub needed: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct List {
    pub key: String,
    /// The columns after the name.
    pub cols: Vec<(String, Col)>,
    /// How many rows a person gave. They come first; what follows them is worked out.
    pub rows: usize,
}

impl Table {
    pub fn open(&self) -> bool {
        self.left_out.is_none() && (self.needed > 0 || self.problem.is_some())
    }
    pub fn figures(&self) -> impl Iterator<Item = (&Row, usize, &Line, bool, Option<&String>)> {
        self.rows.iter().flat_map(|r| {
            r.cells.iter().enumerate().filter_map(move |(i, c)| match c {
                Cell::Figure { line, count, fact } => Some((r, i, line, *count, fact.as_ref())),
                _ => None,
            })
        })
    }
}

/// Reads a list a person wrote: one row to a line, cells separated by `|`.
pub fn list_rows(text: &str) -> Vec<(String, Vec<i64>)> {
    list_words(text).into_iter().map(|(n, v)| (n, v.iter().map(|v| v.parse().unwrap_or(0)).collect())).collect()
}

/// The same with every cell as it was written.
pub fn list_words(text: &str) -> Vec<(String, Vec<String>)> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.split('|').map(String::from);
            Some((p.next()?, p.collect()))
        })
        .collect()
}

pub(crate) struct Make {
    pub(crate) t: Table,
}

impl Make {
    pub(crate) fn new(books: &Books, id: &str, title: &str, cols: Vec<String>) -> Self {
        let left_out = books.facts.get(&format!("skip:{id}")).cloned();
        Make { t: Table { id: id.into(), title: title.into(), cols, rows: vec![], ties: vec![], list: None, left_out, problem: None, rounding: None, needed: 0 } }
    }
    pub(crate) fn key(&self, row: &str, col: &str) -> String {
        format!("t.{}.{row}.{col}", self.t.id)
    }
    pub(crate) fn line(&self, row: &str, col: &str, terms: Vec<Term>) -> Line {
        cell_line(self.key(row, col), terms)
    }
    pub(crate) fn known(&self, row: &str, col: &str, terms: Vec<Term>) -> Cell {
        figure(&self.key(row, col), terms)
    }
    pub(crate) fn need(&self, row: &str, col: &str) -> Cell {
        entered(&self.key(row, col))
    }
    /// Nil until a person enters it. Only for a row most companies do not have, in a table that a tie covers.
    pub(crate) fn may(&self, row: &str, col: &str) -> Cell {
        let key = self.key(row, col);
        Cell::Figure { line: self.line(row, col, vec![Term::Fact { cy: key.clone(), py: key.clone(), k: 1, need: false }]), count: false, fact: Some(key) }
    }
    /// Words a person enters.
    pub(crate) fn words(&self, b: &Books, row: &str, col: &str, need: bool) -> Cell {
        let fact = self.key(row, col);
        Cell::Words { text: b.facts.get(&fact).cloned(), fact, need }
    }
    pub(crate) fn count(c: Cell) -> Cell {
        match c {
            Cell::Figure { line, fact, .. } => Cell::Figure { line, count: true, fact },
            c => c,
        }
    }
    pub(crate) fn head(&mut self, label: &str) {
        self.t.rows.push(Row { label: label.into(), kind: RowKind::Group, cells: vec![] });
    }
    pub(crate) fn row(&mut self, kind: RowKind, label: &str, cells: Vec<Cell>) {
        self.t.rows.push(Row { label: label.into(), kind, cells });
    }
    pub(crate) fn tie(&mut self, label: &str, terms: Vec<Term>) {
        let mut l = self.line("tie", &self.t.ties.len().to_string(), terms);
        l.label = label.into();
        self.t.ties.push(l);
    }
    /// Refers to a cell of this table.
    pub(crate) fn at(&self, row: &str, col: &str, k: i64) -> Term {
        line(self.key(row, col), k)
    }
}

fn cell_line(key: String, terms: Vec<Term>) -> Line {
    Line { key, label: String::new(), kind: RowKind::Line, note: None, terms, py_fact: false, cy: None, py: None }
}

/// A cell worked out from the books or from other cells.
pub(crate) fn figure(key: &str, terms: Vec<Term>) -> Cell {
    Cell::Figure { line: cell_line(key.into(), terms), count: false, fact: None }
}

/// A cell a person has to enter.
pub(crate) fn entered(key: &str) -> Cell {
    Cell::Figure { line: cell_line(key.into(), vec![Term::Fact { cy: key.into(), py: key.into(), k: 1, need: true }]), count: false, fact: Some(key.into()) }
}

/// The balance of these codes, this year or last, with the side a statement shows.
pub(crate) fn balance(codes: &[&str], y: usize, k: i64) -> Vec<Term> {
    codes.iter().map(|c| if y == 0 { code(c, k) } else { code_prev(c, k) }).collect()
}

pub(crate) const RECEIVABLE_AGES: [&str; 6] = ["Not due", "Less than 6 months", "6 months to 1 year", "1 to 2 years", "2 to 3 years", "More than 3 years"];
pub(crate) const PAYABLE_AGES: [&str; 6] = ["Unbilled", "Not due", "Less than 1 year", "1 to 2 years", "2 to 3 years", "More than 3 years"];
const PROJECT_AGES: [&str; 4] = ["Less than 1 year", "1 to 2 years", "2 to 3 years", "More than 3 years"];

/// The tables that belong to each note, by the note's title.
pub fn tables(b: &Books, live: &dyn Fn(&str) -> bool, sheet: &Sheet, soce: &Sheet) -> Vec<Table> {
    let year = [b.year_end, b.year_end - 1];
    let two = |as_at: bool| if as_at { at_ends(b) } else { for_years(b) };
    let any = |codes: &[&str]| codes.iter().any(|c| live(c));
    let mut out = Vec::new();
    if let Some(g) = &b.group {
        match sheet.title.as_str() {
            "Goodwill" => out.extend(crate::more::goodwill(b, g)),
            "Investments accounted for using the equity method" => out.push(crate::more::equity_method(b, g)),
            "Non-controlling interests" => out.push(crate::more::others(b, g)),
            _ => {}
        }
    }
    match sheet.title.as_str() {
        "Property, plant and equipment" => out.extend(movement(b, live, "ppe", "Property, Plant and Equipment", "IA_AS008", "IA_PL023")),
        "Right-of-use assets" => out.extend(movement(b, live, "rou", "Right-of-use assets", "IA_AS010", "IA_PL024")),
        "Investment property" => out.extend(movement(b, live, "property", "Investment property", "IA_AS013", "IA_PL025")),
        "Other intangible assets" => out.extend(movement(b, live, "intangible", "Other intangible assets", "IA_AS018", "IA_PL026")),
        "Capital work-in-progress" => out.push(projects(b, "cwip", "Ageing of capital work-in-progress", "IA_AS011")),
        "Intangible assets under development" => out.push(projects(b, "development", "Ageing of intangible assets under development", "IA_AS019")),
        "Trade receivables" => {
            let good = ["IA_AS074", "IA_AS025", "IA_AS041", "IA_AS042", "IA_AS057"];
            let parts: [(&str, &str, &[&str]); 3] = [
                ("good", "Considered good", &good),
                ("risk", "Significant increase in credit risk", &["IA_AS075", "IA_AS043"]),
                ("impaired", "Credit impaired", &["IA_AS076", "IA_AS044"]),
            ];
            for (y, end) in year.iter().enumerate() {
                out.push(ageing(
                    b,
                    live,
                    &format!("receivables{y}"),
                    &format!("Ageing from the due date of payment, before the allowance, 31 March {end}"),
                    &RECEIVABLE_AGES,
                    y,
                    1,
                    &parts,
                    ["Undisputed trade receivables", "Disputed trade receivables"],
                ));
            }
        }
        "Trade payables" => {
            let small = ["IA_EL023", "IA_EL037"];
            let parts: [(&str, &str, &[&str]); 2] = [("mse", "Micro and small enterprises", &small), ("others", "Others", &["IA_EL024", "IA_EL038"])];
            for (y, end) in year.iter().enumerate() {
                out.push(ageing(
                    b,
                    live,
                    &format!("payables{y}"),
                    &format!("Ageing from the due date of payment, 31 March {end}"),
                    &PAYABLE_AGES,
                    y,
                    -1,
                    &parts,
                    ["Undisputed trade payables", "Disputed trade payables"],
                ));
            }
            if any(&small) {
                out.push(msmed(b, &small));
            }
        }
        "Equity share capital" => out.extend(shares(b, year, "IA_EL001")),
        "Borrowings" => out.push(disclosures::terms(b, &disclosures::Heads::div2().debt)),
        "Other equity" => {
            let mut m = Make::new(b, "reserves", "Movement in each reserve", two(false));
            for l in soce.lines.iter().filter(|l| !l.key.starts_with("soce.total.") && !["soce.IA_EL001.", "soce.IA_EL052.", "soce.IA_GE001."].iter().any(|k| l.key.starts_with(k)))
            {
                if l.kind == RowKind::Group {
                    m.head(&l.label);
                    continue;
                }
                let name = l.key.trim_start_matches("soce.");
                let cells = (0..2).map(|y| m.known(name, &y.to_string(), vec![if y == 0 { line(&l.key, 1) } else { line_prev(&l.key, 1) }])).collect();
                m.row(l.kind, &l.label, cells);
            }
            // The two capital lines carry their own note, and the closing group is the total of the statement.
            let last = m.t.rows.iter().rposition(|r| r.kind != RowKind::Group).map_or(0, |i| i + 1);
            m.t.rows.truncate(last);
            let own = |r: &Row| !["Equity share capital", "Instruments entirely equity in nature", "Non-controlling interests"].contains(&r.label.as_str());
            m.t.rows.retain(|r| r.kind != RowKind::Group || own(r));
            out.push(m.t);
        }
        "Cost of materials consumed" => {
            let mut m = Make::new(b, "materials", "Cost of materials consumed", two(false));
            let open = vec![m.known("open", "0", balance(&["IA_AS035"], 1, 1)), m.need("open", "1")];
            m.row(RowKind::Line, "Opening stock", open);
            let buy = vec![m.need("buy", "0"), m.need("buy", "1")];
            m.row(RowKind::Line, "Add: purchases", buy);
            let close = (0..2).map(|y| m.known("close", &y.to_string(), balance(&["IA_AS035"], y, -1))).collect();
            m.row(RowKind::Line, "Less: closing stock", close);
            let total = (0..2).map(|y| m.known("total", &y.to_string(), balance(&["IA_PL010"], y, 1))).collect();
            m.row(RowKind::Total, "Cost of materials consumed", total);
            sums_to(&mut m, &["open", "buy", "close"], "total", 2, "Opening stock, purchases and closing stock do not come to the cost of materials");
            out.push(m.t);
        }
        t if t.starts_with("Changes in inventories") => {
            let kinds: Vec<(&str, &str)> =
                [("IA_AS037", "Finished goods"), ("IA_AS036", "Work-in-progress"), ("IA_AS038", "Stock-in-trade")].into_iter().filter(|k| live(k.0)).collect();
            if !kinds.is_empty() {
                let mut m = Make::new(b, "inventories", "Changes by kind of inventory", two(false));
                m.head("Opening stock");
                for (c, label) in &kinds {
                    let cells = vec![m.known(&format!("open-{c}"), "0", balance(&[c], 1, 1)), m.need(&format!("open-{c}"), "1")];
                    m.row(RowKind::Line, label, cells);
                }
                let added = [("acquired", "Add: stock that came with an acquired business"), ("trial", "Add: stock from trial run production")];
                for (k, label) in added {
                    let cells = ["0", "1"].map(|y| m.may(k, y)).into();
                    m.row(RowKind::Line, label, cells);
                }
                m.head("Closing stock");
                for (c, label) in &kinds {
                    let cells = (0..2).map(|y| m.known(&format!("close-{c}"), &y.to_string(), balance(&[c], y, -1))).collect();
                    m.row(RowKind::Line, label, cells);
                }
                let total = (0..2).map(|y| m.known("total", &y.to_string(), balance(&["IA_PL012", "IA_PL013"], y, 1))).collect();
                m.row(RowKind::Total, "Net (increase) / decrease", total);
                let rows: Vec<String> = kinds.iter().flat_map(|k| [format!("open-{}", k.0), format!("close-{}", k.0)]).chain(added.iter().map(|a| a.0.to_string())).collect();
                sums_to(
                    &mut m,
                    &rows.iter().map(String::as_str).collect::<Vec<_>>(),
                    "total",
                    2,
                    "The change by kind does not come to the change in the statement of profit and loss",
                );
                out.push(m.t);
            }
        }
        "Other expenses" => {
            for (id, title, c, rows) in [
                ("repairs", "Repairs and maintenance", "IA_PL029", &[("plant", "Plant and machinery"), ("buildings", "Buildings"), ("others", "Others")][..]),
                (
                    "auditor",
                    "Payments to the auditor",
                    "IA_PL034",
                    &[("audit", "Statutory audit"), ("tax", "Tax audit"), ("other", "Other services"), ("expenses", "Reimbursement of expenses")][..],
                ),
            ] {
                if live(c) {
                    let mut m = Make::new(b, id, title, two(false));
                    for (k, label) in rows {
                        let cells = (0..2).map(|y| m.need(k, &y.to_string())).collect();
                        m.row(RowKind::Line, label, cells);
                    }
                    let total = (0..2).map(|y| m.known("total", &y.to_string(), balance(&[c], y, 1))).collect();
                    m.row(RowKind::Total, "Total", total);
                    sums_to(&mut m, &rows.iter().map(|r| r.0).collect::<Vec<_>>(), "total", 2, &format!("The parts do not come to {}", title.to_lowercase()));
                    out.push(m.t);
                }
            }
            if live("IA_PL035") {
                out.push(csr(b, "IA_PL035"));
            }
            if b.new_layout() {
                out.extend(crate::more::sundry(b, live));
            }
        }
        "Tax expense" => {
            let mut m = Make::new(b, "tax", "Tax expense reconciled with profit before tax", two(false));
            let pbt = vec![m.known("pbt", "0", vec![line("pl.pbt", 1)]), m.known("pbt", "1", vec![line_prev("pl.pbt", 1)])];
            m.row(RowKind::Subtotal, "Profit / (loss) before tax", pbt);
            for (k, label) in [
                ("rate", "Tax at the applicable rate"),
                ("disallowed", "Expenses that are not deductible"),
                ("exempt", "Income not taxed, or taxed at another rate"),
                ("other", "Other items"),
            ] {
                let cells = (0..2).map(|y| m.need(k, &y.to_string())).collect();
                m.row(RowKind::Line, label, cells);
            }
            let earlier = (0..2).map(|y| m.known("earlier", &y.to_string(), balance(&["IA_PL044"], y, 1))).collect();
            m.row(RowKind::Line, "Tax relating to earlier years", earlier);
            let oci = (0..2).map(|y| m.may("oci", &y.to_string())).collect();
            m.row(RowKind::Line, "Less: tax on other comprehensive income, if counted above", oci);
            let total = (0..2).map(|y| m.known("total", &y.to_string(), balance(&["IA_PL042", "IA_PL043", "IA_PL058", "IA_PL044"], y, 1))).collect();
            m.row(RowKind::Total, "Tax expense", total);
            for y in ["0", "1"] {
                let mut t: Vec<Term> = ["rate", "disallowed", "exempt", "other", "earlier"].iter().map(|r| m.at(r, y, 1)).collect();
                t.extend([m.at("oci", y, -1), m.at("total", y, -1)]);
                m.tie("The items do not come to the tax expense", t);
            }
            out.push(m.t);
        }
        "Deferred tax liabilities (net)" | "Deferred tax assets (net)" => {
            let k = if sheet.title.contains("assets") { 1 } else { -1 };
            let codes: &[&str] = if k == 1 { &["IA_AS030", "IA_AS081"] } else { &["IA_EL029"] };
            // The expense belongs to one side only when the other holds nothing.
            let alone = !(any(&["IA_AS030", "IA_AS081"]) && live("IA_EL029"));
            out.extend(deferred(b, k, codes, &["IA_PL043", "IA_PL058"], Some(&["IA_OC005", "IA_OC009"]), alone));
        }
        _ => {}
    }
    out
}

/// Deferred tax by item. From version 4.1 the charge must agree with the books (`more::apart` asks about the
/// tax on other comprehensive income, which can be current tax), and an Ind AS company gives last year's movement too (Ind AS 12, paragraph 81(g)).
pub(crate) fn deferred(b: &Books, k: i64, codes: &[&str], charge: &[&str], oci: Option<&[&str]>, alone: bool) -> Vec<Table> {
    let id = if k == 1 { "dta" } else { "dtl" };
    let years = if b.new_layout() && oci.is_some() && !b.no_last_year() { 2 } else { 1 };
    let mut out = Vec::new();
    for y in 0..years {
        let end = b.year_end - y as i32;
        let mut cols = vec![format!("1 April {}", end - 1), "Profit and loss".into()];
        cols.extend(oci.map(|_| "Other comprehensive income".to_string()));
        cols.push(format!("31 March {end}"));
        let last = cols.len() - 1;
        let title = if y == 0 { "Movement by item, this year" } else { "Movement by item, last year" };
        let mut m = Make::new(b, &if y == 0 { id.to_string() } else { format!("{id}1") }, title, cols.clone());
        let key = format!("list.{}", m.t.id);
        let rows = b.facts.get(&key).map(|t| list_rows(t)).unwrap_or_default();
        for (n, (name, v)) in rows.iter().enumerate() {
            let r = n.to_string();
            let mut cells: Vec<Cell> = (0..last).map(|c| m.known(&r, &c.to_string(), vec![Term::Fixed { amount: v.get(c).copied().unwrap_or(0) }])).collect();
            cells.push(m.known(&r, &last.to_string(), (0..last).map(|c| m.at(&r, &c.to_string(), 1)).collect()));
            m.row(RowKind::Line, name, cells);
        }
        let all = |m: &Make, c: usize| -> Vec<Term> { (0..rows.len()).map(|r| m.at(&r.to_string(), &c.to_string(), 1)).collect() };
        let total = (0..=last)
            .map(|c| {
                let terms = match c {
                    0 if y == 0 => balance(codes, 1, k),
                    c if c == last => balance(codes, y, k),
                    c => all(&m, c),
                };
                m.known("total", &c.to_string(), terms)
            })
            .collect();
        m.row(RowKind::Total, "Total", total);
        if !rows.is_empty() {
            for c in [0, last].into_iter().filter(|c| y == 0 || *c == last) {
                let mut t = all(&m, c);
                t.push(m.at("total", &c.to_string(), -1));
                let says = match (c, y) {
                    (0, _) => "The opening amounts do not come to last year's balance",
                    (_, 0) => "The closing amounts do not come to this year's balance",
                    _ => "The closing amounts do not come to last year's balance",
                };
                m.tie(says, t);
            }
            // A charge raises a liability and lowers an asset.
            if b.new_layout() && alone && !charge.is_empty() {
                let mut t = all(&m, 1);
                t.extend(balance(charge, y, k));
                m.tie("The charge does not come to the deferred tax in profit and loss", t);
            }
        }
        m.t.list = Some(List { key, rows: rows.len(), cols: cols[..last].iter().map(|c| (c.clone(), Col::Amount)).collect() });
        out.push(m.t);
    }
    out
}

pub(crate) fn at_ends(b: &Books) -> Vec<String> {
    [b.year_end, b.year_end - 1].map(|y| format!("As at 31 March {y}")).into()
}

pub(crate) fn for_years(b: &Books) -> Vec<String> {
    [b.year_end, b.year_end - 1].map(|y| format!("Year ended 31 March {y}")).into()
}

/// What the MSMED Act, 2006 asks to be shown.
pub(crate) fn msmed(b: &Books, small: &[&str]) -> Table {
    let mut m = Make::new(b, "msmed", "Dues to micro and small enterprises, MSMED Act, 2006", at_ends(b));
    // A format without a head for these dues asks for them.
    let cells = (0..2).map(|y| if small.is_empty() { m.need("payables", &y.to_string()) } else { m.known("payables", &y.to_string(), balance(small, y, -1)) }).collect();
    m.row(RowKind::Line, if small.is_empty() { "Principal in sundry creditors" } else { "Principal in trade payables" }, cells);
    let cells = (0..2).map(|y| m.need("outside", &y.to_string())).collect();
    m.row(RowKind::Line, "Principal in other liabilities, such as dues for capital goods", cells);
    let cells = ["0", "1"].map(|y| m.known("principal", y, vec![m.at("payables", y, 1), m.at("outside", y, 1)])).into();
    m.row(RowKind::Subtotal, "Principal amount remaining unpaid at the year end", cells);
    for (k, label) in [
        ("interest", "Interest due on the above and remaining unpaid"),
        ("late", "Principal paid beyond the appointed day during the year"),
        ("paid", "Interest paid on such payments, section 16"),
        ("delay", "Interest due for delay in payments already made"),
        ("accrued", "Interest accrued and remaining unpaid at the year end"),
        ("further", "Further interest due in later years until it is paid"),
    ] {
        let cells = (0..2).map(|y| m.need(k, &y.to_string())).collect();
        m.row(RowKind::Line, label, cells);
    }
    m.t
}

pub(crate) fn csr(b: &Books, charged: &str) -> Table {
    let mut m = Make::new(b, "csr", "Corporate social responsibility, section 135", for_years(b));
    for (k, label) in [
        ("required", "Amount required to be spent during the year"),
        ("spent", "Amount spent during the year"),
        ("short", "Shortfall at the end of the year"),
        ("before", "Total of previous years' shortfall"),
    ] {
        let cells = (0..2).map(|y| m.need(k, &y.to_string())).collect();
        m.row(RowKind::Line, label, cells);
        if k == "required" {
            let cells = (0..2).map(|y| m.known("charged", &y.to_string(), balance(&[charged], y, 1))).collect();
            m.row(RowKind::Line, "Amount charged to profit and loss", cells);
        }
    }
    if b.new_layout() {
        for (k, label) in [("nature", "Nature of the activities"), ("reason", "Shortfall: reason")] {
            let cells = (0..2).map(|y| m.words(b, k, &y.to_string(), true)).collect();
            m.row(RowKind::Line, label, cells);
        }
    }
    m.t
}

/// Rows that must add up to the total, in every column.
fn sums_to(m: &mut Make, rows: &[&str], total: &str, cols: usize, says: &str) {
    for c in 0..cols {
        let c = c.to_string();
        let mut t: Vec<Term> = rows.iter().map(|r| m.at(r, &c, 1)).collect();
        t.push(m.at(total, &c, -1));
        m.tie(says, t);
    }
}

/// Asset classes across; gross amount, depreciation and net amount down, for both years.
pub(crate) fn movement(b: &Books, live: &dyn Fn(&str) -> bool, id: &str, heading: &str, contra: &str, charge: &str) -> Option<Table> {
    let classes: Vec<&MasterLine> = Master::of(b.format).statement("BS").filter(|m| m.heading == heading && m.code != contra && live(&m.code)).collect();
    if classes.is_empty() {
        return None;
    }
    let one = classes.len() == 1;
    let mut cols: Vec<String> = classes.iter().map(|m| if m.needs_nature() { "Others".into() } else { m.sub_heading.clone() }).collect();
    if !one {
        cols.push("Total".into());
    }
    let mut m = Make::new(b, id, "Movement in the gross and net amounts", cols);
    let policies = b.facts.get("note.policies").map(|t| t.to_lowercase()).unwrap_or_default();
    let depletes = ["quarr", "landfill", "deplet", "mining"].iter().any(|w| policies.contains(w));
    let y = b.year_end;
    // A row whose total is known from the trial balance keeps that total, and the classes must come to it.
    let put = |m: &mut Make, key: &str, kind: RowKind, label: &str, cell: &dyn Fn(&Make, &str) -> Cell, total: Option<Vec<Term>>| {
        let mut cells: Vec<Cell> = classes.iter().map(|c| cell(m, &c.code)).collect();
        let sum: Vec<Term> = classes.iter().map(|c| m.at(key, &c.code, 1)).collect();
        match total {
            Some(t) if one => {
                let mut t: Vec<Term> = t.into_iter().map(Term::negated).collect();
                t.extend(sum);
                m.tie(&format!("{label}: does not agree with the books"), t);
            }
            Some(t) => {
                cells.push(m.known(key, "total", t));
                let mut t = sum;
                t.push(m.at(key, "total", -1));
                m.tie(&format!("{label}: the classes do not come to the total in the books"), t);
            }
            None if !one => cells.push(m.known(key, "total", sum)),
            None => {}
        }
        m.row(kind, label, cells);
    };
    m.head("Gross carrying amount");
    let need = |k: &'static str| move |m: &Make, c: &str| m.need(k, c);
    put(&mut m, "gross0", RowKind::Subtotal, &format!("As at 1 April {}", y - 2), &need("gross0"), None);
    for (n, end) in [(1, y - 1), (2, y)] {
        let (add, less, gross, before) = (format!("add{n}"), format!("less{n}"), format!("gross{n}"), format!("gross{}", n - 1));
        put(&mut m, &add, RowKind::Line, "Additions", &|m, c| m.need(&add, c), None);
        // In a group the assets of a business that was bought stand apart from what was bought one by one (Ind AS 16,
        // paragraph 73(e)(iii); Schedule III).
        let with = format!("with{n}");
        if b.group.is_some() {
            put(&mut m, &with, RowKind::Line, "Acquired with a business", &|m, c| m.may(&with, c), None);
        }
        put(&mut m, &less, RowKind::Line, "Disposals and transfers", &|m, c| m.need(&less, c), None);
        put(&mut m, &gross, RowKind::Subtotal, &format!("As at 31 March {end}"), &|m, c| m.known(&gross, c, balance(&[c], 2 - n, 1)), None);
        for c in &classes {
            let mut t = vec![m.at(&before, &c.code, 1), m.at(&add, &c.code, 1), m.at(&less, &c.code, -1), m.at(&gross, &c.code, -1)];
            if b.group.is_some() {
                t.push(m.at(&with, &c.code, 1));
            }
            let hint = "If the books keep the asset at its written down value, draft an entry on M2 that shows cost and accumulated depreciation apart";
            m.tie(&format!("{}: the movement does not come to the balance at 31 March {end}. {hint}", c.sub_heading), t);
        }
    }
    m.head(if id == "intangible" { "Accumulated amortisation" } else { "Accumulated depreciation" });
    put(&mut m, "dep0", RowKind::Subtotal, &format!("As at 1 April {}", y - 2), &need("dep0"), None);
    for (n, end) in [(1, y - 1), (2, y)] {
        let (add, less, dep, before) = (format!("charge{n}"), format!("back{n}"), format!("dep{n}"), format!("dep{}", n - 1));
        put(&mut m, &add, RowKind::Line, "Charge for the year", &|m, c| m.need(&add, c), Some(balance(&[charge], 2 - n, 1)));
        put(&mut m, &less, RowKind::Line, "Disposals and transfers", &|m, c| m.need(&less, c), None);
        for c in classes.iter().filter(|_| !depletes) {
            let name = c.sub_heading.to_lowercase();
            if name.contains("land") && !["lease", "building", "improve"].iter().any(|w| name.contains(w)) {
                let hint = "Leave its charge nil, or say in the accounting policies that it is a quarry or a landfill";
                let t = vec![m.at(&add, &c.code, 1)];
                m.tie(&format!("{}: land that is owned is not depreciated. {hint}", c.sub_heading), t);
            }
        }
        let closing = |m: &Make, c: &str| m.known(&dep, c, vec![m.at(&before, c, 1), m.at(&add, c, 1), m.at(&less, c, -1)]);
        put(&mut m, &dep, RowKind::Subtotal, &format!("As at 31 March {end}"), &closing, Some(balance(&[contra], 2 - n, -1)));
    }
    m.head("Net carrying amount");
    for (n, end) in [(1, y - 1), (2, y)] {
        let (net, gross, dep) = (format!("net{n}"), format!("gross{n}"), format!("dep{n}"));
        let mut cells: Vec<Cell> = classes.iter().map(|c| m.known(&net, &c.code, vec![m.at(&gross, &c.code, 1), m.at(&dep, &c.code, -1)])).collect();
        if !one {
            cells.push(m.known(&net, "total", vec![m.at(&gross, "total", 1), m.at(&dep, "total", -1)]));
        }
        m.row(RowKind::Total, &format!("As at 31 March {end}"), cells);
    }
    Some(m.t)
}

/// Projects in progress and suspended, by age, for both years.
pub(crate) fn projects(b: &Books, id: &str, title: &str, c: &str) -> Table {
    let mut cols: Vec<String> = PROJECT_AGES.iter().map(|c| c.to_string()).collect();
    cols.push("Total".into());
    let mut m = Make::new(b, id, title, cols);
    for y in 0..2 {
        m.head(&format!("As at 31 March {}", b.year_end - y as i32));
        for (k, label) in [("going", "Projects in progress"), ("stopped", "Projects temporarily suspended")] {
            let r = format!("{k}{y}");
            let mut cells: Vec<Cell> = (0..4).map(|a| m.need(&r, &a.to_string())).collect();
            cells.push(m.known(&r, "total", (0..4).map(|a| m.at(&r, &a.to_string(), 1)).collect()));
            m.row(RowKind::Line, label, cells);
        }
        let r = format!("all{y}");
        let mut cells: Vec<Cell> =
            (0..4).map(|a| m.known(&r, &a.to_string(), ["going", "stopped"].iter().map(|k| m.at(&format!("{k}{y}"), &a.to_string(), 1)).collect())).collect();
        cells.push(m.known(&r, "total", balance(&[c], y, 1)));
        m.row(RowKind::Total, "Total", cells);
        let t = vec![m.at(&format!("going{y}"), "total", 1), m.at(&format!("stopped{y}"), "total", 1), m.at(&r, "total", -1)];
        m.tie(&format!("The ageing at 31 March {} does not come to the balance", b.year_end - y as i32), t);
    }
    m.t
}

/// Undisputed and disputed dues by age, for one year.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ageing(
    b: &Books,
    live: &dyn Fn(&str) -> bool,
    id: &str,
    title: &str,
    ages: &[&str; 6],
    y: usize,
    k: i64,
    parts: &[(&str, &str, &[&str])],
    heads: [&str; 2],
) -> Table {
    let mut cols: Vec<String> = ages.iter().map(|c| c.to_string()).collect();
    cols.push("Total".into());
    let mut m = Make::new(b, id, title, cols);
    let has = |codes: &[&str]| codes.iter().any(|c| live(c));
    let mut rows: Vec<String> = Vec::new();
    for (d, head) in heads.iter().enumerate() {
        m.head(head);
        for (p, label, codes) in parts {
            let r = format!("{p}{d}");
            // Nothing in the books of this kind means nothing to age.
            let mut cells: Vec<Cell> = (0..6).map(|a| if has(codes) { m.need(&r, &a.to_string()) } else { m.known(&r, &a.to_string(), vec![]) }).collect();
            cells.push(m.known(&r, "total", (0..6).map(|a| m.at(&r, &a.to_string(), 1)).collect()));
            m.row(RowKind::Line, label, cells);
            rows.push(r);
        }
    }
    let mut cells: Vec<Cell> = (0..6).map(|a| m.known("all", &a.to_string(), rows.iter().map(|r| m.at(r, &a.to_string(), 1)).collect())).collect();
    let every: Vec<&str> = parts.iter().flat_map(|p| p.2).copied().collect();
    cells.push(m.known("all", "total", balance(&every, y, k)));
    m.row(RowKind::Total, "Total", cells);
    for (p, label, codes) in parts.iter().filter(|p| has(p.2)) {
        let mut t = vec![m.at(&format!("{p}0"), "total", 1), m.at(&format!("{p}1"), "total", 1)];
        t.extend(balance(codes, y, -k));
        m.tie(&format!("{label}: the ageing does not come to the balance"), t);
    }
    m.t
}

/// Authorised and issued capital, the reconciliation of shares, holders above 5% and promoters.
pub(crate) fn shares(b: &Books, year: [i32; 2], capital: &str) -> Vec<Table> {
    let cols: Vec<String> = year.iter().flat_map(|y| [format!("Number, {y}"), format!("Amount, {y}")]).collect();
    let mut m = Make::new(b, "shares", "Authorised and issued capital, and shares outstanding", cols);
    let n = |m: &Make, r: &str, y: usize| Make::count(m.need(r, &format!("n{y}")));
    let cells = (0..2).flat_map(|y| [n(&m, "authorised", y), m.need("authorised", &format!("a{y}"))]).collect();
    m.row(RowKind::Line, "Authorised equity shares", cells);
    m.head("Issued, subscribed and fully paid up");
    let opening = (0..2)
        .flat_map(|y| {
            let first = if y == 1 { n(&m, "open", 1) } else { Make::count(m.known("open", "n0", vec![m.at("close", "n1", 1)])) };
            let amount = match (capital, y) {
                ("IA_EL001", 0) => m.known("open", "a0", vec![line("soce.IA_EL001.open", 1)]),
                ("IA_EL001", _) => m.known("open", "a1", vec![line_prev("soce.IA_EL001.open", 1)]),
                // Without a statement of changes in equity, last year's opening amount is asked for here.
                (_, 0) => m.known("open", "a0", balance(&[capital], 1, -1)),
                _ => m.need("open", "a1"),
            };
            [first, amount]
        })
        .collect();
    m.row(RowKind::Line, "Outstanding at the beginning of the year", opening);
    let issued = (0..2).flat_map(|y| [n(&m, "issue", y), m.need("issue", &format!("a{y}"))]).collect();
    m.row(RowKind::Line, "Issued during the year, less bought back", issued);
    let close = (0..2)
        .flat_map(|y| {
            [
                Make::count(m.known("close", &format!("n{y}"), vec![m.at("open", &format!("n{y}"), 1), m.at("issue", &format!("n{y}"), 1)])),
                m.known("close", &format!("a{y}"), balance(&[capital], y, -1)),
            ]
        })
        .collect();
    m.row(RowKind::Total, "Outstanding at the end of the year", close);
    for (y, end) in year.iter().enumerate() {
        let a = format!("a{y}");
        let t = vec![m.at("open", &a, 1), m.at("issue", &a, 1), m.at("close", &a, -1)];
        m.tie(&format!("Share capital: the movement in {end} does not come to the balance"), t);
    }
    let held = |id: &str, title: &str, change: bool| {
        let mut cols: Vec<String> = year.iter().flat_map(|y| [format!("Shares, {y}"), format!("% held, {y}")]).collect();
        if change {
            cols.push("% change in shares".into());
        }
        let mut m = Make::new(b, id, title, cols);
        let key = format!("list.{id}");
        for (r, (name, v)) in b.facts.get(&key).map(|t| list_rows(t)).unwrap_or_default().iter().enumerate() {
            let r = r.to_string();
            let mut cells = Vec::new();
            for y in 0..2 {
                cells.push(Make::count(m.known(&r, &y.to_string(), vec![Term::Fixed { amount: v.get(y).copied().unwrap_or(0) }])));
                cells.push(calc(How::Share { over: m.key(&r, &y.to_string()), under: format!("t.shares.close.n{y}") }));
            }
            if change {
                // Schedule III: the change in the number of shares over the number at the start of the year.
                cells.push(calc(How::Change { now: m.key(&r, "0"), was: m.key(&r, "1") }));
            }
            m.row(RowKind::Line, name, cells);
        }
        m.t.list = Some(List { rows: m.t.rows.iter().filter(|r| r.kind == RowKind::Line).count(), key, cols: year.iter().map(|y| (format!("Shares, {y}"), Col::Count)).collect() });
        m.t
    };
    vec![m.t, held("holders", "Shareholders holding more than 5%", false), held("promoters", "Shares held by promoters", true)]
}

pub(crate) fn calc(how: How) -> Cell {
    Cell::Calc { how, text: "–".into() }
}

/// After the figures are known: ratios and percentages, what is still needed, and what does not tie.
pub(crate) fn settle(tables: &mut [Table], values: &HashMap<String, [Option<Paise>; 2]>, digit: Paise) {
    let at = |k: &str| values.get(k).and_then(|v| v[0]);
    // `None` while a part is unknown, `Some(None)` over nil.
    let over = |a: &str, b: &str| -> Option<Option<f64>> { at(a).zip(at(b)).map(|(a, b)| (b != 0).then(|| a as f64 / b as f64)) };
    let show = |v: Option<Option<f64>>, percent: bool| match v {
        None => "–".to_string(),
        Some(None) => "n/a".into(),
        Some(Some(v)) => {
            let h = (v * if percent { 10_000.0 } else { 100.0 }).round() as i64;
            format!("{}{}{}", if h < 0 { "-" } else { "" }, crate::money::show(h.abs()), if percent { "%" } else { "" })
        }
    };
    for t in tables {
        for r in &mut t.rows {
            let mut seen: Vec<Option<Option<f64>>> = Vec::new();
            let mut large = false;
            for c in &mut r.cells {
                match c {
                    Cell::Figure { line, .. } => line.cy = at(&line.key),
                    Cell::Calc { how: How::Each { over, under, basic }, text } => {
                        let of = |under: &str| at(over).zip(at(under)).filter(|(_, n)| *n > 0).map(|(v, n)| crate::money::div_round(v, n));
                        let v = of(under).map(|v| if v < 0 { basic.as_deref().and_then(of).map_or(v, |b| b.min(v)) } else { v });
                        *text = v.map_or("–".into(), crate::money::show);
                    }
                    Cell::Calc { how, text } => {
                        let (v, percent) = match how {
                            How::Share { over: a, under } => (over(a, under), true),
                            How::Times { over: a, under } => (over(a, under), false),
                            How::Change { now, was } => (over(now, was).map(|v| v.map(|v| v - 1.0)), true),
                            How::Each { .. } => (None, false),
                            How::Drift => {
                                let v = seen.first().copied().flatten().zip(seen.get(1).copied().flatten());
                                let v = v.map(|(a, b)| a.zip(b).filter(|(_, b)| *b != 0.0).map(|(a, b)| (a - b) / b));
                                large = v.flatten().is_some_and(|v| v.abs() > 0.25);
                                (v, true)
                            }
                        };
                        seen.push(v);
                        *text = show(v, percent);
                    }
                    // Schedule III asks for a reason only when a ratio moved by more than a quarter.
                    Cell::Words { need, .. } if !seen.is_empty() => *need = large,
                    _ => {}
                }
            }
        }
        let words = t.rows.iter().flat_map(|r| &r.cells).filter(|c| matches!(c, Cell::Words { text: None, need: true, .. })).count();
        let empty_list = t.list.as_ref().is_some_and(|_| !t.rows.iter().any(|r| r.kind == RowKind::Line));
        t.needed = t.figures().filter(|f| f.4.is_some() && f.2.cy.is_none()).count() + words + usize::from(empty_list);
        let out = |large: bool| {
            let found = t.ties.iter().filter_map(|l| at(&l.key).map(|v| (l, v))).find(|(_, v)| *v != 0 && (v.abs() > digit) == large);
            found.map(|(l, v)| format!("{}. Difference: ₹ {}{}", l.label, crate::money::show(v), if large { "" } else { ", accepted as rounding" }))
        };
        (t.problem, t.rounding) = (out(true), out(false));
    }
}
