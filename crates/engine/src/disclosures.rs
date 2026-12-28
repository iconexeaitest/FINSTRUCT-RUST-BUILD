//! The notes that no line of the statements leads to: leases, employee benefits, financial instruments and risk,
//! related parties and ratios. The books give what they can, a person gives the rest, and ties say what does not agree.
//! A table never refers to a cell of another table, because a person may leave either of them out.
use crate::books::Books;
use crate::master::{Format, Master, MasterLine};
use crate::more;
use crate::notes::{balance, calc, entered, figure, list_words, Cell, Col, How, List, Make, Table};
use crate::statements::{line, line_prev, RowKind, Sheet, Term};
use RowKind::{Line as Plain, Subtotal, Total};

const YEARS: [&str; 2] = ["0", "1"];

/// How many tables of its own a year can add.
pub(crate) const CUSTOM: usize = 20;

/// The balance sheet codes under these headings; `current` keeps one side of the split only.
pub(crate) fn heads(headings: &[&str], current: Option<bool>) -> Vec<&'static str> {
    let hit = |m: &&crate::master::MasterLine| m.statement == "BS" && headings.contains(&m.heading.as_str()) && (current.is_none() || m.current == current);
    Master::div2().lines.iter().filter(hit).map(|m| m.code.as_str()).collect()
}

fn costs(heading: &str) -> Vec<&'static str> {
    Master::div2().statement("PL").filter(|m| m.heading == heading).map(|m| m.code.as_str()).collect()
}

/// The heads that ratios and loan terms are worked out from, by format.
pub(crate) struct Heads {
    current_assets: Vec<&'static str>,
    current_liabilities: Vec<&'static str>,
    pub(crate) debt: Vec<&'static str>,
    /// Borrowings and leases to be paid within the year.
    short: Vec<&'static str>,
    stock: Vec<&'static str>,
    buyers: Vec<&'static str>,
    sellers: Vec<&'static str>,
    invested: Vec<&'static str>,
    sales: Vec<&'static str>,
    finance: Vec<&'static str>,
    wear: Vec<&'static str>,
    sold: Vec<&'static str>,
    exceptional: Vec<&'static str>,
    soft: Vec<&'static str>,
    deferred: Vec<&'static str>,
    /// A statement of changes in equity gives the opening equity; otherwise it is last year's closing.
    changes: bool,
}

impl Heads {
    pub(crate) fn div2() -> Heads {
        let side = |side: &str| -> Vec<&'static str> {
            Master::div2().statement("BS").filter(|m| m.current == Some(true) && m.side.as_deref() == Some(side)).map(|m| m.code.as_str()).collect()
        };
        Heads {
            current_assets: side("ASSETS"),
            current_liabilities: side("EQUITY_LIAB"),
            debt: heads(&["Borrowings"], None),
            short: heads(&["Borrowings", "Lease liabilities"], Some(true)),
            stock: heads(&["Inventories"], None),
            buyers: heads(&["Trade receivables"], None).into_iter().filter(|c| !["IA_AS077", "IA_AS045"].contains(c)).collect(),
            sellers: heads(&["Trade payables"], None),
            invested: [heads(&["Investments"], None), vec!["IA_AS029", "IA_AS048", "IA_AS050"]].concat(),
            sales: costs("Revenue from operations"),
            finance: costs("Finance costs"),
            wear: costs("Depreciation and amortisation expense"),
            sold: vec!["IA_PL007", "IA_PL038"],
            exceptional: vec!["IA_PL041"],
            soft: heads(&["Other intangible assets", "Intangible assets under development"], None),
            deferred: vec!["IA_EL029"],
            changes: true,
        }
    }
    pub(crate) fn div1() -> Heads {
        let m = Master::of(Format::Div1);
        let pick = |want: &dyn Fn(&crate::master::MasterLine) -> bool| -> Vec<&'static str> { m.lines.iter().filter(|l| want(l)).map(|l| l.code.as_str()).collect() };
        let headed = |h: &'static [&'static str]| pick(&|l| h.contains(&l.heading.as_str()));
        Heads {
            current_assets: pick(&|l| l.group == "Current assets"),
            current_liabilities: pick(&|l| l.group == "Current liabilities"),
            debt: Self::plain_debt(Format::Div1),
            short: [headed(&["Short-term borrowings"]), vec!["CO_EL109"]].concat(),
            stock: headed(&["Inventories"]),
            buyers: pick(&|l| l.statement == "BS" && l.cf_class == "OPERATING_WC" && (l.heading == "Trade receivables" || l.sub_heading.contains("trade receivables"))),
            sellers: [headed(&["Trade payables"]), vec!["CO_EL107"]].concat(),
            invested: [headed(&["Non-current investments", "Current investments"]), vec!["CO_AS106", "CO_AS037", "CO_AS108", "CO_AS109"]].concat(),
            sales: headed(&["Revenue from operations"]),
            finance: headed(&["Finance costs"]),
            wear: headed(&["Depreciation and amortisation expense"]),
            sold: vec!["CO_PL007", "CO_PL052"],
            exceptional: headed(&["Exceptional items", "Extraordinary items"]),
            soft: headed(&["Intangible assets", "Intangible assets under development"]),
            deferred: headed(&["Deferred tax liabilities (net)"]),
            changes: false,
        }
    }
    pub(crate) fn plain_debt(format: Format) -> Vec<&'static str> {
        let named = ["Long-term borrowings", "Short-term borrowings", "Secured loans", "Unsecured loans"];
        Master::of(format).statement("BS").filter(|m| named.contains(&m.heading.as_str())).map(|m| m.code.as_str()).collect()
    }
    pub(crate) fn debt_of(format: Format) -> Vec<&'static str> {
        if format == Format::Div2 {
            heads(&["Borrowings"], None)
        } else {
            Self::plain_debt(format)
        }
    }
}

