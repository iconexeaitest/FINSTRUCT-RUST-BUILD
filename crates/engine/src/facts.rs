//! Facts a trial balance cannot hold. Each is asked for, never estimated.
use crate::books::Books;
use crate::disclosures;
use crate::master::{Format, Master};
use crate::money::{parse_amount, show, Paise};
use crate::notes::{Cell, Col};
use crate::statements::{taxed_apart, Line, Pack, RowKind, Term};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Amount,
    Count,
    Text,
}

#[derive(Clone, Debug, Serialize)]
pub struct Ask {
    pub key: String,
    pub label: String,
    pub why: String,
    pub kind: Kind,
    pub group: &'static str,
    pub value: Option<String>,
    pub problem: Option<String>,
    /// Asked, but the year can be signed without it.
    pub optional: bool,
    /// The answer is not what last year's column of the trial balance gives. Last year's signed statements
    /// may have grouped an item in another way, so a reason settles it.
    pub differs: bool,
}

impl Ask {
    pub fn open(&self) -> bool {
        !self.optional && (self.value.is_none() || self.problem.is_some())
    }
}

/// Turns what a person typed into the stored form, or says what is wrong with it.
pub fn clean(kind: Kind, text: &str) -> Result<String, String> {
    let t = text.trim();
    match kind {
        Kind::Text if t.is_empty() => Err("Write the answer, or say that it does not apply".into()),
        Kind::Text => Ok(t.chars().take(4000).collect()),
        Kind::Amount if t.is_empty() => Err("Enter an amount. For nil, enter 0".into()),
        Kind::Amount => parse_amount(t).map(|v| v.to_string()),
        Kind::Count => t.replace(',', "").parse::<i64>().ok().filter(|v| *v >= 0).map(|v| v.to_string()).ok_or_else(|| "Enter a whole number".into()),
    }
}

/// What last year's column of the trial balance gives for a cash flow line made only of income and expenses.
/// Lines that need the balances of the year before cannot be worked out, so they give nothing.
fn from_last_column(books: &Books, l: &Line) -> Option<Paise> {
    let by = books.by_code();
    let mut sum = None;
    for t in l.terms.iter().filter(|t| **t != Term::Reclass) {
        let v = match t {
            Term::Code { code, prev: false, k } if Master::find(code).is_some_and(|m| m.statement != "BS") => k * by.get(code.as_str()).map_or(0, |v| v[1]),
            Term::Item { id, prev: false, k } => k * books.with_entries(*id)[1],
            _ => return None,
        };
        sum = Some(sum.unwrap_or(0) + v);
    }
    sum
}

