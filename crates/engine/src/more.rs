//! The notes that version 4.1 adds. A year signed before has none of them (`Books::new_layout`).
use crate::books::Books;
use crate::disclosures::{actuary, heads, Heads};
use crate::master::{Format, Master, MasterLine};
use crate::money::{show, Paise};
use crate::notes::{at_ends, balance, calc, for_years, list_words, Cell, How, Make, Table};
use crate::statements::{line, line_prev, separate_limit, RowKind, Sheet, Term};
use RowKind::{Line as Plain, Subtotal, Total};

const YEARS: [&str; 2] = ["0", "1"];
type Live<'a> = &'a dyn Fn(&str) -> bool;

fn ends(b: &Books, what: &str) -> Vec<String> {
    [b.year_end, b.year_end - 1].map(|y| format!("{what} 31 March {y}")).to_vec()
}
fn pick(b: &Books, want: &dyn Fn(&MasterLine) -> bool) -> Vec<&'static str> {
    Master::of(b.format).lines.iter().filter(|l| l.mappable() && want(l)).map(|l| l.code.as_str()).collect()
}
/// Ledgers in use whose name holds one of these words.
fn named(b: &Books, words: &[&str], want: &dyn Fn(&MasterLine) -> bool) -> bool {
    let master = Master::of(b.format);
    b.ledgers.iter().filter(|l| l.cy != 0 || l.py != 0).any(|l| master.get(&l.code).is_some_and(want) && words.iter().any(|w| l.name.to_lowercase().contains(w)))
}

/// Statements in words, one to a row.
struct Say<'a> {
    b: &'a Books,
    m: Make,
}
impl<'a> Say<'a> {
    fn new(b: &'a Books, id: &str, title: &str, col: &str) -> Self {
        Say { b, m: Make::new(b, id, title, vec![col.into()]) }
    }
    fn row(&mut self, on: bool, key: &str, label: &str) {
        if on {
            let cells = vec![self.m.words(self.b, key, "0", true)];
            self.m.row(Plain, label, cells);
        }
    }
}

/// Income from the entity's own activity, without other income.
fn sales(b: &Books) -> Vec<&'static str> {
    pick(b, &|l| l.statement == "PL" && l.group == "Income" && l.heading != "Other income")
}

/// What Schedule III asks a company to say in words: Division I, Part I, paragraph 6 Y; Division II, Part I, paragraph 6 L.
pub(crate) fn regulatory(b: &Books, live: Live) -> Table {
    let any = |want: &dyn Fn(&MasterLine) -> bool| pick(b, want).iter().any(|c| live(c));
    let working = any(&|l| l.heading.to_lowercase().contains("borrowings") && l.current == Some(true) && l.sub_heading.contains("from banks"));
    // A loan from a director is not one from a bank or a financial institution.
    let master = Master::of(b.format);
    let own = ["related part", "director", "deposits", "debentures", "deferred payment", "lease"];
    let debt = Heads::debt_of(b.format).iter().any(|c| live(c) && master.get(c).is_some_and(|l| !own.iter().any(|w| l.sub_heading.to_lowercase().contains(w))));
    let block = any(&|l| l.heading == "Property, Plant and Equipment");
    let land = any(&|l| {
        ["Property, Plant and Equipment", "Investment property"].contains(&l.heading.as_str())
            && ["land", "building", "investment property"].iter().any(|w| l.sub_heading.to_lowercase().contains(w))
    });
    let mut s = Say::new(b, "regulatory", "Additional information that Schedule III asks for", "Statement");
    s.row(working, "returns", "Quarterly returns to banks for working capital, against the books");
    s.row(debt, "purpose", "Use of the borrowings from banks and financial institutions");
    s.row(debt, "charges", "Charges to be registered, or satisfied, with the Registrar after the time allowed");
    s.row(debt, "defaulter", "Wilful defaulter");
    s.row(land, "deeds", "Title deeds of immovable property");
    s.row(block, "revalued", "Revaluation of property, plant and equipment");
    for (key, label) in [
        ("lent", "Loans to promoters, directors, key managers and related parties that are repayable on demand or without terms"),
        ("benami", "Proceedings for holding benami property"),
        ("struck", "Dealings with companies struck off the register"),
        ("layers", "Limit on the number of layers of companies"),
        ("schemes", "Schemes of arrangement approved in the year"),
        ("passed", "Funds advanced, lent or received for passing on to others through intermediaries"),
        ("undisclosed", "Income disclosed or surrendered in a tax assessment and not in the books"),
        ("crypto", "Dealings in crypto currency or virtual currency"),
    ] {
        s.row(true, key, label);
    }
    s.m.t
}

/// Ind AS 10, paragraph 17, and section 134(1): when the statements were approved, and by whom.
pub(crate) fn approval(b: &Books) -> Table {
    let mut s = Say::new(b, "approval", "Approval of these statements", "Details");
    s.row(true, "date", "Date of approval for issue");
    s.row(true, "by", "Approved by");
    s.m.t
}

/// Secured, unsecured and doubtful, as Schedule III Division I and the Guidance Notes ask for receivables and loans.
pub(crate) fn split(b: &Books, live: Live, id: &str, heading: &str) -> Table {
    let of = |want: &dyn Fn(&str) -> bool| pick(b, &|l| l.statement == "BS" && l.heading == heading && want(&l.sub_heading.to_lowercase()));
    let allowance = of(&|s| s.contains("allowance"));
    let bad = of(&|s| s.contains("doubtful") && !s.contains("allowance"));
    let gross = of(&|s| !s.contains("allowance"));
    let any = |c: &[&str]| c.iter().any(|c| live(c));
    let mut m = Make::new(b, id, "By security", ends(b, "As at"));
    m.ask("secured", "Secured, considered good");
    let cells = YEARS.map(|y| {
        let mut t = balance(&gross, usize::from(y == "1"), 1);
        t.push(m.at("secured", y, -1));
        if any(&bad) || any(&allowance) {
            t.push(m.at("doubtful", y, -1));
        }
        m.known("unsecured", y, t)
    });
    m.row(Plain, "Unsecured, considered good", cells.into());
    if any(&bad) {
        m.books(Plain, "doubtful", "Doubtful", &bad, 1);
    } else if any(&allowance) {
        // The books hold an allowance and do not say against which debts.
        m.ask("doubtful", "Doubtful");
    }
    if any(&allowance) {
        m.books(Plain, "allowance", "Less: allowance for doubtful amounts", &allowance, 1);
    }
    m.books(Total, "total", "Total", &[gross, allowance].concat(), 1);
    m.t
}

/// Each reserve through the year. Last year's opening balances are asked for.
pub(crate) fn reserves(b: &Books, note: &Sheet, result: &str) -> Vec<Table> {
    let cols = ["Opening", if b.surplus() { "Surplus of the year" } else { "Profit of the year" }, "Other additions, less deductions", "Closing"].map(String::from);
    (0..2)
        .map(|y| {
            let mut m = Make::new(b, &format!("reserve{y}"), &format!("Movement in each reserve, year ended 31 March {}", b.year_end - y as i32), cols.to_vec());
            let of = |key: &str, back: usize| if back == 0 { line(key, 1) } else { line_prev(key, 1) };
            let mut rows = Vec::new();
            for l in note.lines.iter().filter(|l| l.kind == Plain) {
                let r = l.key.rsplit('.').next().unwrap_or_default().to_string();
                let mine = l.terms.iter().any(|t| matches!(t, Term::Line { key, .. } if key == result));
                let open = if y == 0 { m.known(&r, "open", vec![of(&l.key, 1)]) } else { m.need(&r, "open") };
                let cells = vec![
                    open,
                    m.known(&r, "result", if mine { vec![of(result, y)] } else { vec![] }),
                    m.known(&r, "other", vec![m.at(&r, "close", 1), m.at(&r, "open", -1), m.at(&r, "result", -1)]),
                    m.known(&r, "close", vec![of(&l.key, y)]),
                ];
                m.row(Plain, &l.label, cells);
                rows.push(r);
            }
            let cells = ["open", "result", "other", "close"].map(|c| m.known("total", c, rows.iter().map(|r| m.at(r, c, 1)).collect()));
            m.row(Total, "Total", cells.into());
            m.t
        })
        .collect()
}

/// Earmarked funds and the corpus through each year: what came in, what was used and what is left.
pub(crate) fn funds(b: &Books, live: Live) -> Vec<Table> {
    let of = |h: &str| pick(b, &|l| l.is_fund() && l.heading == h);
    let mut kinds: Vec<(String, Vec<&str>)> = vec![("Corpus fund".into(), of("Corpus fund"))];
    kinds.extend(of("Earmarked funds").into_iter().filter_map(|c| Some((Master::of(b.format).get(c)?.sub_heading.clone(), vec![c]))));
    kinds.retain(|k| k.1.iter().any(|c| live(c)));
    if kinds.is_empty() && !b.format.is_non_profit() {
        return vec![];
    }
    // The result of the year adds to what is not set apart, so the table comes to all the funds.
    let result = Master::of(b.format).statement("BS").find(|l| l.is_fund() && l.cf_class == "PROFIT").map_or("", |l| l.heading.as_str());
    let is_free = |l: &MasterLine| l.is_fund() && (l.cf_class == "PROFIT" || l.heading == result && l.sub_heading.starts_with("Balance at the beginning"));
    let free = pick(b, &|l| b.format.is_non_profit() && is_free(l));
    let named = if result.contains("members") { "Members' fund" } else { "Accumulated surplus" };
    let kept = pick(b, &|l| b.format.is_non_profit() && l.is_fund() && !is_free(l) && !["Corpus fund", "Earmarked funds"].contains(&l.heading.as_str()));
    (0..2)
        .map(|y| {
            let cols = ["Opening", "Received or set apart", "Less: used or transferred", "Closing"].map(String::from).to_vec();
            let mut m = Make::new(b, &format!("funds{y}"), &format!("Movement in each fund, year ended 31 March {}", b.year_end - y as i32), cols);
            for (label, codes) in &kinds {
                let r = codes[0];
                let given: Vec<&str> = codes.iter().copied().filter(|c| Master::of(b.format).get(c).is_some_and(|l| l.sub_heading.contains("received during the year"))).collect();
                let cells = vec![
                    if y == 0 { m.known(r, "open", balance(codes, 1, -1)) } else { m.need(r, "open") },
                    if given.iter().any(|c| live(c)) { m.known(r, "in", balance(&given, y, -1)) } else { m.need(r, "in") },
                    m.need(r, "out"),
                    m.known(r, "close", balance(codes, y, -1)),
                ];
                m.row(Plain, label, cells);
                let t = vec![m.at(r, "open", 1), m.at(r, "in", 1), m.at(r, "out", -1), m.at(r, "close", -1)];
                m.tie(&format!("{label}: the movement does not come to the balance"), t);
            }
            let mut all: Vec<&str> = kinds.iter().map(|k| k.1[0]).collect();
            if kept.iter().any(|c| live(c)) {
                let cells = vec![
                    if y == 0 { m.known("kept", "open", balance(&kept, 1, -1)) } else { m.need("kept", "open") },
                    m.need("kept", "in"),
                    m.need("kept", "out"),
                    m.known("kept", "close", balance(&kept, y, -1)),
                ];
                m.row(Plain, "Other funds", cells);
                let t = vec![m.at("kept", "open", 1), m.at("kept", "in", 1), m.at("kept", "out", -1), m.at("kept", "close", -1)];
                m.tie("Other funds: the movement does not come to the balance", t);
                all.push("kept");
            }
            if !free.is_empty() {
                let result = crate::plain::carried(b.format, &|c| live(c));
                let year = |y: usize| vec![if y == 0 { line(result, 1) } else { line_prev(result, 1) }];
                let before = |y: usize| balance(&free, y, -1);
                // What the books hold before the result of the year is the opening balance less what was moved.
                let (open, out) = if y == 0 {
                    let open = [before(1), year(1)].concat();
                    (open.clone(), m.known("free", "out", [open, balance(&free, 0, 1)].concat()))
                } else {
                    ([before(1), vec![m.at("free", "out", 1)]].concat(), m.may("free", "out"))
                };
                let cells = vec![m.known("free", "open", open), m.known("free", "in", year(y)), out, m.known("free", "close", [before(y), year(y)].concat())];
                m.row(Plain, &format!("{named}: the surplus or deficit of the year is added"), cells);
                all.push("free");
            }
            let cells = ["open", "in", "out", "close"].map(|c| m.known("total", c, all.iter().map(|k| m.at(k, c, 1)).collect()));
            m.row(Total, "Total", cells.into());
            m.t
        })
        .collect()
}