/// Each partner's account through the year. The closing balances must come to the balance sheet.
pub(crate) fn partners(b: &Books, notes: &[String], y: usize) -> Table {
    let cols = ["Opening", "Introduced", "Remuneration", "Interest", "Share of profit", "Withdrawn"];
    let mut all: Vec<String> = cols.map(String::from).into();
    all.push("Closing".into());
    let mut m = Make::new(b, ["partners", "partners1"][y], &format!("Capital and current accounts of each partner, year ended 31 March {}", b.year_end - y as i32), all);
    let key = format!("list.{}", m.t.id);
    let rows = b.facts.get(&key).map(|t| crate::notes::list_rows(t)).unwrap_or_default();
    for (r, (name, v)) in rows.iter().enumerate() {
        let r = r.to_string();
        let mut cells: Vec<Cell> = (0..6).map(|c| m.known(&r, &c.to_string(), vec![Term::Fixed { amount: v.get(c).copied().unwrap_or(0) }])).collect();
        cells.push(m.known(&r, "6", (0..6).map(|c| m.at(&r, &c.to_string(), if c == 5 { -1 } else { 1 })).collect()));
        m.row(Plain, name, cells);
    }
    if !rows.is_empty() {
        let sum = |m: &Make, c: usize| (0..rows.len()).map(|r| m.at(&r.to_string(), &c.to_string(), 1)).collect::<Vec<_>>();
        let cells = (0..7).map(|c| m.known("total", &c.to_string(), sum(&m, c))).collect();
        m.row(Total, "Total", cells);
        let mut t = vec![m.at("total", "6", 1)];
        t.extend(notes.iter().map(|n| if y == 0 { line(n, -1) } else { line_prev(n, -1) }));
        m.tie("The closing balances do not come to the partners' accounts in the balance sheet", t);
    }
    m.t.list = Some(List { key, rows: rows.len(), cols: cols.map(|c| (c.to_string(), Col::Amount)).into() });
    m.t
}

/// Receipts and payments from the cash book. The trial balance gives only the cash at both ends, so every other row is
/// entered, and the account must close at the cash and bank in the balance sheet.
pub(crate) fn receipts(b: &Books) -> Table {
    let master = Master::of(b.format);
    let cash: Vec<&str> = master.lines.iter().filter(|m| m.is_cash()).map(|m| m.code.as_str()).collect();
    let cols = [b.year_end, b.year_end - 1].map(|y| format!("Year ended 31 March {y}")).to_vec();
    let mut m = Make::new(b, "receipts", "Receipts and payments, from the cash book", cols);
    let mut parts: Vec<(&str, i64)> = Vec::new();
    let mut group = "";
    // Only a client with foreign contributions has an account for them.
    let abroad = !b.new_layout() || b.ledgers.iter().any(|l| ["fcra", "foreign contribution"].iter().any(|w| l.name.to_lowercase().contains(w)));
    let caption = |l: &MasterLine| if abroad { l.sub_heading.clone() } else { l.sub_heading.replace(" (including FCRA account)", "") };
    for l in master.statement("RP").filter(|l| !l.new || b.new_layout()) {
        if l.group != group {
            group = &l.group;
            m.head(group);
        }
        if l.cf_class == "CASH" && l.group == "Receipts" {
            let cells = vec![m.known(&l.code, "0", balance(&cash, 1, 1)), m.may(&l.code, "1")];
            m.row(Plain, &caption(l), cells);
            parts.push((&l.code, 1));
        } else if l.cf_class == "CASH" {
            m.books(Subtotal, &l.code, &caption(l), &cash, 1);
            parts.push((&l.code, -1));
        } else {
            m.maybe(&l.code, &l.sub_heading);
            parts.push((&l.code, if l.group == "Receipts" { 1 } else { -1 }));
        }
    }
    m.agree(&parts, "Opening cash and bank, with receipts less payments, does not come to the closing cash and bank");
    m.t
}

/// Rows with one column for each year.
impl Make {
    pub(crate) fn books(&mut self, kind: RowKind, row: &str, label: &str, codes: &[&str], k: i64) {
        let cells = (0..2).map(|y| self.known(row, YEARS[y], balance(codes, y, k))).collect();
        self.row(kind, label, cells);
    }
    pub(crate) fn ask(&mut self, row: &str, label: &str) {
        let cells = YEARS.map(|y| self.need(row, y)).into();
        self.row(Plain, label, cells);
    }
    /// For a row most companies do not have.
    pub(crate) fn maybe(&mut self, row: &str, label: &str) {
        let cells = YEARS.map(|y| self.may(row, y)).into();
        self.row(Plain, label, cells);
    }
    pub(crate) fn sum(&mut self, kind: RowKind, row: &str, label: &str, parts: &[(&str, i64)]) {
        let cells = YEARS.map(|y| self.known(row, y, self.all(y, parts))).into();
        self.row(kind, label, cells);
    }
    /// This year opens with last year's closing row; last year's opening is asked for.
    pub(crate) fn opening(&mut self, row: &str, label: &str, close: &str) {
        let cells = vec![self.known(row, "0", vec![self.at(close, "1", 1)]), self.need(row, "1")];
        self.row(Plain, label, cells);
    }
    fn all(&self, col: &str, parts: &[(&str, i64)]) -> Vec<Term> {
        parts.iter().map(|(r, k)| self.at(r, col, *k)).collect()
    }
    pub(crate) fn agree(&mut self, parts: &[(&str, i64)], says: &str) {
        for y in YEARS {
            let t = self.all(y, parts);
            self.tie(says, t);
        }
    }
}

