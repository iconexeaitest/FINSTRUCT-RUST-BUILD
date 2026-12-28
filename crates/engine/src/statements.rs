//! Statements as lines, where each line is a list of terms. The engine adds the terms up, and the
//! workbook turns the same terms into formulas, so a figure and its formula cannot drift apart.
use crate::books::Books;
use crate::cashflow;
use crate::disclosures;
use crate::master::{Category, Format, Master, MasterLine, ASSOCIATES};
use crate::money::{div_round, Paise};
use crate::notes::{self, Table};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// One amount added into a line. `prev` reads the year before the column being built.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Term {
    Code {
        code: String,
        prev: bool,
        k: i64,
    },
    Ledger {
        id: i64,
        k: i64,
    },
    Line {
        key: String,
        prev: bool,
        k: i64,
    },
    /// A ledger with the entries posted to it, moved to another line of the cash flow by a person.
    Item {
        id: i64,
        prev: bool,
        k: i64,
    },
    /// An amount or a number a person entered, kept under a key for each year. When it is missing, a `need` leaves
    /// the line unknown; otherwise it counts as nil and the missing answer keeps the year open.
    Fact {
        cy: String,
        py: String,
        k: i64,
        need: bool,
    },
    /// A figure from a list a person wrote, such as shareholders.
    Fixed {
        amount: i64,
    },
    /// The average of two other lines of the same year.
    Mean {
        a: String,
        b: String,
        k: i64,
    },
    /// One part in `by` of another line, such as one percent.
    Part {
        of: String,
        by: i64,
        k: i64,
    },
    /// Cash flow reclassifications into and out of this line. This year only.
    Reclass,
}

impl Term {
    /// The same term with its sign turned.
    pub(crate) fn negated(self) -> Term {
        match self {
            Term::Code { code, prev, k } => Term::Code { code, prev, k: -k },
            Term::Ledger { id, k } => Term::Ledger { id, k: -k },
            Term::Line { key, prev, k } => Term::Line { key, prev, k: -k },
            Term::Item { id, prev, k } => Term::Item { id, prev, k: -k },
            Term::Fact { cy, py, k, need } => Term::Fact { cy, py, k: -k, need },
            Term::Fixed { amount } => Term::Fixed { amount: -amount },
            Term::Mean { a, b, k } => Term::Mean { a, b, k: -k },
            Term::Part { of, by, k } => Term::Part { of, by, k: -k },
            Term::Reclass => Term::Reclass,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    Section,
    Group,
    Line,
    Subtotal,
    Total,
}

#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub key: String,
    pub label: String,
    pub kind: RowKind,
    pub note: Option<u32>,
    pub terms: Vec<Term>,
    /// Last year cannot be worked out from two balance sheets; it is a fact under this key.
    pub py_fact: bool,
    pub cy: Option<Paise>,
    pub py: Option<Paise>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Sheet {
    pub id: String,
    pub title: String,
    pub note: Option<u32>,
    pub lines: Vec<Line>,
    /// The note's tables, in the layout listed companies publish.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<Table>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Moved {
    /// The ledger in the trial balance. `None` for a ledger that only a posted entry carries.
    pub id: Option<i64>,
    /// Places of its posted entry lines among all entry lines.
    pub entries: Vec<usize>,
    pub ledger: String,
    pub from: String,
    pub to: Category,
    pub amount: Paise,
    pub why: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Eps {
    pub basic: [Option<Paise>; 2],
    pub diluted: [Option<Paise>; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct Pack {
    pub bs: Sheet,
    pub pl: Sheet,
    pub oci: Sheet,
    pub soce: Sheet,
    pub cfs: Sheet,
    pub pl118: Sheet,
    /// Each profit and loss heading of Division II, split by where Ind AS 118 puts it, for both years.
    pub recon: Sheet,
    pub notes: Vec<Sheet>,
    pub moved: Vec<Moved>,
    pub eps: Eps,
    #[serde(skip)]
    pub values: HashMap<String, [Option<Paise>; 2]>,
}

impl Pack {
    pub fn cy(&self, key: &str) -> Paise {
        self.values.get(key).and_then(|v| v[0]).unwrap_or(0)
    }
    pub fn py(&self, key: &str) -> Option<Paise> {
        self.values.get(key).and_then(|v| v[1])
    }
    pub fn sheets(&self) -> impl Iterator<Item = &Sheet> {
        [&self.bs, &self.pl, &self.oci, &self.soce, &self.cfs, &self.pl118, &self.recon].into_iter().chain(&self.notes)
    }
}

pub(crate) fn code(code: &str, k: i64) -> Term {
    Term::Code { code: code.into(), prev: false, k }
}
pub(crate) fn code_prev(code: &str, k: i64) -> Term {
    Term::Code { code: code.into(), prev: true, k }
}
pub(crate) fn line(key: impl Into<String>, k: i64) -> Term {
    Term::Line { key: key.into(), prev: false, k }
}
pub(crate) fn line_prev(key: impl Into<String>, k: i64) -> Term {
    Term::Line { key: key.into(), prev: true, k }
}

impl Sheet {
    pub(crate) fn new(id: &str, title: &str) -> Self {
        Sheet { id: id.into(), title: title.into(), note: None, lines: Vec::new(), tables: Vec::new() }
    }
    pub(crate) fn head(&mut self, kind: RowKind, label: &str) {
        let key = format!("{}.h{}", self.id, self.lines.len());
        self.lines.push(Line { key, label: label.into(), kind, note: None, terms: vec![], py_fact: false, cy: None, py: None });
    }
    pub(crate) fn add(&mut self, kind: RowKind, key: &str, label: &str, note: Option<u32>, terms: Vec<Term>) {
        self.lines.push(Line { key: key.into(), label: label.into(), kind, note, terms, py_fact: false, cy: None, py: None });
    }
    pub fn get(&self, key: &str) -> Option<&Line> {
        self.lines.iter().find(|l| l.key == key)
    }
}

pub(crate) fn slug(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-")
}

/// The profit and loss group that hands a part of the result to non-controlling interests.
const SHARED: &str = "Appropriation";
const NCI: &str = "IA_GE001";
const NCI_PROFIT: &str = "IA_GP002";

/// The head that carries the non-controlling interests' part of what goes to a reserve through other comprehensive income.
pub fn nci_of(reserve: &str) -> &'static str {
    match reserve {
        "IA_EL008" => "IA_GP008",
        "IA_EL009" => "IA_GP009",
        "IA_EL010" => "IA_GP010",
        "IA_EL011" => "IA_GP011",
        "IA_EL012" => "IA_GP012",
        "IA_EL054" => "IA_GP054",
        _ => "IA_GP003",
    }
}
/// What non-controlling interests take of other comprehensive income: of one reserve, or of all.
fn shared(live: &dyn Fn(&str) -> bool, reserve: Option<&str>, k: i64) -> Vec<Term> {
    let heads = Master::div2().statement("PL").filter(|l| l.group == SHARED && l.code != NCI_PROFIT && live(&l.code));
    let takes = |r: &str, c: &str| ["IA_EL006", "IA_EL008", "IA_EL009", "IA_EL010", "IA_EL011", "IA_EL012", "IA_EL054"].contains(&r) && nci_of(r) == c;
    heads.filter(|l| reserve.is_none_or(|r| takes(r, &l.code))).map(|l| code(&l.code, k)).collect()
}
/// The heads of other comprehensive income that belongs to non-controlling interests.
pub(crate) fn others_in_oci() -> Vec<&'static str> {
    Master::div2().statement("PL").filter(|l| l.group == SHARED && l.code != NCI_PROFIT).map(|l| l.code.as_str()).collect()
}
/// Schedule III: the result, split between the owners of the parent and non-controlling interests.
fn owners(s: &mut Sheet, live: &dyn Fn(&str) -> bool) {
    if !Master::div2().statement("PL").any(|l| l.group == SHARED && live(&l.code)) {
        return;
    }
    let nci = "Non-controlling interests";
    for (title, all, own, theirs, terms) in [
        ("Profit / (loss) for the year attributable to", "pl.pat", "pl.carried", "pl.nci", vec![code(NCI_PROFIT, 1)]),
        ("Other comprehensive income attributable to", "oci.total", "oci.owners", "oci.nci", shared(live, None, 1)),
        ("Total comprehensive income attributable to", "oci.tci", "tci.owners", "tci.nci", vec![line("pl.nci", 1), line("oci.nci", 1)]),
    ] {
        s.head(RowKind::Group, title);
        s.add(RowKind::Line, own, "Owners of the parent", None, vec![line(all, 1), line(theirs, -1)]);
        s.add(RowKind::Line, theirs, nci, None, terms);
    }
}

struct Heading<'a> {
    key: String,
    first: &'a MasterLine,
    codes: Vec<&'a MasterLine>,
}

/// The reserve each item of other comprehensive income is carried to.
pub(crate) fn reserve_for(oci: &str) -> &'static str {
    match oci {
        "IA_OC002" => "IA_EL008",
        "IA_OC003" => "IA_EL011",
        "IA_OC006" => "IA_EL009",
        "IA_OC007" => "IA_EL010",
        "IA_OC008" => "IA_EL012",
        "IA_OC010" | "IA_OC011" => "IA_EL054",
        _ => "IA_EL006",
    }
}

/// Where the tax on other comprehensive income goes: with its item when there is only one, otherwise to retained earnings.
pub(crate) fn reserve_for_tax(tax: &str, live: &dyn Fn(&str) -> bool) -> &'static str {
    let items: &[&str] = if tax == "IA_OC005" { &["IA_OC001", "IA_OC002", "IA_OC003", "IA_OC004", "IA_OC010"] } else { &["IA_OC006", "IA_OC007", "IA_OC008", "IA_OC011"] };
    let used: Vec<&&str> = items.iter().filter(|c| live(c)).collect();
    if used.len() == 1 {
        reserve_for(used[0])
    } else {
        "IA_EL006"
    }
}

