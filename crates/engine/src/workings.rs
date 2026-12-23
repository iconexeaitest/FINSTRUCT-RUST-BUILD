//! Working notes behind the adjustments. A working is a page of boxes and tables with formulas, and each page is data:
//! the ones FinStruct brings are in `data/masters/WORKINGS.json`, and an office can add its own. A working says what a
//! ledger should stand at; the entry is only the step from the books to that figure. So it never counts anything
//! twice, and when the facts or the books change it shows the new difference.
use crate::books::{Books, EntryLine};
use crate::calc::{self, eval, from_paise, parse, to_paise, Expr, Names, Val, ONE};
use crate::master::{Format, Master};
use crate::money::{parse_amount, show, Paise};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Money,
    Percent,
    Number,
    Date,
    Text,
    /// One ledger. A new one is written as `name|head`.
    Ledger,
    /// Several ledgers, split by `;`.
    Ledgers,
    Choice,
}

/// A box, a column or a figure.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub kind: Kind,
    /// Worked out from the others. A person cannot type over it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub formula: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// What it starts with.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub start: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub help: String,
    /// The working can be used without it.
    pub optional: bool,
    /// The column whose figure becomes this one next year.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub next: String,
    /// Kept as it is next year. Other typed cells start empty.
    pub keep: bool,
    /// Formats it is used in; empty for all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub formats: Vec<Format>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub key: String,
    pub title: String,
    pub cols: Vec<Field>,
}

/// One line of the entry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub label: String,
    /// A line for each row of this table.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub each: String,
    /// The box or column that holds the ledger.
    pub ledger: String,
    /// `to`: the ledger should stand at the amount. `add`: the amount is added. `rest`: the other side of its group.
    pub basis: String,
    /// Debit positive, credit negative.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub amount: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub when: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Words that find the usual head for a new ledger, by format.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub heads: BTreeMap<String, String>,
}

/// Something that should come to nil, such as the register against the books.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Test {
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub each: String,
    pub formula: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spec {
    pub id: String,
    pub name: String,
    pub standard: String,
    pub what: String,
    /// Formats it is offered for; empty for all.
    pub formats: Vec<Format>,
    pub asks: Vec<Field>,
    pub tables: Vec<Grid>,
    pub figures: Vec<Field>,
    pub lines: Vec<Rule>,
    pub tests: Vec<Test>,
    pub narration: String,
    /// The entry is turned round on the first day of next year.
    pub reversing: bool,
    /// Worked out after the others, because it uses the profit.
    pub last: bool,
    /// Where its rates and limits come from.
    pub source: String,
}

/// What a person typed. Every cell is text, as it was written; a cell that begins with `=` is a formula.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub asks: BTreeMap<String, String>,
    pub rows: BTreeMap<String, Vec<BTreeMap<String, String>>>,
    /// The trial balance already carries this adjustment. The working then only compares.
    pub in_books: bool,
    pub remark: String,
}

/// What a working may read from the books.
#[derive(Default)]
pub struct Env<'a> {
    pub books: Option<&'a Books>,
    /// Opening balance by ledger name.
    pub opening: BTreeMap<String, Paise>,
    /// `books.pbt`, `itdep.charge` and the like.
    pub others: BTreeMap<String, i128>,
    pub year_end: i32,
    pub format: Format,
}