/// Rows a person writes: a name, then the columns. An amount is known by its place among the amounts. Returns how many rows there are.
pub(crate) fn list(b: &Books, m: &mut Make, text: &[usize]) -> usize {
    let key = format!("list.{}", m.t.id);
    let rows = b.facts.get(&key).map(|t| list_words(t)).unwrap_or_default();
    for (r, (name, v)) in rows.iter().enumerate() {
        let cells = (0..m.t.cols.len())
            .map(|i| {
                let written = v.get(i).cloned().unwrap_or_default();
                if text.contains(&i) {
                    Cell::Text { text: written }
                } else {
                    let place = i - text.iter().filter(|t| **t < i).count();
                    m.known(&r.to_string(), &place.to_string(), vec![Term::Fixed { amount: written.parse().unwrap_or(0) }])
                }
            })
            .collect();
        m.row(Plain, name, cells);
    }
    let cols = m.t.cols.iter().enumerate().map(|(i, c)| (c.clone(), if text.contains(&i) { Col::Text } else { Col::Amount })).collect();
    m.t.list = Some(List { key, cols, rows: rows.len() });
    rows.len()
}

/// The terms of each loan, with the amounts tied to the balance sheet.
pub(crate) fn terms(b: &Books, debt: &[&str]) -> Table {
    let mut cols: Vec<String> = ["Nature", "Interest rate", "Repayment", "Security"].map(String::from).into();
    cols.extend([b.year_end, b.year_end - 1].map(|y| format!("31 March {y}")));
    let mut m = Make::new(b, "terms", "Terms of each loan, by lender", cols);
    let n = list(b, &mut m, &[0, 1, 2, 3]);
    let mut cells = vec![Cell::Blank; 4];
    cells.extend((0..2).map(|y| m.known("total", YEARS[y], balance(debt, y, -1))));
    m.row(Total, "Total borrowings", cells);
    if n > 0 {
        for y in YEARS {
            let mut t: Vec<Term> = (0..n).map(|r| m.at(&r.to_string(), y, 1)).collect();
            t.push(m.at("total", y, -1));
            m.tie("The loans do not come to the borrowings in the balance sheet", t);
        }
    }
    m.t
}

/// A note of its own, with the lines whose heads are in use.
fn note(no: u32, title: &str, live: &dyn Fn(&str) -> bool, lines: &[(&str, &[&str], i64)], total: Option<&str>) -> Sheet {
    let mut s = Sheet::new(&format!("n{no}"), title);
    s.note = Some(no);
    let mut all = vec![];
    for (i, (label, codes, k)) in lines.iter().enumerate().filter(|(_, l)| l.1.iter().any(|c| live(c))) {
        let key = format!("n{no}.d{i}");
        s.add(Plain, &key, label, None, balance(codes, 0, *k));
        all.push(line(key, 1));
    }
    match total {
        Some(label) if !all.is_empty() => s.add(Total, &format!("n{no}.total"), label, None, all),
        _ if all.is_empty() => s.head(RowKind::Group, "Given by the company"),
        _ => {}
    }
    s
}

/// The notes, numbered after `last`.
pub(crate) fn notes(b: &Books, live: &dyn Fn(&str) -> bool, last: u32, flows: &Sheet) -> Vec<Sheet> {
    let ends = [b.year_end, b.year_end - 1];
    let flow = || ends.map(|y| format!("Year ended 31 March {y}")).to_vec();
    let at_end = || ends.map(|y| format!("As at 31 March {y}")).to_vec();
    let mut out: Vec<Sheet> = Vec::new();
    let mut put = |title: &str, lines: &[(&str, &[&str], i64)], total: Option<&str>, tables: Vec<Table>| {
        let mut s = note(last + 1 + out.len() as u32, title, live, lines, total);
        if title == more::CONTINGENT {
            s.lines.clear();
            more::words_only(&mut s);
        }
        s.tables = tables;
        out.push(s);
    };
    let any = |c: &[&str]| c.iter().any(|c| live(c));
    if any(&heads(&["Lease liabilities", "Right-of-use assets"], None)) {
        put(
            "Leases",
            &[
                ("Depreciation on right-of-use assets", &["IA_PL024"], 1),
                ("Interest on lease liabilities", &["IA_PL020"], 1),
                ("Rent for short-term and low-value leases", &["IA_PL028"], 1),
            ],
            Some("Recognised in profit and loss"),
            leases(b, flow(), at_end()),
        );
    }
    if any(&["IA_PL015", "IA_PL016", "IA_OC001"]) {
        put(
            "Gratuity and other employee benefits",
            &[("Contribution to provident and other funds", &["IA_PL015"], 1), ("Gratuity", &["IA_PL016"], 1)],
            Some("Recognised in employee benefits expense"),
            if any(&["IA_PL016", "IA_OC001"]) { gratuity(b, flow(), at_end()) } else { vec![] },
        );
    }
    let (assets, debts) = (instruments(true), instruments(false));
    let codes = |g: &[(&'static str, Vec<&'static str>)]| g.iter().flat_map(|a| a.1.clone()).collect::<Vec<_>>();
    if any(&codes(&assets)) || any(&codes(&debts)) {
        let mut tables: Vec<Table> = (0..2).map(|y| categories(b, live, y, &assets, &debts)).collect();
        if b.new_layout() {
            tables.push(more::near(b));
        }
        put("Financial instruments", &[("Total financial assets", &codes(&assets), 1), ("Total financial liabilities", &codes(&debts), -1)], None, tables);
        let (borrowings, leases, cash) = (heads(&["Borrowings"], None), heads(&["Lease liabilities"], None), heads(&["Cash and cash equivalents"], None));
        let lines: [(&str, &[&str], i64); 3] = [("Borrowings", &borrowings, -1), ("Lease liabilities", &leases, -1), ("Less: cash and cash equivalents", &cash, -1)];
        // From version 4.1 net debt is told once, in the table on capital management.
        let (lines, total) = if b.new_layout() { (&lines[..0], None) } else { (&lines[..], Some("Net debt")) };
        put("Financial risk and capital management", lines, total, risk(b, live, &debts, flow(), at_end()));
    }
    if b.new_layout() {
        put(more::CONTINGENT, &[], None, vec![]);
        put("Earnings per share", &[], None, vec![more::eps(b, live)]);
        put("Revenue from contracts with customers", &[], None, more::contracts(b, live));
        if b.group.is_some() {
            put("Operating segments", &[], None, more::group_segments(b));
        } else {
            put("Operating segments", &[], None, more::segments(b));
        }
        let owed = more::provisions(b, live);
        if !owed.is_empty() {
            put("Provisions other than for employees", &[], None, owed);
        }
        let moved = more::financing(b, live, flows);
        if !moved.is_empty() {
            put("Changes in liabilities from financing", &[], None, moved);
        }
    }
    put(
        "Related party disclosures",
        &[
            ("Investments in subsidiaries, associates and joint ventures", &["IA_AS021"], 1),
            ("Loans to related parties", &["IA_AS026", "IA_AS054"], 1),
            ("Advances to related parties", &["IA_AS082", "IA_AS088"], 1),
            ("Loans from related parties", &["IA_EL020", "IA_EL035"], -1),
        ],
        None,
        parties(b),
    );
    let h = Heads::div2();
    if !b.ratios_left_out() {
        put("Ratios", &[("Current assets", &h.current_assets, 1), ("Less: current liabilities", &h.current_liabilities, 1)], Some("Working capital"), vec![ratios(b, live, &h)]);
    }
    if let Some(g) = &b.group {
        put("Entities in the group and what each brings", &[], None, more::group(b, g));
    }
    if b.new_layout() {
        put("Additional regulatory information", &[], None, vec![more::regulatory(b, live)]);
        put("Approval of the financial statements", &[], None, vec![more::approval(b)]);
    }
    let own = custom(b);
    if !own.is_empty() {
        put("Other disclosures", &[], None, own);
    }
    out
}