pub(crate) const RELEASED: &str = "t.grants.released.0";

/// Capital grants: the part taken to income each year moves no cash.
pub(crate) fn grants(b: &Books, codes: &[&str]) -> Table {
    let mut m = Make::new(b, "grants", "Movement in capital grants", ends(b, "Year ended"));
    m.opening("open", "Balance at the beginning of the year", "close");
    m.ask("received", "Received");
    m.ask("released", "Less: taken to income");
    m.books(Total, "close", "Balance at the end of the year", codes, -1);
    m.agree(&[("open", 1), ("received", 1), ("released", -1), ("close", -1)], "The movement does not come to the capital grants in the balance sheet");
    m.t
}

/// Turnover and borrowings that decide whether an entity is an SMC, or an MSME by the announcement of ICAI for others.
pub(crate) const SIZE_LIMITS: [Paise; 2] = [250_00_00_000_00, 50_00_00_000_00];
pub(crate) fn size(b: &Books, live: Live) -> Table {
    let mut m = Make::new(b, "size", "Size of the entity and the Accounting Standards", vec![format!("Year ended 31 March {}", b.year_end - 1)]);
    let cells = vec![m.known("turnover", "0", balance(&sales(b), 1, -1))];
    m.row(Plain, "Turnover, without other income", cells);
    if Heads::debt_of(b.format).iter().any(|c| live(c)) {
        let cells = vec![m.need("debt", "0")];
        m.row(Plain, "Borrowings, the highest at any time in the year", cells);
    }
    let label = if b.format.is_company() {
        "Small and medium-sized company (SMC): status, and the exemptions used"
    } else {
        "Micro, small or medium-sized entity (MSME) by the criteria of ICAI: status, and the exemptions used"
    };
    let cells = vec![m.words(b, "status", "0", true)];
    m.row(Plain, label, cells);
    m.t
}

/// The assumptions behind a provision for gratuity (AS 15, paragraph 120(l)), which small entities give too.
pub(crate) fn benefits(b: &Books) -> Option<Table> {
    named(b, &["gratuity", "leave encash", "retirement"], &|l| l.statement == "BS" && !l.is_debit()).then(|| actuary(b, "Gratuity and leave: assumptions behind the provision"))
}

/// The movement of the obligation and the cost of the year (AS 15, paragraph 120), which a group that is not small gives.
pub(crate) fn gratuity(b: &Books) -> Option<Table> {
    if b.format != Format::Div1 || b.group.is_none() {
        return None;
    }
    let mut m = Make::new(b, "gratuity", "Gratuity: obligation and cost, from the actuary's report", ends(b, "Year ended"));
    m.head("Obligation");
    m.opening("open", "At the beginning of the year", "close");
    m.maybe("acquired", "Of entities that joined in the year");
    m.ask("service", "Current service cost");
    m.ask("interest", "Interest cost");
    m.maybe("past", "Past service cost");
    m.maybe("actuarial", "Actuarial loss / (gain)");
    m.ask("paid", "Less: benefits paid");
    m.sum(RowKind::Subtotal, "close", "At the end of the year", &[("open", 1), ("acquired", 1), ("service", 1), ("interest", 1), ("past", 1), ("actuarial", 1), ("paid", -1)]);
    m.maybe("held", "Less: plan assets, if the plan is funded");
    m.maybe("others", "Other benefits in the provision, such as leave");
    m.books(Plain, "provided", "Provision for employee benefits in the balance sheet", &["CO_EL018", "CO_EL116"], -1);
    m.agree(&[("close", 1), ("held", -1), ("others", 1), ("provided", -1)], "The obligation, with other benefits, does not come to the provision in the balance sheet");
    m.head("Cost for the year");
    m.sum(RowKind::Subtotal, "cost", "In profit and loss", &[("service", 1), ("interest", 1), ("past", 1), ("actuarial", 1)]);
    m.maybe("return", "Return on plan assets, and cost shown under another head");
    m.books(Plain, "booked", "Gratuity in employee benefits expense", &["CO_PL024"], 1);
    m.agree(&[("cost", 1), ("return", -1), ("booked", -1)], "The gratuity cost does not come to the expense in the books");
    Some(m.t)
}

/// The obligation, the plan assets and the experience adjustments of this year and the four before it: AS 15, paragraph 120(n).
pub(crate) fn five_years(b: &Books) -> Option<Table> {
    if b.format != Format::Div1 || b.group.is_none() {
        return None;
    }
    let cols = (0..5).map(|y| format!("31 March {}", b.year_end - y)).collect();
    let mut m = Make::new(b, "gratuity-five", "Gratuity: this year and the four years before it", cols);
    let years = ["0", "1", "2", "3", "4"];
    let cells = years.map(|y| if y < "2" { m.known("obligation", y, vec![line(format!("t.gratuity.close.{y}"), 1)]) } else { m.need("obligation", y) });
    m.row(Plain, "Obligation at the end of the year", cells.into());
    let cells = years.map(|y| if y < "2" { m.known("held", y, vec![line(format!("t.gratuity.held.{y}"), 1)]) } else { m.may("held", y) });
    m.row(Plain, "Less: plan assets, if the plan is funded", cells.into());
    let cells = years.map(|y| m.known("deficit", y, vec![m.at("obligation", y, 1), m.at("held", y, -1)]));
    m.row(RowKind::Subtotal, "Deficit / (surplus)", cells.into());
    let cells = years.map(|y| m.need("experience", y));
    m.row(Plain, "Experience adjustment on the obligation, loss / (gain)", cells.into());
    let cells = years.map(|y| m.may("experience-held", y));
    m.row(Plain, "Experience adjustment on plan assets, loss / (gain)", cells.into());
    Some(m.t)
}

/// Division I of a group: the closing stock of the year, with that of the entities that joined, is the stock in the balance sheet.
pub(crate) fn stock_joined(b: &Books) -> Option<Table> {
    let shown = ["CO_AS029", "CO_AS030", "CO_AS031"];
    let charged = ["CO_PL018", "CO_PL019", "CO_PL020"];
    let by = b.by_code();
    let of = |codes: &[&str], y: usize| -> Paise { codes.iter().filter_map(|c| by.get(c)).map(|v| v[y]).sum() };
    if b.format != Format::Div1 || b.group.is_none() || (0..2).all(|y| of(&shown, y) + of(&charged, y) == 0) {
        return None;
    }
    let mut m = Make::new(b, "stock-joined", "Closing stock and the balance sheet", ends(b, "As at"));
    m.books(Plain, "charged", "Closing stock in the statement of profit and loss", &charged, -1);
    m.maybe("joined", "Add: stock of entities that joined on the last day of the year");
    m.maybe("other", "Add / (less): exchange differences and other changes");
    m.books(Total, "shown", "Finished goods, work-in-progress and stock-in-trade in the balance sheet", &shown, 1);
    m.agree(&[("charged", 1), ("joined", 1), ("other", 1), ("shown", -1)], "The closing stock does not come to the inventories in the balance sheet");
    Some(m.t)
}

/// How far what is carried at amortised cost stands from its fair value: Ind AS 107, paragraphs 25 and 29.
pub(crate) fn near(b: &Books) -> Table {
    let mut s = Say::new(b, "fairnear", "Fair value of items at amortised cost", "Details");
    s.row(true, "near", "Whether the carrying amounts are close to the fair values, and why; for any item that is not, its fair value");
    s.m.t
}

/// Imports, spending and earnings in foreign currency: Schedule III, Division I, Part II, paragraph 5(viii).
pub(crate) fn foreign(b: &Books, live: Live) -> Option<Table> {
    let trades = named(b, &["export", "import", "foreign", "overseas", "exchange gain", "exchange loss"], &|l| l.statement == "PL");
    if !trades && !["CO_PL102", "CO_PL111", "CO_PL117"].iter().any(|c| live(c)) {
        return None;
    }
    let mut m = Make::new(b, "foreign", "Imports, and spending and earnings in foreign currency", ends(b, "Year ended"));
    m.head("Imports, at CIF value");
    m.ask("raw", "Raw materials");
    m.maybe("parts", "Components and spare parts");
    m.maybe("capital", "Capital goods");
    m.head("Spending in foreign currency");
    m.ask("fees", "Royalty, know-how, professional fees, interest and other matters");
    m.maybe("dividend", "Dividends sent abroad");
    m.head("Earnings in foreign currency");
    m.ask("exports", "Exports of goods, at FOB value");
    m.maybe("other", "Royalty, services, interest and other income");
    let used = pick(b, &|l| l.heading == "Cost of materials consumed");
    if used.iter().any(|c| live(c)) {
        m.head("Materials consumed");
        m.ask("imported", "Imported");
        let cells = YEARS.map(|y| m.known("indian", y, vec![m.at("consumed", y, 1), m.at("imported", y, -1)]));
        m.row(Plain, "Indigenous", cells.into());
        m.books(Subtotal, "consumed", "Total", &used, 1);
        for (row, label) in [("imported", "Imported, share of the total"), ("indian", "Indigenous, share of the total")] {
            let cells = YEARS.map(|y| calc(How::Share { over: m.key(row, y), under: m.key("consumed", y) }));
            m.row(Plain, label, cells.into());
        }
    }
    Some(m.t)
}

/// What stands under miscellaneous expenses when together it is above the limit. The ledgers say it by their names; a
/// single ledger for sundry expenses above the limit says nothing to a reader, so what it holds is asked for.
pub(crate) fn sundry(b: &Books, live: Live) -> Option<Table> {
    let limit = separate_limit(b.by_code().iter().filter(|(c, _)| sales(b).contains(c)).map(|(_, v)| -v[0]).sum());
    let codes = pick(b, &|l| l.sub_heading == "Miscellaneous expenses");
    let vague = |n: &str| ["misc", "sundry", "other expense", "general expense", "office expense"].iter().any(|w| n.to_lowercase().contains(w));
    let large: Vec<_> =
        b.ledgers.iter().filter(|l| codes.contains(&l.code.as_str()) && live(&l.code) && vague(&l.name)).filter(|l| b.with_entries(l.id).iter().any(|v| v.abs() > limit)).collect();
    if large.is_empty() {
        let small: Vec<_> = b
            .ledgers
            .iter()
            .filter(|l| codes.contains(&l.code.as_str()) && b.with_entries(l.id).iter().any(|v| *v != 0) && b.with_entries(l.id).iter().all(|v| v.abs() <= limit))
            .collect();
        if small.len() < 2 || (0..2).all(|y| small.iter().map(|l| b.with_entries(l.id)[y]).sum::<Paise>() <= limit) {
            return None;
        }
        let mut m = Make::new(b, "misc", "What the miscellaneous expenses consist of", ends(b, "Year ended"));
        for l in &small {
            let r = l.id.to_string();
            let cells = [false, true].map(|prev| m.known(&r, YEARS[usize::from(prev)], vec![Term::Item { id: l.id, prev, k: 1 }]));
            m.row(Plain, &l.name, cells.into());
        }
        let cells = YEARS.map(|y| m.known("total", y, small.iter().map(|l| m.at(&l.id.to_string(), y, 1)).collect()));
        m.row(Total, "Total", cells.into());
        return Some(m.t);
    }
    let names = large.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ");
    let mut m = Make::new(b, "sundry", &format!("What {names} consists of"), ends(b, "Year ended"));
    let n = crate::disclosures::list(b, &mut m, &[]);
    let cells = [false, true].map(|prev| m.known("total", YEARS[usize::from(prev)], large.iter().map(|l| Term::Item { id: l.id, prev, k: 1 }).collect()));
    m.row(Total, "Total", cells.into());
    if n > 0 {
        for y in YEARS {
            let mut t: Vec<Term> = (0..n).map(|r| m.at(&r.to_string(), y, 1)).collect();
            t.push(m.at("total", y, -1));
            m.tie("The items do not come to the expense in the books", t);
        }
    }
    Some(m.t)
}

/// The holding company or whoever controls the entity (Ind AS 24, paragraph 13; AS 18, paragraph 21).
pub(crate) fn control(b: &Books) -> Table {
    let mut s = Say::new(b, "control", "Who controls the entity", "Name and relationship");
    s.row(true, "parent", "Holding company or other controlling party, and the ultimate one");
    s.m.t
}

/// Ind AS 24, paragraph 17.
pub(crate) fn pay(b: &Books) -> Table {
    let mut m = Make::new(b, "pay", "Pay of key managers, with directors", ends(b, "Year ended"));
    m.ask("short", "Short-term benefits");
    m.ask("after", "Post-employment benefits, such as gratuity");
    m.maybe("long", "Other long-term benefits");
    m.maybe("end", "Termination benefits");
    m.maybe("shares", "Share-based payment");
    m.sum(Total, "total", "Total", &[("short", 1), ("after", 1), ("long", 1), ("end", 1), ("shares", 1)]);
    m.t
}