/// Items of other comprehensive income whose tax a person must give, because one tax line covers several of them:
/// the tax line, the item and its reserve. Items kept in retained earnings take what is left.
pub(crate) fn taxed_apart(live: &dyn Fn(&str) -> bool) -> Vec<(&'static str, &'static str, &'static str)> {
    [("IA_OC005", &["IA_OC001", "IA_OC002", "IA_OC003", "IA_OC004", "IA_OC010"][..]), ("IA_OC009", &["IA_OC006", "IA_OC007", "IA_OC008", "IA_OC011"][..])]
        .into_iter()
        .filter(|(tax, items)| live(tax) && items.iter().filter(|c| live(c)).count() > 1)
        .flat_map(|(tax, items)| items.iter().filter(|c| live(c) && reserve_for(c) != "IA_EL006").map(move |c| (tax, *c, reserve_for(c))))
        .collect()
}

/// What moves between retained earnings, which holds the whole tax line, and the reserve of each item.
fn tax_split(reserve: &str, live: &dyn Fn(&str) -> bool) -> Vec<Term> {
    let fact = |item: &str, k| Term::Fact { cy: format!("ocitax.{item}.cy"), py: format!("ocitax.{item}.py"), k, need: false };
    taxed_apart(live).into_iter().filter(|t| t.2 == reserve || reserve == "IA_EL006").map(|t| fact(t.1, if reserve == "IA_EL006" { 1 } else { -1 })).collect()
}

/// The title of the note a heading belongs to.
fn note_title(l: &MasterLine) -> String {
    let t = sentence(&l.heading);
    match t.as_str() {
        "Other non-current assets" | "Other current assets" => "Other assets".into(),
        "Other non-current liabilities" | "Other current liabilities" => "Other liabilities".into(),
        _ => t,
    }
}

/// A ledger on a line of its own. From version 4.1 the entries posted to it stand on the same line.
pub(crate) fn by_name(b: &Books, l: &crate::books::Ledger, k: i64) -> Term {
    if b.new_layout() {
        Term::Item { id: l.id, prev: false, k }
    } else {
        Term::Ledger { id: l.id, k }
    }
}
fn amounts(b: &Books, l: &crate::books::Ledger) -> [Paise; 2] {
    if b.new_layout() {
        b.with_entries(l.id)
    } else {
        [l.cy, l.py]
    }
}
pub(crate) fn shown_by_name(b: &Books, named: &[&crate::books::Ledger]) -> [Paise; 2] {
    named.iter().map(|x| amounts(b, x)).fold([0, 0], |a, x| [a[0] + x[0], a[1] + x[1]])
}
pub(crate) fn size_of(b: &Books, l: &crate::books::Ledger) -> Paise {
    let [cy, py] = amounts(b, l);
    cy.abs().max(py.abs())
}