fn years(b: &Books, what: &str) -> Vec<String> {
    [b.year_end, b.year_end - 1].map(|y| format!("{what} 31 March {y}")).to_vec()
}

/// Names, dealings and balances of related parties, all entered.
pub(crate) fn parties(b: &Books) -> Vec<Table> {
    let (flow, at_end) = (|| years(b, "Year ended"), || years(b, "As at"));
    let mut tables = Vec::new();
    for (id, title, cols) in [
        ("parties", "Names and relationship", vec!["Relationship".to_string()]),
        ("dealings", "Transactions during the year, in the order entered", [vec!["Nature".to_string()], flow()].concat()),
        ("owed", "Balances at the year end, in the order entered", [vec!["Nature".to_string()], at_end()].concat()),
    ] {
        let mut m = Make::new(b, id, title, cols);
        list(b, &mut m, &[0]);
        tables.push(m.t);
    }
    if b.new_layout() {
        tables.insert(1, more::control(b));
        if b.format == Format::Div2 {
            tables.insert(3, more::pay(b));
        }
    }
    tables
}

/// Tables the entity adds itself.
pub(crate) fn custom(b: &Books) -> Vec<Table> {
    let flow = || years(b, "Year ended");
    (1..=CUSTOM)
        .filter_map(|i| Some((i, b.facts.get(&format!("custom.{i}"))?)))
        .map(|(i, name)| {
            let mut m = Make::new(b, &format!("custom{i}"), name, [flow(), vec!["Remarks".to_string()]].concat());
            list(b, &mut m, &[2]);
            m.t
        })
        .collect()
}

fn leases(b: &Books, flow: Vec<String>, at_end: Vec<String>) -> Vec<Table> {
    let owed = heads(&["Lease liabilities"], None);
    let mut m = Make::new(b, "leasemove", "Movement in lease liabilities", flow);
    m.opening("open", "Balance at the beginning of the year", "close");
    m.maybe("acquired", "Acquired with a business");
    m.ask("new", "Additions");
    m.books(Plain, "interest", "Interest", &["IA_PL020"], 1);
    m.ask("ended", "Less: leases ended or changed");
    m.ask("paid", "Less: payments, principal and interest");
    m.books(Total, "close", "Balance at the end of the year", &owed, -1);
    m.agree(&[("open", 1), ("acquired", 1), ("new", 1), ("interest", 1), ("ended", -1), ("paid", -1), ("close", -1)], "The movement does not come to the lease liabilities");
    let mut due = Make::new(b, "leasedue", "Contractual lease payments, before discounting", at_end);
    due.ask("one", "Within one year");
    due.ask("five", "After one year but within five years");
    due.ask("later", "After five years");
    due.sum(Total, "all", "Total lease payments", &[("one", 1), ("five", 1), ("later", 1)]);
    due.books(Plain, "carried", "Lease liabilities in the balance sheet", &owed, -1);
    vec![m.t, due.t]
}

/// The assumptions of the actuary, in the actuary's words.
pub(crate) fn actuary(b: &Books, title: &str) -> Table {
    let mut a = Make::new(b, "assumptions", title, years(b, "As at"));
    for (k, label) in [("discount", "Discount rate"), ("growth", "Salary growth"), ("leave", "Employees leaving"), ("mortality", "Mortality table")] {
        let cells = YEARS.map(|y| a.words(b, k, y, true)).into();
        a.row(Plain, label, cells);
    }
    a.t
}

