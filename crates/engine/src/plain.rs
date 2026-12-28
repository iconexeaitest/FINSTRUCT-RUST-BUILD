//! The formats outside Ind AS: companies under Schedule III, Division I, LLPs, proprietors, firms, associations and
//! trusts. All follow the vertical layout with funds and liabilities first. The masters say which heads there are and in
//! what order, so one builder serves them all.
use crate::books::Books;
use crate::cashflow;
use crate::disclosures::{self, Heads};
use crate::master::{Format, Master, MasterLine};
use crate::money::Paise;
use crate::more;
use crate::notes::{self, Table, PAYABLE_AGES, RECEIVABLE_AGES};
use crate::statements::{by_name, code, line, sentence, separate_limit, shown_by_name, size_of, slug, Eps, Pack, RowKind, Sheet, Term};
use std::collections::HashMap;

struct Heading {
    key: String,
    title: String,
    first: &'static MasterLine,
    codes: Vec<&'static MasterLine>,
    note: u32,
}

/// What is left of a head when the items above the limit of Schedule III stand by name.
pub(crate) fn small_rest(b: &Books) -> &'static str {
    if b.new_layout() {
        "Miscellaneous expenses (items above the Schedule III limit are listed by name)"
    } else {
        "Miscellaneous expenses (each item within the Schedule III limit)"
    }
}

/// The equity line that takes this year's result.
fn takes_result(m: &MasterLine) -> bool {
    m.statement == "BS" && m.cf_class == "PROFIT"
}

/// The result that goes to the balance sheet: what is left where a share was already carried to the partners.
pub(crate) fn carried(format: Format, live: &dyn Fn(&str) -> bool) -> &'static str {
    if Master::of(format).statement("PL").any(|m| m.group.starts_with("Appropriation") && live(&m.code)) {
        "pl.carried"
    } else {
        "pl.pat"
    }
}

pub(crate) fn build(books: &Books) -> Pack {
    let master = Master::of(books.format);
    let by_code = books.by_code();
    let live = |c: &str| by_code.get(c).is_some_and(|v| *v != [0, 0]) || books.group.is_none() && books.ledgers.iter().any(|l| l.code == c && (l.cy != 0 || l.py != 0));

    let mut heads: Vec<Heading> = Vec::new();
    for l in master.statement("BS").chain(master.statement("PL")) {
        let i = heads.iter().position(|h| (&h.first.statement, &h.first.group, &h.first.heading) == (&l.statement, &l.group, &l.heading)).unwrap_or_else(|| {
            let key = format!("{}.{}", l.statement.to_lowercase(), slug(&format!("{} {}", l.group, l.heading)));
            heads.push(Heading { key, title: sentence(&l.heading), first: l, codes: vec![], note: 0 });
            heads.len() - 1
        });
        if live(&l.code) || takes_result(l) {
            heads[i].codes.push(l);
        }
    }
    heads.retain(|h| !h.codes.is_empty());
    let sales = heads.iter().filter(|h| h.first.group == "Income" && h.first.heading != "Other income").flat_map(|h| &h.codes);
    let sales: Paise = sales.map(|l| -by_code.get(l.code.as_str()).map_or(0, |v| v[0])).sum();
    let limit = if books.format.is_company() { separate_limit(sales) } else { 0 };

    let carried = carried(books.format, &live);
    let mut notes: Vec<Sheet> = Vec::new();
    for (i, h) in heads.iter_mut().enumerate() {
        h.note = i as u32 + 3;
        let mut n = Sheet::new(&format!("n{}", h.note), &h.title);
        n.note = Some(h.note);
        let mut total = Vec::new();
        for l in &h.codes {
            let k = l.sign();
            let key = format!("{}.{}", n.id, l.code);
            if l.needs_nature() || by_ledger(books, l) {
                // Shown ledger by ledger, because the client's own names say what they are.
                let named: Vec<_> = books.ledgers.iter().filter(|x| x.code == l.code && (l.statement == "BS" || l.is_grant() || size_of(books, x) > limit)).collect();
                let mut rest = vec![code(&l.code, k)];
                for x in &named {
                    let key = format!("{}.L{}", n.id, x.id);
                    n.add(RowKind::Line, &key, &x.name, None, vec![by_name(books, x, k)]);
                    total.push(line(key, 1));
                    rest.push(by_name(books, x, -k));
                }
                let shown = shown_by_name(books, &named);
                if by_code.get(l.code.as_str()).copied().unwrap_or_default() != shown {
                    n.add(RowKind::Line, &key, if l.statement == "BS" || books.new_layout() && !books.format.is_company() { "Others" } else { small_rest(books) }, None, rest);
                    total.push(line(key, 1));
                }
                continue;
            }
            let mut terms = vec![code(&l.code, k)];
            if takes_result(l) {
                terms.push(line(carried, 1));
            }
            n.add(RowKind::Line, &key, caption(books, l, &live), None, terms);
            total.push(line(key, 1));
        }
        n.add(RowKind::Total, &format!("{}.total", n.id), "Total", None, total);
        notes.push(n);
    }

    let bs = balance_sheet(&heads);
    let pl = result(books, &heads);
    let soce = Sheet::new("soce", "Statement of Changes in Equity");
    let last = heads.last().map_or(2, |h| h.note);
    for (n, h) in notes.iter_mut().zip(&heads) {
        n.tables = tables(books, &live, n, h);
    }
    if books.new_layout() {
        let debt = Heads::plain_debt(books.format);
        if let Some(i) = heads.iter().position(|h| h.codes.iter().any(|l| debt.contains(&l.code.as_str()))) {
            notes[i].tables.insert(0, disclosures::terms(books, &debt));
        }
    }
    notes.extend(own_notes(books, &live, last));
    let cfs = if books.cash_flow_left_out().is_some() { Sheet::new("cf", "") } else { cashflow::build(books, &live) };
    let empty = |id: &str| Sheet::new(id, "");
    let mut pack = Pack {
        bs,
        pl,
        oci: empty("oci"),
        soce,
        cfs,
        pl118: empty("p118"),
        recon: empty("r118"),
        notes,
        moved: vec![],
        eps: Eps { basic: [None; 2], diluted: [None; 2] },
        values: HashMap::new(),
    };
    crate::statements::evaluate(&mut pack, books, &by_code);
    if books.format == Format::Div1 {
        pack.eps = crate::statements::eps(books, &pack);
    }
    pack
}

