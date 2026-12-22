//! Cash flow by the indirect method (Ind AS 7). Every balance sheet code belongs to exactly one line, and
//! each non-cash item is taken out of the balance sheet movement it caused, so the total always equals the
//! movement in cash. A person may put a ledger in another class; the amount then leaves one line and enters another,
//! so the total still holds. `tests/random_books.rs` proves both.
use crate::books::{Books, Ledger};
use crate::master::{Master, MasterLine};
use crate::statements::{code, code_prev, line, line_prev, RowKind, Sheet, Term};
use serde::Serialize;

pub const NON_CASH: &str = "cf.noncash";

/// The cash flow line a balance sheet code moves. `None` for cash itself and for reserves, which share one line.
pub fn line_for(m: &MasterLine) -> Option<(&'static str, &'static str)> {
    let h = m.heading.as_str();
    let assets = m.side.as_deref() == Some("ASSETS");
    Some(match m.code.as_str() {
        "IA_AS031" | "IA_EL041" | "IA_AS063" | "IA_EL051" => PPE,
        "IA_AS055" => INTEREST,
        "IA_EL039" => FINANCE_COSTS,
        "IA_EL040" | "IA_EL062" | "IA_EL063" => DIVIDENDS,
        "IA_EL061" => EQUITY,
        "IA_EL033" => LONG_TERM,
        "IA_AS080" => INVESTMENTS,
        "IA_AS029" => DEPOSITS,
        "IA_AS027" | "IA_AS053" => ("cf.wc.loans", "(Increase) / decrease in loans to employees"),
        "IA_AS030" | "IA_AS081" | "IA_AS032" | "IA_AS058" | "IA_EL029" | "IA_EL050" => TAX,
        "IA_EL001" | "IA_EL052" | "IA_EL002" | "IA_EL014" | "IA_EL015" | "IA_EL016" => EQUITY,
        _ if h == "Cash and cash equivalents" => return None,
        _ if h == "Other equity" => DIVIDENDS,
        _ if h == "Loans" => LOANS,
        _ if h == "Investments" => INVESTMENTS,
        _ if h.starts_with("Bank balances") => DEPOSITS,
        _ if h == "Borrowings" => {
            if m.current == Some(true) {
                SHORT_TERM
            } else {
                LONG_TERM
            }
        }
        _ if h == "Lease liabilities" => LEASES,
        _ if h == "Trade receivables" => ("cf.wc.receivables", "(Increase) / decrease in trade receivables"),
        _ if h == "Inventories" => ("cf.wc.inventories", "(Increase) / decrease in inventories"),
        _ if h == "Other financial assets" => ("cf.wc.other-financial-assets", "(Increase) / decrease in other financial assets"),
        _ if h == "Trade payables" => ("cf.wc.payables", "Increase / (decrease) in trade payables"),
        _ if h == "Other financial liabilities" => ("cf.wc.other-financial-liabilities", "Increase / (decrease) in other financial liabilities"),
        _ if h == "Provisions" => ("cf.wc.provisions", "Increase / (decrease) in provisions"),
        _ if assets && h.starts_with("Other ") && h.ends_with("current assets") => ("cf.wc.other-assets", "(Increase) / decrease in other assets"),
        _ if !assets => ("cf.wc.other-liabilities", "Increase / (decrease) in other liabilities"),
        _ => PPE,
    })
}

const PPE: (&str, &str) = ("cf.inv.ppe", "Property, plant, equipment and intangible assets, purchases net of sales");
const INVESTMENTS: (&str, &str) = ("cf.inv.investments", "Investments, purchases net of sales");
const ACQUISITIONS: (&str, &str) = ("cf.inv.acquisitions", "Businesses acquired, net of cash that came with them");
const LOANS: (&str, &str) = ("cf.inv.loans", "Loans given, net of repayments");
const DEPOSITS: (&str, &str) = ("cf.inv.deposits", "Bank deposits placed, net of maturities");
const INTEREST: (&str, &str) = ("cf.inv.interest", "Interest and dividends received");
const EQUITY: (&str, &str) = ("cf.fin.equity", "Proceeds from shares, premium and warrants");
const LONG_TERM: (&str, &str) = ("cf.fin.long", "Long-term borrowings, proceeds net of repayments");
const SHORT_TERM: (&str, &str) = ("cf.fin.short", "Short-term borrowings, net");
const LEASES: (&str, &str) = ("cf.fin.lease", "Principal paid on lease liabilities");
const FINANCE_COSTS: (&str, &str) = ("cf.fin.costs", "Finance costs paid");
const DIVIDENDS: (&str, &str) = ("cf.fin.dividends", "Dividends paid and other movements in reserves");
const TAX: (&str, &str) = ("cf.tax", "Income taxes paid, net of refunds");