fn gratuity(b: &Books, flow: Vec<String>, at_end: Vec<String>) -> Vec<Table> {
    let mut m = Make::new(b, "gratuity", "Gratuity: obligation, plan assets and cost, from the actuary's report", flow);
    m.head("Obligation");
    m.opening("open", "At the beginning of the year", "close");
    m.maybe("acquired", "Acquired with a business, or transferred in / (out)");
    m.ask("service", "Current service cost");
    m.maybe("past", "Past service cost");
    m.ask("interest", "Interest cost");
    m.maybe("people", "Remeasurement, loss / (gain): demographic assumptions");
    m.ask("rates", "Remeasurement, loss / (gain): financial assumptions");
    m.ask("events", "Remeasurement, loss / (gain): experience");
    m.ask("paid", "Less: benefits paid");
    let parts = [("open", 1), ("acquired", 1), ("service", 1), ("past", 1), ("interest", 1), ("people", 1), ("rates", 1), ("events", 1), ("paid", -1)];
    m.sum(Subtotal, "close", "At the end of the year", &parts);
    // Most small plans are not funded, so these rows count as nil until they are entered.
    m.head("Plan assets, if the plan is funded");
    let first = vec![m.known("fund", "0", vec![m.at("held", "1", 1)]), m.may("fund", "1")];
    m.row(Plain, "At the beginning of the year", first);
    m.maybe("income", "Interest income");
    m.maybe("added", "Contributions");
    m.maybe("return", "Return other than interest income, gain / (loss)");
    m.maybe("used", "Less: benefits paid from the fund");
    m.sum(Subtotal, "held", "At the end of the year", &[("fund", 1), ("income", 1), ("added", 1), ("return", 1), ("used", -1)]);
    m.sum(Total, "net", "Net liability / (asset)", &[("close", 1), ("held", -1)]);
    if b.new_layout() {
        m.maybe("others", "Other benefits in the provision, such as leave");
        m.books(Plain, "provided", "Provision for employee benefits in the balance sheet", &["IA_EL027", "IA_EL048"], -1);
        m.agree(&[("net", 1), ("others", 1), ("provided", -1)], "The net liability, with other benefits, does not come to the provision in the balance sheet");
    }
    m.head("Cost for the year");
    m.sum(Subtotal, "cost", "In profit and loss: service cost and net interest", &[("service", 1), ("past", 1), ("interest", 1), ("income", -1)]);
    m.maybe("elsewhere", "Of this, shown under another expense head, such as finance costs");
    m.books(Plain, "booked", "Gratuity in employee benefits expense", &["IA_PL016"], 1);
    m.sum(Subtotal, "oci", "In other comprehensive income, loss / (gain)", &[("people", 1), ("rates", 1), ("events", 1), ("return", -1)]);
    m.books(Plain, "oci-booked", "Remeasurement in the books, loss / (gain)", &["IA_OC001"], 1);
    m.agree(&[("cost", 1), ("elsewhere", -1), ("booked", -1)], "The gratuity cost does not come to the expense in the books");
    m.agree(&[("oci", 1), ("oci-booked", -1)], "The remeasurement does not come to other comprehensive income in the books");
    let a = actuary(b, "Gratuity: actuarial assumptions");
    let mut s = Make::new(b, "sensitivity", "Gratuity: the obligation after a change of 1% in one assumption", at_end.clone());
    for (k, label) in [
        ("discount-up", "Discount rate higher by 1%"),
        ("discount-down", "Discount rate lower by 1%"),
        ("growth-up", "Salary growth higher by 1%"),
        ("growth-down", "Salary growth lower by 1%"),
    ] {
        s.ask(k, label);
    }
    let mut p = Make::new(b, "payouts", "Gratuity: expected payments, before discounting", at_end);
    for (k, label) in [("one", "Within one year"), ("five", "2 to 5 years"), ("ten", "6 to 10 years"), ("later", "More than 10 years")] {
        p.ask(k, label);
    }
    vec![m.t, a, s.t, p.t]
}

/// Financial assets or liabilities by class. Investments in group companies are carried at cost, outside these categories.
fn instruments(assets: bool) -> Vec<(&'static str, Vec<&'static str>)> {
    let names: &[(&str, &str)] = if assets {
        &[
            ("Investments", "Investments"),
            ("Trade receivables", "Trade receivables"),
            ("Loans", "Loans"),
            ("Other financial assets", "Other financial assets"),
            ("Cash and cash equivalents", "Cash and cash equivalents"),
            ("Other bank balances", "Bank balances other than cash and cash equivalents"),
        ]
    } else {
        &[
            ("Borrowings", "Borrowings"),
            ("Lease liabilities", "Lease liabilities"),
            ("Trade payables", "Trade payables"),
            ("Other financial liabilities", "Other financial liabilities"),
        ]
    };
    names.iter().map(|(label, h)| (*label, heads(&[h], None).into_iter().filter(|c| !["IA_AS021", "IA_AS072"].contains(c)).collect())).collect()
}

type Group = (&'static str, Vec<&'static str>);

