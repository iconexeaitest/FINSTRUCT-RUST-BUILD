//! Tie-outs. A failed check is shown for review; no statement ever carries a balancing row.
use crate::books::Books;
use crate::master::{Format, Master};
use crate::money::{show, Paise, Unit};
use crate::statements::{Pack, RowKind};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub id: String,
    pub label: String,
    pub result: String,
    pub ok: bool,
}

fn check(id: &str, label: &str, ok: bool, good: String, bad: String) -> Check {
    Check { id: id.into(), label: label.into(), result: if ok { good } else { bad }, ok }
}

/// A second calculation that shares nothing with `statements`: balances are added by statement and side only.
pub fn second_calculation(b: &Books) -> [[Paise; 4]; 2] {
    let m = Master::of(b.format);
    let ind_as = b.format == Format::Div2;
    let mut out = [[0; 4]; 2]; // assets, equity and liabilities, profit, other comprehensive income
    let all = b.ledgers.iter().map(|l| (&l.code, [l.cy, l.py])).chain(b.entries.iter().flat_map(|e| e.lines.iter().map(|l| (&l.code, [l.cy, l.py]))));
    for (code, v) in all {
        let Some(l) = m.get(code) else { continue };
        for y in 0..2 {
            match (l.statement.as_str(), l.side.as_deref()) {
                ("BS", Some("ASSETS")) => out[y][0] += v[y],
                ("BS", _) => out[y][1] -= v[y],
                // What non-controlling interests take of other comprehensive income comes off that, not off the profit.
                ("PL", _) if ind_as && l.group == "Appropriation" && l.code != "IA_GP002" => out[y][3] -= v[y],
                ("PL", _) => out[y][2] -= v[y],
                _ => out[y][3] -= v[y],
            }
        }
    }
    for y in &mut out {
        y[1] += y[2] + y[3];
    }
    out
}

/// The columns of the statement of changes in equity whose rows, as shown, do not add up to the closing balance.
fn columns_out(p: &Pack, y: usize) -> Vec<String> {
    let mut out = Vec::new();
    let (mut name, mut sum): (&str, Paise) = ("", 0);
    for l in &p.soce.lines {
        let v = if y == 0 { l.cy } else { l.py };
        match l.kind {
            RowKind::Group => (name, sum) = (&l.label, 0),
            RowKind::Line => sum += v.unwrap_or(0),
            // A closing balance that is not known yet is asked for elsewhere.
            _ if v.is_some_and(|v| v != sum) => out.push(format!("{name}, by {}", show(v.unwrap_or(0) - sum))),
            _ => {}
        }
    }
    out
}