/// Schedule III: an item above 1% of revenue or ₹10,00,000, whichever is higher, is shown by itself.
pub(crate) fn separate_limit(revenue: Paise) -> Paise {
    (revenue.abs() / 100).max(10_00_000 * 100)
}

pub fn build(books: &Books) -> Pack {
    let mut pack = build_own(books);
    if books.group.is_some() {
        for s in [&mut pack.bs, &mut pack.pl, &mut pack.soce, &mut pack.cfs].into_iter().filter(|s| !s.title.is_empty()) {
            s.title = format!("Consolidated {}", s.title);
        }
    }
    pack
}

fn build_own(books: &Books) -> Pack {
    if books.format != Format::Div2 {
        return crate::plain::build(books);
    }
    let master = Master::div2();
    let by_code = books.by_code();
    let live = |c: &str| by_code.get(c).is_some_and(|v| *v != [0, 0]);
    // In a group the entries take investments and equity out. A head they leave at nil has no note.
    let ledger_live = |c: &str| books.group.is_none() && books.ledgers.iter().any(|l| l.code == c && (l.cy != 0 || l.py != 0));
    let mut notes: Vec<Sheet> = Vec::new();
    let mut note_no = 2u32;

    // Headings in statement order, each with the lines used this year or last.
    let collect = |stmt: &'static str| -> Vec<Heading> {
        let mut heads: Vec<Heading> = Vec::new();
        let mut at: HashMap<(String, String), usize> = HashMap::new();
        for l in master.statement(stmt).filter(|l| l.group != SHARED) {
            let id = (l.group.clone(), l.heading.clone());
            let i = *at.entry(id).or_insert_with(|| {
                heads.push(Heading { key: format!("{}.{}", stmt.to_lowercase(), slug(&format!("{} {}", l.group, l.heading))), first: l, codes: vec![] });
                heads.len() - 1
            });
            if live(&l.code) || ledger_live(&l.code) {
                heads[i].codes.push(l);
            }
        }
        heads
    };
    let bs_heads = collect("BS");
    let pl_heads = collect("PL");
    let revenue: Paise =
        pl_heads.iter().filter(|h| h.first.heading == "Revenue from operations").flat_map(|h| &h.codes).map(|l| -by_code.get(l.code.as_str()).map_or(0, |v| v[0])).sum();
    let limit = separate_limit(revenue);

    // ---- notes
    let mut head_note: HashMap<String, u32> = HashMap::new();
    let pl_total = |key: &str| line(key, 1);
    let mut head_total: HashMap<String, String> = HashMap::new();
    let all_heads: Vec<&Heading> = bs_heads.iter().chain(&pl_heads).filter(|h| !h.codes.is_empty() || h.first.heading == "Other equity").collect();
    for h in &all_heads {
        let equity_result = h.first.heading == "Other equity";
        // One note holds the non-current and the current part of a heading, each in its own block.
        let title = note_title(h.first);
        let blocks = all_heads.iter().filter(|o| note_title(o.first) == title).count() > 1;
        let at = notes.iter().position(|n| n.title == title);
        let mut n = match at {
            Some(i) => notes.remove(i),
            None => {
                note_no += 1;
                let mut n = Sheet::new(&format!("n{note_no}"), &title);
                n.note = Some(note_no);
                n
            }
        };
        let block = if h.first.current == Some(true) { "current" } else { "non-current" };
        if blocks {
            n.lines.retain(|l| l.kind != RowKind::Total);
            n.head(RowKind::Group, if block == "current" { "Current" } else { "Non-current" });
        }
        let mut total = Vec::new();
        let mut codes = h.codes.clone();
        if equity_result {
            // Reserves that only receive this year's result still need their line.
            for m in master.lines.iter().filter(|m| m.heading == "Other equity") {
                let receives = m.code == "IA_EL006"
                    || master.statement("OCI").any(|o| live(&o.code) && (if o.cf_class == "TAX" { reserve_for_tax(&o.code, &live) } else { reserve_for(&o.code) }) == m.code);
                if receives && !codes.iter().any(|c| c.code == m.code) {
                    codes.push(m);
                }
            }
            codes.sort_by_key(|c| c.order);
        }
        let net_change = h.first.heading.starts_with("Changes in inventories") && !live("IA_PL013");
        for l in &codes {
            let k = l.sign();
            if (l.needs_nature() || books.section8() && l.is_grant()) && !equity_result {
                // Shown ledger by ledger, because the client's own names say what they are.
                let named: Vec<_> = books.ledgers.iter().filter(|x| x.code == l.code && (h.first.statement == "BS" || l.is_grant() || size_of(books, x) > limit)).collect();
                for x in &named {
                    let key = format!("{}.L{}", n.id, x.id);
                    n.add(RowKind::Line, &key, &x.name, None, vec![by_name(books, x, k)]);
                    total.push(line(key, 1));
                }
                let whole = by_code.get(l.code.as_str()).copied().unwrap_or_default();
                let shown = shown_by_name(books, &named);
                if whole != shown {
                    let key = format!("{}.{}", n.id, l.code);
                    let mut terms = vec![code(&l.code, k)];
                    terms.extend(named.iter().map(|x| by_name(books, x, -k)));
                    n.add(RowKind::Line, &key, if h.first.statement == "BS" { "Others" } else { crate::plain::small_rest(books) }, None, terms);
                    total.push(line(key, 1));
                }
                continue;
            }
            let key = format!("{}.{}", n.id, l.code);
            let mut terms = vec![code(&l.code, k)];
            if equity_result {
                if l.code == "IA_EL006" {
                    terms.push(pl_total(crate::plain::carried(Format::Div2, &live)));
                }
                for o in master.statement("OCI").filter(|o| live(&o.code)) {
                    let to = if o.cf_class == "TAX" { reserve_for_tax(&o.code, &live) } else { reserve_for(&o.code) };
                    if to == l.code {
                        terms.push(code(&o.code, -1));
                    }
                }
                terms.extend(tax_split(&l.code, &live));
                terms.extend(shared(&live, Some(&l.code), -1));
            }
            // A net change booked under the closing stock is still a net change.
            let only_close = books.new_layout() && l.code == "IA_PL013" && !live("IA_PL012");
            let label = if net_change && l.code == "IA_PL012" || only_close { "Net (increase) / decrease in inventories" } else { &l.sub_heading };
            n.add(RowKind::Line, &key, label, None, terms);
            total.push(line(key, 1));
        }
        let total_key = format!("{}.total", n.id);
        if blocks {
            let key = format!("{}.{block}", n.id);
            n.add(RowKind::Subtotal, &key, &format!("Total {block}"), None, total);
            head_total.insert(h.key.clone(), key);
            let parts = n.lines.iter().filter(|l| l.kind == RowKind::Subtotal).map(|l| line(&l.key, 1)).collect();
            n.add(RowKind::Total, &total_key, "Total", None, parts);
        } else {
            n.add(RowKind::Total, &total_key, "Total", None, total);
            head_total.insert(h.key.clone(), total_key);
        }
        head_note.insert(h.key.clone(), n.note.unwrap_or(0));
        notes.insert(at.unwrap_or(notes.len()), n);
    }

    // ---- balance sheet
    let mut bs = Sheet::new("bs", "Balance Sheet");
    let mut side_totals: Vec<(&str, Vec<Term>)> = vec![("ASSETS", vec![]), ("EQUITY_LIAB", vec![])];
    let parts: [(&str, &str, Option<bool>, &str, &str); 5] = [
        ("ASSETS", "Non-current assets", Some(false), "bs.nca", "Total non-current assets"),
        ("ASSETS", "Current assets", Some(true), "bs.ca", "Total current assets"),
        ("EQUITY_LIAB", "Equity", None, "bs.equity", "Total equity"),
        ("EQUITY_LIAB", "Non-current liabilities", Some(false), "bs.ncl", "Total non-current liabilities"),
        ("EQUITY_LIAB", "Current liabilities", Some(true), "bs.cl", "Total current liabilities"),
    ];
    for (i, (side, title, current, key, total_label)) in parts.iter().enumerate() {
        if i == 0 {
            bs.head(RowKind::Section, "Assets");
        } else if i == 2 {
            bs.head(RowKind::Section, "Equity and liabilities");
        }
        bs.head(RowKind::Group, title);
        let mut terms = Vec::new();
        for h in bs_heads.iter().filter(|h| h.first.side.as_deref() == Some(side) && h.first.current == *current) {
            let Some(no) = head_note.get(&h.key) else { continue };
            let label = if h.first.group.contains("Financial") {
                format!("Financial {}: {}", if *side == "ASSETS" { "assets" } else { "liabilities" }, lower_first(&h.first.heading))
            } else {
                sentence(&h.first.heading)
            };
            if h.first.heading == "Trade payables" {
                // Schedule III asks for dues to micro and small enterprises on the face.
                for l in &h.codes {
                    let small = l.sub_heading.starts_with("Total outstanding dues of micro");
                    let k = format!("{}.{}", h.key, if small { "mse" } else { "others" });
                    let caption = if small { "Financial liabilities: trade payables, micro and small enterprises" } else { "Financial liabilities: trade payables, others" };
                    bs.add(RowKind::Line, &k, caption, Some(*no), vec![line(format!("n{no}.{}", l.code), 1)]);
                    terms.push(line(k, 1));
                }
                continue;
            }
            // What belongs to the owners stands apart from the part of others.
            if i == 2 && books.new_layout() && books.group.is_some() && h.first.heading.starts_with("Non-controlling") {
                bs.add(RowKind::Subtotal, "bs.owners", "Equity attributable to the owners of the parent", None, terms.clone());
            }
            bs.add(RowKind::Line, &h.key, &label, Some(*no), vec![line(&head_total[&h.key], 1)]);
            terms.push(line(&h.key, 1));
        }
        bs.add(RowKind::Subtotal, key, total_label, None, terms);
        side_totals.iter_mut().find(|s| s.0 == *side).expect("side").1.push(line(*key, 1));
        if i == 1 {
            bs.add(RowKind::Total, "bs.assets", "Total assets", None, side_totals[0].1.clone());
        } else if i == 4 {
            bs.add(RowKind::Total, "bs.el", "Total equity and liabilities", None, side_totals[1].1.clone());
        }
    }

    // ---- profit and loss, Schedule III Division II
    let mut pl = Sheet::new("pl", "Statement of Profit and Loss");
    let add_group = |pl: &mut Sheet, wanted: &dyn Fn(&str) -> bool| -> Vec<Term> {
        let mut t = Vec::new();
        for h in pl_heads.iter().filter(|h| wanted(&h.first.group)) {
            if let Some(no) = head_note.get(&h.key) {
                pl.add(RowKind::Line, &h.key, &sentence(&h.first.heading), Some(*no), vec![line(&head_total[&h.key], 1)]);
                t.push(line(&h.key, 1));
            }
        }
        t
    };
    let negate = |t: Vec<Term>| -> Vec<Term> {
        t.into_iter()
            .map(|t| match t {
                Term::Line { key, prev, k } => Term::Line { key, prev, k: -k },
                other => other,
            })
            .collect()
    };
    pl.head(RowKind::Group, "Income");
    let t = add_group(&mut pl, &|g| g == "Income");
    pl.add(RowKind::Subtotal, "pl.income", "Total income", None, t);
    pl.head(RowKind::Group, "Expenses");
    let t = add_group(&mut pl, &|g| g == "Expenses");
    pl.add(RowKind::Subtotal, "pl.expenses", "Total expenses", None, t);
    let mut base = vec![line("pl.income", 1), line("pl.expenses", -1)];
    if pl_heads.iter().any(|h| h.first.group == ASSOCIATES && !h.codes.is_empty()) {
        pl.add(RowKind::Subtotal, "pl.pbs", "Profit / (loss) before share of associates and joint ventures and tax", None, base);
        base = vec![line("pl.pbs", 1)];
        base.extend(add_group(&mut pl, &|g| g == ASSOCIATES));
    }
    let exceptional = pl_heads.iter().any(|h| h.first.group.starts_with("Exceptional") && !h.codes.is_empty());
    pl.add(
        RowKind::Subtotal,
        "pl.pbe",
        if exceptional { "Profit / (loss) before exceptional items and tax" } else { "Profit / (loss) before tax from operations" },
        None,
        base.clone(),
    );
    let mut t = vec![line("pl.pbe", 1)];
    t.extend(negate(add_group(&mut pl, &|g| g.starts_with("Exceptional"))));
    // Losses are positive here, so the caption says which way to read it.
    for l in pl.lines.iter_mut().filter(|l| l.label == "Exceptional items" && l.kind == RowKind::Line) {
        l.label = "Exceptional items, loss / (gain)".into();
    }
    pl.add(RowKind::Subtotal, "pl.pbt", "Profit / (loss) before tax", None, t);
    if !exceptional {
        pl.lines.retain(|l| l.key != "pl.pbe");
        pl.lines.last_mut().expect("pbt").terms = base;
    }
    let mut t = vec![line("pl.pbt", 1)];
    t.extend(negate(add_group(&mut pl, &|g| g == "Tax expense")));
    let disc = add_group(&mut Sheet::new("x", "x"), &|g| g.starts_with("Discontinued"));
    if disc.is_empty() {
        pl.add(RowKind::Total, "pl.pat", "Profit / (loss) for the year", None, t);
    } else {
        pl.add(RowKind::Subtotal, "pl.cont", "Profit / (loss) from continuing operations", None, t);
        let mut t = vec![line("pl.cont", 1)];
        t.extend(add_group(&mut pl, &|g| g.starts_with("Discontinued")));
        pl.add(RowKind::Total, "pl.pat", "Profit / (loss) for the year", None, t);
    }

    // ---- other comprehensive income
    let mut oci = Sheet::new("oci", "Other Comprehensive Income");
    let mut t = Vec::new();
    for (title, codes) in
        [("Items that will not be reclassified to profit or loss", ["A (i)", "A (ii)"]), ("Items that will be reclassified to profit or loss", ["B (i)", "B (ii)"])]
    {
        let used: Vec<_> = master.statement("OCI").filter(|l| codes.iter().any(|c| l.heading.starts_with(&format!("{c} "))) && (live(&l.code) || ledger_live(&l.code))).collect();
        if used.is_empty() {
            continue;
        }
        oci.head(RowKind::Group, title);
        for l in used {
            let key = format!("oci.{}", l.code);
            let label = if l.cf_class == "TAX" { "Income tax on the above" } else { l.sub_heading.as_str() };
            oci.add(RowKind::Line, &key, label, None, vec![code(&l.code, -1)]);
            t.push(line(key, 1));
        }
    }
    oci.add(RowKind::Subtotal, "oci.total", "Other comprehensive income for the year, net of tax", None, t);
    oci.add(RowKind::Total, "oci.tci", "Total comprehensive income for the year", None, vec![line("pl.pat", 1), line("oci.total", 1)]);
    owners(&mut oci, &live);

    let soce = changes_in_equity(&by_code, &notes);
    for n in &mut notes {
        n.tables = notes::tables(books, &live, n, &soce);
    }
    let cfs = cashflow::build(books, &live);
    notes.extend(disclosures::notes(books, &live, note_no, &cfs));
    let (pl118, recon, moved) = ind_as_118(books, master, &pl_heads, &head_note);

    let mut pack = Pack { bs, pl, oci, soce, cfs, pl118, recon, notes, moved, eps: Eps { basic: [None; 2], diluted: [None; 2] }, values: HashMap::new() };
    evaluate(&mut pack, books, &by_code);
    pack.eps = eps(books, &pack);
    pack
}