/// Every fact this year needs, with its answer where there is one.
pub fn asks(books: &Books, pack: &Pack) -> Vec<Ask> {
    let mut out = Vec::new();
    let mut add = |key: &str, label: &str, why: &str, kind: Kind, group: &'static str| {
        out.push(Ask { key: key.into(), label: label.into(), why: why.into(), kind, group, value: books.facts.get(key).cloned(), problem: None, optional: false, differs: false });
    };
    let ind_as = books.format == Format::Div2;
    let company = books.format.is_company();
    let standard = if ind_as { "Ind AS 1 needs it in words" } else { "AS 1 needs it in words" };
    if books.no_last_year() {
        add(
            "py.none",
            "Why there are no figures for last year",
            "The trial balance has none. Import one that has them, or say, for example, that this is the first year",
            Kind::Text,
            "Last year",
        );
    }
    add(
        "note.corporate",
        if company { "Note 1: corporate information" } else { "Note 1: about the entity" },
        if ind_as {
            "Schedule III and Ind AS 1 need it in words"
        } else if books.section8() {
            "What it does, where, and its licence under section 8 of the Companies Act, 2013"
        } else {
            "What it does, where, and under which law it is set up"
        },
        Kind::Text,
        "Notes",
    );
    add("note.policies", if ind_as { "Note 2: material accounting policies" } else { "Note 2: significant accounting policies" }, standard, Kind::Text, "Notes");
    if company {
        add("note.shares", "Equity share capital: rights attached to the shares", "From the articles of association", Kind::Text, "Notes");
    }
    add("note.contingent", "Contingent liabilities and commitments", "Not in a trial balance. Say nil if there are none", Kind::Text, "Notes");
    if books.new_layout() {
        for (key, office, number) in books.who_signs() {
            let first = key == "sign.first";
            let label = if company {
                ["Who signs: first director", "Who signs: second director", "Who signs: chief financial officer", "Who signs: company secretary"]
                    [books.who_signs().iter().position(|s| s.0 == key).unwrap_or(0)]
                .to_string()
            } else {
                format!("Who signs: {}{}", office.to_lowercase(), if first { "" } else { ", second" })
            };
            let why = format!(
                "Name, office{}, with commas between them. {}",
                if number.is_empty() { String::new() } else { format!(", {}", number.trim_end_matches(':')) },
                if first { "Printed under the signature" } else { "Write None where there is nobody" }
            );
            add(key, &label, &why, Kind::Text, "Who signs");
        }
        if pack.cfs.get("cf.inv.ppe-sold").is_some() {
            add(
                crate::cashflow::SOLD_FOR,
                "Money received for fixed assets sold, this year",
                "The books show a result on sale. Purchases and sales are shown apart in the cash flow",
                Kind::Amount,
                "Cash flow",
            );
        }
    }
    if company {
        add("eps.shares.cy", "Weighted average equity shares, this year", "Needed for earnings per share", Kind::Count, "Earnings per share");
        add("eps.shares.py", "Weighted average equity shares, last year", "Needed for earnings per share", Kind::Count, "Earnings per share");
    }
    for s in [&pack.cfs, &pack.soce].into_iter().filter(|s| s.id != "cf" || books.cash_flow_left_out().is_none()) {
        let group = if s.id == "cf" { "Last year's cash flow" } else { "Last year's opening equity" };
        let mut head = "";
        for l in &s.lines {
            if l.kind == RowKind::Group {
                head = &l.label;
            }
            if l.py_fact {
                let label = if s.id == "cf" { l.label.clone() } else { format!("{head}: opening balance last year") };
                add(&format!("py:{}", l.key), &label, "From last year's signed statements", Kind::Amount, group);
            }
        }
    }
    let by = books.by_code();
    let live = |c: &str| by.get(c).is_some_and(|v| *v != [0, 0]);
    let master = Master::div2();
    for (_, item, _) in taxed_apart(&live) {
        for (y, when) in [("cy", "this year"), ("py", "last year")] {
            let label = format!("Tax on: {}, {when}", master.get(item).map_or(item, |m| &m.sub_heading));
            add(
                &format!("ocitax.{item}.{y}"),
                &label,
                "One tax ledger covers several items. A charge is positive. The rest stays in retained earnings",
                Kind::Amount,
                "Other comprehensive income",
            );
        }
    }
    for (ask, line, v) in out.iter_mut().filter_map(|a| pack.cfs.get(a.key.strip_prefix("py:")?).and_then(|l| Some((a, l, from_last_column(books, l)?)))) {
        ask.differs = line.py.is_some_and(|p| p != v);
        ask.why =
            format!("From last year's signed statements. Last year's column of the trial balance gives {}{}", show(v), if ask.differs { ". Check which is right" } else { "" });
    }
    // Two sources for one figure: a person corrects it, or says why last year's statements show another one.
    let apart: Vec<Ask> = out
        .iter()
        .filter(|a| a.differs)
        .map(|a| {
            let key = format!("why.{}", a.key);
            Ask {
                label: format!("{}: why it differs from the trial balance", a.label),
                why: "Correct the figure, or give the reason, such as a regrouping in last year's statements".into(),
                kind: Kind::Text,
                group: a.group,
                value: books.facts.get(&key).cloned(),
                problem: None,
                optional: false,
                differs: false,
                key,
            }
        })
        .collect();
    out.extend(apart);
    let asked: Vec<String> = out.iter().map(|a| a.key.clone()).collect();
    let mut may = |key: &str, label: &str, why: &str, group: &'static str| {
        out.push(Ask {
            key: key.into(),
            label: label.into(),
            why: why.into(),
            kind: Kind::Amount,
            group,
            value: books.facts.get(key).cloned(),
            problem: None,
            optional: true,
            differs: false,
        });
    };
    for (y, when) in [("cy", "this year"), ("py", "last year")].into_iter().filter(|_| ind_as) {
        may(
            &format!("dividend.{y}"),
            &format!("Dividends paid, {when}"),
            "Shown on its own line in the statement of changes in equity. Leave it empty if there was none",
            "If there were any",
        );
    }
    for key in ["cf.noncash", "cf.inv.acquisitions"].into_iter().filter(|_| books.cash_flow_left_out().is_none()) {
        if let Some(l) = pack.cfs.get(key).filter(|l| !l.py_fact || books.facts.contains_key(&format!("py:{key}"))) {
            if !asked.contains(&format!("py:{key}")) {
                may(&format!("py:{key}"), &format!("{}, last year", l.label), "From last year's signed cash flow. Leave it empty if there was none", "If there were any");
            }
        }
    }
    for (id, says) in apart_in_notes(books, pack) {
        let key = format!("why.{id}");
        out.push(Ask {
            label: "Two parts of the statements differ".into(),
            why: format!("{says}. Correct one of them, or give the reason"),
            kind: Kind::Text,
            group: "Statements and notes",
            value: books.facts.get(&key).cloned(),
            problem: None,
            optional: false,
            differs: false,
            key,
        });
    }
    out
}