/// Ind AS 108, paragraphs 20 to 34.
pub(crate) fn segments(b: &Books) -> Vec<Table> {
    let mut s = Say::new(b, "segments", "Operating segments", "Details");
    s.row(true, "operating", "Segments, and how the business is looked at when resources are given");
    s.row(true, "customers", "Customers with ten per cent of the revenue or more, both years");
    let mut m = Make::new(b, "places", "Revenue and non-current assets by place", ends(b, "Year ended, or as at,"));
    let fixed = [
        "Property, Plant and Equipment",
        "Right-of-use assets",
        "Capital work-in-progress",
        "Investment property",
        "Goodwill",
        "Other intangible assets",
        "Intangible assets under development",
        "Other non-current assets",
    ];
    for (id, title, codes, k) in
        [("sales", "Revenue from operations", sales(b), -1), ("assets", "Non-current assets, without financial instruments and tax", heads(&fixed, None), 1)]
    {
        let (out, home, all) = (format!("{id}-out"), format!("{id}-in"), format!("{id}-all"));
        m.head(title);
        let cells = YEARS.map(|y| m.known(&home, y, vec![m.at(&all, y, 1), m.at(&out, y, -1)]));
        m.row(Plain, "In India", cells.into());
        m.ask(&out, "Outside India");
        m.books(Subtotal, &all, "Total", &codes, k);
    }
    vec![s.m.t, m.t]
}

/// The entities of a group, and what each brings to its net assets and result (Schedule III, general instructions for
/// consolidated statements). What the entities have in common comes off in a row of its own.
pub(crate) fn group(b: &Books, g: &crate::group::Printed) -> Vec<Table> {
    use crate::group::Relation::{Associate, Joint, Parent};
    let ind_as = b.format == Format::Div2;
    let [nci, theirs] = if ind_as { ["IA_GE001", "IA_GP002"] } else { ["CO_GE002", "CO_GP002"] };
    let words = |t: &str| Cell::Text { text: t.into() };
    let mut m = Make::new(b, "group-parts", "Entities in the group", ["Relation", "Business", "Country", "Rests on", "Share held, %", "Last year, %"].map(String::from).to_vec());
    for p in g.parts.iter().filter(|p| p.relation != Parent) {
        let what = match p.relation {
            Associate => "Associate",
            Joint => "Joint venture",
            _ => "Subsidiary",
        };
        m.row(Plain, &p.name, vec![words(what), words(&p.activity), words(&p.country), words(&p.control), words(&p.share), words(&p.share_last)]);
    }
    let mut out = vec![m.t];
    if !g.left_out.is_empty() {
        let mut m = Make::new(b, "group-out", "Entities that are not consolidated", vec!["Reason".into()]);
        for (name, why) in &g.left_out {
            m.row(Plain, name, vec![words(why)]);
        }
        out.push(m.t);
    }
    for (y, id) in ["group-net", "group-net1"].into_iter().enumerate() {
        let mut names = vec![("net", "Net assets"), ("profit", "Share of profit or loss")];
        if ind_as {
            names.extend([("oci", "Share of other comprehensive income"), ("tci", "Share of total comprehensive income")]);
        }
        let cols = names.iter().flat_map(|n| [n.1.to_string(), "% of the whole".into()]).collect();
        let mut m =
            Make::new(b, id, &format!("What each entity brings, {} 31 March {}", if ind_as { "year ended" } else { "as at and for the year ended" }, b.year_end - y as i32), cols);
        let share = |m: &Make, row: &str, col: &str| calc(How::Share { over: m.key(row, col), under: m.key("all", col) });
        let mut rows: Vec<String> = Vec::new();
        // The order and the headings of Schedule III: parent, subsidiaries, associates, joint ventures, each Indian first.
        let place = |p: &crate::group::Shown| match p.relation {
            Parent => (0, "Parent".to_string()),
            Associate if ind_as => (3, "Associates, as per the equity method".into()),
            Joint if ind_as => (5, "Joint ventures, as per the equity method".into()),
            Associate => (3, "Associates".into()),
            Joint => (5, "Joint ventures".into()),
            _ => (1, "Subsidiaries".into()),
        };
        let heading = |p: &crate::group::Shown| {
            let (n, t) = place(p);
            if n == 0 {
                (0, t)
            } else {
                (n + i32::from(!p.indian()), format!("{t}: {}", if p.indian() { "Indian" } else { "foreign" }))
            }
        };
        let mut order: Vec<(usize, &crate::group::Shown)> = g.parts.iter().enumerate().collect();
        order.sort_by_key(|(_, p)| heading(p).0);
        let mut under = String::new();
        for (i, p) in order {
            let title = heading(p).1;
            if title != under {
                m.head(&title);
                under = title;
            }
            let label = p.name.clone();
            let row = i.to_string();
            let mut cells = Vec::new();
            for (c, _) in &names {
                let v = match *c {
                    "net" => p.net[y],
                    "profit" => p.profit[y],
                    "oci" => p.oci[y],
                    _ => p.profit[y] + p.oci[y],
                };
                cells.extend([m.known(&row, c, vec![Term::Fixed { amount: v }]), share(&m, &row, c)]);
            }
            m.row(Plain, &label, cells);
            rows.push(row);
        }
        let last = |key: &str, k: i64| if y == 0 { line(key, k) } else { line_prev(key, k) };
        let shared = crate::statements::others_in_oci();
        let part = |c: &str| -> [Vec<Term>; 2] {
            let oci = || balance(&shared, y, 1);
            match c {
                "net" if ind_as => [balance(&[nci], y, -1), vec![last("bs.equity", 1)]],
                "net" => [balance(&[nci], y, -1), [vec![last("bs.equity", 1)], balance(&[nci], y, -1)].concat()],
                "profit" => [balance(&[theirs], y, 1), vec![last("pl.pat", 1)]],
                "oci" => [oci(), vec![last("oci.total", 1)]],
                _ => [[balance(&[theirs], y, 1), oci()].concat(), vec![last("oci.tci", 1)]],
            }
        };
        let row = |m: &mut Make, kind, key: &str, label: &str, terms: &dyn Fn(&Make, &str) -> Vec<Term>| {
            let cells = names.iter().flat_map(|(c, _)| [m.known(key, c, terms(m, c)), share(m, key, c)]).collect();
            m.row(kind, label, cells);
        };
        m.head("All entities together");
        row(&mut m, Plain, "nci", if ind_as { "Non-controlling interests" } else { "Minority interest" }, &|_, c| part(c)[0].clone());
        rows.push("nci".into());
        row(&mut m, Plain, "off", "Eliminations and consolidation adjustments", &|m, c| {
            let mut t = vec![m.at("all", c, 1)];
            t.extend(rows.iter().map(|r| m.at(r, c, -1)));
            t
        });
        row(&mut m, Total, "all", "Total", &|_, c| part(c)[1].clone());
        out.push(m.t);
    }
    if ind_as {
        interests(b, g, &mut out);
    } else {
        let mut s = Say::new(b, "group-say", "Entities that joined the group", "Details");
        joined(&mut s, g);
        if !s.m.t.rows.is_empty() {
            out.push(s.m.t);
        }
    }
    out
}

/// What was paid for the entities that joined (Ind AS 103; AS 3 and AS 21 ask for it too).
fn joined(s: &mut Say, g: &crate::group::Printed) {
    s.row(
        g.parts.iter().any(|p| p.goodwill[1] != [0, 0] || p.nci[1] != [0, 0]),
        "joined",
        "Entities that joined in either year: what was paid and how, what was taken over, and what they added to revenue and profit",
    );
}

/// Ind AS 112: the figures of subsidiaries in which others hold a part, those of associates and joint ventures, and
/// what only the management can say about control and restrictions.
fn interests(b: &Books, g: &crate::group::Printed, out: &mut Vec<Table>) {
    let fixed = |v: Paise| vec![Term::Fixed { amount: v }];
    let put = |m: &mut Make, kind, key: &str, label: &str, v: [Paise; 2]| {
        let cells = [0, 1].map(|y| m.known(key, YEARS[y], fixed(v[y]))).into();
        m.row(kind, label, cells);
    };
    for (i, p) in g.parts.iter().enumerate().filter(|(_, p)| !p.others.is_empty()) {
        let mut m = Make::new(b, &format!("group-nci{i}"), &format!("{}: figures of its own, before what is between the entities is taken out", p.name), for_years(b));
        put(&mut m, Plain, "ca", "Current assets", p.own[0]);
        put(&mut m, Plain, "nca", "Non-current assets", p.own[1]);
        put(&mut m, Plain, "cl", "Less: current liabilities", p.own[2]);
        put(&mut m, Plain, "ncl", "Less: non-current liabilities", p.own[3]);
        m.sum(Total, "net", "Net assets", &[("ca", 1), ("nca", 1), ("cl", -1), ("ncl", -1)]);
        put(&mut m, Plain, "nci", &format!("Carrying amount of non-controlling interests ({}%)", p.others), p.nci[0]);
        put(&mut m, Plain, "income", "Total income", p.own[4]);
        put(&mut m, Plain, "profit", "Profit / (loss) for the year", p.own[5]);
        put(&mut m, Plain, "oci", "Other comprehensive income", p.own[6]);
        m.sum(Total, "tci", "Total comprehensive income", &[("profit", 1), ("oci", 1)]);
        put(&mut m, Plain, "theirs", "Profit / (loss) that belongs to non-controlling interests", p.nci[1]);
        m.maybe("paid", "Dividends paid to non-controlling interests");
        // A company that joined on the last day of last year brought no cash flow of that year.
        let last = if p.own[4][1] == 0 && p.own[5][1] == 0 { m.known("cash", "1", fixed(0)) } else { m.need("cash", "1") };
        let cells = vec![m.known("cash", "0", fixed(p.size[2])), last];
        m.row(Plain, "Net increase / (decrease) in cash and cash equivalents", cells);
        out.push(m.t);
    }
    for (i, p) in g.parts.iter().enumerate().filter(|(_, p)| p.by_equity()) {
        let mut m = Make::new(b, &format!("group-equity{i}"), &format!("{}: its own figures, and the amount carried", p.name), for_years(b));
        m.ask("ca", "Current assets");
        m.ask("nca", "Non-current assets");
        m.ask("cl", "Less: current liabilities");
        m.ask("ncl", "Less: non-current liabilities");
        m.sum(Total, "net", "Net assets", &[("ca", 1), ("nca", 1), ("cl", -1), ("ncl", -1)]);
        put(&mut m, Plain, "share", &format!("Share of the group in them ({}%)", p.share), [0, 1].map(|y| p.carried[3][y] - p.carried[1][y]));
        put(&mut m, Plain, "goodwill", if p.carried[1].iter().any(|v| *v < 0) { "Less: capital reserve" } else { "Goodwill" }, p.carried[1]);
        m.sum(Total, "carried", "Amount carried under the equity method", &[("share", 1), ("goodwill", 1)]);
        m.ask("income", "Revenue");
        put(&mut m, Plain, "profit", "Profit / (loss) for the year", p.own[5]);
        put(&mut m, Plain, "oci", "Other comprehensive income", p.own[6]);
        m.sum(Total, "tci", "Total comprehensive income", &[("profit", 1), ("oci", 1)]);
        put(&mut m, Plain, "received", "Dividends received from it", p.carried[2]);
        if let Some(whole) = crate::calc::number(p.share.trim_end_matches('%')).ok().filter(|n| *n > 0) {
            for (y, col) in YEARS.iter().enumerate() {
                let net = (i128::from(p.carried[3][y] - p.carried[1][y]) * 100 * crate::calc::ONE / whole) as Paise;
                let mut t = vec![m.at("net", col, 1)];
                t.extend(fixed(-net));
                m.tie("The net assets are not those that the share of the group rests on", t);
            }
        }
        out.push(m.t);
    }
    let mut s = Say::new(b, "group-say", "Judgements, risks and restrictions", "Details");
    let some = |f: &dyn Fn(&crate::group::Shown) -> bool| g.parts.iter().any(f);
    s.row(true, "control", "How it was judged that the group controls, or has influence over, each entity");
    s.row(true, "limits", "What restricts the use of assets and the payment of debts within the group");
    joined(&mut s, g);
    s.row(some(&|p| p.by_equity()), "owing", "Commitments and contingent liabilities towards associates and joint ventures");
    s.row(true, "support", "Support given to an entity of the group without a duty to do so");
    s.row(
        true,
        "undistributed",
        "Profits of subsidiaries, associates and joint ventures not yet distributed: the amount for which no deferred tax liability is recognised, and why",
    );
    out.push(s.m.t);
}