const DEPRECIATION: [&str; 4] = ["IA_PL023", "IA_PL024", "IA_PL025", "IA_PL026"];
const FINANCE: [&str; 5] = ["IA_PL019", "IA_PL020", "IA_PL053", "IA_PL054", "IA_PL021"];
const INTEREST_INCOME: [&str; 4] = ["IA_PL004", "IA_PL048", "IA_PL005", "IA_PL050"];
const INVESTMENT_GAINS: [&str; 5] = ["IA_PL006", "IA_PL049", "IA_PL051", "IA_PL056", "IA_PL057"];
const ASSET_SALES: [&str; 2] = ["IA_PL007", "IA_PL038"];
const TAX_EXPENSE: [&str; 4] = ["IA_PL042", "IA_PL043", "IA_PL044", "IA_PL058"];
const OCI_TAX: [&str; 2] = ["IA_OC005", "IA_OC009"];

/// Operating items that stay in profit and move no other line.
const IN_PROFIT: &str = "cf.pbt";
/// Lines that add an item back to profit when its cash is shown under investing or financing.
const ADD_BACK: [(&str, &str); 4] =
    [(INTEREST.0, "cf.investing-income"), (PPE.0, "cf.investing-income"), (INVESTMENTS.0, "cf.investing-income"), (FINANCE_COSTS.0, "cf.finance-costs")];

/// Where a ledger goes in the cash flow.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Flow {
    pub line: String,
    /// operating, investing, financing, non_cash or cash
    pub class: &'static str,
    /// Why one class cannot be chosen for this ledger. `None` means a person may change it.
    pub fixed: Option<&'static str>,
}

pub fn class(line: &str) -> &'static str {
    match line {
        _ if line.starts_with("cf.inv.") => "investing",
        _ if line.starts_with("cf.fin.") => "financing",
        _ => "operating",
    }
}

/// The class that follows from the head.
pub fn flow_for(m: &MasterLine) -> Flow {
    let c = m.code.as_str();
    let at = |line: &str, fixed| Flow { line: line.into(), class: class(line), fixed };
    let non_cash = |line: &str, fixed| Flow { line: line.into(), class: "non_cash", fixed: Some(fixed) };
    match m.statement.as_str() {
        "BS" => match line_for(m) {
            None => Flow { line: "cf.close".into(), class: "cash", fixed: Some("This is the cash that the statement explains") },
            Some(DIVIDENDS) if m.heading == "Other equity" => at(DIVIDENDS.0, Some("Follows the statement of changes in equity")),
            Some((line, _)) => at(line, None),
        },
        "PL" if DEPRECIATION.contains(&c) => non_cash("cf.depreciation", "Moves no cash. It is added back and set against the asset"),
        "PL" if c == "IA_PL036" => non_cash("cf.credit-loss", "Moves no cash. It is added back and set against receivables"),
        "PL" if c == "IA_PL022" => non_cash("cf.unwinding", "Moves no cash. It is added back and set against provisions"),
        "PL" if c == "IA_PL017" => non_cash("cf.share-based", "Moves no cash. It is added back and set against reserves"),
        "PL" if TAX_EXPENSE.contains(&c) => at(TAX.0, Some("Income tax is shown on its own line")),
        "PL" if ASSET_SALES.contains(&c) => at(PPE.0, Some("Goes with the money received for the asset")),
        "PL" if INVESTMENT_GAINS.contains(&c) => at(INVESTMENTS.0, Some("Goes with the money received for the investment")),
        "PL" if FINANCE.contains(&c) => at(FINANCE_COSTS.0, None),
        "PL" if INTEREST_INCOME.contains(&c) => at(INTEREST.0, None),
        "PL" if ["IA_PL045", "IA_PL046"].contains(&c) => at("cf.discontinued", Some("Discontinued operations are shown apart")),
        "PL" => at(IN_PROFIT, None),
        _ => non_cash("cf.oci", "Moves no cash. It is set against the balance it changed"),
    }
}