#[derive(Clone, Debug, Serialize)]
pub struct Shown {
    pub text: String,
    /// Paise for money, the plain number otherwise, in billionths.
    #[serde(skip)]
    pub val: Val,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GridOut {
    pub key: String,
    pub rows: Vec<BTreeMap<String, Shown>>,
    pub totals: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Aim {
    pub label: String,
    pub name: String,
    /// The head of a ledger that the trial balance does not have.
    pub new_code: Option<String>,
    pub basis: String,
    pub amount: Paise,
    pub group: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Worked {
    pub asks: BTreeMap<String, Shown>,
    pub tables: Vec<GridOut>,
    pub figures: BTreeMap<String, Shown>,
    pub aims: Vec<Aim>,
    /// Tests that do not come to nil.
    pub differences: Vec<(String, Paise)>,
    /// What a person still has to fill in or put right.
    pub problems: Vec<String>,
}

pub fn builtin() -> &'static [Spec] {
    static LIST: OnceLock<Vec<Spec>> = OnceLock::new();
    LIST.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/WORKINGS.json")).expect("WORKINGS.json is read by a test"))
}

fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= 30 && k.starts_with(|c: char| c.is_ascii_lowercase()) && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

const GIVEN: [&str; 5] = ["fy_start", "fy_end", "fy_days", "ind_as", "company"];

impl Spec {
    /// What is wrong with a page, in words for the person who writes one.
    pub fn check(&self) -> Vec<String> {
        let mut bad = Vec::new();
        if self.name.trim().is_empty() {
            bad.push("Give it a name".into());
        }
        if self.figures.is_empty() && self.lines.is_empty() {
            bad.push("Add at least one figure or one line of an entry".into());
        }
        let mut fields: Vec<(&str, &Field)> = self.asks.iter().map(|f| ("", f)).chain(self.figures.iter().map(|f| ("", f))).collect();
        for t in &self.tables {
            if !key_ok(&t.key) {
                bad.push(format!("Table \"{}\" needs a short name of small letters", t.title));
            }
            fields.extend(t.cols.iter().map(|c| (t.key.as_str(), c)));
        }
        let mut seen = Vec::new();
        for (t, f) in &fields {
            if !key_ok(&f.key) || GIVEN.contains(&f.key.as_str()) {
                bad.push(format!("\"{}\" needs a short name of small letters, digits or _", f.label));
            }
            if seen.contains(&(*t, f.key.as_str())) {
                bad.push(format!("The short name \"{}\" is used twice", f.key));
            }
            seen.push((*t, f.key.as_str()));
        }
        let mut test = |what: &str, formula: &str, table: Option<&Grid>, upto: usize| match parse(formula) {
            Err(e) => bad.push(format!("{what}: {e}")),
            Ok(e) => {
                let mut used = BTreeMap::new();
                calc::names(&e, &mut used);
                for (n, whole) in used {
                    let fine = if whole {
                        n.split_once('.').is_some_and(|(t, c)| self.tables.iter().any(|x| x.key == t && x.cols.iter().any(|y| y.key == c)))
                    } else if let Some((other, _)) = n.split_once('.') {
                        !self.tables.iter().any(|t| t.key == other)
                    } else {
                        GIVEN.contains(&n.as_str())
                            || self.asks.iter().any(|f| f.key == n)
                            || self.figures.iter().take(upto).any(|f| f.key == n)
                            || table.is_some_and(|t| t.cols.iter().any(|f| f.key == n))
                    };
                    if !fine {
                        bad.push(format!("{what}: \"{n}\" is not a box, a column or a figure above it"));
                    }
                }
            }
        };
        let all = self.figures.len();
        for f in self.asks.iter().filter(|f| !f.formula.is_empty()) {
            test(&f.label, &f.formula, None, 0);
        }
        for t in &self.tables {
            for f in t.cols.iter().filter(|f| !f.formula.is_empty()) {
                test(&f.label, &f.formula, Some(t), 0);
            }
        }
        for (i, f) in self.figures.iter().enumerate() {
            test(&f.label, &f.formula, None, i);
        }
        let table = |k: &str| self.tables.iter().find(|t| t.key == k);
        for l in &self.lines {
            let t = table(&l.each);
            for f in [&l.amount, &l.when].into_iter().filter(|f| !f.is_empty()) {
                test(&l.label, f, t, all);
            }
        }
        for x in &self.tests {
            test(&x.label, &x.formula, table(&x.each), all);
        }
        for l in &self.lines {
            if !l.each.is_empty() && table(&l.each).is_none() {
                bad.push(format!("{}: there is no table \"{}\"", l.label, l.each));
            }
            let holds = self.asks.iter().chain(table(&l.each).into_iter().flat_map(|t| &t.cols)).any(|f| f.key == l.ledger && f.kind == Kind::Ledger);
            if !holds {
                bad.push(format!("{}: choose the box that holds the ledger", l.label));
            }
            if !["to", "add", "rest"].contains(&l.basis.as_str()) || (l.basis != "rest") == l.amount.is_empty() {
                bad.push(format!("{}: say whether the ledger is brought to an amount, gets an amount added, or takes the other side", l.label));
            }
        }
        if self.lines.len() == 1 && self.lines[0].each.is_empty() {
            bad.push("An entry needs a second line".into());
        }
        bad
    }

    pub fn offered(&self, f: Format) -> bool {
        self.formats.is_empty() || self.formats.contains(&f)
    }
}

fn used(f: &Field, format: Format) -> bool {
    f.formats.is_empty() || f.formats.contains(&format)
}

/// `name|head` of a new ledger, or only the name.
pub fn ledger_name(t: &str) -> (&str, Option<&str>) {
    match t.split_once('|') {
        Some((n, c)) => (n.trim(), Some(c.trim())),
        None => (t.trim(), None),
    }
}

/// Reads one typed cell.
fn read(kind: Kind, text: &str) -> Result<Val, String> {
    let t = text.trim();
    Ok(match kind {
        Kind::Money if t.is_empty() => Val::Num(0),
        Kind::Money => from_paise(parse_amount(t)?),
        Kind::Percent if t.is_empty() => Val::Num(0),
        Kind::Percent => Val::Num(calc::number(t.trim_end_matches('%'))? / 100),
        Kind::Number if t.is_empty() => Val::Num(0),
        Kind::Number => Val::Num(calc::number(t)?),
        Kind::Date if t.is_empty() => Val::Num(0),
        Kind::Date => Val::Num(i128::from(calc::day(t)?) * ONE),
        Kind::Text | Kind::Ledger | Kind::Ledgers | Kind::Choice => Val::Text(t.to_string()),
    })
}

/// A value the way a person reads it.
pub fn display(kind: Kind, v: &Val) -> String {
    let plain = |n: i128, most: usize| {
        let sign = if n < 0 { "-" } else { "" };
        let frac = format!("{:09}", n.abs() % ONE);
        let frac = frac[..most].trim_end_matches('0');
        format!("{sign}{}{}{frac}", n.abs() / ONE, if frac.is_empty() { "" } else { "." })
    };
    match (kind, v) {
        (_, Val::Text(t)) => t.clone(),
        (Kind::Money, _) => show(v.paise()),
        (Kind::Percent, Val::Num(n)) => format!("{}%", plain((n * 100 + ONE / 20_000 * n.signum()) / (ONE / 10_000) * (ONE / 10_000), 4)),
        (Kind::Date, Val::Num(0)) => String::new(),
        (Kind::Date, Val::Num(n)) => calc::show_day((n / ONE) as i64),
        (_, Val::Num(n)) => plain(*n, 4),
    }
}

struct Scope<'a> {
    env: &'a Env<'a>,
    asks: &'a BTreeMap<String, Shown>,
    figures: &'a BTreeMap<String, Shown>,
    tables: &'a [GridOut],
    row: Option<&'a BTreeMap<String, Shown>>,
}

impl Names for Scope<'_> {
    fn get(&self, n: &str) -> Option<Val> {
        if let Some(s) = self.row.and_then(|r| r.get(n)).or_else(|| self.asks.get(n)).or_else(|| self.figures.get(n)) {
            return Some(s.val.clone());
        }
        let y = i64::from(self.env.year_end);
        let yes = |b: bool| if b { ONE } else { 0 };
        let whole = |v: i64| i128::from(v) * ONE;
        Some(Val::Num(match n {
            "fy_start" => whole(calc::serial(y - 1, 4, 1)),
            "fy_end" => whole(calc::serial(y, 3, 31)),
            "fy_days" => whole(calc::serial(y, 3, 31) - calc::serial(y - 1, 4, 1) + 1),
            "ind_as" => yes(self.env.format == Format::Div2),
            "company" => yes(self.env.format.is_company()),
            // Another working that is not there counts as nil.
            _ if n.contains('.') => self.env.others.get(n).copied().unwrap_or(0),
            _ => return None,
        }))
    }
    fn column(&self, n: &str) -> Option<Vec<Val>> {
        let (t, c) = n.split_once('.')?;
        Some(self.tables.iter().find(|x| x.key == t)?.rows.iter().filter_map(|r| r.get(c)).map(|s| s.val.clone()).collect())
    }
    fn balance(&self, ledger: &str, opening: bool) -> i128 {
        let one = |t: &str| {
            let name = ledger_name(t).0;
            if opening {
                return self.env.opening.get(name).copied().unwrap_or(0);
            }
            self.env.books.map_or(0, |b| balance(b, name))
        };
        i128::from(ledger.split(';').filter(|t| !t.trim().is_empty()).map(one).sum::<Paise>()) * (ONE / 100)
    }
}