/// How the risks of financial instruments arise and are met, in words (Ind AS 107, paragraphs 33 and 35B), and trade
/// receivables by age with the loss allowance held against each age (paragraph 35N).
pub(crate) fn risks(b: &Books, live: Live) -> Vec<Table> {
    let mut s = Say::new(b, "group-risk", "How the risks are managed", "Details");
    s.row(true, "credit", "Credit risk: how it arises, and how expected losses are worked out");
    s.row(true, "liquid", "Liquidity risk: how payments are kept covered");
    s.row(true, "market", "Currency and interest rate risk, and what a reasonable change would do");
    let mut out = vec![s.m.t];
    let allowance = ["IA_AS077", "IA_AS045"];
    let debts = pick(b, &|l| l.statement == "BS" && l.heading == "Trade receivables");
    if !b.new_layout() || !debts.iter().any(|c| live(c)) {
        return out;
    }
    let held = allowance.iter().any(|c| live(c));
    for y in 0..2 {
        let title = format!("Credit risk: trade receivables by age and loss rate, 31 March {}", b.year_end - y as i32);
        let mut m = Make::new(b, &format!("exposure{y}"), &title, ["Gross amount", "Loss rate", "Loss allowance"].map(String::from).to_vec());
        let row = |m: &mut Make, kind, r: &str, label: &str, gross: Vec<Term>, loss: Cell| {
            let cells = vec![m.known(r, "gross", gross), calc(How::Share { over: m.key(r, "loss"), under: m.key(r, "gross") }), loss];
            m.row(kind, label, cells);
        };
        for (a, label) in crate::notes::RECEIVABLE_AGES.iter().enumerate() {
            let r = a.to_string();
            let loss = if held { m.need(&r, "loss") } else { m.known(&r, "loss", vec![]) };
            row(&mut m, Plain, &r, label, vec![line(format!("t.receivables{y}.all.{a}"), 1)], loss);
        }
        let all = |m: &Make, c: &str| (0..6).map(|a| m.at(&a.to_string(), c, 1)).collect::<Vec<_>>();
        let (gross, loss) = (all(&m, "gross"), m.known("all", "loss", all(&m, "loss")));
        row(&mut m, Total, "all", "Total", gross, loss);
        let mut t = vec![m.at("all", "loss", 1)];
        t.extend(balance(&allowance, y, 1));
        m.tie("The allowance by age does not come to the allowance in the balance sheet", t);
        out.push(m.t);
    }
    out
}

/// What the accounts of partners rest on, in words.
pub(crate) fn sharing(b: &Books, live: Live) -> Table {
    let mut s = Say::new(b, "sharing", "Sharing of profit", "Details");
    s.row(true, "ratio", "Share of each partner in profits and losses");
    let kept = pick(b, &|l| l.statement == "BS" && l.heading.starts_with("Reserves and surplus"));
    s.row(kept.iter().any(|c| live(c)), "kept", "Profit kept in reserves and not credited to the partners, and why");
    s.m.t
}

/// Goodwill from the opening to the closing balance. An impairment is an entry of its own, and is given here.
pub(crate) fn goodwill(b: &Books, g: &crate::group::Printed) -> Vec<Table> {
    let ind_as = b.format == Format::Div2;
    let head = if ind_as { "IA_AS014" } else { "CO_GA001" };
    let sum = |k: usize| [0, 1].map(|y| g.parts.iter().map(|p| p.goodwill[k][y]).sum::<Paise>());
    let mut m = Make::new(b, "goodwill-move", "Movement in goodwill on consolidation", for_years(b));
    let own = |m: &mut Make, key: &str, label: &str, v: [Paise; 2]| {
        let cells = [0, 1].map(|y| m.known(key, YEARS[y], vec![Term::Fixed { amount: v[y] }])).into();
        m.row(Plain, label, cells);
    };
    own(&mut m, "open", "At the beginning of the year", sum(0));
    own(&mut m, "new", "From entities that joined in the year", sum(1));
    if ind_as {
        own(&mut m, "fx", "Exchange differences", sum(2));
    }
    m.maybe("loss", if ind_as { "Less: impairment" } else { "Less: amortisation and impairment" });
    m.maybe("other", "Other goodwill of the entities, with its movements");
    m.books(Total, "close", "At the end of the year", &[head], 1);
    let fx: &[(&str, i64)] = if ind_as { &[("fx", 1)] } else { &[] };
    m.agree(&[&[("open", 1), ("new", 1), ("loss", -1), ("other", 1), ("close", -1)], fx].concat(), "The movement does not come to the goodwill in the balance sheet");
    let mut out = vec![m.t];
    let mut from = Make::new(b, "goodwill-from", "Goodwill by entity", at_ends(b));
    for (i, p) in g.parts.iter().enumerate().filter(|(_, p)| p.goodwill != [[0; 2]; 3]) {
        let v = [0, 1].map(|y| p.goodwill.iter().map(|k| k[y]).sum::<Paise>());
        own(&mut from, &i.to_string(), &p.name, v);
    }
    if !from.t.rows.is_empty() {
        out.push(from.t);
    }
    let mut s = Say::new(b, "goodwill-test", if ind_as { "Test for impairment" } else { "Goodwill in later years" }, "Details");
    if ind_as {
        s.row(true, "unit", "The units to which goodwill was allotted");
        s.row(true, "basis", "Basis of the recoverable amount, and years of the forecast");
        s.row(true, "rates", "Growth rate beyond the forecast, and discount rate before tax");
        s.row(true, "change", "Whether a reasonable change in an assumption would lead to a loss");
    } else {
        s.row(true, "basis", "Whether goodwill is amortised or tested for impairment, and the result of the year");
    }
    out.push(s.m.t);
    out
}

/// How the amount of each associate and joint venture is made up (Ind AS 28 and 112; AS 23, paragraph 12).
pub(crate) fn equity_method(b: &Books, g: &crate::group::Printed) -> Table {
    let mut m = Make::new(b, "equity-parts", "How the amount is made up", at_ends(b));
    for (i, p) in g.parts.iter().enumerate().filter(|(_, p)| p.by_equity() && p.carried != [[0; 2]; 4]) {
        m.head(&format!("{} ({}%)", p.name, p.share));
        let mut put = |kind, key: &str, label: &str, v: [Paise; 2]| {
            let cells = [0, 1].map(|y| m.known(&format!("{key}{i}"), YEARS[y], vec![Term::Fixed { amount: v[y] }])).into();
            m.row(kind, label, cells);
        };
        let [cost, inside, _, carried] = p.carried;
        let what = if inside.iter().any(|v| *v < 0) { "Cost of the investment, below its share of the net assets by the capital reserve" } else { "Cost of the investment" };
        put(Plain, "cost", what, cost);
        put(Plain, "since", "Share of results since then, less dividends", [0, 1].map(|y| carried[y] - cost[y]));
        put(Subtotal, "carried", "Amount carried", carried);
        put(Plain, "inside", if inside.iter().any(|v| *v < 0) { "Of which capital reserve" } else { "Of which goodwill" }, inside.map(|v| v.abs()));
    }
    m.t
}

/// The part of others from the opening to the closing balance.
pub(crate) fn others(b: &Books, g: &crate::group::Printed) -> Table {
    let mut m = Make::new(b, "nci-move", "Movement in the year", for_years(b));
    let head = if b.format == Format::Div2 { "IA_GE001" } else { "CO_GE002" };
    let sum = |k: usize| [0, 1].map(|y| g.parts.iter().map(|p| p.nci[k][y]).sum::<Paise>());
    let (profit, oci) = (sum(1), sum(2));
    let cells = vec![m.known("open", "0", balance(&[head], 1, -1)), m.need("open", "1")];
    m.row(Plain, "At the beginning of the year", cells);
    for (key, label, v) in [("profit", "Share of the profit / (loss) for the year", profit), ("oci", "Share of other comprehensive income", oci)] {
        if b.format == Format::Div2 || key == "profit" {
            let cells = [0, 1].map(|y| m.known(key, YEARS[y], vec![Term::Fixed { amount: v[y] }])).into();
            m.row(Plain, label, cells);
        }
    }
    m.maybe("joined", "From entities that joined in the year");
    m.maybe("other", "Dividends, exchange differences and other movements");
    m.books(Total, "close", "At the end of the year", &[head], -1);
    let oci: &[(&str, i64)] = if b.format == Format::Div2 { &[("oci", 1)] } else { &[] };
    m.agree(&[&[("open", 1), ("profit", 1), ("joined", 1), ("other", 1), ("close", -1)], oci].concat(), "The movement does not come to the balance sheet");
    m.t
}

/// Worked out by the program. A person cannot give a segment this name, because the difference would then hide itself.
pub const UNALLOCATED: &str = "Not allocated, and between segments";

/// Segments of a group. Results and assets are given by a person and must come to those of the group.
pub(crate) fn group_segments(b: &Books) -> Vec<Table> {
    let ind_as = b.format == Format::Div2;
    let mut s = Say::new(b, "segments", if ind_as { "Operating segments (Ind AS 108)" } else { "Business and geographical segments (AS 17)" }, "Details");
    s.row(true, "operating", "Segments, and how the business is looked at when resources are given");
    s.row(
        true,
        "customers",
        if ind_as { "Customers with ten per cent of the revenue or more, both years" } else { "Geographical segments, and how prices between segments are set" },
    );
    let mut out = vec![s.m.t];
    for y in 0..2 {
        let id = ["group-seg", "group-seg1"][y];
        let cols =
            ["Revenue from outside", "Revenue from other segments", "Result before tax", "Assets", "Liabilities", "Depreciation", "Assets bought"].map(String::from).to_vec();
        let mut m = Make::new(b, id, &format!("Segments, year ended 31 March {}", b.year_end - y as i32), cols);
        let n = crate::disclosures::list(b, &mut m, &[]);
        let assets = |t: Vec<Term>| t;
        let last = |key: &str| if y == 0 { line(key, 1) } else { line_prev(key, 1) };
        let whole = [
            balance(&sales(b), y, -1),
            vec![],
            vec![last("pl.pbt")],
            assets(vec![last("bs.assets")]),
            // Under the Accounting Standards the interest of the minority is no liability, and no part of the shareholders' funds.
            [vec![last("bs.assets"), if y == 0 { line("bs.equity", -1) } else { line_prev("bs.equity", -1) }], if ind_as { vec![] } else { balance(&["CO_GE002"], y, 1) }].concat(),
            balance(&pick(b, &|l| l.statement == "PL" && l.heading.starts_with("Depreciation")), y, 1),
            vec![],
        ];
        let mut left = Vec::new();
        let mut total = Vec::new();
        for (c, t) in whole.into_iter().enumerate() {
            let col = c.to_string();
            let mut rest: Vec<Term> = if c == 1 || c == 6 { vec![] } else { vec![m.at("all", &col, 1)] };
            // Nothing in the statements says what was bought, so the segments themselves give the total.
            let given = |k: i64| (0..n).map(|r| m.at(&r.to_string(), &col, k)).collect::<Vec<Term>>();
            if c != 6 {
                rest.extend(given(-1));
            }
            let t = if c == 6 { given(1) } else { t };
            left.push(m.known("rest", &col, rest));
            total.push(m.known("all", &col, t));
        }
        m.row(Plain, UNALLOCATED, left);
        m.row(Total, "As in the consolidated statements", total);
        let gap = vec![m.at("rest", "0", 1)];
        m.tie("Revenue of the segments from outside does not come to the revenue of the group", gap);
        out.push(m.t);
    }
    // Ind AS 108, paragraph 33; AS 17, paragraphs 48 to 51.
    let mut m = Make::new(b, "group-places", "By place", for_years(b));
    m.head("Revenue from customers");
    m.ask("sales-in", "In India");
    m.ask("sales-out", "Outside India");
    m.books(Subtotal, "sales", "Revenue from operations", &sales(b), -1);
    m.agree(&[("sales-in", 1), ("sales-out", 1), ("sales", -1)], "Revenue by place does not come to the revenue of the group");
    m.head(if ind_as { "Non-current assets, without financial instruments and deferred tax" } else { "Assets" });
    m.ask("assets-in", "In India");
    m.ask("assets-out", "Outside India");
    m.sum(Subtotal, "assets", if ind_as { "Total" } else { "Assets by place" }, &[("assets-in", 1), ("assets-out", 1)]);
    if !ind_as {
        let cells = vec![m.known("whole", "0", vec![line("bs.assets", 1)]), m.known("whole", "1", vec![line_prev("bs.assets", 1)])];
        m.row(Plain, "Total assets in the balance sheet", cells);
        m.agree(&[("assets", 1), ("whole", -1)], "Assets by place do not come to the balance sheet");
    }
    out.push(m.t);
    out
}