/// The lines a person may choose for a ledger: every working capital, investing and financing line for a balance,
/// and operating, investing or financing for an income or an expense.
pub fn choices(m: &MasterLine) -> Vec<(&'static str, &'static str)> {
    if flow_for(m).fixed.is_some() {
        return vec![];
    }
    if m.statement == "PL" {
        return vec![(IN_PROFIT, "In operating profit"), INTEREST, PPE, INVESTMENTS, FINANCE_COSTS];
    }
    let mut out: Vec<(&str, &str)> = Vec::new();
    for d in Master::div2().statement("BS").filter_map(line_for).filter(|d| d.0.starts_with("cf.wc.")) {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out.extend([TAX, PPE, INVESTMENTS, LOANS, DEPOSITS, INTEREST, EQUITY, LONG_TERM, SHORT_TERM, LEASES, FINANCE_COSTS, DIVIDENDS]);
    out
}

/// Where this ledger goes: the person's choice, or what follows from its head.
pub fn flow_of(l: &Ledger) -> Option<Flow> {
    let m = Master::div2().get(&l.code)?;
    let own = flow_for(m);
    Some(match &l.flow {
        Some(f) if choices(m).iter().any(|c| c.0 == f) => Flow { line: f.clone(), class: class(f), fixed: None },
        _ => own,
    })
}

/// What a person's choices add to each line and take from the line the head gives. Each move adds up to nil.
fn chosen(books: &Books) -> Vec<(String, Term)> {
    let mut out = Vec::new();
    for l in books.ledgers.iter().filter(|l| l.flow.is_some()) {
        let (Some(m), Some(to)) = (Master::div2().get(&l.code), flow_of(l)) else { continue };
        let from = flow_for(m);
        if from.line == to.line {
            continue;
        }
        let item = |prev, k| Term::Item { id: l.id, prev, k };
        for (line, k) in [(&from.line, -1), (&to.line, 1)] {
            if m.statement == "BS" {
                out.extend([(line.clone(), item(true, k)), (line.clone(), item(false, -k))]);
            } else if let Some((_, back)) = ADD_BACK.iter().find(|a| a.0 == line) {
                out.extend([(back.to_string(), item(false, k)), (line.clone(), item(false, -k))]);
            }
        }
    }
    out
}

pub fn build(books: &Books, live: &dyn Fn(&str) -> bool) -> Sheet {
    let master = Master::div2();
    let mut s = Sheet::new("cf", "Statement of Cash Flows");
    let chosen = chosen(books);
    let used = |key: &str| books.reclass.iter().any(|r| r.to_line == key || r.from_line == key) || books.facts.contains_key(&format!("py:{key}"));
    // Movement in balance sheet codes on a line: last year less this year, on debit-positive balances.
    let moves = |key: &str| -> Vec<Term> {
        master
            .statement("BS")
            .filter(|m| m.heading != "Other equity" || line_for(m) == Some(EQUITY))
            .filter(|m| live(&m.code) && line_for(m).is_some_and(|l| l.0 == key))
            .flat_map(|m| [code_prev(&m.code, 1), code(&m.code, -1)])
            .collect()
    };
    let codes = |list: &[&str], k: i64| -> Vec<Term> { list.iter().filter(|c| live(c)).map(|c| code(c, k)).collect() };
    let put = |s: &mut Sheet, def: (&str, &str), parts: Vec<Vec<Term>>, total: &mut Vec<Term>| {
        let mut terms: Vec<Term> = parts.into_iter().flatten().chain(chosen.iter().filter(|c| c.0 == def.0).map(|c| c.1.clone())).collect();
        let idle = terms.is_empty() && !used(def.0);
        // These two are always there, so that a person can move an amount to them.
        if idle && ![NON_CASH, ACQUISITIONS.0].contains(&def.0) {
            return;
        }
        terms.push(Term::Reclass);
        s.add(RowKind::Line, def.0, def.1, None, terms);
        s.lines.last_mut().expect("line").py_fact = !idle;
        total.push(line(def.0, 1));
    };

    s.head(RowKind::Group, "A. Cash flows from operating activities");
    s.add(RowKind::Line, "cf.pbt", "Profit / (loss) before tax", None, vec![line("pl.pbt", 1)]);
    let mut op = vec![line("cf.pbt", 1)];
    put(&mut s, ("cf.discontinued", "Profit / (loss) from discontinued operations"), vec![codes(&["IA_PL045", "IA_PL046"], -1)], &mut op);
    put(&mut s, ("cf.depreciation", "Depreciation and amortisation"), vec![codes(&DEPRECIATION, 1)], &mut op);
    put(&mut s, ("cf.credit-loss", "Allowance for expected credit loss"), vec![codes(&["IA_PL036"], 1)], &mut op);
    put(&mut s, ("cf.share-based", "Share-based payment expense"), vec![codes(&["IA_PL017"], 1)], &mut op);
    put(&mut s, ("cf.unwinding", "Unwinding of discount on provisions"), vec![codes(&["IA_PL022"], 1)], &mut op);
    put(&mut s, ("cf.finance-costs", "Finance costs"), vec![codes(&FINANCE, 1)], &mut op);
    let income: Vec<&str> = [&INTEREST_INCOME[..], &INVESTMENT_GAINS, &ASSET_SALES].concat();
    put(&mut s, ("cf.investing-income", "Interest, dividends and gains shown under investing"), vec![codes(&income, 1)], &mut op);
    let remeasured: Vec<&str> = master.statement("OCI").filter(|m| !["TAX", "INVESTING"].contains(&m.cf_class.as_str()) && m.code != "IA_OC003").map(|m| m.code.as_str()).collect();
    put(&mut s, ("cf.oci", "Remeasurements in other comprehensive income"), vec![codes(&remeasured, -1)], &mut op);
    put(&mut s, (NON_CASH, "Other non-cash items"), vec![], &mut op);
    s.add(RowKind::Subtotal, "cf.before-wc", "Operating profit before working capital changes", None, op);
    let mut wc = vec![line("cf.before-wc", 1)];
    let mut done: Vec<&str> = Vec::new();
    for m in master.statement("BS") {
        let Some(def) = line_for(m).filter(|d| d.0.starts_with("cf.wc.")) else { continue };
        if done.contains(&def.0) {
            continue;
        }
        done.push(def.0);
        // The allowance and the unwinding are already added back above.
        let non_cash = match def.0 {
            "cf.wc.receivables" => codes(&["IA_PL036"], -1),
            "cf.wc.provisions" => codes(&["IA_PL022"], -1),
            _ => vec![],
        };
        put(&mut s, def, vec![moves(def.0), non_cash], &mut wc);
    }
    s.add(RowKind::Subtotal, "cf.generated", "Cash generated from operations", None, wc);
    let mut a = vec![line("cf.generated", 1)];
    put(&mut s, TAX, vec![codes(&TAX_EXPENSE, -1), codes(&OCI_TAX, -1), moves(TAX.0)], &mut a);
    s.add(RowKind::Subtotal, "cf.a", "Net cash from / (used in) operating activities", None, a);

    s.head(RowKind::Group, "B. Cash flows from investing activities");
    let mut b = vec![];
    put(&mut s, PPE, vec![moves(PPE.0), codes(&DEPRECIATION, -1), codes(&ASSET_SALES, -1), codes(&["IA_OC003"], -1)], &mut b);
    put(&mut s, INVESTMENTS, vec![moves(INVESTMENTS.0), codes(&INVESTMENT_GAINS, -1), codes(&["IA_OC002", "IA_OC006"], -1)], &mut b);
    put(&mut s, ACQUISITIONS, vec![], &mut b);
    put(&mut s, LOANS, vec![moves(LOANS.0)], &mut b);
    put(&mut s, DEPOSITS, vec![moves(DEPOSITS.0)], &mut b);
    put(&mut s, INTEREST, vec![codes(&INTEREST_INCOME, -1), moves(INTEREST.0)], &mut b);
    s.add(RowKind::Subtotal, "cf.b", "Net cash from / (used in) investing activities", None, b);

    s.head(RowKind::Group, "C. Cash flows from financing activities");
    let mut c = vec![];
    put(&mut s, EQUITY, vec![moves(EQUITY.0)], &mut c);
    put(&mut s, LONG_TERM, vec![moves(LONG_TERM.0)], &mut c);
    put(&mut s, SHORT_TERM, vec![moves(SHORT_TERM.0)], &mut c);
    put(&mut s, LEASES, vec![moves(LEASES.0)], &mut c);
    put(&mut s, FINANCE_COSTS, vec![codes(&FINANCE, -1), moves(FINANCE_COSTS.0)], &mut c);
    // Reserves: this year's trial balance carries opening balances, so anything beyond last year's
    // closing (opening, profit and other comprehensive income) was a payment or a transfer.
    let mut reserves = moves(DIVIDENDS.0);
    for m in master.statement("BS").filter(|m| m.heading == "Other equity" && line_for(m) == Some(DIVIDENDS) && live(&m.code)) {
        reserves.extend([code(&m.code, -1), code_prev(&m.code, 1)]);
    }
    reserves.extend([line_prev("pl.pat", -1), line_prev("oci.total", -1)]);
    reserves.extend(codes(&["IA_PL017"], -1));
    put(&mut s, DIVIDENDS, vec![reserves], &mut c);
    s.add(RowKind::Subtotal, "cf.c", "Net cash from / (used in) financing activities", None, c);

    let cash: Vec<&MasterLine> = master.statement("BS").filter(|m| m.heading == "Cash and cash equivalents").collect();
    s.add(RowKind::Subtotal, "cf.net", "Net increase / (decrease) in cash and cash equivalents", None, vec![line("cf.a", 1), line("cf.b", 1), line("cf.c", 1)]);
    s.add(RowKind::Line, "cf.open", "Cash and cash equivalents at the beginning of the year", None, cash.iter().filter(|m| live(&m.code)).map(|m| code_prev(&m.code, 1)).collect());
    s.lines.last_mut().expect("line").py_fact = true;
    s.add(RowKind::Total, "cf.close", "Cash and cash equivalents at the end of the year", None, vec![line("cf.net", 1), line("cf.open", 1)]);
    s
}