/// Each class by measurement category, and the level of what is carried at fair value.
fn categories(b: &Books, live: &dyn Fn(&str) -> bool, y: usize, assets: &[Group], debts: &[Group]) -> Table {
    let cols = ["Through profit or loss", "Through OCI", "Amortised cost", "Total", "Level 1", "Level 2", "Level 3"].map(String::from).to_vec();
    let mut m = Make::new(b, &format!("fair{y}"), &format!("Categories and fair value levels, 31 March {}", b.year_end - y as i32), cols);
    const COLS: [&str; 7] = ["fvtpl", "fvoci", "cost", "all", "l1", "l2", "l3"];
    for (title, id, groups, k) in [("Financial assets", "a", assets, 1), ("Financial liabilities", "d", debts, -1)] {
        let used: Vec<(String, &Group)> = groups.iter().enumerate().filter(|(_, g)| g.1.iter().any(|c| live(c))).map(|(i, g)| (format!("{id}{i}"), g)).collect();
        if used.is_empty() {
            continue;
        }
        m.head(title);
        for (r, (label, codes)) in &used {
            let total = m.known(r, "all", balance(codes, y, k));
            let cost = m.known(r, "cost", vec![m.at(r, "all", 1), m.at(r, "fvtpl", -1), m.at(r, "fvoci", -1)]);
            // The heads of the investments say how they are measured. A derivative inside another class is entered.
            let (profit, oci) = if *label == "Investments" {
                (m.known(r, "fvtpl", balance(&["IA_AS023", "IA_AS040"], y, 1)), m.known(r, "fvoci", balance(&["IA_AS022"], y, 1)))
            } else if label.starts_with("Other financial") {
                (m.may(r, "fvtpl"), m.may(r, "fvoci"))
            } else {
                (m.known(r, "fvtpl", vec![]), m.known(r, "fvoci", vec![]))
            };
            let fair = *label == "Investments" && ["IA_AS022", "IA_AS023", "IA_AS040"].iter().any(|c| live(c));
            let levels = ["l1", "l2", "l3"].map(|c| {
                if fair {
                    m.need(r, c)
                } else if label.starts_with("Other financial") {
                    m.may(r, c)
                } else {
                    m.known(r, c, vec![])
                }
            });
            let mut cells = vec![profit, oci, cost, total];
            cells.extend(levels);
            m.row(Plain, label, cells);
            let t = [("l1", 1), ("l2", 1), ("l3", 1), ("fvtpl", -1), ("fvoci", -1)].iter().map(|(c, k)| m.at(r, c, *k)).collect();
            m.tie(&format!("{label}: the levels do not come to the amount at fair value"), t);
        }
        let row = format!("{id}-total");
        let cells = COLS.map(|c| m.known(&row, c, used.iter().map(|u| m.at(&u.0, c, 1)).collect())).into();
        m.row(Total, &format!("Total {}", title.to_lowercase()), cells);
    }
    m.t
}

fn risk(b: &Books, live: &dyn Fn(&str) -> bool, debts: &[Group], flow: Vec<String>, at_end: Vec<String>) -> Vec<Table> {
    let any = |c: &[&str]| c.iter().any(|c| live(c));
    let mut out = Vec::new();
    for (y, col) in YEARS.iter().enumerate() {
        let cols = ["Within 1 year", "1 to 5 years", "After 5 years", "Total due", "Balance sheet"].map(String::from).to_vec();
        let mut m = Make::new(b, &format!("liquidity{y}"), &format!("Liquidity: contractual payments before discounting, 31 March {}", b.year_end - y as i32), cols);
        let mut rows = Vec::new();
        for (i, (label, codes)) in debts.iter().enumerate().filter(|(_, d)| any(&d.1)) {
            let r = i.to_string();
            let later: Vec<&str> = heads(&[label], Some(false));
            // Trade and other dues bear no interest: all of a current one falls due within the year.
            let plain = !["Borrowings", "Lease liabilities"].contains(label);
            let mut cells = if plain && !any(&later) {
                vec![m.known(&r, "one", balance(codes, y, -1)), m.known(&r, "five", vec![]), m.known(&r, "later", vec![])]
            } else {
                ["one", "five", "later"].map(|c| m.need(&r, c)).into()
            };
            cells.push(m.known(&r, "due", ["one", "five", "later"].iter().map(|c| m.at(&r, c, 1)).collect()));
            cells.push(m.known(&r, "carried", balance(codes, y, -1)));
            m.row(Plain, label, cells);
            if *label == "Lease liabilities" {
                let t = vec![m.at(&r, "due", 1), line(format!("t.leasedue.all.{col}"), -1)];
                m.tie("Lease liabilities: the payments due do not come to the total lease payments in the note on leases", t);
            }
            rows.push(r);
        }
        let cells = ["one", "five", "later", "due", "carried"].map(|c| m.known("total", c, rows.iter().map(|r| m.at(r, c, 1)).collect())).into();
        m.row(Total, "Total", cells);
        if !rows.is_empty() {
            out.push(m.t);
        }
    }
    let allowance = ["IA_AS077", "IA_AS045"];
    if any(&allowance) {
        let mut m = Make::new(b, "losses", "Credit risk: movement in the allowance on trade receivables", flow);
        m.opening("open", "At the beginning of the year", "close");
        m.ask("charge", "Charge for the year, less amounts written back");
        m.ask("used", "Less: written off against the allowance");
        m.books(Total, "close", "At the end of the year", &allowance, -1);
        m.agree(&[("open", 1), ("charge", 1), ("used", -1), ("close", -1)], "The movement does not come to the allowance in the balance sheet");
        out.push(m.t);
    }
    let debt = heads(&["Borrowings"], None);
    if any(&debt) {
        let mut m = Make::new(b, "rates", "Interest rate risk", at_end.clone());
        m.ask("floating", "Borrowings at a variable rate");
        let fixed = YEARS.map(|y| m.known("fixed", y, vec![m.at("all", y, 1), m.at("floating", y, -1)])).into();
        m.row(Plain, "Borrowings not at a variable rate", fixed);
        m.books(Total, "all", "Total borrowings", &debt, -1);
        for (r, label, k) in [("up", "Effect on profit before tax if rates rise by 1%", -1), ("down", "Effect on profit before tax if rates fall by 1%", 1)] {
            let cells = YEARS.map(|y| m.known(r, y, vec![Term::Part { of: m.key("floating", y), by: 100, k }])).into();
            m.row(Plain, label, cells);
        }
        out.push(m.t);
    }
    if any(&["IA_PL008", "IA_PL039"]) {
        let mut m = Make::new(b, "currency", "Currency risk: balances in foreign currency that are not hedged, in rupees", [vec!["Currency".to_string()], at_end.clone()].concat());
        list(b, &mut m, &[0]);
        out.push(m.t);
    }
    if b.new_layout() || b.group.is_some() {
        out.splice(0..0, crate::more::risks(b, live));
    }
    let mut m = Make::new(b, "capital", "Capital management", at_end);
    m.books(Plain, "debt", "Borrowings and lease liabilities", &heads(&["Borrowings", "Lease liabilities"], None), -1);
    let k = if b.new_layout() { -1 } else { 1 };
    m.books(Plain, "cash", "Less: cash and cash equivalents", &heads(&["Cash and cash equivalents"], None), k);
    m.sum(Subtotal, "net", "Net debt", &[("debt", 1), ("cash", -k)]);
    let cells = vec![m.known("equity", "0", vec![line("bs.equity", 1)]), m.known("equity", "1", vec![line_prev("bs.equity", 1)])];
    m.row(Plain, "Total equity", cells);
    let cells = YEARS.map(|y| calc(How::Times { over: m.key("net", y), under: m.key("equity", y) })).into();
    m.row(Total, "Net debt to equity, times", cells);
    out.push(m.t);
    out
}

