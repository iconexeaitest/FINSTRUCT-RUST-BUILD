//! Cash flow by the indirect method (Ind AS 7). Every balance sheet code belongs to exactly one line, and
//! each non-cash item is taken out of the balance sheet movement it caused, so the total always equals the
//! movement in cash. A person may put a ledger in another class; the amount then leaves one line and enters another,
//! so the total still holds. `tests/random_books.rs` proves both.
use crate::books::{Books, Ledger};
use crate::master::{Format, Master, MasterLine};
use crate::statements::{code, code_prev, line, line_prev, RowKind, Sheet, Term};
use serde::Serialize;

pub const NON_CASH: &str = "cf.noncash";
/// Money received for fixed assets sold this year. The books hold only the result, so a person gives it.
pub const SOLD_FOR: &str = "cf.sold.cy";

/// The cash flow line a balance sheet code moves. `None` for cash itself and for reserves, which share one line.
pub fn line_for(m: &MasterLine) -> Option<(&'static str, &'static str)> {
    if !m.code.starts_with("IA_") {
        return plain_line(m);
    }
    let h = m.heading.as_str();
    let assets = m.side.as_deref() == Some("ASSETS");
    Some(match m.code.as_str() {
        "IA_AS031" | "IA_EL041" | "IA_AS063" | "IA_EL051" => PPE,
        "IA_AS055" => INTEREST,
        "IA_EL039" | "IA_EL065" => FINANCE_COSTS,
        "IA_EL040" | "IA_EL062" | "IA_EL063" => DIVIDENDS,
        "IA_EL061" => EQUITY,
        "IA_GE001" => NCI,
        "IA_GA001" => INVESTMENTS,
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

const RECEIVABLES: (&str, &str) = ("cf.wc.receivables", "(Increase) / decrease in trade receivables");
const INVENTORIES: (&str, &str) = ("cf.wc.inventories", "(Increase) / decrease in inventories");
const OTHER_ASSETS: (&str, &str) = ("cf.wc.other-assets", "(Increase) / decrease in loans, advances and other assets");
const PAYABLES: (&str, &str) = ("cf.wc.payables", "Increase / (decrease) in trade payables");
const PROVISIONS: (&str, &str) = ("cf.wc.provisions", "Increase / (decrease) in provisions");
const OTHER_LIABILITIES: (&str, &str) = ("cf.wc.other-liabilities", "Increase / (decrease) in other liabilities");
const PLAIN_WORKING: [(&str, &str); 6] = [RECEIVABLES, INVENTORIES, OTHER_ASSETS, PAYABLES, PROVISIONS, OTHER_LIABILITIES];
const FUNDS: (&str, &str) = ("cf.fin.funds", "Capital and funds introduced, net of drawings and amounts used");
const GRANTS: (&str, &str) = ("cf.fin.grants", "Capital grants received, net of amounts taken to income");

/// The same for the formats outside Ind AS, whose masters say what class each head is.
fn plain_line(m: &MasterLine) -> Option<(&'static str, &'static str)> {
    let (h, s) = (m.heading.to_lowercase(), m.sub_heading.to_lowercase());
    let company = m.code.starts_with("CO_");
    if m.is_cash() {
        return None;
    }
    match m.code.as_str() {
        "CO_GE002" => return Some(NCI),
        "CO_GA001" => return Some(ACQUISITIONS),
        "CO_GA002" => return Some(INVESTMENTS),
        _ => {}
    }
    if m.cf_class == "TAX" {
        return Some(TAX);
    }
    if s == "profit and loss transfer account" {
        return Some(if company { DIVIDENDS } else { FUNDS });
    }
    let line = if m.side.as_deref() == Some("ASSETS") {
        match m.cf_class.as_str() {
            "OPERATING_NONCASH" if s.contains("depreciation") || s.contains("amortisation") => PPE,
            "OPERATING_NONCASH" if s.contains("diminution") => INVESTMENTS,
            // Every allowance goes with receivables, where the charge for it is set off.
            "OPERATING_NONCASH" => RECEIVABLES,
            "INVESTING" if s.starts_with("interest accrued") => INTEREST,
            "INVESTING" if s == "capital advances" => PPE,
            "INVESTING" if h.contains("investments") => INVESTMENTS,
            "INVESTING" if h.contains("bank balances") || s.starts_with("bank deposits") => DEPOSITS,
            "INVESTING" if h.contains("loans and advances") => LOANS,
            "INVESTING" => PPE,
            _ if h == "inventories" => INVENTORIES,
            _ if h.contains("receivables") || h == "debtors" || s.contains("trade receivables") => RECEIVABLES,
            _ => OTHER_ASSETS,
        }
    } else {
        match m.cf_class.as_str() {
            _ if m.is_fund() && !company => FUNDS,
            "FINANCING" if m.is_fund() || s.contains("application money") => EQUITY,
            _ if m.is_fund() || s.contains("dividend") => DIVIDENDS,
            "FINANCING" if h == "capital grants" => GRANTS,
            "FINANCING" if s.starts_with("interest accrued") => FINANCE_COSTS,
            "FINANCING" if s.contains("finance lease") => LEASES,
            "FINANCING" if h == "short-term borrowings" && !s.contains("long-term") => SHORT_TERM,
            "FINANCING" => LONG_TERM,
            _ if h.contains("provisions") => PROVISIONS,
            _ if h == "trade payables" || s == "sundry creditors" || s.contains("trade payables") => PAYABLES,
            _ => OTHER_LIABILITIES,
        }
    };
    Some(line)
}

/// How an income or an expense enters the cash flow.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Profit,
    Depreciation,
    CreditLoss,
    Unwinding,
    ShareBased,
    Finance,
    Interest,
    InvestmentGain,
    AssetSale,
    Tax,
    Discontinued,
    /// A share of profit already carried to the partners' accounts.
    Appropriation,
    /// Interest credited to the partners' accounts. Nothing is paid until they draw it.
    Credited,
}

fn role_is(m: &MasterLine, r: Role) -> bool {
    m.statement == "PL" && role(m) == r
}

fn role(m: &MasterLine) -> Role {
    let c = m.code.as_str();
    if c.starts_with("IA_") {
        return match c {
            "IA_PL036" => Role::CreditLoss,
            "IA_PL022" => Role::Unwinding,
            "IA_PL017" => Role::ShareBased,
            "IA_PL045" | "IA_PL046" => Role::Discontinued,
            "IA_GP001" => Role::InvestmentGain,
            _ if m.group == "Appropriation" => Role::Appropriation,
            _ if DEPRECIATION.contains(&c) => Role::Depreciation,
            _ if TAX_EXPENSE.contains(&c) => Role::Tax,
            _ if ASSET_SALES.contains(&c) => Role::AssetSale,
            _ if INVESTMENT_GAINS.contains(&c) => Role::InvestmentGain,
            _ if FINANCE.contains(&c) => Role::Finance,
            _ if INTEREST_INCOME.contains(&c) => Role::Interest,
            _ => Role::Profit,
        };
    }
    let s = m.sub_heading.to_lowercase();
    match m.cf_class.as_str() {
        _ if m.group.starts_with("Discontinu") => Role::Discontinued,
        _ if m.group.starts_with("Appropriation") => Role::Appropriation,
        "TAX" => Role::Tax,
        "OPERATING_NONCASH" if s.contains("doubtful") => Role::CreditLoss,
        "OPERATING_NONCASH" if s.contains("diminution") => Role::InvestmentGain,
        "OPERATING_NONCASH" if s.contains("stock option") => Role::ShareBased,
        "OPERATING_NONCASH" => Role::Depreciation,
        "FINANCING" if s == "interest on partners' capital" => Role::Credited,
        "FINANCING" => Role::Finance,
        "INVESTING" if s.starts_with("interest") || s.starts_with("dividend") => Role::Interest,
        "INVESTING" if s.contains("sale of property") => Role::AssetSale,
        "INVESTING" => Role::InvestmentGain,
        _ => Role::Profit,
    }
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
const NCI: (&str, &str) = ("cf.fin.nci", "Dividends paid to and other dealings with non-controlling interests");
/// The effect of exchange rates on cash held abroad stands apart from the three activities (Ind AS 7, paragraph 28).
pub const FX: &str = "cf.fx";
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
    let at = |line: &str, fixed| Flow { line: line.into(), class: class(line), fixed };
    let non_cash = |line: &str, fixed| Flow { line: line.into(), class: "non_cash", fixed: Some(fixed) };
    match m.statement.as_str() {
        "BS" => match line_for(m) {
            None => Flow { line: "cf.close".into(), class: "cash", fixed: Some("This is the cash that the statement explains") },
            Some(DIVIDENDS) if m.heading == "Other equity" => at(DIVIDENDS.0, Some("Follows the statement of changes in equity")),
            Some(l) if m.is_fund() && [DIVIDENDS, FUNDS].contains(&l) => at(l.0, Some("Follows the owners' funds in the balance sheet")),
            Some((line, _)) => at(line, None),
        },
        "PL" => match role(m) {
            Role::Depreciation => non_cash("cf.depreciation", "Moves no cash. It is added back and set against the asset"),
            Role::CreditLoss => non_cash("cf.credit-loss", "Moves no cash. It is added back and set against receivables"),
            Role::Unwinding => non_cash("cf.unwinding", "Moves no cash. It is added back and set against provisions"),
            Role::ShareBased => non_cash("cf.share-based", "Moves no cash. It is added back and set against reserves"),
            Role::Appropriation => non_cash(FUNDS.0, "Moves no cash. It carries the profit to the partners' accounts"),
            Role::Credited => non_cash(FUNDS.0, "Moves no cash. It is credited to the partners' accounts"),
            Role::Tax => at(TAX.0, Some("Income tax is shown on its own line")),
            Role::AssetSale => at(PPE.0, Some("Goes with the money received for the asset")),
            Role::InvestmentGain => at(INVESTMENTS.0, Some("Goes with the money received for the investment")),
            Role::Finance => at(FINANCE_COSTS.0, None),
            Role::Interest => at(INTEREST.0, None),
            Role::Discontinued => at("cf.discontinued", Some("Discontinued operations are shown apart")),
            Role::Profit => at(IN_PROFIT, None),
        },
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
    if !m.code.starts_with("IA_") {
        let mut out = PLAIN_WORKING.to_vec();
        out.extend([TAX, PPE, INVESTMENTS, LOANS, DEPOSITS, INTEREST, EQUITY, LONG_TERM, SHORT_TERM, LEASES, FINANCE_COSTS]);
        return out;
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
    let m = Master::find(&l.code)?;
    let own = flow_for(m);
    Some(match &l.flow {
        Some(f) if choices(m).iter().any(|c| c.0 == f) => Flow { line: f.clone(), class: class(f), fixed: None },
        _ => own,
    })
}

/// The same within its year. A year signed in version 4.0 keeps interest to partners as a finance cost.
pub fn flow_in(b: &Books, l: &Ledger) -> Option<Flow> {
    if b.new_layout() || !Master::find(&l.code).is_some_and(|m| role_is(m, Role::Credited)) {
        return flow_of(l);
    }
    let line = l.flow.clone().filter(|f| [IN_PROFIT, INTEREST.0, PPE.0, INVESTMENTS.0, FINANCE_COSTS.0].contains(&f.as_str())).unwrap_or_else(|| FINANCE_COSTS.0.into());
    Some(Flow { class: class(&line), line, fixed: None })
}

/// What a person's choices add to each line and take from the line the head gives. Each move adds up to nil.
fn chosen(books: &Books) -> Vec<(String, Term)> {
    let mut out = Vec::new();
    let old = |m: &MasterLine| !books.new_layout() && role_is(m, Role::Credited);
    for l in books.ledgers.iter().filter(|l| l.flow.is_some()) {
        let (Some(m), Some(to)) = (Master::find(&l.code), flow_in(books, l)) else { continue };
        let mut from = flow_for(m);
        if old(m) {
            from.line = FINANCE_COSTS.0.into();
        }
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
    let master = Master::of(books.format);
    let ind_as = books.format == Format::Div2;
    let company = books.format.is_company();
    let new = books.new_layout();
    // Interest credited to partners was a finance cost paid until version 4.1.
    let role = |m: &MasterLine| Some(role(m)).filter(|r| new || *r != Role::Credited).unwrap_or(Role::Finance);
    let sold = new && (master.statement("PL").any(|m| live(&m.code) && role(m) == Role::AssetSale) || books.facts.contains_key(SOLD_FOR));
    let got = |k: i64| -> Vec<Term> {
        if sold {
            vec![Term::Fact { cy: SOLD_FOR.into(), py: "cf.none".into(), k, need: false }]
        } else {
            vec![]
        }
    };
    let release = |k: i64| -> Vec<Term> {
        if new && master.statement("BS").any(|m| live(&m.code) && line_for(m) == Some(GRANTS)) {
            vec![Term::Fact { cy: crate::more::RELEASED.into(), py: "cf.none".into(), k, need: false }]
        } else {
            vec![]
        }
    };
    let mut s = Sheet::new("cf", if ind_as { "Statement of Cash Flows" } else { "Cash Flow Statement" });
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
    let role_codes = |list: &[Role], k: i64| -> Vec<Term> { master.statement("PL").filter(|m| live(&m.code) && list.contains(&role(m))).map(|m| code(&m.code, k)).collect() };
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
    // Without tax or discontinued operations the profit and loss account has one result only.
    let taxed = crate::plain::has_tax(books.format) || !role_codes(&[Role::Discontinued], 1).is_empty();
    let word = if books.surplus() { "Surplus / (deficit)" } else { "Profit / (loss)" };
    let (from, label) = if taxed { ("pl.pbt", format!("{word} before tax")) } else { ("pl.pat", format!("{word} for the year")) };
    s.add(RowKind::Line, "cf.pbt", &label, None, vec![line(from, 1)]);
    let mut op = vec![line("cf.pbt", 1)];
    put(&mut s, ("cf.discontinued", "Profit / (loss) from discontinued operations"), vec![role_codes(&[Role::Discontinued], -1)], &mut op);
    put(&mut s, ("cf.depreciation", "Depreciation and amortisation"), vec![role_codes(&[Role::Depreciation], 1)], &mut op);
    put(&mut s, ("cf.credit-loss", if ind_as { "Allowance for expected credit loss" } else { "Provision for doubtful debts" }), vec![role_codes(&[Role::CreditLoss], 1)], &mut op);
    put(&mut s, ("cf.share-based", "Share-based payment expense"), vec![role_codes(&[Role::ShareBased], 1)], &mut op);
    put(&mut s, ("cf.unwinding", "Unwinding of discount on provisions"), vec![role_codes(&[Role::Unwinding], 1)], &mut op);
    put(&mut s, ("cf.finance-costs", "Finance costs"), vec![role_codes(&[Role::Finance], 1)], &mut op);
    put(&mut s, ("cf.partners-interest", "Interest credited to partners"), vec![role_codes(&[Role::Credited], 1)], &mut op);
    put(&mut s, ("cf.grant-release", "Capital grants taken to income"), vec![release(-1)], &mut op);
    // In a group the share of the results of associates is taken out here as well, and often alone.
    let gains = [Role::Interest, Role::InvestmentGain, Role::AssetSale];
    let shares = |m: &crate::master::MasterLine| m.sub_heading.starts_with("Share of profit");
    let any = |of: bool| master.statement("PL").any(|m| live(&m.code) && gains.contains(&role(m)) && shares(m) == of);
    let label = match (any(true), any(false)) {
        (true, false) => "Share of results of associates and joint ventures",
        (true, true) => "Share of results of associates and joint ventures, and interest, dividends and gains shown under investing",
        _ => "Interest, dividends and gains shown under investing",
    };
    put(&mut s, ("cf.investing-income", label), vec![role_codes(&[Role::Interest, Role::InvestmentGain, Role::AssetSale], 1)], &mut op);
    let remeasured: Vec<&str> = master.statement("OCI").filter(|m| !["TAX", "INVESTING"].contains(&m.cf_class.as_str()) && m.code != "IA_OC003").map(|m| m.code.as_str()).collect();
    put(&mut s, ("cf.oci", "Remeasurements in other comprehensive income"), vec![codes(&remeasured, -1)], &mut op);
    // What a person moved here says what it is.
    let mut said: Vec<&str> = books.reclass.iter().filter(|r| r.to_line == NON_CASH || r.from_line == NON_CASH).map(|r| r.description.trim()).collect();
    said.dedup();
    let named = match said[..] {
        [one] if new && !one.is_empty() && one.chars().count() <= 90 => one.to_string(),
        _ => "Other non-cash items".into(),
    };
    put(&mut s, (NON_CASH, &named), vec![], &mut op);
    s.add(
        RowKind::Subtotal,
        "cf.before-wc",
        if books.surplus() { "Operating surplus before working capital changes" } else { "Operating profit before working capital changes" },
        None,
        op,
    );
    let mut wc = vec![line("cf.before-wc", 1)];
    let mut done: Vec<&str> = Vec::new();
    // Outside Ind AS a person may also choose a line that no head of the format leads to.
    let working = master.statement("BS").filter_map(line_for).chain(PLAIN_WORKING.into_iter().filter(|_| !ind_as));
    for def in working.filter(|d| d.0.starts_with("cf.wc.")) {
        if done.contains(&def.0) {
            continue;
        }
        done.push(def.0);
        // The allowance and the unwinding are already added back above.
        let non_cash = match def.0 {
            "cf.wc.receivables" => role_codes(&[Role::CreditLoss], -1),
            "cf.wc.provisions" => role_codes(&[Role::Unwinding], -1),
            _ => vec![],
        };
        put(&mut s, def, vec![moves(def.0), non_cash], &mut wc);
    }
    s.add(RowKind::Subtotal, "cf.generated", "Cash generated from operations", None, wc);
    let mut a = vec![line("cf.generated", 1)];
    put(&mut s, TAX, vec![role_codes(&[Role::Tax], -1), codes(&OCI_TAX, -1), moves(TAX.0)], &mut a);
    s.add(RowKind::Subtotal, "cf.a", "Net cash from / (used in) operating activities", None, a);

    s.head(RowKind::Group, "B. Cash flows from investing activities");
    let mut b = vec![];
    let bought = (PPE.0, if sold { "Purchase of property, plant, equipment and intangible assets" } else { PPE.1 });
    put(&mut s, bought, vec![moves(PPE.0), role_codes(&[Role::Depreciation], -1), role_codes(&[Role::AssetSale], -1), codes(&["IA_OC003"], -1), got(-1)], &mut b);
    put(&mut s, ("cf.inv.ppe-sold", "Proceeds from sale of property, plant and equipment"), vec![got(1)], &mut b);
    put(&mut s, INVESTMENTS, vec![moves(INVESTMENTS.0), role_codes(&[Role::InvestmentGain], -1), codes(&["IA_OC002", "IA_OC006", "IA_GC001", "IA_GC002"], -1)], &mut b);
    put(&mut s, ACQUISITIONS, vec![moves(ACQUISITIONS.0)], &mut b);
    put(&mut s, LOANS, vec![moves(LOANS.0)], &mut b);
    put(&mut s, DEPOSITS, vec![moves(DEPOSITS.0)], &mut b);
    put(&mut s, INTEREST, vec![role_codes(&[Role::Interest], -1), moves(INTEREST.0)], &mut b);
    s.add(RowKind::Subtotal, "cf.b", "Net cash from / (used in) investing activities", None, b);

    s.head(RowKind::Group, "C. Cash flows from financing activities");
    let mut c = vec![];
    put(&mut s, EQUITY, vec![moves(EQUITY.0)], &mut c);
    put(&mut s, LONG_TERM, vec![moves(LONG_TERM.0)], &mut c);
    put(&mut s, SHORT_TERM, vec![moves(SHORT_TERM.0)], &mut c);
    put(&mut s, LEASES, vec![moves(LEASES.0)], &mut c);
    put(&mut s, FINANCE_COSTS, vec![role_codes(&[Role::Finance], -1), moves(FINANCE_COSTS.0)], &mut c);
    // Reserves: this year's trial balance carries opening balances, so anything beyond last year's
    // closing (opening, profit and other comprehensive income) was a payment or a transfer.
    let mut reserves = moves(DIVIDENDS.0);
    for m in master.statement("BS").filter(|m| m.heading == "Other equity" && line_for(m) == Some(DIVIDENDS) && live(&m.code)) {
        reserves.extend([code(&m.code, -1), code_prev(&m.code, 1)]);
    }
    let shared = master.statement("PL").any(|m| m.group == "Appropriation" && live(&m.code));
    reserves.push(line_prev(if company { crate::plain::carried(books.format, live) } else { "pl.pat" }, -1));
    if ind_as {
        reserves.push(line_prev(if shared { "oci.owners" } else { "oci.total" }, -1));
    }
    reserves.extend(role_codes(&[Role::ShareBased], -1));
    if company {
        put(&mut s, DIVIDENDS, vec![reserves], &mut c);
        // The share of the result that goes to them is no payment.
        put(&mut s, NCI, vec![moves(NCI.0), role_codes(&[Role::Appropriation], -1)], &mut c);
    } else {
        // The year's result reaches the funds in the balance sheet, less any share already carried to the partners.
        let funds = vec![moves(FUNDS.0), vec![line_prev(crate::plain::carried(books.format, live), -1)], role_codes(&[Role::Appropriation, Role::Credited], -1)];
        put(&mut s, FUNDS, funds, &mut c);
        put(&mut s, (GRANTS.0, if new { "Capital grants received" } else { GRANTS.1 }), vec![moves(GRANTS.0), release(1)], &mut c);
    }
    s.add(RowKind::Subtotal, "cf.c", "Net cash from / (used in) financing activities", None, c);

    let cash: Vec<&MasterLine> = master.statement("BS").filter(|m| m.is_cash()).collect();
    s.add(RowKind::Subtotal, "cf.net", "Net increase / (decrease) in cash and cash equivalents", None, vec![line("cf.a", 1), line("cf.b", 1), line("cf.c", 1)]);
    let mut close = vec![line("cf.net", 1), line("cf.open", 1)];
    if used(FX) {
        put(&mut s, (FX, "Effect of exchange rate changes on cash and cash equivalents"), vec![], &mut close);
    }
    s.add(RowKind::Line, "cf.open", "Cash and cash equivalents at the beginning of the year", None, cash.iter().filter(|m| live(&m.code)).map(|m| code_prev(&m.code, 1)).collect());
    s.lines.last_mut().expect("line").py_fact = true;
    s.add(RowKind::Total, "cf.close", "Cash and cash equivalents at the end of the year", None, close);
    s
}