/// The same matter told twice, in a statement and in a note, with two amounts. Nothing is worked out from it: a person
/// corrects one of them or says why both stand.
fn apart_in_notes(books: &Books, pack: &Pack) -> Vec<(String, String)> {
    let cells: Vec<(&str, Paise)> =
        pack.notes.iter().flat_map(|n| &n.tables).filter(|t| t.left_out.is_none()).flat_map(|t| t.figures()).filter_map(|f| Some((f.2.key.as_str(), f.2.cy?))).collect();
    let cell = |key: &str| cells.iter().find(|c| c.0 == key).map(|c| c.1);
    let flow = |key: &str| pack.cfs.get(key).filter(|_| books.cash_flow_left_out().is_none());
    let last = |key: &str| flow(key).and_then(|l| l.py);
    let mut out = Vec::new();
    let mut add = |id: &'static str, a: Option<Paise>, b: Option<Paise>, all: bool, says: &dyn Fn(&str, &str) -> String| {
        if let (Some(a), Some(b)) = (a, b) {
            if if all { a != b } else { (a == 0) != (b == 0) } {
                out.push((id.to_string(), says(&show(a), &show(b))));
            }
        }
    };
    // Bought and sold in the notes is not the cash paid, so only nil against an amount is asked about.
    let moved: Vec<Paise> = cells
        .iter()
        .filter(|(k, _)| ["t.ppe.", "t.intangible.", "t.property."].iter().any(|t| k.starts_with(t)) && (k.contains(".add1.") || k.contains(".less1.")))
        .map(|c| c.1.abs())
        .collect();
    let moved = (!moved.is_empty()).then(|| moved.iter().sum());
    add("ppe-last", last("cf.inv.ppe"), moved, false, &|a, b| {
        format!("Last year's cash flow has {a} for fixed assets bought and sold. The notes show additions and disposals of {b} last year")
    });
    add("finance-last", last("cf.finance-costs"), last("cf.fin.costs"), false, &|a, b| {
        format!("Last year's cash flow adds back finance costs of {a}, and shows {b} as finance costs paid")
    });
    let paid = |code: &str| cell(&format!("t.receipts.{code}.1")).map(|v| -v);
    for code in ["AO_RP009", "TR_RP012"] {
        add("rp-assets-last", last("cf.inv.ppe"), paid(code), true, &|a, b| {
            format!("Last year's cash flow has {a} for fixed assets. Last year's receipts and payments account has {b}")
        });
    }
    let expense = |y: usize| -> Option<Paise> { flow("cf.credit-loss").and_then(|l| if y == 0 { l.cy } else { l.py }) };
    for (y, id, when) in [(0, "losses-now", "this year"), (1, "losses-last", "last year")] {
        add(id, expense(y), cell(&format!("t.losses.charge.{y}")), true, &|a, b| {
            format!("The allowance for credit loss charged {when} is {a} in the statement of profit and loss. The movement in the note shows {b}")
        });
    }
    let partners = cell("t.partners.total.1").zip(cell("t.partners.total.5")).map(|(brought, taken)| brought - taken);
    add("partners-cash", flow("cf.fin.funds").and_then(|l| l.cy), partners, true, &|a, b| {
        let what =
            if books.new_layout() { "Remuneration credited to partners is not cash: move it" } else { "Remuneration and interest credited to partners are not cash: move them" };
        format!("The cash flow has {a} as capital introduced less drawings. The partners' accounts show {b}. {what} on F3, Moves between lines, to the line for items without cash")
    });
    if books.new_layout() {
        let before = cell("t.partners1.total.1").zip(cell("t.partners1.total.5")).map(|(brought, taken)| brought - taken);
        if let (Some(a), Some(b)) = (last("cf.fin.funds"), before) {
            if a != b {
                out.push((
                    "partners-cash-last".into(),
                    format!("Last year's cash flow has {} as capital introduced less drawings. The partners' accounts of last year show {}", show(a), show(b)),
                ));
            }
        }
        out.extend(crate::more::apart(books, pack));
    }
    out
}