/// What a ledger stands at with every posted entry.
pub fn balance(b: &Books, name: &str) -> Paise {
    let own: Paise = b.ledgers.iter().filter(|l| l.name == name).map(|l| l.cy).sum();
    own + b.entries.iter().flat_map(|e| &e.lines).filter(|l| l.name == name).map(|l| l.cy).sum::<Paise>()
}

fn cell(f: &Field, given: Option<&String>, scope: &Scope, problems: &mut Vec<String>, place: &str) -> Shown {
    let typed = given.map(|t| t.trim()).filter(|t| !t.is_empty());
    let mut problem = None;
    let val = if !f.formula.is_empty() || typed.is_some_and(|t| t.starts_with('=')) {
        let text = if f.formula.is_empty() { &typed.unwrap_or("")[1..] } else { &f.formula };
        parse(text).and_then(|e| eval(&e, scope))
    } else {
        read(f.kind, typed.unwrap_or(&f.start))
    };
    let val = val.unwrap_or_else(|e| {
        problem = Some(e);
        Val::Num(0)
    });
    // Money is whole paise, in every cell, so that a column always adds up.
    let val = match (f.kind, val) {
        (Kind::Money, Val::Num(n)) => Val::Num(to_paise(n)),
        (_, v) => v,
    };
    if f.kind == Kind::Choice && !f.options.is_empty() && !val.text().is_empty() && !f.options.iter().any(|o| o == val.text()) {
        problem = Some(format!("Choose one of: {}", f.options.join(", ")));
    }
    if let Some(p) = &problem {
        problems.push(format!("{place}{}: {p}", f.label));
    } else if f.formula.is_empty() && !f.optional && typed.is_none() && f.start.is_empty() {
        problems.push(format!("{place}{} is needed", f.label));
    }
    Shown { text: display(f.kind, &val), val, problem }
}