/// Liabilities from financing, opening to closing (Ind AS 7, paragraphs 44A to 44E). The cash is that of the cash flow.
pub(crate) fn financing(b: &Books, live: Live, flows: &Sheet) -> Vec<Table> {
    let long: Vec<&str> = [heads(&["Borrowings"], Some(false)), vec!["IA_EL033"]].concat();
    let short: Vec<&str> = heads(&["Borrowings"], Some(true)).into_iter().filter(|c| *c != "IA_EL033").collect();
    let cost = pick(b, &|l| l.heading == "Finance costs" && l.cf_class == "FINANCING");
    let kinds: [(&str, &str, Vec<&str>, &str); 4] = [
        ("long", "Long-term borrowings, with current maturities", long, "cf.fin.long"),
        ("short", "Short-term borrowings", short, "cf.fin.short"),
        ("lease", "Lease liabilities", heads(&["Lease liabilities"], None), "cf.fin.lease"),
        ("interest", "Interest and other finance costs accrued", vec!["IA_EL039", "IA_EL065"], "cf.fin.costs"),
    ];
    let on = |codes: &[&str]| codes.iter().any(|c| live(c));
    let used: Vec<_> = kinds.iter().filter(|k| on(&k.2) || k.0 == "interest" && on(&cost)).collect();
    if used.is_empty() {
        return vec![];
    }
    (0..2)
        .map(|y| {
            let cols = ["Opening", "Cash flows", "Finance costs charged", "Other changes without cash", "Closing"].map(String::from).to_vec();
            let mut m = Make::new(b, &format!("finmove{y}"), &format!("Liabilities from financing, year ended 31 March {}", b.year_end - y as i32), cols);
            for (r, label, codes, key) in &used {
                let cash = if flows.get(key).is_none() {
                    vec![]
                } else if y == 0 {
                    vec![line(*key, 1)]
                } else {
                    vec![line_prev(*key, 1)]
                };
                let cells = vec![
                    if y == 0 { m.known(r, "open", balance(codes, 1, -1)) } else { m.need(r, "open") },
                    m.known(r, "cash", cash),
                    m.known(r, "cost", if *r == "interest" { balance(&cost, y, 1) } else { vec![] }),
                    m.need(r, "other"),
                    m.known(r, "close", balance(codes, y, -1)),
                ];
                m.row(Plain, label, cells);
                let t = [("open", 1), ("cash", 1), ("cost", 1), ("other", 1), ("close", -1)].map(|(c, k)| m.at(r, c, k));
                m.tie(&format!("{label}: opening balance, cash flows and other changes do not come to the balance"), t.into());
            }
            let cells = ["open", "cash", "cost", "other", "close"].map(|c| m.known("total", c, used.iter().map(|k| m.at(k.0, c, 1)).collect()));
            m.row(Total, "Total", cells.into());
            m.t
        })
        .collect()
}

/// Provisions other than those for employees (Ind AS 37, paragraphs 84 and 85).
pub(crate) fn provisions(b: &Books, live: Live) -> Vec<Table> {
    let codes = ["IA_EL028", "IA_EL049"];
    if !codes.iter().any(|c| live(c)) {
        return vec![];
    }
    let mut m = Make::new(b, "provmove", "Movement in provisions other than for employees", ends(b, "Year ended"));
    m.opening("open", "Balance at the beginning of the year", "close");
    m.ask("added", "Added in the year");
    m.ask("used", "Less: used in the year");
    m.maybe("back", "Less: not needed and written back");
    m.maybe("discount", "Unwinding of the discount");
    m.books(Total, "close", "Balance at the end of the year", &codes, -1);
    m.agree(&[("open", 1), ("added", 1), ("used", -1), ("back", -1), ("discount", 1), ("close", -1)], "The movement does not come to the provisions in the balance sheet");
    let mut s = Say::new(b, "provwhy", "What the provisions are for", "Details");
    s.row(true, "nature", "Nature, expected time of payment and uncertainties");
    vec![m.t, s.m.t]
}

/// Ind AS 115, paragraphs 116 and 126AA.
pub(crate) fn contracts(b: &Books, live: Live) -> Vec<Table> {
    let owed = ["IA_EL031", "IA_EL046"];
    let mut m = Make::new(b, "contracts", "Balances from contracts with customers", ends(b, "As at"));
    m.books(Plain, "buyers", "Trade receivables", &heads(&["Trade receivables"], None), 1);
    if live("IA_AS062") {
        m.books(Plain, "assets", "Contract assets", &["IA_AS062"], 1);
    }
    if owed.iter().any(|c| live(c)) {
        m.books(Plain, "advance", "Contract liabilities", &owed, -1);
        m.ask("earned", "Revenue of the year that was in contract liabilities at its beginning");
    }
    let mut p = Make::new(b, "price", "Revenue and the contract price", ends(b, "Year ended"));
    p.ask("contract", "Revenue at the price in the contracts");
    p.ask("less", "Less: discounts, rebates, returns and penalties");
    p.books(Total, "revenue", "Revenue from operations", &sales(b), -1);
    p.agree(&[("contract", 1), ("less", -1), ("revenue", -1)], "The contract price less discounts does not come to the revenue");
    let mut out = vec![m.t, p.t];
    out.splice(0..0, products(b));
    let mut s = Say::new(b, "promise", "What is promised to customers", "Details");
    s.row(true, "when", "When goods and services pass to the customer: at a point in time or over time, and how that is judged");
    s.row(true, "pay", "Terms of payment, any financing in the price, and duties for returns, refunds and warranties");
    s.row(true, "rest", "Orders in hand at the year end and when they will be revenue, or that none runs for more than a year");
    out.push(s.m.t);
    out
}

/// Revenue by product and service, from the ledgers of the client under their own names: Ind AS 115, paragraph 114, and Ind AS 108, paragraph 32.
fn products(b: &Books) -> Option<Table> {
    let codes = sales(b);
    let mut kinds: Vec<(&str, i64)> = Vec::new();
    for l in b.ledgers.iter().filter(|l| codes.contains(&l.code.as_str()) && b.with_entries(l.id) != [0, 0]) {
        kinds.push((&l.name, l.id));
    }
    if b.group.is_some() || kinds.len() < 2 || kinds.len() > 20 {
        return None;
    }
    let mut m = Make::new(b, "products", "Revenue by product and service", ends(b, "Year ended"));
    for (name, id) in &kinds {
        let l = b.ledgers.iter().find(|l| l.id == *id)?;
        let cells = YEARS.iter().enumerate().map(|(y, col)| m.known(&format!("L{id}"), col, vec![Term::Fixed { amount: -b.with_entries(l.id)[y] }])).collect();
        m.row(Plain, name, cells);
    }
    m.books(Total, "total", "Revenue from operations", &codes, -1);
    let rows: Vec<String> = kinds.iter().map(|k| format!("L{}", k.1)).collect();
    let parts: Vec<(&str, i64)> = rows.iter().map(|r| (r.as_str(), 1)).chain([("total", -1)]).collect();
    m.agree(&parts, "The products and services do not come to the revenue");
    Some(m.t)
}

/// The title of the note on them. It holds the words of the fact `note.contingent`.
pub const CONTINGENT: &str = "Contingent liabilities and commitments";

/// A note that holds only words. Its two rows keep the place of the words in the workbook.
pub(crate) fn words_only(s: &mut Sheet) {
    s.head(RowKind::Group, "");
    s.head(RowKind::Group, "");
}

/// The profit and the number of shares behind earnings per share (AS 20, paragraph 48; Ind AS 33, paragraph 70).
pub(crate) fn eps(b: &Books, live: Live) -> Table {
    let mut m = Make::new(b, "eps", "Profit used and number of shares", ends(b, "Year ended"));
    let own = crate::plain::carried(b.format, live);
    let title = if b.surplus() { "Surplus / (deficit)" } else { "Profit / (loss)" };
    let whose = if b.group.is_some() { "for the owners of the parent" } else { "for the holders of equity shares" };
    let cells = vec![m.known("profit", "0", vec![line(own, 1)]), m.known("profit", "1", vec![line_prev(own, 1)])];
    m.row(Plain, &format!("{title} for the year {whose}, used for basic and diluted"), cells);
    let fact = |m: &Make, row: &str, what: &str, y: usize, need: bool| {
        let key = format!("eps.{what}.{}", ["cy", "py"][y]);
        let term = Term::Fact { cy: key.clone(), py: key.clone(), k: 1, need };
        // The number for basic is asked for among the facts; the shares that may still be issued are entered here.
        Cell::Figure { line: m.line(row, YEARS[y], vec![term]), count: true, fact: (!need).then_some(key) }
    };
    let cells = [0, 1].map(|y| fact(&m, "shares", "shares", y, true)).into();
    m.row(Plain, "Weighted average number of equity shares, for basic", cells);
    let cells = [0, 1].map(|y| fact(&m, "more", "dilutive", y, false)).into();
    m.row(Plain, "Add: shares that may still be issued, such as under options or on conversion", cells);
    let cells = YEARS.map(|y| Make::count(m.known("diluted", y, vec![m.at("shares", y, 1), m.at("more", y, 1)]))).into();
    m.row(Subtotal, "Weighted average number of equity shares, for diluted", cells);
    let each = |m: &Make, row: &str, y: &str, basic: Option<String>| calc(How::Each { over: m.key("profit", y), under: m.key(row, y), basic });
    let cells = YEARS.map(|y| each(&m, "shares", y, None)).into();
    m.row(Plain, "Basic, ₹ a share", cells);
    let cells = YEARS.map(|y| each(&m, "diluted", y, Some(m.key("shares", y)))).into();
    m.row(Plain, "Diluted, ₹ a share", cells);
    let cells = YEARS.map(|y| calc(How::Each { over: format!("t.shares.close.a{y}"), under: format!("t.shares.close.n{y}"), basic: None })).into();
    m.row(Plain, "Nominal value of a share, paid up, ₹", cells);
    m.t
}

/// The last day on which a loan is paid, as a year and a month, from words such as "until March 2033".
pub fn paid_until(words: &str) -> Option<(i32, u32)> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let t = words.to_lowercase();
    if t.contains("demand") {
        return None;
    }
    let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    w.windows(2)
        .filter_map(|p| {
            let month = MONTHS.iter().position(|m| p[0].starts_with(m) && p[0].chars().all(char::is_alphabetic))?;
            Some((p[1].parse::<i32>().ok().filter(|y| (2000..2100).contains(y))?, month as u32 + 1))
        })
        .max()
}

/// The standards that a person says are left aside as a whole, by number: "the exemptions from AS 3, AS 17 and from parts of AS 15" gives 3 and 17.
fn left_aside(said: &str) -> Vec<String> {
    let t = said.to_lowercase();
    let mut out = Vec::new();
    // "No exemption is used, and AS 17 is followed in full" leaves nothing aside.
    let used = |s: &&str| !["no ", "not ", "none of the "].iter().any(|n| s.find("exempt").is_some_and(|i| s[..i].ends_with(n)));
    for s in t.split('.').filter(used).filter_map(|s| s.find("exempt").map(|i| &s[i..])) {
        let whole = s.split("part").next().unwrap_or(s);
        let w: Vec<&str> = whole.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        out.extend(w.windows(2).filter(|p| p[0] == "as" && p[1].chars().all(|c| c.is_ascii_digit())).map(|p| p[1].to_string()));
    }
    out
}