/// Heads that hold whatever has no head of its own. Only the client's own names say what is in them.
fn by_ledger(b: &Books, l: &MasterLine) -> bool {
    let s = l.sub_heading.as_str();
    b.new_layout()
        && (s.starts_with("Administrative and ")
            || s.starts_with("Other current ")
            || ["Other income", "Other expenses", "Other receipts", "Other payables", "Receivables and other assets"].contains(&s)
            || l.is_grant())
}

/// The caption of a head, in the words that fit this entity.
fn caption<'a>(b: &Books, l: &'a MasterLine, live: &dyn Fn(&str) -> bool) -> &'a str {
    match l.code.as_str() {
        "CO_EL007" if b.section8() => "Income and expenditure account, surplus / (deficit)",
        // The advance tax stands on its own line among the assets, so nothing is set off here.
        "LL_EL030" if b.new_layout() && live("LL_AS041") => "Provision for income tax",
        // The client's own ledger says that the advance tax is set off.
        _ if b.new_layout() && l.sub_heading == "Provision for income tax" && b.ledgers.iter().any(|x| x.code == l.code && x.name.to_lowercase().contains("net of")) => {
            "Provision for income tax (net of advance tax)"
        }
        _ => &l.sub_heading,
    }
}

fn balance_sheet(heads: &[Heading]) -> Sheet {
    let mut bs = Sheet::new("bs", "Balance Sheet");
    let mut funds = Vec::new();
    for (side, title, key, total) in [("EQUITY_LIAB", "Funds and liabilities", "bs.el", "Total funds and liabilities"), ("ASSETS", "Assets", "bs.assets", "Total assets")] {
        let equity = heads.iter().any(|h| h.first.code.starts_with("CO_") || h.first.code.starts_with("LL_"));
        let (title, total) = if side == "EQUITY_LIAB" && equity { ("Equity and liabilities", "Total equity and liabilities") } else { (title, total) };
        bs.head(RowKind::Section, title);
        let mut whole = Vec::new();
        let mut groups: Vec<&str> = Vec::new();
        for h in heads.iter().filter(|h| h.first.side.as_deref() == Some(side)) {
            if !groups.contains(&h.first.group.as_str()) {
                groups.push(&h.first.group);
            }
        }
        let fund = |g: &str| heads.iter().any(|h| h.first.group == g && h.first.is_fund());
        let several = groups.iter().filter(|g| fund(g)).count() > 1;
        let last_fund = groups.iter().rfind(|g| fund(g)).copied();
        for g in groups {
            let of: Vec<&Heading> = heads.iter().filter(|h| h.first.side.as_deref() == Some(side) && h.first.group == g).collect();
            bs.head(RowKind::Group, &sentence(g));
            let mut t = Vec::new();
            for h in &of {
                let both = h.codes.iter().any(|l| l.sub_heading.starts_with("Total outstanding dues of"));
                if both {
                    // Dues to micro and small enterprises are shown on the face.
                    for l in &h.codes {
                        let small = l.sub_heading.starts_with("Total outstanding dues of micro");
                        let (k, caption) = if small { ("mse", "Trade payables: micro and small enterprises") } else { ("others", "Trade payables: others") };
                        let k = format!("{}.{k}", h.key);
                        bs.add(RowKind::Line, &k, caption, Some(h.note), vec![line(format!("n{}.{}", h.note, l.code), 1)]);
                        t.push(line(k, 1));
                    }
                    continue;
                }
                bs.add(RowKind::Line, &h.key, &h.title, Some(h.note), vec![line(format!("n{}.total", h.note), 1)]);
                t.push(line(&h.key, 1));
            }
            // A group of one line that says the same needs no total of its own.
            if t.len() == 1 && of[0].title.eq_ignore_ascii_case(g) {
                bs.lines.retain(|l| !(l.kind == RowKind::Group && l.label == sentence(g)));
            } else {
                let sum = if fund(g) && !several { "bs.equity".to_string() } else { format!("bs.sum.{}", slug(&format!("{side} {g}"))) };
                bs.add(RowKind::Subtotal, &sum, &format!("Total {}", lower(g)), None, t);
                t = vec![line(&sum, 1)];
            }
            whole.extend(t.clone());
            if fund(g) && several {
                funds.extend(t);
                if last_fund == Some(g) {
                    bs.add(RowKind::Subtotal, "bs.equity", "Total funds", None, std::mem::take(&mut funds));
                }
            }
        }
        bs.add(RowKind::Total, key, total, None, whole);
    }
    bs
}