/// Works a page out. The same facts and books always give the same result.
pub fn work(spec: &Spec, data: &Data, env: &Env) -> Worked {
    let mut w = Worked::default();
    let empty = BTreeMap::new();
    for f in spec.asks.iter().filter(|f| used(f, env.format)) {
        let scope = Scope { env, asks: &w.asks, figures: &empty, tables: &[], row: None };
        let s = cell(f, data.asks.get(&f.key), &scope, &mut w.problems, "");
        w.asks.insert(f.key.clone(), s);
    }
    for t in &spec.tables {
        let mut out = GridOut { key: t.key.clone(), rows: Vec::new(), totals: BTreeMap::new() };
        for (i, row) in data.rows.get(&t.key).into_iter().flatten().enumerate() {
            if row.values().all(|v| v.trim().is_empty()) {
                continue;
            }
            let mut done: BTreeMap<String, Shown> = BTreeMap::new();
            // Formulas may use a column that stands further right, so the typed cells come first.
            for typed in [true, false] {
                for f in t.cols.iter().filter(|f| f.formula.is_empty() == typed && used(f, env.format)) {
                    let scope = Scope { env, asks: &w.asks, figures: &empty, tables: &w.tables, row: Some(&done) };
                    let s = cell(f, row.get(&f.key), &scope, &mut w.problems, &format!("{}, row {}: ", t.title, i + 1));
                    done.insert(f.key.clone(), s);
                }
            }
            out.rows.push(done);
        }
        for f in t.cols.iter().filter(|f| f.kind == Kind::Money && used(f, env.format)) {
            let sum: Paise = out.rows.iter().filter_map(|r| r.get(&f.key)).map(|s| s.val.paise()).sum();
            out.totals.insert(f.key.clone(), show(sum));
        }
        w.tables.push(out);
    }
    for f in &spec.figures {
        let scope = Scope { env, asks: &w.asks, figures: &w.figures, tables: &w.tables, row: None };
        let s = cell(f, None, &scope, &mut w.problems, "");
        w.figures.insert(f.key.clone(), s);
    }
    let rows = |each: &str| -> Vec<Option<&BTreeMap<String, Shown>>> {
        if each.is_empty() {
            vec![None]
        } else {
            w.tables.iter().filter(|t| t.key == each).flat_map(|t| &t.rows).map(Some).collect()
        }
    };
    let (mut aims, mut problems, mut differences) = (Vec::new(), Vec::new(), Vec::new());
    for l in &spec.lines {
        for (i, row) in rows(&l.each).into_iter().enumerate() {
            let scope = Scope { env, asks: &w.asks, figures: &w.figures, tables: &w.tables, row };
            let run = |t: &str| parse(t).and_then(|e| eval(&e, &scope));
            if !l.when.is_empty() && run(&l.when).is_ok_and(|v| v.num() == 0) {
                continue;
            }
            let amount = if l.amount.is_empty() { Ok(0) } else { run(&l.amount).map(|v| v.paise()) };
            let text = scope.get(&l.ledger).map(|v| v.text().to_string()).unwrap_or_default();
            let (name, code) = ledger_name(&text);
            match amount {
                Err(e) => problems.push(format!("{}: {e}", l.label)),
                Ok(0) if name.is_empty() && l.basis != "rest" => {}
                Ok(_) if name.is_empty() => problems.push(format!("{}: choose the ledger", l.label)),
                Ok(amount) => aims.push(Aim {
                    label: l.label.clone(),
                    name: name.into(),
                    new_code: code.map(Into::into),
                    basis: l.basis.clone(),
                    amount,
                    group: if l.group == "row" { format!("row {i}") } else { l.group.clone() },
                }),
            }
        }
    }
    for t in &spec.tests {
        for row in rows(&t.each) {
            let scope = Scope { env, asks: &w.asks, figures: &w.figures, tables: &w.tables, row };
            match parse(&t.formula).and_then(|e| eval(&e, &scope)) {
                Ok(v) if v.paise() != 0 => {
                    let of = row.and_then(|r| r.get("name")).map(|s| format!(", {}", s.text)).unwrap_or_default();
                    differences.push((format!("{}{of}", t.label), v.paise()));
                }
                Ok(_) => {}
                Err(e) => problems.push(format!("{}: {e}", t.label)),
            }
        }
    }
    w.aims = aims;
    w.differences = differences;
    w.problems.extend(problems);
    w.problems.dedup();
    w
}