/// What the program knows from one place and a person said otherwise in another: ageing, terms of loans, tax, and the
/// exemptions of a small entity.
fn known_apart(b: &Books, pack: &crate::statements::Pack, cell: &dyn Fn(&str) -> Option<Paise>, say: &mut dyn FnMut(String, bool, String)) {
    let master = Master::of(b.format);
    let by = b.by_code();
    let of = |codes: &[&str], y: usize| -> Paise { codes.iter().filter_map(|c| by.get(c)).map(|v| v[y]).sum() };
    let live = |c: &str| by.get(c).is_some_and(|v| *v != [0, 0]);
    let tables = || pack.notes.iter().flat_map(|n| &n.tables).filter(|t| t.left_out.is_none());
    let rows = |id: &str| b.facts.get(&format!("list.{id}")).filter(|_| tables().any(|t| t.id == id)).map(|t| list_words(t)).unwrap_or_default();
    let when = |y: usize| ["this year", "last year"][y];
    // The cells of one row of a table, by column.
    let cells_of = |id: &str, row: &str| -> Vec<(String, Paise)> {
        let start = format!("t.{id}.{row}.");
        tables().filter(|t| t.id == id).flat_map(|t| t.figures()).filter_map(|f| Some((f.2.key.strip_prefix(&start)?.to_string(), f.2.cy?))).collect()
    };

    // No share was issued or bought back, so the average is the number itself.
    for (y, key) in [(0, "eps.shares.cy"), (1, "eps.shares.py")] {
        let [open, close] = ["open", "close"].map(|r| cell(&format!("t.shares.{r}.n{y}")));
        let average = b.facts.get(key).and_then(|v| v.parse::<Paise>().ok());
        if let (Some(open), Some(close), Some(n)) = (open, close, average) {
            let (low, high) = (open.min(close), open.max(close));
            say(
                format!("eps-shares-{y}"),
                close > 0 && (n < low || n > high),
                format!("Earnings per share {} rest on {n} shares. The note on share capital opens with {open} and closes with {close}", when(y)),
            );
        }
    }

    // A project that was there a year ago and was not finished is older than a year.
    for (id, heading, what) in
        [("cwip", "Capital work-in-progress", "capital work-in-progress"), ("development", "Intangible assets under development", "intangible assets under development")]
    {
        let codes = pick(b, &|l| l.statement == "BS" && l.heading == heading);
        // Without the movements of the year nothing is known of what was finished.
        let old: Paise = b.ledgers.iter().filter(|l| codes.contains(&l.code.as_str())).filter_map(|l| Some((l.moves.open.unwrap_or(l.py) - l.moves.cr?).max(0))).sum();
        let aged = |y: usize, from: usize| -> Option<Paise> {
            let v: Vec<Paise> = ["going", "stopped"].iter().flat_map(|k| (from..4).map(move |a| format!("t.{id}.{k}{y}.{a}"))).filter_map(|k| cell(&k)).collect();
            (!v.is_empty()).then(|| v.iter().sum())
        };
        if let Some(told) = aged(0, 1) {
            say(
                format!("{id}-age"),
                told < old,
                format!("Of the {what} with which the year opened, {} is still there and so is older than one year. The ageing shows {} above one year", show(old), show(told)),
            );
        }
    }

    // What was to be paid a year ago, less what was paid, is still to be paid.
    let [due, was, soon, paid] = ["leasedue.all.0", "leasedue.all.1", "leasedue.one.1", "leasemove.paid.0"].map(|k| cell(&format!("t.{k}")));
    let still = ["acquired", "new", "ended"].iter().all(|k| cell(&format!("t.leasemove.{k}.0")).unwrap_or(0) == 0);
    if let (Some(due), Some(was), Some(soon), Some(paid), true) = (due, was, soon, paid, still) {
        say(
            "lease-due".into(),
            (was - paid - due).abs() > was / 100 || (soon - paid).abs() > was / 100,
            format!(
                "Lease payments of {} were due a year ago, {} of them within the year. {} was paid and no lease was added or ended. The table shows {} still due",
                show(was),
                show(soon),
                show(paid),
                show(due)
            ),
        );
    }
    // Rent that is not a lease liability is of short-term or low-value leases only.
    say(
        "rent-short".into(),
        b.format == Format::Div2 && live("IA_PL028") && !heads(&["Lease liabilities"], None).iter().any(|c| live(c)),
        format!(
            "Rent of {} is shown as that of short-term and low-value leases, and no lease liability is recognised. Say that every lease is of this kind, or draft the liability (Ind AS 116, paragraphs 5 and 6)",
            show(of(&["IA_PL028"], 0))
        ),
    );
    // Buildings, vehicles and computers do not wear at one rate.
    for (n, open) in [(1, "gross0"), (2, "gross1")] {
        let rates: Vec<i64> = cells_of("ppe", &format!("charge{n}"))
            .into_iter()
            .filter(|(c, v)| c != "total" && *v > 0)
            .filter_map(|(c, v)| cell(&format!("t.ppe.{open}.{c}")).filter(|g| *g > 0).map(|g| (i128::from(v) * 100_000 / i128::from(g)) as i64))
            .collect();
        let even = rates.iter().max().zip(rates.iter().min()).is_some_and(|(a, b)| a - b <= 20);
        say(
            format!("one-rate-{}", 2 - n),
            rates.len() > 2 && even,
            format!(
                "The depreciation {} is the same part of the cost, {:.2} per cent, in all {} classes of assets. Give the charge of each class from the asset register",
                when(2 - n),
                rates.first().copied().unwrap_or(0) as f64 / 1000.0,
                rates.len()
            ),
        );
    }

    // An asset is not worn below nothing.
    for n in [2, 1] {
        let below: Vec<String> =
            cells_of("ppe", &format!("net{n}")).into_iter().filter(|(c, v)| c != "total" && *v < 0).map(|(c, _)| master.get(&c).map_or(c, |l| l.sub_heading.clone())).collect();
        say(
            format!("worn-{}", 2 - n),
            !below.is_empty(),
            format!("{}: more depreciation than cost {}. Correct the depreciation of each class in the note", below.join(", "), when(2 - n)),
        );
    }

    // The terms of a loan say until when it is paid.
    let loans = rows("terms");
    for y in 0..2 {
        let Some(later) = cell(&format!("t.liquidity{y}.0.later")) else { continue };
        let five = b.year_end - y as i32 + 5;
        let owed = |r: &(String, Vec<String>)| r.1.get(4 + y).and_then(|v| v.parse::<Paise>().ok()).unwrap_or(0) != 0;
        let beyond: Vec<&str> = loans.iter().filter(|r| owed(r) && r.1.get(2).and_then(|t| paid_until(t)).is_some_and(|d| d > (five, 3))).map(|r| r.0.as_str()).collect();
        say(
            format!("loan-end-{y}"),
            !beyond.is_empty() && later == 0,
            format!("By its terms, {} is paid after 31 March {five}. The table of payments at 31 March {} shows none after five years", beyond.join(", "), b.year_end - y as i32),
        );
        let now = -of(&heads(&["Borrowings"], Some(true)), y);
        let one = cell(&format!("t.liquidity{y}.0.one")).unwrap_or(now);
        say(
            format!("loan-now-{y}"),
            one < now,
            format!("Borrowings of {} are current in the balance sheet {}. The table of payments shows {} within a year", show(now), when(y), show(one)),
        );
    }

    // An allowance is held against debts that are doubtful.
    for (id, what) in [("split-receivables", "trade receivables"), ("split-long", "long-term loans and advances"), ("split-short", "short-term loans and advances")] {
        for (y, col) in YEARS.iter().enumerate() {
            let [held, bad] = ["allowance", "doubtful"].map(|r| cell(&format!("t.{id}.{r}.{col}")));
            if let (Some(held), Some(bad)) = (held, bad) {
                say(
                    format!("{id}-{y}"),
                    held != 0 && bad < held.abs(),
                    format!("An allowance of {} is held against {what} {}. The note shows {} as doubtful", show(held.abs()), when(y), show(bad)),
                );
            }
        }
    }

    // Income tax: a profit without tax, tax and advance tax side by side, and what the policy says of deferred tax.
    let policy = b.facts.get("note.policies").map(|t| t.to_lowercase()).unwrap_or_default();
    let tax = pick(b, &|l| l.statement == "PL" && l.group == "Tax expense");
    for y in 0..2 {
        let profit = if y == 0 { Some(pack.cy("pl.pbt")) } else { pack.py("pl.pbt") }.unwrap_or(0);
        say(
            format!("no-tax-{y}"),
            b.taxed()
                && !b.surplus()
                && !policy.is_empty()
                && profit > 0
                && !tax.iter().any(|c| by.get(c).is_some_and(|v| v[y] != 0))
                && !policy.contains("no provision for income tax"),
            format!("There is a profit of {} before tax {} and no tax, and no policy says why. Draft the tax on M2, or give the policy on income tax on N2", show(profit), when(y)),
        );
    }
    let side = |assets: bool| {
        pick(b, &|l| {
            let s = l.sub_heading.to_lowercase();
            l.statement == "BS" && l.cf_class == "TAX" && l.is_debit() == assets && !["deferred", "mat credit"].iter().any(|w| s.contains(w))
        })
    };
    let (paid, owed) = (of(&side(true), 0), -of(&side(false), 0));
    say(
        "tax-gross".into(),
        paid > 0 && owed > 0,
        format!(
            "Advance tax of {} and a provision for income tax of {} are both shown. Where the tax can be set off and will be settled net, {} shows one amount. Draft the set-off on M2, or say which years stay apart",
            show(paid),
            show(owed),
            if b.format == Format::Div2 { "Ind AS 12, paragraph 71," } else { "AS 22, paragraph 27," }
        ),
    );
    say(
        "deferred-policy".into(),
        !b.has_deferred_tax() && tax.iter().any(|c| live(c)) && policy.contains("deferred tax is recognised"),
        "The policy on income tax says that deferred tax is recognised. The statements have none, and do not say why. Correct the policy on N2, or draft the deferred tax on M2"
            .into(),
    );

    // Tax far below the lowest rate for a company has a cause. An Ind AS company reconciles it in a table.
    for y in 0..2 {
        let profit = if y == 0 { Some(pack.cy("pl.pbt")) } else { pack.py("pl.pbt") }.unwrap_or(0);
        let charged = of(&tax, y);
        say(
            format!("tax-low-{y}"),
            b.taxed() && !b.surplus() && b.format != Format::Div2 && profit > 0 && charged > 0 && charged < profit / 100 * 15,
            format!("Tax of {} on a profit of {} {} is below 15 per cent. Correct the tax on M2, or say what lowers it", show(charged), show(profit), when(y)),
        );
    }
    // What is allowed for tax only when it is paid is a difference between the books and the tax.
    let staff_owed = -of(
        &pick(b, &|l| l.statement == "BS" && !l.is_debit() && ["provision for employee", "provision for gratuity"].iter().any(|w| l.sub_heading.to_lowercase().contains(w))),
        0,
    );
    let items: Vec<String> = ["dta", "dtl"].iter().flat_map(|id| rows(id)).map(|r| r.0.to_lowercase()).collect();
    let told = items.iter().any(|t| ["gratuity", "employee", "leave", "43b", "disallow"].iter().any(|w| t.contains(w)));
    say(
        "deferred-staff".into(),
        b.format == Format::Div2 && staff_owed > 0 && !told && (!items.is_empty() || !b.has_deferred_tax() && policy.contains("deferred tax is recognised")),
        format!(
            "Provisions for employees of {} are allowed for tax only when they are paid. The deferred tax has no item for them. Draft it on M2, or say why there is none",
            show(staff_owed)
        ),
    );
    say(
        "deferred-timing".into(),
        staff_owed > 0 && policy.contains("deferred tax is not recognised") && ["no timing difference", "has timing difference", "have timing difference"].iter().any(|w| policy.contains(w)),
        format!("The policy on income tax says that there are no timing differences. The provisions for employees of {} are one. Correct the reason on N2, or draft the deferred tax on M2", show(staff_owed)),
    );
    say(
        "deferred-none".into(),
        b.has_deferred_tax() && policy.contains("deferred tax is not recognised"),
        "The policy on income tax says that deferred tax is not recognised. The statements have deferred tax. Correct the policy on N2".into(),
    );

    // What an actuary values falls due mostly after the year.
    let staff = |current: bool| -> Paise {
        let mine = |l: &&crate::books::Ledger| {
            l.name.to_lowercase().contains("gratuity") && master.get(&l.code).is_some_and(|m| m.statement == "BS" && !m.is_debit() && (m.current == Some(true)) == current)
        };
        -b.ledgers.iter().filter(mine).map(|l| b.with_entries(l.id)[0]).sum::<Paise>()
    };
    let room = master.statement("BS").any(|l| !l.is_debit() && l.current == Some(false) && l.heading.to_lowercase().contains("provisions"));
    say(
        "gratuity-current".into(),
        room && staff(true) > 0 && staff(false) == 0,
        format!(
            "The whole provision for gratuity of {} is shown as current. The part that is paid after twelve months is long-term. Split the ledger, or draft an entry on M2",
            show(staff(true))
        ),
    );

    let soon = [0, 1].map(|y| cell(&format!("t.payouts.one.{y}")).unwrap_or(0));
    say(
        "gratuity-soon".into(),
        soon[0] > 0 && staff(true) == 0 && staff(false) > 0,
        format!(
            "Gratuity of {} is expected to be paid within a year. The balance sheet shows the whole provision of {} as non-current. Split the ledger, or draft an entry on M2",
            show(soon[0]),
            show(staff(false))
        ),
    );

    // A deferred tax asset is not left out for prudence while there are profits to use it.
    let profits = [Some(pack.cy("pl.pbt")), pack.py("pl.pbt")].map(|v| v.unwrap_or(0));
    say(
        "deferred-prudence".into(),
        b.taxed() && b.format != Format::Div2 && profits.iter().all(|p| *p > 0) && policy.split(['\n', '.']).any(|l| l.contains("pruden") && (l.contains("deferred tax") || l.contains("asset on"))),
        format!(
            "The policy leaves a deferred tax asset out for prudence. There are profits before tax of {} this year and {} last year. Where profits make it reasonably certain that the asset will be used, AS 22 recognises it (paragraphs 13 to 15). Draft it on M2, or give the reason in full on N2",
            show(profits[0]),
            show(profits[1])
        ),
    );
    // An allowance or a warranty provision is allowed for tax only when the loss or the claim comes.
    for (id, words, what) in [
        ("deferred-allowance", &["allowance", "doubtful", "credit loss", "disallow", "43b"][..], "The allowance for doubtful debts"),
        ("deferred-warranty", &["warrant", "other provision", "disallow"][..], "The provision for warranty"),
    ] {
        let mine = |l: &&crate::books::Ledger| {
            let name = l.name.to_lowercase();
            let Some(m) = master.get(&l.code).filter(|m| m.statement == "BS") else { return false };
            if id == "deferred-warranty" {
                !m.is_debit() && name.contains("warrant")
            } else {
                m.cf_class == "OPERATING_NONCASH" && ["allowance", "doubtful"].iter().any(|w| m.sub_heading.to_lowercase().contains(w))
            }
        };
        let held = -b.ledgers.iter().filter(mine).map(|l| b.with_entries(l.id)[0]).sum::<Paise>();
        say(
            id.into(),
            held > 0 && !items.is_empty() && !items.iter().any(|t| words.iter().any(|w| t.contains(w))),
            format!("{what} of {} is allowed for tax only later. The deferred tax has no item for it. Give the item in the note, or say why there is no difference", show(held)),
        );
    }

    // Debts are a year older a year later.
    for (id, what) in [("receivables", "trade receivables"), ("payables", "trade payables")] {
        let aged = |y: usize, a: std::ops::Range<usize>| a.filter_map(|a| cell(&format!("t.{id}{y}.all.{a}"))).sum::<Paise>();
        let ages = [(3, 0..3, "1 to 2 years", "less than 1 year"), (4, 3..4, "2 to 3 years", "1 to 2 years"), (5, 4..6, "more than 3 years", "more than 2 years")];
        if b.group.is_none() && !b.no_last_year() && aged(1, 0..6) != 0 {
            for (a, from, now, then) in ages {
                let (told, most) = (aged(0, a..a + 1), aged(1, from));
                say(
                    format!("{id}-age-{a}"),
                    told > most,
                    format!(
                        "Of the {what}, {} is {now} old this year. Last year {} was {then} old, and no more can have reached that age. Correct the ageing",
                        show(told),
                        show(most)
                    ),
                );
            }
        }
    }

    // Straight-line depreciation on a cost that did not change does not change either.
    let straight = ["straight line", "straight-line"].iter().any(|w| policy.contains(w));
    let changed: Vec<String> = cells_of("ppe", "gross0")
        .into_iter()
        .filter(|(c, g)| {
            let at = |r: &str| cell(&format!("t.ppe.{r}.{c}")).unwrap_or(0);
            let (was, now) = (at("charge1"), at("charge2"));
            let still = at("gross1") == *g && at("gross2") == *g && ["add1", "add2", "less1", "less2"].iter().all(|r| at(r) == 0);
            c != "total" && *g > 0 && still && was > 0 && now > 0 && (was - now).abs() > was / 100 && at("net2") > 0
        })
        .map(|(c, _)| master.get(&c).map_or(c, |l| l.sub_heading.clone()))
        .collect();
    say(
        "charge-same".into(),
        straight && !changed.is_empty(),
        format!("{}: the cost is the same in both years and the method is straight line, yet the depreciation differs. Correct the charge in the note, or give the reason, such as a changed life", changed.join(", ")),
    );
    say(
        "lives-told".into(),
        policy.lines().any(|l| {
            ["useful lives that the management", "useful lives as the management", "useful lives estimated by the management", "management expects"].iter().any(|w| l.contains(w))
                && !l.contains("year")
                && !l.contains("schedule ii")
        }),
        "The policy on depreciation speaks of the useful lives that the management expects and does not give them. Give the life or the rate of each class on N2".into(),
    );

    // An exemption that was not used is not claimed.
    let aside = left_aside(b.facts.get("t.size.status.0").map_or("", |t| t));
    let has = |n: &str| aside.iter().any(|a| a == n);
    let filled = |ids: &[&str]| tables().any(|t| ids.contains(&t.id.as_str()) && t.needed == 0 && !t.rows.is_empty());
    for (n, used, what) in [
        ("3", b.cash_flow_left_out().is_none() && !pack.cfs.lines.is_empty(), "has a cash flow statement"),
        ("17", filled(&["segments", "group-seg"]), "has a note on segments"),
        ("18", filled(&["parties", "dealings", "owed"]), "has a note on related parties"),
        ("20", b.format.is_company(), "gives earnings per share"),
        ("22", b.has_deferred_tax(), "recognises deferred tax"),
        ("24", pack.pl.get("pl.cont").is_some(), "shows discontinued operations apart"),
    ] {
        say(
            format!("exempt-{n}"),
            has(n) && used,
            format!("The note on the size of the entity says that the exemption from AS {n} was used. This paper {what}. Name only the exemptions that were used"),
        );
    }
}