/// The ratios that Schedule III lists, then the amounts they are worked out from. A change of more than a quarter needs a reason.
pub(crate) fn ratios(b: &Books, live: &dyn Fn(&str) -> bool, h: &Heads) -> Table {
    let ends = [b.year_end, b.year_end - 1];
    let any = |c: &[&str]| c.iter().any(|c| live(c));
    let cols = ["Numerator".to_string(), "Denominator".into(), format!("31 March {}", ends[0]), format!("31 March {}", ends[1]), "Change".into(), "Reason".into()].to_vec();
    let mut m = Make::new(b, "ratios", "Ratios, Schedule III", cols);
    let Heads { debt, stock, buyers, sellers, invested, finance, wear, .. } = h;
    let (owes, stocks, sells, buys, invests) = (any(debt), any(stock), any(buyers), any(sellers), any(invested));
    // In a group the return on equity is that of the owners: their profit on their equity. All who gave capital count in the other.
    let ind_as = b.format == Format::Div2;
    let (share, theirs) = if ind_as { ("IA_GP002", "IA_GE001") } else { ("CO_GP002", "CO_GE002") };
    let others = b.group.is_some() && (live(share) || live(theirs));
    let bought = if ind_as { "IA_AS014" } else { "CO_GA001" };
    let goodwill = b.new_layout() && live(bought);
    let (own, mean_of) = if others { ("own", "Average equity of the owners of the parent") } else { ("result", "Average equity") };
    let own_result = if others { "Profit after tax before exceptional items, of the owners of the parent" } else { "Profit after tax before exceptional items" };
    let capital = match (others, goodwill) {
        (true, true) => "Equity and non-controlling interests, less goodwill and other intangible assets, with borrowings and deferred tax liabilities",
        (true, false) => "Equity and non-controlling interests, less intangible assets, with borrowings and deferred tax liabilities",
        (false, true) => "Equity less goodwill and other intangible assets, with borrowings and deferred tax liabilities",
        _ => "Equity less intangible assets, with borrowings and deferred tax liabilities",
    };
    let list: [(&str, &str, &str, &str, &str, bool, bool); 11] = [
        ("Current ratio, times", "Current assets", "Current liabilities", "ca", "cl", false, true),
        ("Debt-equity ratio, times", "Total borrowings", "Total equity", "debt", "equity", false, owes),
        (
            "Debt service coverage ratio, times",
            "Profit after tax before exceptional items, finance costs, depreciation and result on sale of assets",
            "Finance costs, current borrowings and current lease liabilities",
            "earned",
            "service",
            false,
            owes,
        ),
        ("Return on equity", own_result, mean_of, own, "equity-mean", true, true),
        ("Inventory turnover, times", "Revenue from operations", "Average inventories", "sales", "stock-mean", false, stocks),
        ("Trade receivables turnover, times", "Revenue from operations", "Average trade receivables before the allowance", "sales", "buyers-mean", false, sells),
        ("Trade payables turnover, times", "Purchases", "Average trade payables", "bought", "sellers-mean", false, buys),
        ("Net capital turnover, times", "Revenue from operations", "Current assets less current liabilities", "sales", "working", false, true),
        ("Net profit ratio", "Profit after tax before exceptional items", "Revenue from operations", "result", "sales", true, true),
        ("Return on capital employed", "Profit before finance costs, tax and exceptional items", capital, "ebit", "employed", true, true),
        ("Return on investment", "Income from investments and deposits", "Average investments and deposits", "gains", "invested", true, invests),
    ];
    for (i, (label, over, under, a, d, percent, used)) in list.iter().enumerate() {
        if !used {
            continue;
        }
        let ratio = |y: &str| {
            let (over, under) = (m.key(a, y), m.key(d, y));
            calc(if *percent { How::Share { over, under } } else { How::Times { over, under } })
        };
        let words = |t: &str| Cell::Text { text: t.into() };
        let cells = vec![words(over), words(under), ratio("0"), ratio("1"), calc(How::Drift), m.words(b, &format!("why{i}"), "0", false)];
        m.row(Plain, label, cells);
    }
    m.head("Worked out from");
    let mut put = |label: &str, [a, b]: [Cell; 2]| m.row(Plain, label, vec![Cell::Blank, Cell::Blank, a, b, Cell::Blank, Cell::Blank]);
    let k = |row: &str, y: &str| format!("t.ratios.{row}.{y}");
    let of = |row: &str, codes: &[&str], sign: i64| -> [Cell; 2] { [0, 1].map(|y| figure(&k(row, YEARS[y]), balance(codes, y, sign))) };
    let from = |row: &str, cy: Vec<Term>, py: Vec<Term>| -> [Cell; 2] { [figure(&k(row, "0"), cy), figure(&k(row, "1"), py)] };
    let parts = |row: &str, p: &[(&str, i64)]| -> [Cell; 2] { YEARS.map(|y| figure(&k(row, y), p.iter().map(|(r, s)| line(k(r, y), *s)).collect())) };
    let ask = |row: &str, y: &str| entered(&k(row, y));
    let mean = |row: &str, close: &str, open: &str| YEARS.map(|y| figure(&k(row, y), vec![Term::Mean { a: k(close, y), b: k(open, y), k: 1 }]));
    put("Current assets", of("ca", &h.current_assets, 1));
    put("Current liabilities", of("cl", &h.current_liabilities, -1));
    put("Current assets less current liabilities", parts("working", &[("ca", 1), ("cl", -1)]));
    put("Total equity", from("equity", vec![line("bs.equity", 1)], vec![line_prev("bs.equity", 1)]));
    let opening = if h.changes {
        from("equity-open", vec![line("soce.total.open", 1)], vec![line_prev("soce.total.open", 1)])
    } else {
        [figure(&k("equity-open", "0"), vec![line_prev("bs.equity", 1)]), ask("equity-open", "1")]
    };
    if others && ind_as {
        // Total equity holds the share of others here; in Division I it stands outside equity.
        let less = |c: &str, was: bool| if was { line_prev(c, -1) } else { line(c, -1) };
        put("Non-controlling interests", of("nci", &[theirs], -1));
        put("Equity of the owners of the parent", parts("owners", &[("equity", 1), ("nci", -1)]));
        let key = format!("soce.{theirs}.open");
        put(
            "Equity of the owners of the parent, opening",
            from("equity-open", vec![line("soce.total.open", 1), less(&key, false)], vec![line_prev("soce.total.open", 1), less(&key, true)]),
        );
        put(mean_of, mean("equity-mean", "owners", "equity-open"));
    } else {
        put("Total equity, opening", opening);
        put(mean_of, mean("equity-mean", "equity", "equity-open"));
        if others {
            put("Minority interest", of("nci", &[theirs], -1));
        }
    }
    put("Total borrowings", of("debt", debt, -1));
    put("Revenue from operations", of("sales", &h.sales, -1));
    let exceptional = |y: usize| balance(&h.exceptional, y, 1);
    put("Profit after tax before exceptional items", from("result", [vec![line("pl.pat", 1)], exceptional(0)].concat(), [vec![line_prev("pl.pat", 1)], exceptional(1)].concat()));
    if others {
        put("Share of others in the profit", of("shared", &[share], 1));
        put(own_result, parts("own", &[("result", 1), ("shared", -1)]));
    }
    put("Finance costs, with interest on leases", of("finance", finance, 1));
    if owes {
        put("Depreciation and amortisation", of("wear", wear, 1));
        put("Loss / (gain) on sale of property, plant and equipment", of("sold", &h.sold, 1));
        put("Earnings available for debt service", parts("earned", &[("result", 1), ("finance", 1), ("wear", 1), ("sold", 1)]));
        put("Current borrowings and current lease liabilities", of("short", &h.short, -1));
        put("Debt service", parts("service", &[("finance", 1), ("short", 1)]));
    }
    for (on, row, label, codes, sign) in
        [(stocks, "stock", "Inventories", stock, 1), (sells, "buyers", "Trade receivables before the allowance", buyers, 1), (buys, "sellers", "Trade payables", sellers, -1)]
    {
        if on {
            let (open, avg) = (format!("{row}-open"), format!("{row}-mean"));
            put(label, of(row, codes, sign));
            put(&format!("{label}, opening"), [figure(&k(&open, "0"), balance(codes, 1, sign)), ask(&open, "1")]);
            put(&format!("{label}, average"), mean(&avg, row, &open));
        }
    }
    if buys {
        put("Purchases of materials, goods and stores", [ask("bought", "0"), ask("bought", "1")]);
    }
    let ebit = |y: usize| [vec![if y == 0 { line("pl.pbt", 1) } else { line_prev("pl.pbt", 1) }], exceptional(y), balance(finance, y, 1)].concat();
    put("Profit before finance costs, tax and exceptional items", from("ebit", ebit(0), ebit(1)));
    let soft = if goodwill { [vec![bought], h.soft.clone()].concat() } else { h.soft.clone() };
    put(
        if goodwill { "Goodwill and other intangible assets, with those under development" } else { "Other intangible assets, with those under development" },
        of("soft", &soft, 1),
    );
    put("Deferred tax liabilities", of("deferred", &h.deferred, -1));
    put("Capital employed", parts("employed", &[&[("equity", 1), ("soft", -1), ("debt", 1), ("deferred", 1)][..], if others && !ind_as { &[("nci", 1)] } else { &[] }].concat()));
    if invests {
        put("Income from investments and deposits", [ask("gains", "0"), ask("gains", "1")]);
        put("Average investments and deposits", [ask("invested", "0"), ask("invested", "1")]);
    }
    if b.section8() {
        let own = |t: &str| t.replace("Profit after tax", "Surplus").replace("Net profit", "Net surplus").replace("Profit before", "Surplus before");
        for r in &mut m.t.rows {
            r.label = own(&r.label);
            for c in &mut r.cells {
                if let Cell::Text { text } = c {
                    *text = own(text);
                }
            }
        }
    }
    m.t
}