/// One ledger of a working: where it stands, where it should stand, and the step between.
#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub label: String,
    pub name: String,
    pub code: String,
    pub now: Paise,
    pub step: Paise,
    pub after: Paise,
}

/// The entry that brings the books to the working. Nothing to do gives steps of nil. `posted` holds the lines this
/// working has already brought into the books.
pub fn entry(w: &Worked, books: &Books, data: &Data, posted: &[EntryLine]) -> Result<Vec<Step>, Vec<String>> {
    let mut bad = Vec::new();
    let master = Master::of(books.format);
    let mut out: Vec<Step> = Vec::new();
    let mut groups: BTreeMap<&str, Paise> = BTreeMap::new();
    let mut lines: Vec<(&Aim, Paise)> = Vec::new();
    // Several lines on one ledger are one aim.
    let mut to: BTreeMap<&str, (Paise, &Aim)> = BTreeMap::new();
    for a in w.aims.iter().filter(|a| a.basis == "to") {
        to.entry(&a.name).or_insert((0, a)).0 += a.amount;
    }
    for (name, (want, a)) in &to {
        let step = want - balance(books, name);
        *groups.entry(&a.group).or_default() += step;
        lines.push((a, step));
    }
    let mut added: BTreeMap<&str, (Paise, &Aim)> = BTreeMap::new();
    for a in w.aims.iter().filter(|a| a.basis == "add") {
        added.entry(&a.name).or_insert((0, a)).0 += a.amount;
    }
    for (name, (want, a)) in &added {
        if to.contains_key(name) {
            bad.push(format!("\"{name}\" cannot be brought to an amount and have another added in one working"));
        }
        let step = if data.in_books { 0 } else { want - posted.iter().filter(|p| p.name == **name).map(|p| p.cy).sum::<Paise>() };
        *groups.entry(&a.group).or_default() += step;
        lines.push((a, step));
    }
    // Lines of one ledger in several groups went to the first; the groups that share it are then one.
    let shared = to.len() + added.len() < w.aims.iter().filter(|a| a.basis != "rest").count();
    let rests: Vec<&Aim> = w.aims.iter().filter(|a| a.basis == "rest").collect();
    if shared && !rests.is_empty() {
        let first = rests[0].name.as_str();
        if rests.iter().any(|r| r.name != first) {
            bad.push("Rows that share a ledger must also share the ledger on the other side. Give each its own".into());
        }
        let sum: Paise = groups.values().sum();
        lines.push((rests[0], -sum));
        groups.clear();
    } else {
        for r in rests {
            let sum = groups.insert(&r.group, 0).unwrap_or(0);
            lines.push((r, -sum));
        }
    }
    let left: Paise = groups.values().sum();
    if left != 0 {
        bad.push(format!("The two sides differ by ₹ {}. Compare the opening balances and the additions of the working with the books", show(left)));
    }
    for (a, step) in lines {
        if let Some(s) = out.iter_mut().find(|s| s.name == a.name) {
            s.step += step;
            s.after += step;
            continue;
        }
        let code = books.ledgers.iter().find(|l| l.name == a.name).map(|l| l.code.clone());
        let code = code.or_else(|| books.entries.iter().flat_map(|e| &e.lines).find(|l| l.name == a.name).map(|l| l.code.clone()));
        let code = code.or_else(|| a.new_code.clone().filter(|c| master.get(c).is_some_and(|m| m.mappable())));
        let Some(code) = code else {
            bad.push(format!("\"{}\" is not in the trial balance. Choose its head", a.name));
            continue;
        };
        let now = balance(books, &a.name);
        out.push(Step { label: a.label.clone(), name: a.name.clone(), code, now, step, after: now + step });
    }
    if bad.is_empty() {
        Ok(out)
    } else {
        Err(bad)
    }
}