fn lower(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_lowercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub(crate) fn has_tax(format: Format) -> bool {
    Master::of(format).statement("PL").any(|m| m.group == "Tax expense")
}

fn result(books: &Books, heads: &[Heading]) -> Sheet {
    let (format, non_profit) = (books.format, books.surplus());
    let mut pl = Sheet::new("pl", books.result_title());
    let word = if non_profit { "Surplus / (deficit)" } else { "Profit / (loss)" };
    let of = |g: &str| -> Vec<&Heading> { heads.iter().filter(|h| h.first.statement == "PL" && h.first.group.starts_with(g)).collect() };
    let put = |pl: &mut Sheet, list: Vec<&Heading>, k: i64| -> Vec<Term> {
        list.into_iter()
            .map(|h| {
                // A loss is positive under these two heads, so the caption says which way to read it.
                let title =
                    if h.title.starts_with("Exceptional items") || h.title.starts_with("Extraordinary items") { format!("{}, loss / (gain)", h.title) } else { h.title.clone() };
                pl.add(RowKind::Line, &h.key, &title, Some(h.note), vec![line(format!("n{}.total", h.note), 1)]);
                line(&h.key, k)
            })
            .collect()
    };
    pl.head(RowKind::Group, "Income");
    let t = put(&mut pl, of("Income"), 1);
    pl.add(RowKind::Subtotal, "pl.income", "Total income", None, t);
    let spent = if non_profit { "expenditure" } else { "expenses" };
    pl.head(RowKind::Group, if non_profit { "Expenditure" } else { "Expenses" });
    let t = put(&mut pl, of("Expen"), 1);
    pl.add(RowKind::Subtotal, "pl.expenses", &format!("Total {spent}"), None, t);
    // Each step starts from the result so far and takes the next items off, only where there are any.
    let mut from = vec![line("pl.income", 1), line("pl.expenses", -1)];
    let special = of("Exceptional");
    let (exceptional, extraordinary): (Vec<&Heading>, Vec<&Heading>) = special.into_iter().partition(|h| h.title.starts_with("Exceptional"));
    let partners = of("Partners' remuneration");
    let mut step = |pl: &mut Sheet, key: &str, label: String, next: Vec<&Heading>, k: i64| {
        if !next.is_empty() {
            pl.add(RowKind::Subtotal, key, &label, None, std::mem::take(&mut from));
            from = vec![line(key, 1)];
            from.extend(put(pl, next, k));
        }
    };
    let associates = of(crate::master::ASSOCIATES);
    let before = [
        (!associates.is_empty(), "share of associates"),
        (!exceptional.is_empty(), "exceptional items"),
        (!extraordinary.is_empty(), "extraordinary items"),
        (!partners.is_empty(), "partners' remuneration"),
    ];
    let name = |from: usize| {
        let mut left: Vec<&str> = before[from..].iter().filter(|b| b.0).map(|b| b.1).collect();
        left.extend(has_tax(format).then_some("tax"));
        let end = left.pop().unwrap_or("tax");
        format!("{word} before {}", if left.is_empty() { end.into() } else { format!("{} and {end}", left.join(", ")) })
    };
    step(&mut pl, "pl.pbs", name(0), associates, 1);
    step(&mut pl, "pl.pbe", name(1), exceptional, -1);
    step(&mut pl, "pl.pbx", name(2), extraordinary, -1);
    step(&mut pl, "pl.pbr", name(3), partners, -1);
    let (tax, closed) = (of("Tax expense"), of("Discontinu"));
    let mut t = from;
    // A proprietor and a trust have no tax line, and need no result before it.
    if has_tax(format) || !closed.is_empty() {
        pl.add(RowKind::Subtotal, "pl.pbt", &format!("{word} before tax"), None, t);
        t = vec![line("pl.pbt", 1)];
        t.extend(put(&mut pl, tax, -1));
    }
    if !closed.is_empty() {
        pl.add(RowKind::Subtotal, "pl.cont", &format!("{word} from continuing operations"), None, t);
        t = vec![line("pl.cont", 1)];
        t.extend(put(&mut pl, closed, 1));
    }
    let year = if non_profit { "Excess of income over expenditure / (expenditure over income) for the year".into() } else { format!("{word} for the year") };
    pl.add(RowKind::Total, "pl.pat", &year, None, t);
    let shares = put(&mut pl, of("Appropriation"), -1);
    if !shares.is_empty() {
        let label = if format.is_company() { "Attributable to the owners of the parent" } else { "Balance carried to the balance sheet" };
        pl.add(RowKind::Subtotal, "pl.carried", label, None, [vec![line("pl.pat", 1)], shares].concat());
    }
    pl
}

/// The tables of a note: what the format asks for beyond the balances themselves.
fn tables(b: &Books, live: &dyn Fn(&str) -> bool, n: &Sheet, h: &Heading) -> Vec<Table> {
    let company = b.format == Format::Div1;
    let year = [b.year_end, b.year_end - 1];
    let like = |t: &str| h.codes.iter().filter(|l| l.sub_heading.to_lowercase().contains(t)).map(|l| l.code.as_str()).collect::<Vec<_>>();
    let mut out = Vec::new();
    let contra = |soft: bool| {
        let word = if soft { "accumulated amortisation" } else { "accumulated depreciation" };
        Master::of(b.format).statement("BS").find(|m| m.heading == h.first.heading && m.sub_heading.to_lowercase().contains(word)).map(|m| m.code.as_str())
    };
    let charge = |soft: bool| {
        let all: Vec<&str> = Master::of(b.format).statement("PL").filter(|m| m.heading.starts_with("Depreciation")).map(|m| m.code.as_str()).collect();
        if soft {
            all.get(1).copied()
        } else {
            all.first().copied()
        }
    };
    if b.new_layout() {
        match h.first.heading.as_str() {
            "Trade receivables" => out.push(more::split(b, live, "split-receivables", "Trade receivables")),
            "Long-term loans and advances" if company || b.format == Format::Llp => out.push(more::split(b, live, "split-long", "Long-term loans and advances")),
            "Short-term loans and advances" if company || b.format == Format::Llp => out.push(more::split(b, live, "split-short", "Short-term loans and advances")),
            "Reserves and surplus" if company => out.extend(more::reserves(b, n, carried(b.format, live))),
            t if t.starts_with("Changes in inventories") => out.extend(more::stock_joined(b)),
            "Capital grants" => out.push(more::grants(b, &h.codes.iter().map(|l| l.code.as_str()).collect::<Vec<_>>())),
            "Deferred tax liabilities (net)" | "Deferred tax assets (net)" => {
                let all =
                    |side: &str| Master::of(b.format).statement("BS").filter(|m| m.heading == format!("Deferred tax {side} (net)")).map(|m| m.code.as_str()).collect::<Vec<_>>();
                let k = if h.first.heading.contains("assets") { 1 } else { -1 };
                let alone = !(all("assets").iter().any(|c| live(c)) && all("liabilities").iter().any(|c| live(c)));
                let charge: Vec<&str> = Master::of(b.format).statement("PL").filter(|m| m.sub_heading == "Deferred tax").map(|m| m.code.as_str()).collect();
                out.extend(notes::deferred(b, k, &all(if k == 1 { "assets" } else { "liabilities" }), &charge, None, alone));
            }
            "Other expenses" => out.extend(more::sundry(b, live)),
            _ => {}
        }
    }
    if let Some(g) = &b.group {
        match h.first.heading.as_str() {
            "Goodwill on consolidation" => out.extend(more::goodwill(b, g)),
            "Investments accounted for using the equity method" => out.push(more::equity_method(b, g)),
            "Minority interest" => out.push(more::others(b, g)),
            _ => {}
        }
    }
    match h.first.heading.as_str() {
        "Property, Plant and Equipment" | "Fixed assets" => out.extend(notes::movement(b, live, "ppe", &h.first.heading, contra(false).unwrap_or(""), charge(false).unwrap_or(""))),
        // Only where the format keeps amortisation apart; elsewhere one ledger covers both.
        "Intangible assets" if charge(true).is_some() => {
            out.extend(notes::movement(b, live, "intangible", &h.first.heading, contra(true).unwrap_or(""), charge(true).unwrap_or("")))
        }
        "Capital work-in-progress" if company => out.push(notes::projects(b, "cwip", "Ageing of capital work-in-progress", &h.first.code)),
        "Intangible assets under development" if company => out.push(notes::projects(b, "development", "Ageing of intangible assets under development", &h.first.code)),
        "Trade receivables" if company => {
            let doubtful = like("doubtful").into_iter().filter(|c| !like("allowance").contains(c)).collect::<Vec<_>>();
            let good: Vec<&str> = h.codes.iter().map(|l| l.code.as_str()).filter(|c| !doubtful.contains(c) && !like("allowance").contains(c)).collect();
            let parts: [(&str, &str, &[&str]); 2] = [("good", "Considered good", &good), ("impaired", "Considered doubtful", &doubtful)];
            // Schedule III splits the debts at six months on the face of this note. The ageing must say the same.
            let old = like("exceeding six months");
            let split = old.iter().any(|c| live(c)) && good.iter().all(|c| !live(c) || old.contains(c) || like("less than six months").contains(c));
            for (y, end) in year.iter().enumerate() {
                let title = format!("Ageing from the due date of payment, before the allowance, 31 March {end}");
                let mut m = notes::Make {
                    t: notes::ageing(b, live, &format!("receivables{y}"), &title, &RECEIVABLE_AGES, y, 1, &parts, ["Undisputed trade receivables", "Disputed trade receivables"]),
                };
                if split {
                    let mut t: Vec<Term> = (0..2).flat_map(|d| (2..6).map(move |a| (d, a))).map(|(d, a)| m.at(&format!("good{d}"), &a.to_string(), 1)).collect();
                    t.extend(notes::balance(&old, y, -1));
                    m.tie("Considered good: the debts older than six months do not come to the ledgers for debts exceeding six months", t);
                }
                out.push(m.t);
            }
        }
        "Trade payables" => {
            let small = like("dues of micro");
            let others: Vec<&str> = h.codes.iter().map(|l| l.code.as_str()).filter(|c| !small.contains(c)).collect();
            if company {
                let parts: [(&str, &str, &[&str]); 2] = [("mse", "Micro and small enterprises", &small), ("others", "Others", &others)];
                for (y, end) in year.iter().enumerate() {
                    let title = format!("Ageing from the due date of payment, 31 March {end}");
                    out.push(notes::ageing(b, live, &format!("payables{y}"), &title, &PAYABLE_AGES, y, -1, &parts, ["Undisputed trade payables", "Disputed trade payables"]));
                }
            }
            if !small.is_empty() {
                out.push(notes::msmed(b, &small));
            }
        }
        "Share capital" if live("CO_EL001") => out.extend(notes::shares(b, year, "CO_EL001")),
        "Partners' capital account" | "Partners' capital accounts" => {
            let notes = partner_notes(n, live, b.format);
            out.push(disclosures::partners(b, &notes, 0));
            if b.new_layout() && !b.no_last_year() {
                out.push(disclosures::partners(b, &notes, 1));
            }
            if b.new_layout() {
                out.push(more::sharing(b, live));
            }
        }
        "Long-term borrowings" if company && !b.new_layout() => {
            let debt = Heads::plain_debt(b.format);
            out.push(disclosures::terms(b, &debt));
        }
        "Other expenses" if company && live("CO_PL055") => out.push(notes::csr(b, "CO_PL055")),
        _ => {}
    }
    // Whoever has its accounts audited under a law gives these dues (MSMED Act, 2006, section 22), nil included.
    if b.new_layout() && b.format.is_non_profit() && h.codes.iter().any(|l| l.sub_heading == "Sundry creditors" && live(&l.code)) {
        out.push(notes::msmed(b, &[]));
    }
    out
}

/// The notes whose totals the table of partners' accounts must come to: capital, then current accounts.
fn partner_notes(capital: &Sheet, live: &dyn Fn(&str) -> bool, format: Format) -> Vec<String> {
    let no = capital.note.unwrap_or(0);
    let current = Master::of(format).statement("BS").any(|m| m.heading.starts_with("Partners' current account") && (live(&m.code) || takes_result(m)));
    let mut out = vec![format!("n{no}.total")];
    if current {
        out.push(format!("n{}.total", no + 1));
    }
    out
}

/// Notes that no line of the statements leads to.
fn own_notes(b: &Books, live: &dyn Fn(&str) -> bool, last: u32) -> Vec<Sheet> {
    let mut out: Vec<Sheet> = Vec::new();
    let mut put = |title: &str, tables: Vec<Table>| {
        let no = last + 1 + out.len() as u32;
        let mut s = Sheet::new(&format!("n{no}"), title);
        s.note = Some(no);
        if title == more::CONTINGENT {
            more::words_only(&mut s);
        } else {
            s.head(RowKind::Group, "Given by the entity");
        }
        s.tables = tables;
        out.push(s);
    };
    if b.new_layout() {
        put(more::CONTINGENT, vec![]);
        if b.format.is_company() {
            put("Earnings per share", vec![more::eps(b, live)]);
        }
    }
    if b.format.is_non_profit() {
        put("Receipts and payments account", vec![disclosures::receipts(b)]);
    }
    if b.format.is_company() || b.format == Format::Llp {
        put("Related party disclosures", disclosures::parties(b));
    }
    if b.new_layout() {
        put("Size of the entity", vec![more::size(b, live)]);
        if let Some(t) = more::benefits(b) {
            put("Employee benefits", more::gratuity(b).into_iter().chain(more::five_years(b)).chain([t]).collect());
        }
        let moved = more::funds(b, live);
        if !moved.is_empty() {
            put("Movement in funds", moved);
        }
        if let Some(t) = Some(b).filter(|b| b.format == Format::Div1).and_then(|b| more::foreign(b, live)) {
            put("Foreign currency", vec![t]);
        }
    }
    if b.format == Format::Div1 && !b.ratios_left_out() {
        put("Ratios", vec![disclosures::ratios(b, live, &Heads::div1())]);
    }
    if let Some(g) = b.group.as_ref().filter(|_| b.format == Format::Div1) {
        put("Entities in the group and what each brings", more::group(b, g));
        if g.segments {
            put("Segments", more::group_segments(b));
        }
    }
    if b.new_layout() && b.format == Format::Div1 {
        put("Additional regulatory information", vec![more::regulatory(b, live)]);
        put("Approval of the financial statements", vec![more::approval(b)]);
    }
    let own = disclosures::custom(b);
    if !own.is_empty() {
        put("Other disclosures", own);
    }
    out
}