/// Earnings per share in paise, once the number of shares is known.
pub(crate) fn eps(books: &Books, pack: &Pack) -> Eps {
    let shares = |k: &str| books.facts.get(k).and_then(|v| v.parse::<i64>().ok()).filter(|v| *v > 0);
    let per = |p: Option<Paise>, s: Option<i64>| Some(div_round(p?, s?));
    // Of a group, only what belongs to the owners of the parent.
    let own = if books.format.is_company() && pack.values.contains_key("pl.carried") { "pl.carried" } else { "pl.pat" };
    let pat = [Some(pack.cy(own)), pack.py(own)];
    let basic = [per(pat[0], shares("eps.shares.cy")), per(pat[1], shares("eps.shares.py"))];
    let extra = |k: &str| books.facts.get(k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let diluted = |i: usize, y: &str| {
        let d = per(pat[i], shares(&format!("eps.shares.{y}")).map(|s| s + extra(&format!("eps.dilutive.{y}"))))?;
        // Ind AS 33: potential shares that would reduce a loss per share are not dilutive.
        Some(if basic[i]? < 0 { basic[i]?.min(d) } else { d })
    };
    Eps { basic, diluted: [diluted(0, "cy"), diluted(1, "py")] }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_lowercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The master writes some headings in title case; statements use sentence case throughout.
pub(crate) fn sentence(s: &str) -> String {
    match s {
        "Property, Plant and Equipment" => "Property, plant and equipment".into(),
        other => other.into(),
    }
}

/// The rows of each component and of the total, in the order they are shown.
pub const EQUITY_ROWS: [(&str, &str); 6] = [
    ("open", "Balance at the beginning of the year"),
    ("profit", "Profit / (loss) for the year"),
    ("oci", "Other comprehensive income, net of tax"),
    ("dividend", "Dividends paid"),
    ("other", "Issue of shares, transfers and other movements"),
    ("close", "Balance at the end of the year"),
];

fn changes_in_equity(by_code: &HashMap<&str, [Paise; 2]>, notes: &[Sheet]) -> Sheet {
    let master = Master::div2();
    let live = |c: &str| by_code.get(c).is_some_and(|v| *v != [0, 0]);
    let other = notes.iter().find(|n| n.title == "Other equity").expect("other equity note is always built");
    let mut s = Sheet::new("soce", "Statement of Changes in Equity");
    // Code, caption and the note line that holds its closing balance.
    let mut cols: Vec<(String, String, String)> = Vec::new();
    for note in notes
        .iter()
        .filter(|n| ["Equity share capital", "Instruments entirely equity in nature"].contains(&n.title.as_str()))
        .chain([other])
        .chain(notes.iter().filter(|n| n.title == "Non-controlling interests"))
    {
        for l in note.lines.iter().filter(|l| l.kind == RowKind::Line) {
            let c = l.key.rsplit('.').next().unwrap_or_default();
            if let Some(m) = master.get(c) {
                let caption = if m.heading == "Other equity" { &m.sub_heading } else { &m.heading };
                cols.push((c.to_string(), caption.clone(), l.key.clone()));
            }
        }
    }
    let mut totals: [Vec<Term>; EQUITY_ROWS.len()] = Default::default();
    for (c, label, close) in &cols {
        s.head(RowKind::Group, label);
        let k = |r: &str| format!("soce.{c}.{r}");
        let mut result = vec![];
        let mut oci = vec![];
        if c == "IA_EL006" {
            result.push(line(crate::plain::carried(Format::Div2, &live), 1));
        }
        if c == NCI {
            result.extend(live(NCI_PROFIT).then(|| code(NCI_PROFIT, 1)));
            oci.extend(shared(&live, None, 1));
        } else {
            oci.extend(shared(&live, Some(c), -1));
        }
        for o in master.statement("OCI").filter(|o| live(&o.code)) {
            let to = if o.cf_class == "TAX" { reserve_for_tax(&o.code, &live) } else { reserve_for(&o.code) };
            if to == c {
                oci.push(code(&o.code, -1));
            }
        }
        oci.extend(tax_split(c, &live));
        let paid = if c == "IA_EL006" { vec![Term::Fact { cy: "dividend.cy".into(), py: "dividend.py".into(), k: -1, need: false }] } else { vec![] };
        s.add(RowKind::Line, &k("open"), EQUITY_ROWS[0].1, None, vec![line_prev(close, 1)]);
        s.lines.last_mut().expect("line").py_fact = true;
        s.add(RowKind::Line, &k("profit"), EQUITY_ROWS[1].1, None, result);
        s.add(RowKind::Line, &k("oci"), EQUITY_ROWS[2].1, None, oci);
        s.add(RowKind::Line, &k("dividend"), EQUITY_ROWS[3].1, None, paid);
        s.add(
            RowKind::Line,
            &k("other"),
            if c == NCI { "On acquisition of subsidiaries, and other movements" } else { EQUITY_ROWS[4].1 },
            None,
            vec![line(close, 1), line(k("open"), -1), line(k("profit"), -1), line(k("oci"), -1), line(k("dividend"), -1)],
        );
        s.add(
            RowKind::Subtotal,
            &k("close"),
            EQUITY_ROWS[5].1,
            None,
            vec![line(k("open"), 1), line(k("profit"), 1), line(k("oci"), 1), line(k("dividend"), 1), line(k("other"), 1)],
        );
        for (total, (r, _)) in totals.iter_mut().zip(EQUITY_ROWS) {
            total.push(line(k(r), 1));
        }
    }
    s.head(RowKind::Group, "Total equity");
    for (total, (r, label)) in totals.into_iter().zip(EQUITY_ROWS) {
        s.add(if r == "close" { RowKind::Total } else { RowKind::Line }, &format!("soce.total.{r}"), label, None, total);
    }
    s
}

fn ind_as_118(books: &Books, master: &Master, heads: &[Heading], notes: &HashMap<String, u32>) -> (Sheet, Sheet, Vec<Moved>) {
    let mut s = Sheet::new("p118", "Statement of Profit or Loss, Ind AS 118");
    let mut moved = Vec::new();
    let mut recon = Sheet::new("r118", "Reconciliation of the two profit and loss formats");
    // category -> heading -> terms, expenses negative
    let mut lines: BTreeMap<Category, Vec<(String, String, Option<u32>, Vec<Term>)>> = BTreeMap::new();
    for h in heads {
        // where the heading goes -> terms
        let mut parts: Vec<(String, Vec<Term>)> = Vec::new();
        for l in &h.codes {
            let rule = master.category(&l.code);
            let ledgers: Vec<_> = books.ledgers.iter().filter(|x| x.code == l.code).collect();
            let away: Vec<_> = ledgers.iter().filter(|x| x.category.is_some_and(|c| c != rule.cat)).collect();
            let mut put = |cat: Category, terms: Vec<Term>| {
                let label = match (h.first.heading.as_str(), cat) {
                    ("Revenue from operations", Category::Operating) => "Revenue".to_string(),
                    ("Other income", Category::Operating) => "Other operating income".into(),
                    (_, Category::Investing) => "Income from investments, deposits and other financial assets".into(),
                    ("Finance costs", Category::Financing) => "Interest and other borrowing costs".into(),
                    (_, Category::Financing) => "Other financing income and expenses".into(),
                    ("Exceptional items", _) => "Items shown as exceptional under Schedule III".into(),
                    ("Tax expense", _) => "Income taxes".into(),
                    (other, _) => other.to_string(),
                };
                let to = format!("{}: {label}", if cat == Category::IncomeTaxes { "Income taxes".to_string() } else { format!("{cat:?}") });
                match parts.iter_mut().find(|x| x.0 == to) {
                    Some(x) => x.1.extend(terms.clone()),
                    None => parts.push((to, terms.clone())),
                }
                let list = lines.entry(cat).or_default();
                let note = notes.get(&h.key).copied();
                match list.iter_mut().find(|x| x.1 == label) {
                    Some(x) => {
                        x.3.extend(terms);
                        if x.2 != note {
                            x.2 = None;
                        }
                    }
                    None => list.push((format!("p118.{}", slug(&format!("{cat:?} {label}"))), label, note, terms)),
                }
            };
            let mut main = vec![code(&l.code, -1)];
            main.extend(away.iter().map(|x| Term::Item { id: x.id, prev: false, k: 1 }));
            put(rule.cat, main);
            for x in &away {
                put(x.category.expect("filtered"), vec![Term::Item { id: x.id, prev: false, k: -1 }]);
            }
            let old = &h.first.heading;
            for x in &ledgers {
                let cat = x.category.unwrap_or(rule.cat);
                let changed = matches!((old.as_str(), cat), ("Other income", _) | ("Finance costs", _) | (_, Category::Investing | Category::Financing));
                let cy = books.with_entries(x.id)[0];
                if changed && cy != 0 {
                    let why = if x.category.is_some_and(|c| c != rule.cat) { "Chosen by a person on M1".to_string() } else { rule.why.clone() };
                    moved.push(Moved {
                        id: Some(x.id),
                        entries: books.entry_lines(x).map(|(i, _)| i).collect(),
                        ledger: x.name.clone(),
                        from: old.clone(),
                        to: cat,
                        amount: -cy,
                        why,
                    });
                }
            }
            if matches!(old.as_str(), "Other income" | "Finance costs") || matches!(rule.cat, Category::Investing | Category::Financing) {
                let mut new: BTreeMap<&str, (Vec<usize>, Paise)> = BTreeMap::new();
                for (i, x) in books.entries.iter().flat_map(|e| &e.lines).enumerate().filter(|(_, x)| x.code == l.code && !ledgers.iter().any(|y| y.name == x.name)) {
                    let at = new.entry(&x.name).or_default();
                    at.0.push(i);
                    at.1 -= x.cy;
                }
                for (name, (entries, amount)) in new.into_iter().filter(|(_, (_, a))| *a != 0) {
                    moved.push(Moved { id: None, entries, ledger: name.into(), from: old.clone(), to: rule.cat, amount, why: rule.why.clone() });
                }
            }
        }
        if notes.contains_key(&h.key) {
            recon.head(RowKind::Group, &sentence(&h.first.heading));
            for (to, terms) in parts {
                recon.add(RowKind::Line, &format!("r118.{}.{}", h.key, slug(&to)), &to, None, terms);
            }
            let sign = if h.first.group == "Income" || h.first.group == ASSOCIATES || h.first.group.starts_with("Discontinued") { 1 } else { -1 };
            recon.add(RowKind::Subtotal, &format!("r118.{}", h.key), "As shown under Division II", None, vec![line(&h.key, sign)]);
        }
    }
    recon.head(RowKind::Group, "Profit / (loss) for the year");
    recon.add(RowKind::Line, "r118.new", "Under Ind AS 118", None, vec![line("p118.pat", 1)]);
    recon.add(RowKind::Total, "r118.old", "Under Division II", None, vec![line("pl.pat", 1)]);
    let mut block = |s: &mut Sheet, cat: Category, title: &str, carry: Option<&str>, key: &str, total: &str, kind: RowKind| {
        let mut t: Vec<Term> = carry.map(|c| line(c, 1)).into_iter().collect();
        if let Some(list) = lines.remove(&cat) {
            s.head(RowKind::Group, title);
            for (k, label, note, terms) in list {
                s.add(RowKind::Line, &k, &label, note, terms);
                t.push(line(k, 1));
            }
        }
        s.add(kind, key, total, None, t);
    };
    block(&mut s, Category::Operating, "Operating", None, "p118.op", "Operating profit / (loss)", RowKind::Subtotal);
    block(&mut s, Category::Investing, "Investing", Some("p118.op"), "p118.pbf", "Profit / (loss) before financing and income taxes", RowKind::Subtotal);
    block(&mut s, Category::Financing, "Financing", Some("p118.pbf"), "p118.pbt", "Profit / (loss) before income taxes", RowKind::Subtotal);
    let has_disc = heads.iter().any(|h| h.first.group.starts_with("Discontinued") && !h.codes.is_empty());
    if has_disc {
        block(&mut s, Category::IncomeTaxes, "Income taxes", Some("p118.pbt"), "p118.cont", "Profit / (loss) from continuing operations", RowKind::Subtotal);
        block(&mut s, Category::Discontinued, "Discontinued operations", Some("p118.cont"), "p118.pat", "Profit / (loss) for the year", RowKind::Total);
    } else {
        block(&mut s, Category::IncomeTaxes, "Income taxes", Some("p118.pbt"), "p118.pat", "Profit / (loss) for the year", RowKind::Total);
    }
    (s, recon, moved)
}

/// Works out every line for both years. Lines may refer to lines that come later.
pub(crate) fn evaluate(pack: &mut Pack, books: &Books, by_code: &HashMap<&str, [Paise; 2]>) {
    let defs: HashMap<String, (Vec<Term>, bool, bool)> = pack
        .sheets()
        .flat_map(|s| s.lines.iter().chain(s.tables.iter().flat_map(|t| t.figures().map(|f| f.2).chain(&t.ties))))
        .map(|l| (l.key.clone(), (l.terms.clone(), l.py_fact, matches!(l.kind, RowKind::Section | RowKind::Group))))
        .collect();
    let ledgers: HashMap<i64, [Paise; 2]> = books.ledgers.iter().map(|l| (l.id, [l.cy, l.py])).collect();
    struct Ctx<'a> {
        defs: &'a HashMap<String, (Vec<Term>, bool, bool)>,
        books: &'a Books,
        by_code: &'a HashMap<&'a str, [Paise; 2]>,
        ledgers: &'a HashMap<i64, [Paise; 2]>,
        memo: HashMap<(String, usize), Option<Paise>>,
    }
    fn value(c: &mut Ctx, key: &str, year: usize) -> Option<Paise> {
        if year > 1 {
            return None;
        }
        if let Some(v) = c.memo.get(&(key.to_string(), year)) {
            return *v;
        }
        let (terms, py_fact, heading) = c.defs.get(key).unwrap_or_else(|| panic!("line {key} is not defined"));
        if *heading {
            return None;
        }
        let v = if *py_fact && year == 1 {
            c.books.amount_fact(&format!("py:{key}"))
        } else {
            let mut total = 0;
            let mut known = true;
            for t in terms {
                let part = match t {
                    Term::Code { code, prev, k } => {
                        let y = year + *prev as usize;
                        if y > 1 {
                            None
                        } else {
                            Some(k * c.by_code.get(code.as_str()).map_or(0, |v| v[y]))
                        }
                    }
                    Term::Ledger { id, k } => Some(k * c.ledgers.get(id).map_or(0, |v| v[year])),
                    Term::Item { id, prev, k } => {
                        let y = year + *prev as usize;
                        if y > 1 {
                            None
                        } else {
                            Some(k * c.books.with_entries(*id)[y])
                        }
                    }
                    Term::Line { key, prev, k } => value(c, key, year + *prev as usize).map(|v| k * v),
                    Term::Fact { cy, py, k, need } => c.books.amount_fact(if year == 0 { cy } else { py }).map(|v| k * v).or(if *need { None } else { Some(0) }),
                    Term::Fixed { amount } => Some(*amount),
                    Term::Mean { a, b, k } => value(c, a, year).zip(value(c, b, year)).map(|(a, b)| k * div_round(a + b, 2)),
                    Term::Part { of, by, k } => value(c, of, year).map(|v| k * div_round(v, *by)),
                    Term::Reclass if year == 0 => Some(
                        c.books
                            .reclass
                            .iter()
                            .map(|r| {
                                if r.to_line == key {
                                    r.amount
                                } else if r.from_line == key {
                                    -r.amount
                                } else {
                                    0
                                }
                            })
                            .sum(),
                    ),
                    Term::Reclass => Some(0),
                };
                match part {
                    Some(p) => total += p,
                    None => known = false,
                }
            }
            known.then_some(total)
        };
        c.memo.insert((key.to_string(), year), v);
        v
    }
    let mut ctx = Ctx { defs: &defs, books, by_code, ledgers: &ledgers, memo: HashMap::new() };
    let keys: Vec<String> = defs.iter().filter(|(_, d)| !d.2).map(|(k, _)| k.clone()).collect();
    for k in keys {
        // A cell of a note table stands for one year only.
        let v = [value(&mut ctx, &k, 0), if k.starts_with("t.") { None } else { value(&mut ctx, &k, 1) }];
        pack.values.insert(k, v);
    }
    let values = &pack.values;
    for s in [&mut pack.bs, &mut pack.pl, &mut pack.oci, &mut pack.soce, &mut pack.cfs, &mut pack.pl118, &mut pack.recon].into_iter().chain(&mut pack.notes) {
        for l in &mut s.lines {
            if let Some(v) = values.get(&l.key) {
                [l.cy, l.py] = *v;
            }
        }
        notes::settle(&mut s.tables, values, books.unit.rupees());
    }
}

/// A ledger, an entry or another line, and what it brings to a statement line.
#[derive(Clone, Debug, Serialize)]
pub struct Behind {
    pub label: String,
    pub cy: Paise,
    pub py: Paise,
}

/// What stands behind a line of the balance sheet, a profit and loss format or a note. The parts add up to the line.
/// A note is opened down to its ledgers. A total of another statement, such as the profit, stays one part.
pub fn behind(b: &Books, pack: &Pack, l: &Line) -> Vec<Behind> {
    let mut out = Vec::new();
    open_line(b, pack, l, 1, &mut out);
    out.retain(|x| (x.cy, x.py) != (0, 0));
    out
}

fn open_line(b: &Books, pack: &Pack, l: &Line, by: i64, out: &mut Vec<Behind>) {
    for t in &l.terms {
        match t {
            Term::Code { code, prev: false, k } => {
                let k = k * by;
                out.extend(b.ledgers.iter().filter(|x| x.code == *code).map(|x| Behind { label: x.name.clone(), cy: k * x.cy, py: k * x.py }));
                out.extend(b.entries.iter().flat_map(|e| {
                    e.lines.iter().filter(|x| x.code == *code).map(move |x| Behind { label: format!("Entry E-{:02}: {}", e.no, x.name), cy: k * x.cy, py: k * x.py })
                }));
            }
            Term::Ledger { id, k } => out.extend(b.ledgers.iter().filter(|x| x.id == *id).map(|x| Behind { label: x.name.clone(), cy: k * by * x.cy, py: k * by * x.py })),
            Term::Item { id, prev: false, k } => {
                let k = k * by;
                for x in b.ledgers.iter().filter(|x| x.id == *id) {
                    out.push(Behind { label: x.name.clone(), cy: k * x.cy, py: k * x.py });
                    let own: Vec<usize> = b.entry_lines(x).map(|e| e.0).collect();
                    let posted = b.entries.iter().flat_map(|e| e.lines.iter().map(move |l| (e.no, l))).enumerate().filter(|(i, _)| own.contains(i));
                    out.extend(posted.map(|(_, (no, l))| Behind { label: format!("Entry E-{no:02}: {}", l.name), cy: k * l.cy, py: k * l.py }));
                }
            }
            Term::Line { key, prev: false, k } => match pack.notes.iter().find_map(|n| n.get(key)) {
                Some(inner) => open_line(b, pack, inner, k * by, out),
                None => {
                    let label = pack.sheets().find_map(|s| s.get(key)).map(|x| x.label.clone()).unwrap_or_else(|| key.clone());
                    out.push(Behind { label, cy: k * by * pack.cy(key), py: k * by * pack.py(key).unwrap_or(0) });
                }
            },
            Term::Fact { cy, py, k, .. } => {
                out.push(Behind { label: "Tax on this item, entered by a person".into(), cy: k * by * b.amount_fact(cy).unwrap_or(0), py: k * by * b.amount_fact(py).unwrap_or(0) })
            }
            _ => {}
        }
    }
}

/// What stands behind a line of the cash flow this year, ledger by ledger. The parts add up to the line.
pub fn cash_behind(b: &Books, pack: &Pack, l: &Line) -> Vec<(String, Paise)> {
    let mut out: Vec<(String, Paise)> = Vec::new();
    let mut put = |label: String, v: Paise| match out.iter_mut().find(|x| x.0 == label) {
        Some(x) => x.1 += v,
        None => out.push((label, v)),
    };
    let label = |key: &str| pack.sheets().find_map(|s| s.get(key)).map_or_else(|| key.to_string(), |x| x.label.clone());
    for t in &l.terms {
        match t {
            Term::Code { code, prev, k } => {
                let at = |cy, py| k * if *prev { py } else { cy };
                b.ledgers.iter().filter(|x| x.code == *code).for_each(|x| put(x.name.clone(), at(x.cy, x.py)));
                b.entries.iter().flat_map(|e| &e.lines).filter(|x| x.code == *code).for_each(|x| put(x.name.clone(), at(x.cy, x.py)));
            }
            Term::Item { id, prev, k } => {
                let name = b.ledgers.iter().find(|x| x.id == *id).map(|x| x.name.clone()).unwrap_or_default();
                put(name, k * b.with_entries(*id)[*prev as usize]);
            }
            Term::Ledger { id, k } => b.ledgers.iter().filter(|x| x.id == *id).for_each(|x| put(x.name.clone(), k * x.cy)),
            Term::Line { key, prev: false, k } => put(label(key), k * pack.cy(key)),
            Term::Line { key, prev: true, k } => put(format!("{}, last year", label(key)), k * pack.py(key).unwrap_or(0)),
            Term::Fact { cy, k, .. } => put("Entered by a person".into(), k * b.amount_fact(cy).unwrap_or(0)),
            Term::Reclass => {
                for r in &b.reclass {
                    if r.to_line == l.key {
                        put(format!("Moved in: {}", r.description), r.amount);
                    } else if r.from_line == l.key {
                        put(format!("Moved out: {}", r.description), -r.amount);
                    }
                }
            }
            Term::Fixed { amount } => put("Entered by a person".into(), *amount),
            Term::Mean { .. } | Term::Part { .. } => {}
        }
    }
    out.retain(|x| x.1 != 0);
    out
}