/// The figures a working offers to the others, as `id.figure`.
pub fn offer(spec: &Spec, w: &Worked, others: &mut BTreeMap<String, i128>) {
    for f in &spec.figures {
        if let Some(s) = w.figures.get(&f.key) {
            *others.entry(format!("{}.{}", spec.id, f.key)).or_default() += s.val.num();
        }
    }
}

/// The page for next year: closing figures become opening figures, what stays the same is kept, the rest is empty.
pub fn carry(spec: &Spec, data: &Data, w: &Worked) -> Data {
    let plain = |s: &Shown, kind: Kind| match kind {
        Kind::Money => {
            let p = s.val.paise();
            format!("{}{}.{:02}", if p < 0 { "-" } else { "" }, p.abs() / 100, p.abs() % 100)
        }
        _ => s.text.clone(),
    };
    let kept = |f: &Field, typed: Option<&String>, from: &dyn Fn(&str) -> Option<Shown>| {
        if !f.next.is_empty() {
            return from(&f.next).map(|s| plain(&s, f.kind));
        }
        (f.keep || matches!(f.kind, Kind::Ledger | Kind::Ledgers))
            .then(|| typed.map(|t| ledger_name(t).0.to_string()).filter(|_| f.kind == Kind::Ledger).or(typed.cloned()))
            .flatten()
    };
    let mut out = Data::default();
    for f in spec.asks.iter().filter(|f| f.formula.is_empty()) {
        if let Some(v) = kept(f, data.asks.get(&f.key), &|k| w.asks.get(k).or(w.figures.get(k)).cloned()) {
            out.asks.insert(f.key.clone(), v);
        }
    }
    for (t, done) in spec.tables.iter().zip(&w.tables) {
        let typed = data.rows.get(&t.key).into_iter().flatten().filter(|r| r.values().any(|v| !v.trim().is_empty()));
        let rows = typed
            .zip(&done.rows)
            .map(|(row, d)| t.cols.iter().filter(|f| f.formula.is_empty()).filter_map(|f| Some((f.key.clone(), kept(f, row.get(&f.key), &|k| d.get(k).cloned())?))).collect());
        out.rows.insert(t.key.clone(), rows.collect());
    }
    out
}

/// The value of a formula with the names of one place, for the Excel sheet of a working.
pub fn value_at(e: &Expr, w: &Worked, env: &Env, row: Option<&BTreeMap<String, Shown>>) -> Val {
    eval(e, &Scope { env, asks: &w.asks, figures: &w.figures, tables: &w.tables, row }).unwrap_or(Val::Num(0))
}