pub fn run(b: &Books, p: &Pack) -> Vec<Check> {
    let mut v = Vec::new();
    let years = |cy: Paise, py: Paise| format!("this year {}, last year {}", show(cy), show(py));
    let tb = b.difference();
    let within = tb.iter().all(|d| d.abs() <= b.tolerance);
    v.push(check(
        "tb",
        "Trial balance",
        within,
        if tb == [0, 0] { "Sums to zero for both years".into() } else { format!("Out by ₹ {}. Accepted within the tolerance of ₹ {}", years(tb[0], tb[1]), show(b.tolerance)) },
        format!("Does not sum to zero: {}", years(tb[0], tb[1])),
    ));
    let bad: Vec<_> = b
        .entries
        .iter()
        .filter(|e| e.lines.iter().map(|l| l.cy).sum::<Paise>() != 0 || e.lines.iter().map(|l| l.py).sum::<Paise>() != 0)
        .map(|e| format!("E-{:02}", e.no))
        .collect();
    v.push(check("entries", "Entries", bad.is_empty(), format!("{} posted, each balanced", b.entries.len()), format!("Not balanced: {}", bad.join(", "))));
    let gap = [p.cy("bs.assets") - p.cy("bs.el"), p.py("bs.assets").unwrap_or(0) - p.py("bs.el").unwrap_or(0)];
    v.push(check(
        "bs",
        "Balance sheet",
        within && gap == tb,
        if gap == [0, 0] {
            format!("Both sides ₹ {}", show(p.cy("bs.assets")))
        } else {
            format!("The sides differ by what the trial balance is out by: {}", years(gap[0], gap[1]))
        },
        format!("Sides differ: {}", years(gap[0], gap[1])),
    ));
    let ind_as = b.format == Format::Div2;
    if ind_as {
        let same = p.cy("pl.pat") == p.cy("p118.pat") && p.py("pl.pat") == p.py("p118.pat");
        v.push(check(
            "profit",
            "Profit in both formats",
            same,
            format!("₹ {} in the current format and in Ind AS 118", show(p.cy("pl.pat"))),
            format!("{} against {}", show(p.cy("pl.pat")), show(p.cy("p118.pat"))),
        ));
        let eq = p.cy("soce.total.close") - p.cy("bs.equity");
        let down = columns_out(p, 0);
        v.push(check(
            "equity",
            "Changes in equity",
            eq == 0 && down.is_empty(),
            format!("Every column adds down, and the total closes at ₹ {}, as in the balance sheet", show(p.cy("bs.equity"))),
            if eq != 0 { format!("Differs from the balance sheet by {}", show(eq)) } else { format!("Does not add down: {}", down.join(", ")) },
        ));
    }
    let cash = |y: usize| b.by_code().iter().filter(|(c, _)| Master::of(b.format).get(c).is_some_and(|l| l.is_cash())).map(|(_, v)| v[y]).sum::<Paise>();
    let d = p.cy("cf.close") - cash(0);
    let left = if within { tb[1] - tb[0] } else { 0 };
    if let Some(why) = b.cash_flow_left_out() {
        v.push(check("cash", "Cash flow", true, format!("Left out: {why}"), String::new()));
    } else {
        v.push(check(
            "cash",
            "Cash flow",
            d == left,
            if d == 0 {
                format!("Ends at ₹ {}, as in the balance sheet", show(cash(0)))
            } else {
                format!("Differs from cash and bank by ₹ {}, from the difference in the trial balance", show(d))
            },
            format!("Differs from cash and bank by {}", show(d)),
        ));
    }
    if let Some(close) = p.py("cf.close") {
        let d = close - cash(1);
        v.push(check("cash_py", "Last year's cash flow", d == 0, "Ends at last year's cash and bank".into(), format!("Differs from last year's cash and bank by {}", show(d))));
    }
    if let Some(close) = p.py("soce.total.close") {
        let d = close - p.py("bs.equity").unwrap_or(0);
        let down = columns_out(p, 1);
        v.push(check(
            "equity_py",
            "Last year's changes in equity",
            d == 0 && down.is_empty(),
            "Every column adds down, and the total closes at last year's equity".into(),
            if d != 0 { format!("Differs by {}", show(d)) } else { format!("Does not add down: {}", down.join(", ")) },
        ));
    }
    let second = second_calculation(b);
    let mine = |y: usize| {
        let g = |k: &str| if y == 0 { p.cy(k) } else { p.py(k).unwrap_or(0) };
        [
            g("bs.assets"),
            g("bs.el"),
            g(if p.values.contains_key("pl.carried") { "pl.carried" } else { "pl.pat" }),
            g(if p.values.contains_key("oci.owners") { "oci.owners" } else { "oci.total" }),
        ]
    };
    let ok = second[0] == mine(0) && second[1] == mine(1);
    v.push(check(
        "second",
        "Second calculation",
        ok,
        "The verifier added the trial balance a second way: no difference".into(),
        "The verifier's own totals differ from the statements".into(),
    ));
    if !b.format.is_company() {
        return v;
    }
    let ok = b.unit.allowed(p.cy("pl.income"));
    v.push(check(
        "unit",
        "Unit of presentation",
        ok,
        format!("{} is allowed for this total income", b.unit.label()),
        if b.unit == Unit::Crore {
            "Schedule III does not allow crore when total income is below ₹100 crore".into()
        } else {
            "Schedule III asks for lakh, million or crore when total income is ₹100 crore or more".into()
        },
    ));
    v
}

/// A figure of the cash flow beside the same figure in another statement, this year and last year.
#[derive(Serialize, Clone, Debug)]
pub struct Tie {
    pub what: String,
    pub with: String,
    pub here: [Option<Paise>; 2],
    pub there: [Option<Paise>; 2],
}

pub fn ties(b: &Books, p: &Pack) -> Vec<Tie> {
    let master = Master::of(b.format);
    let cash = b.by_code().iter().filter(|(c, _)| master.get(c).is_some_and(|l| l.is_cash())).fold([0; 2], |a, (_, v)| [a[0] + v[0], a[1] + v[1]]);
    let of = |key: &str| p.values.get(key).copied().unwrap_or([None; 2]);
    let from = p.cfs.get("cf.pbt").and_then(|l| l.terms.iter().find_map(|t| if let crate::Term::Line { key, .. } = t { Some(key.clone()) } else { None })).unwrap_or_default();
    let tie = |what: &str, with: &str, here, there| Tie { what: what.into(), with: with.into(), here, there };
    vec![
        tie("Profit or loss at the top", "Profit and loss (F2)", of("cf.pbt"), of(&from)),
        tie("Cash at the beginning of the year", "Last year's cash and bank in the balance sheet (F1)", [of("cf.open")[0], None], [Some(cash[1]), None]),
        tie("Cash at the end of the year", "Cash and bank in the balance sheet, less overdrafts repayable on demand (F1)", of("cf.close"), [Some(cash[0]), Some(cash[1])]),
    ]
}