/// The same matter in two notes, or in a note and a statement, with two answers. A person corrects one or says why both stand.
pub(crate) fn apart(b: &Books, pack: &crate::statements::Pack) -> Vec<(String, String)> {
    let (master, by) = (Master::of(b.format), b.by_code());
    let tables = || pack.notes.iter().flat_map(|n| &n.tables).filter(|t| t.left_out.is_none());
    let cells: std::collections::HashMap<&str, Paise> = tables().flat_map(|t| t.figures()).filter_map(|f| Some((f.2.key.as_str(), f.2.cy?))).collect();
    let cell = |k: &str| cells.get(k).copied();
    let of = |codes: &[&str], y: usize| -> Paise { codes.iter().filter_map(|c| by.get(c)).map(|v| v[y]).sum() };
    let live = |c: &str| by.get(c).is_some_and(|v| *v != [0, 0]);
    let rows = |id: &str| b.facts.get(&format!("list.{id}")).filter(|_| tables().any(|t| t.id == id)).map(|t| list_words(t)).unwrap_or_default();
    let words = |k: &str| b.facts.get(k).map(|t| t.trim().to_lowercase());
    let money = |t: Option<&String>| t.and_then(|t| t.parse::<Paise>().ok()).unwrap_or(0);
    let when = |y: usize| ["this year", "last year"][y];
    let mut out: Vec<(String, String)> = Vec::new();
    let mut say = |id: String, bad: bool, text: String| {
        if bad {
            out.push((id, text));
        }
    };

    known_apart(b, pack, &cell, &mut say);

    // A company not for profit says so, with its licence.
    let about = words("note.corporate").unwrap_or_default();
    say(
        "licence".into(),
        b.section8() && !about.is_empty() && !["section 8", "section 25"].iter().any(|w| about.contains(w)),
        "The company is licensed under section 8 of the Companies Act, 2013. Note 1 does not say so".into(),
    );

    // Fixed assets: a result on sale needs something sold.
    let sold = pick(b, &|l| l.statement == "PL" && l.cf_class == "INVESTING" && l.sub_heading.contains("sale of property"));
    for y in 0..2 {
        let (gain, n) = (-of(&sold, y), 2 - y);
        let sum = |row: &str| -> Option<Paise> {
            let start = format!("t.ppe.{row}{n}.");
            let v: Vec<Paise> = cells.iter().filter(|(k, _)| k.starts_with(&start) && !k.ends_with(".total")).map(|c| *c.1).collect();
            (!v.is_empty()).then(|| v.iter().sum())
        };
        let Some((gross, back)) = sum("less").zip(sum("back")) else { continue };
        say(
            format!("sale-{y}"),
            gain != 0 && gross == 0,
            format!("The statement of the year's result has {} from the sale of fixed assets {}. The movement of fixed assets shows none sold", show(gain), when(y)),
        );
        let received = if y == 0 { b.amount_fact(crate::cashflow::SOLD_FOR) } else { pack.cfs.get("cf.inv.ppe-sold").and_then(|l| l.py) };
        if let Some(got) = received.filter(|_| gross != 0 && b.cash_flow_left_out().is_none()) {
            say(
                format!("sale-cash-{y}"),
                got != gross - back + gain,
                format!(
                    "Assets with a net amount of {} left the books {}, with a result of {} on sale. The cash flow shows {} received for them",
                    show(gross - back),
                    when(y),
                    show(gain),
                    show(got)
                ),
            );
        }
    }
    // Tax: an expense that is not allowed raises the tax.
    for y in 0..2 {
        let v = cell(&format!("t.tax.disallowed.{y}")).unwrap_or(0);
        let base = cell(&format!("t.tax.pbt.{y}")).unwrap_or(0);
        say(format!("disallowed-{y}"), v < 0 && base > 0, format!("Expenses that are not deductible lower the tax by {} {}. They can only raise it", show(-v), when(y)));
    }
    // Tax on other comprehensive income is in the movement of deferred tax, unless it is current tax.
    let sides = [("dtl", 1), ("dta", -1)].map(|(id, k)| (id, k, tables().any(|t| t.id == id)));
    if sides.iter().filter(|s| s.2).count() == 1 {
        for (id, k, _) in sides.iter().filter(|s| s.2) {
            for (y, n) in [(0, ""), (1, "1")] {
                let (booked, note) = (k * of(&["IA_OC005", "IA_OC009"], y), cell(&format!("t.{id}{n}.total.2")));
                let Some(note) = note.filter(|_| b.format == Format::Div2 && !rows(&format!("{id}{n}")).is_empty()) else { continue };
                say(
                    format!("oci-tax-{y}"),
                    note != booked,
                    format!("Tax on other comprehensive income is {} in the statement {}. The movement of deferred tax shows {}", show(booked), when(y), show(note)),
                );
            }
        }
    }
    // Related parties: a person is named, and the pay and the loans are those of the books.
    let titles = [
        "managing",
        "whole",
        "time",
        "director",
        "directors",
        "manager",
        "managers",
        "key",
        "partner",
        "partners",
        "chief",
        "executive",
        "financial",
        "officer",
        "company",
        "secretary",
        "the",
        "and",
        "of",
        "cfo",
        "ceo",
        "relative",
        "relatives",
        "trustee",
        "trustees",
    ];
    let nameless: Vec<String> =
        rows("parties").into_iter().map(|r| r.0).filter(|n| n.to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).all(|w| titles.contains(&w))).collect();
    say("party-names".into(), !nameless.is_empty(), format!("The related parties are given by name. \"{}\" is an office", nameless.join("\", \"")));
    let is_pay = |n: &str| ["remuneration", "salary", "pay ", "commission"].iter().any(|w| n.contains(w)) || n == "pay";
    let paid = |y: usize| -> Paise { rows("dealings").iter().filter(|r| r.1.first().is_some_and(|n| is_pay(&n.to_lowercase()))).map(|r| money(r.1.get(y + 1))).sum() };
    let bosses = pick(b, &|l| l.sub_heading == "Directors' remuneration" || l.group.starts_with("Partners' remuneration"));
    let listed = tables().any(|t| t.id == "dealings" && t.rows.iter().any(|r| r.kind == Plain));
    for y in 0..2 {
        // Division II has no head for this pay, so the name of the ledger tells it.
        let told = |l: &&crate::books::Ledger| {
            !bosses.contains(&l.code.as_str()) && l.name.to_lowercase().contains("remuneration") && ["director", "managerial"].iter().any(|w| l.name.to_lowercase().contains(w))
        };
        let booked =
            of(&bosses, y) + b.ledgers.iter().filter(told).filter(|l| master.get(&l.code).is_some_and(|m| m.statement == "PL")).map(|l| b.with_entries(l.id)[y]).sum::<Paise>();
        // Other managers and relatives come on top of the directors. Partners do not.
        let bad = if b.format.is_company() { paid(y) < booked } else { paid(y) != booked };
        say(
            format!("pay-{y}"),
            listed && booked != 0 && bad,
            format!("The books charge {} as remuneration of directors or partners {}. The related party note shows {}", show(booked), when(y), show(paid(y))),
        );
        if let Some(total) = cell(&format!("t.pay.total.{y}")) {
            // Sitting fees are pay of a director too (Ind AS 24, paragraph 9).
            let fees: Paise = rows("dealings").iter().filter(|r| r.1.first().is_some_and(|n| n.to_lowercase().contains("sitting fee"))).map(|r| money(r.1.get(y + 1))).sum();
            let person = paid(y) + fees;
            say(
                format!("managers-{y}"),
                listed && total != person,
                format!("The pay of key managers {}, with sitting fees, is {} by kind and {} by person", when(y), show(total), show(person)),
            );
        }
    }
    let loans = pick(b, &|l| {
        l.statement == "BS" && !l.is_debit() && l.cf_class == "FINANCING" && ["related parties", "from directors", "from partners"].iter().any(|w| l.sub_heading.contains(w))
    });
    for y in 0..2 {
        let note: Paise = rows("owed").iter().filter(|r| r.1.first().is_some_and(|n| n.to_lowercase().contains("loan"))).map(|r| money(r.1.get(y + 1))).sum();
        let owed = -of(&loans, y);
        let given = tables().any(|t| t.id == "owed" && t.rows.iter().any(|r| r.kind == Plain));
        say(
            format!("loans-{y}"),
            given && owed != 0 && note.abs() != owed,
            format!("The balance sheet has loans of {} from related parties {}. The related party note shows {}", show(owed), when(y), show(note)),
        );
    }
    let shares = cell("t.shares.close.n0").unwrap_or(0);
    let holder = rows("holders").into_iter().find(|r| shares > 0 && money(r.1.first()) * 2 > shares);
    if let (Some((name, _)), Some(said)) = (holder, words("t.control.parent.0")) {
        say("control".into(), !said.contains(&name.to_lowercase()), format!("{name} holds more than half of the shares. The note on control does not name this holder"));
    }
    // Opening balances of last year are not its closing balances.
    let opened = |id: &str| cell(&format!("t.ratios.{id}-open.1")).zip(cell(&format!("t.ratios.{id}.1")));
    if let Some((open, close)) = opened("equity") {
        let result = pack.py("pl.pat").unwrap_or(0);
        let from: Vec<Paise> = cells.iter().filter(|(k, _)| k.starts_with("t.reserve1.") && k.ends_with(".open") && !k.contains(".total.")).map(|c| *c.1).collect();
        let known = cell("t.shares.open.a1")
            .filter(|_| !from.is_empty() && from.len() == tables().find(|t| t.id == "reserve1").map_or(0, |t| t.rows.len() - 1))
            .map(|s| s + from.iter().sum::<Paise>());
        let bad = known.map_or(open == close && result != 0, |k| k != open);
        let other = known.map_or(format!("The year's result was {}, so the opening is not the closing of the same year", show(result)), |k| {
            format!("The movement in shares and reserves opens at {}", show(k))
        });
        say("equity-open".into(), bad && !b.no_last_year(), format!("The ratios open last year's equity at {}. {other}", show(open)));
    }
    let stock = pick(b, &|l| l.statement == "PL" && (l.sub_heading.starts_with("Opening stock") || l.sub_heading == "Inventories at the beginning of the year"));
    let kinds: Vec<Paise> = cells.iter().filter(|(k, _)| *k == &"t.materials.open.1" || k.starts_with("t.inventories.open-") && k.ends_with(".1")).map(|c| *c.1).collect();
    for (id, name, key, k) in
        [("stock", "inventories", "cf.wc.inventories", 1), ("buyers", "trade receivables", "cf.wc.receivables", 1), ("sellers", "trade payables", "cf.wc.payables", -1)]
    {
        let Some((open, close)) = opened(id) else { continue };
        let moved = pack.cfs.get(key).and_then(|l| l.py).filter(|_| b.cash_flow_left_out().is_none());
        // The allowance goes with receivables in the cash flow, so only the direction and nil are compared there.
        let exact = id != "buyers" || !live("IA_AS045") && !live("CO_AS052");
        if let Some(m) = moved {
            let bad = if exact { (open - close) * k != m } else { (open == close) != (m == 0) };
            say(format!("{id}-flow"), bad, format!("Last year's {name} moved from {} to {} in the ratios. Last year's cash flow shows {}", show(open), show(close), show(m)));
        } else {
            say(format!("{id}-same"), open == close && close != 0, format!("Last year's {name} open and close at the same {}", show(open)));
        }
        if id == "stock" {
            let books = if b.format == Format::Div2 { kinds.iter().sum() } else { of(&stock, 1) };
            say("stock-open".into(), books > open, format!("The ratios open last year's inventories at {}. The opening stock charged last year was {}", show(open), show(books)));
        }
    }
    // Interest to small suppliers is not interest on a loan.
    let small = |n: &str| ["msme", "micro", "small enterprise"].iter().any(|w| n.contains(w));
    let odd: Vec<&str> = b
        .ledgers
        .iter()
        .filter(|l| {
            let n = l.name.to_lowercase();
            small(&n) && n.contains("interest") && l.cy + l.py < 0 && master.get(&l.code).is_some_and(|m| m.statement == "BS" && !m.sub_heading.contains("micro"))
        })
        .map(|l| l.name.as_str())
        .collect();
    say(
        "small-interest".into(),
        !odd.is_empty(),
        format!("{} stands under a head that is not for interest due to micro and small enterprises. Choose that head on M1", odd.join(", ")),
    );
    for y in 0..2 {
        let due = -of(&pick(b, &|l| l.sub_heading.starts_with("Interest accrued and due to micro")), y);
        let charged: Paise = b
            .ledgers
            .iter()
            .filter(|l| small(&l.name.to_lowercase()) && l.name.to_lowercase().contains("interest") && master.get(&l.code).is_some_and(|m| m.statement == "PL"))
            .map(|l| b.with_entries(l.id)[y])
            .sum();
        if let Some(note) = cell(&format!("t.msmed.accrued.{y}")) {
            say(
                format!("small-due-{y}"),
                due != 0 && note != due,
                format!("Interest of {} is due to micro and small enterprises in the balance sheet {}. The note shows {}", show(due), when(y), show(note)),
            );
        }
        if let (0, Some(note)) = (y, cell("t.msmed.paid.0")) {
            let before = -of(&pick(b, &|l| l.sub_heading.starts_with("Interest accrued and due to micro")), 1);
            let left = before + charged - due;
            say(
                "small-paid".into(),
                due + before != 0 && note != left,
                format!(
                    "Interest to micro and small enterprises: {} was due, {} was charged and {} is left, so {} was paid. The note shows {}",
                    show(before),
                    show(charged),
                    show(due),
                    show(left),
                    show(note)
                ),
            );
        }
    }
    // Loans that fall each year have a part due within the year.
    let long = pick(b, &|l| {
        l.statement == "BS" && l.sub_heading.to_lowercase().contains("term loans") && l.current != Some(true)
            || l.sub_heading == "Secured loans from banks"
            || l.heading == "Long-term borrowings" && l.sub_heading == "Secured loans"
    });
    let due = pick(b, &|l| l.sub_heading.starts_with("Current maturities of long-term"));
    let (last, now) = (-of(&long, 1), -of(&long, 0));
    say(
        "maturities".into(),
        !due.is_empty() && now > 0 && last > now && !due.iter().any(|c| live(c)),
        format!("Term loans fell from {} to {} in the year, and no part is shown as due within the next year. Split the ledger, or draft an entry on M2", show(last), show(now)),
    );
    // One head for every kind of fixed asset hides the classes.
    for l in master.lines.iter().filter(|l| l.sub_heading.ends_with("at cost") && l.is_debit()) {
        let n = b.ledgers.iter().filter(|x| x.code == l.code && (x.cy, x.py) != (0, 0)).count();
        say("asset-classes".into(), n > 1, format!("{n} ledgers stand under \"{}\". Each class of asset is shown apart, so choose its own head on M1", l.sub_heading));
    }
    // Debts over six months: the face of the note against the ageing.
    let old = pick(b, &|l| l.heading == "Trade receivables" && l.sub_heading.contains("exceeding six months"));
    for y in 0..2 {
        let aged: Paise = cells
            .iter()
            .filter(|(k, _)| k.starts_with(&format!("t.receivables{y}.good")) && ["2", "3", "4", "5"].iter().any(|a| k.ends_with(&format!(".{a}"))))
            .map(|c| *c.1)
            .sum();
        let new = pick(b, &|l| l.heading == "Trade receivables" && l.sub_heading.contains("less than six months"));
        say(
            format!("old-debts-{y}"),
            new.iter().any(|c| live(c)) && !old.iter().any(|c| live(c)) && aged != 0,
            format!("The ageing shows debts of {} older than six months {}. The ledgers put every debt under six months", show(aged), when(y)),
        );
    }
    // Size of the entity.
    if let (Some(said), Some(turnover)) = (words("t.size.status.0"), cell("t.size.turnover.0")) {
        let debt = cell("t.size.debt.0").unwrap_or(0);
        let large = turnover > SIZE_LIMITS[0] || debt > SIZE_LIMITS[1];
        let claims = !crate::books::no_one(&said) && !said.contains("is not a");
        say(
            "size".into(),
            large && claims,
            format!(
                "Turnover of {} and borrowings of {} in the year before are above the limits of ₹ 250 crore and ₹ 50 crore for a small or medium-sized entity",
                show(turnover),
                show(debt)
            ),
        );
    }
    let exports: Vec<Paise> = (0..2)
        .map(|y| -b.ledgers.iter().filter(|l| l.name.to_lowercase().contains("export") && l.name.to_lowercase().contains("sale")).map(|l| b.with_entries(l.id)[y]).sum::<Paise>())
        .collect();
    for (y, sold) in exports.into_iter().enumerate() {
        if let Some(v) = cell(&format!("t.foreign.exports.{y}")) {
            say(
                format!("exports-{y}"),
                (v == 0) != (sold == 0) || v > sold && sold > 0,
                format!("The books have export sales of {} {}. The note on foreign currency shows exports of {}", show(sold), when(y), show(v)),
            );
        }
    }
    // The cash book against the notes.
    for y in 0..2 {
        let rp = |code: &str| cell(&format!("t.receipts.{code}.{y}"));
        let aop = b.format == Format::Aop;
        if let Some(got) = rp("TR_RP004") {
            let note = -of(&["TR_EL027"], y);
            say(
                format!("rp-corpus-{y}"),
                got != note,
                format!("Corpus donations {} are {} in the receipts and payments account and {} in the note on the corpus fund", when(y), show(got), show(note)),
            );
        }
        if let Some(bought) = rp(if aop { "AO_RP009" } else { "TR_RP012" }) {
            let start = format!("t.ppe.add{}.", 2 - y);
            let had: Vec<Paise> = cells.iter().filter(|(k, _)| k.starts_with(&start) && !k.ends_with(".total")).map(|c| *c.1).collect();
            let wip = pick(b, &|l| l.heading == "Capital work-in-progress");
            let grew = if y == 0 { of(&wip, 0) - of(&wip, 1) } else { 0 };
            // Last year's growth of work in progress is not known here, so only nil against an amount is asked about.
            let bad = if y == 0 || !wip.iter().any(|c| live(c)) { had.iter().sum::<Paise>() + grew != bought } else { (had.iter().sum::<Paise>() == 0) != (bought == 0) };
            say(
                format!("rp-assets-{y}"),
                !had.is_empty() && bad,
                format!(
                    "Fixed assets bought {} are {} in the receipts and payments account. The notes show additions of {}",
                    when(y),
                    show(bought),
                    show(had.iter().sum::<Paise>() + grew)
                ),
            );
        }
        let debt = Heads::debt_of(b.format);
        if let Some((taken, repaid)) = rp(if aop { "AO_RP005" } else { "TR_RP008" }).zip(rp(if aop { "AO_RP011" } else { "TR_RP014" })).filter(|_| y == 0) {
            let moved = of(&debt, 1) - of(&debt, 0);
            say(
                "rp-loans".into(),
                taken - repaid != moved,
                format!("Loans taken less repaid are {} in the receipts and payments account. The loans in the balance sheet moved by {}", show(taken - repaid), show(moved)),
            );
        }
    }
    out
}