/// Tables that wait for client records and are otherwise in order. An office may choose to sign with some of these blank.
pub fn blank_tables(pack: &Pack) -> usize {
    pack.notes.iter().flat_map(|n| &n.tables).filter(|t| t.open() && t.problem.is_none()).count()
}

/// What stops a signature when blank placeholders are allowed: open facts, and tables that do not agree.
pub fn must_close(asks: &[Ask], pack: &Pack) -> Vec<String> {
    let mut rest = pack.clone();
    for t in rest.notes.iter_mut().flat_map(|n| &mut n.tables).filter(|t| t.problem.is_none()) {
        t.needed = 0;
    }
    still_open(asks, &rest)
}

/// Everything still to be given: the facts, then the tables of the notes.
pub fn still_open(asks: &[Ask], pack: &Pack) -> Vec<String> {
    let facts = asks.iter().filter(|a| a.open()).map(|a| a.problem.clone().unwrap_or_else(|| a.label.clone()));
    let tables = pack.notes.iter().flat_map(|n| n.tables.iter().map(move |t| (n, t))).filter(|(_, t)| t.open());
    facts.chain(tables.map(|(n, t)| format!("Note {}, {}{}", n.note.unwrap_or(0), t.title, t.problem.as_ref().map_or(String::new(), |p| format!(": {p}"))))).collect()
}

/// A fact in a note table: its kind, if the table asks for it. `list.` keys hold rows and `skip:` keys a reason. A cell may ask for words.
pub fn table_fact(pack: &Pack, key: &str) -> Option<TableFact> {
    let tables = || pack.notes.iter().flat_map(|n| &n.tables);
    // The name of a table that the office adds itself.
    if key.strip_prefix("custom.").and_then(|n| n.parse().ok()).is_some_and(|n| (1..=disclosures::CUSTOM).contains(&n)) {
        return Some(TableFact::Reason);
    }
    if let Some(id) = key.strip_prefix("skip:") {
        return tables().find(|t| t.id == id).map(|_| TableFact::Reason);
    }
    if let Some(l) = tables().filter_map(|t| t.list.as_ref()).find(|l| l.key == key) {
        return Some(TableFact::Rows(l.cols.iter().map(|c| c.1).collect()));
    }
    if tables().flat_map(|t| &t.rows).flat_map(|r| &r.cells).any(|c| matches!(c, Cell::Words { fact, .. } if fact == key)) {
        return Some(TableFact::Reason);
    }
    tables().flat_map(|t| t.figures()).find(|f| f.4.is_some_and(|k| k == key)).map(|f| TableFact::Figure { count: f.3 })
}

pub enum TableFact {
    Figure { count: bool },
    Rows(Vec<Col>),
    Reason,
}

impl TableFact {
    pub fn clean(&self, text: &str) -> Result<String, String> {
        let cell = |col: Col, t: &str| match col {
            Col::Text => Ok(t.trim().chars().take(200).collect()),
            _ => clean(if col == Col::Count { Kind::Count } else { Kind::Amount }, if t.trim().is_empty() { "0" } else { t }),
        };
        match self {
            TableFact::Reason => clean(Kind::Text, text),
            // Shares bought back make the number negative.
            TableFact::Figure { count: true } if text.trim().starts_with(['-', '(']) => {
                clean(Kind::Count, text.trim().trim_start_matches(['-', '(']).trim_end_matches(')')).map(|v| format!("-{v}"))
            }
            TableFact::Figure { count } => clean(if *count { Kind::Count } else { Kind::Amount }, text),
            TableFact::Rows(cols) => {
                let mut rows = Vec::new();
                for l in text.lines().filter(|l| l.split('|').any(|c| !c.trim().is_empty())).take(200) {
                    let parts: Vec<&str> = l.split('|').collect();
                    let name = parts[0].trim();
                    if name.is_empty() || parts.len() != cols.len() + 1 {
                        return Err("Each row needs a name and its figures".into());
                    }
                    let figures = cols.iter().zip(&parts[1..]).map(|(c, t)| cell(*c, t)).collect::<Result<Vec<_>, _>>()?;
                    rows.push(format!("{}|{}", name.chars().take(200).collect::<String>(), figures.join("|")));
                }
                if rows.is_empty() {
                    return Err("Enter at least one row, or leave the table out with a reason".into());
                }
                Ok(rows.join("\n"))
            }
        }
    }
}
