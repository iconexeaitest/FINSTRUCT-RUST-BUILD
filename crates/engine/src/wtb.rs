//! The working trial balance: the sixteen columns the office works with, for every format. Only the list behind the
//! mapping differs from one format to another.
use crate::books::Books;
use crate::cashflow;
use crate::master::{Master, MasterLine};
use crate::money::Paise;
use serde::Serialize;

pub const COLUMNS: [&str; 16] = [
    "REF CODE",
    "BS / PL",
    "Sch III GROUP",
    "SUB-GROUP",
    "HEADING",
    "Sub-Heading (MAPPING)",
    "Name as per Books (TB)",
    "Opening Balance",
    "Debit Transactions",
    "Credit Transactions",
    "Closing Bal (Book)",
    "Adj Debit",
    "Adj Credit",
    "FINAL CLOSING (CY)",
    "Prev Year Figure",
    "CFS classification",
];

/// The classes a person may put in the last column.
pub const CLASSES: [&str; 5] = ["Operating", "Investing", "Financing", "Cash", "Non-cash"];

#[derive(Clone, Debug, Default, Serialize)]
pub struct WtbRow {
    /// `None` for a ledger that only an entry of ours carries.
    pub id: Option<i64>,
    pub code: String,
    pub ref_code: String,
    pub statement: String,
    pub group: String,
    pub sub_group: String,
    pub heading: String,
    pub sub: String,
    pub name: String,
    pub open: Option<Paise>,
    pub dr: Option<Paise>,
    pub cr: Option<Paise>,
    pub book: Paise,
    /// Adjustments of the file, then of the posted entries.
    pub file_adj: [Paise; 2],
    pub our_adj: [Paise; 2],
    pub fin: Paise,
    /// Last year in the file, and with the regrouping of last year's figures.
    pub file_py: Paise,
    pub py: Paise,
    pub flow: String,
}

pub fn class_name(c: &str) -> &'static str {
    match c {
        "operating" => "Operating",
        "investing" => "Investing",
        "financing" => "Financing",
        "cash" => "Cash",
        _ => "Non-cash",
    }
}

/// What the mapping alone decides about a line: columns A to F and the usual class.
pub fn head_cells(master: &Master, m: &MasterLine) -> [String; 7] {
    [
        master.ref_code(m).to_string(),
        if m.statement == "OCI" { "OCI".into() } else { m.statement.clone() },
        m.group.clone(),
        m.heading.clone(),
        m.sub_heading.clone(),
        m.full_name(),
        class_name(cashflow::flow_for(m).class).into(),
    ]
}

pub fn rows(b: &Books) -> Vec<WtbRow> {
    let master = Master::of(b.format);
    let make = |code: &str, name: &str, flow: Option<&str>| {
        let [ref_code, statement, group, sub_group, heading, sub, usual] = master.get(code).map(|m| head_cells(master, m)).unwrap_or_default();
        WtbRow {
            id: None,
            code: code.into(),
            ref_code,
            statement,
            group,
            sub_group,
            heading,
            sub,
            name: name.into(),
            open: None,
            dr: None,
            cr: None,
            book: 0,
            file_adj: [0; 2],
            our_adj: [0; 2],
            fin: 0,
            file_py: 0,
            py: 0,
            flow: flow.map_or(usual, |f| class_name(f).into()),
        }
    };
    let mut out: Vec<WtbRow> = Vec::new();
    for l in &b.ledgers {
        let flow = cashflow::flow_in(b, l).map(|f| f.class);
        let mut r = make(&l.code, &l.name, flow);
        let m = l.moves;
        (r.id, r.open, r.dr, r.cr, r.file_adj) = (Some(l.id), m.open, m.dr, m.cr, [m.adj_dr, m.adj_cr]);
        (r.book, r.fin, r.file_py, r.py) = (l.cy - m.adj_dr + m.adj_cr, l.cy, l.py, l.py);
        out.push(r);
    }
    for x in b.entries.iter().flat_map(|e| &e.lines) {
        // Where two ledgers share a name and head, the entries go with the first, as in `Books::with_entries`.
        let at = out.iter().position(|r| r.name == x.name && r.code == x.code).unwrap_or_else(|| {
            out.push(make(&x.code, &x.name, None));
            out.len() - 1
        });
        let r = &mut out[at];
        r.our_adj[usize::from(x.cy < 0)] += x.cy.abs();
        r.fin += x.cy;
        r.py += x.py;
    }
    // A ledger that only an entry of ours carries stood at nil in the books.
    let [no_open, no_moves] = lacks(&out);
    for r in out.iter_mut().filter(|r| r.id.is_none()) {
        (r.open, r.dr, r.cr) = ((!no_open).then_some(0), (!no_moves).then_some(0), (!no_moves).then_some(0));
    }
    out
}

/// What the client's trial balance did not hold: opening balances, movements of the year.
pub fn lacks(rows: &[WtbRow]) -> [bool; 2] {
    let any = !rows.is_empty();
    [any && rows.iter().all(|r| r.open.is_none()), any && rows.iter().all(|r| r.dr.is_none() && r.cr.is_none())]
}

/// The same in words, for the screen and the files.
pub fn lacks_text(rows: &[WtbRow]) -> Option<&'static str> {
    match lacks(rows) {
        [true, true] => Some("The trial balance brought in holds no opening balances and no transactions, so those columns are blank"),
        [true, false] => Some("The trial balance brought in holds no opening balances, so that column is blank"),
        [false, true] => Some("The trial balance brought in holds no debit and credit transactions, so those columns are blank"),
        _ => None,
    }
}

/// Whether opening balance and transactions lead to the closing balance in the books. Nothing is said where the file
/// gave neither.
pub fn leads(r: &WtbRow) -> bool {
    (r.open.is_none() && r.dr.is_none() && r.cr.is_none()) || r.open.unwrap_or(0) + r.dr.unwrap_or(0) - r.cr.unwrap_or(0) == r.book
}

/// Totals of the money columns H to O.
pub fn totals(rows: &[WtbRow]) -> [Paise; 8] {
    rows.iter().fold([0; 8], |t, r| {
        let v = [r.open.unwrap_or(0), r.dr.unwrap_or(0), r.cr.unwrap_or(0), r.book, r.file_adj[0] + r.our_adj[0], r.file_adj[1] + r.our_adj[1], r.fin, r.py];
        std::array::from_fn(|i| t[i] + v[i])
    })
}
