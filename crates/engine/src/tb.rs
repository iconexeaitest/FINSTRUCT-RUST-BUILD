//! Reading a trial balance as the client keeps it. The person says which sheet, which row holds the headings and what
//! each column holds; this module suggests an answer to all three. A file is refused only when an amount cannot be
//! read or a year does not sum to zero within the office's tolerance. An accepted difference is noted, never spread.
use crate::money::{parse_amount, show, Paise};
use calamine::{Data, Reader};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// What an office starts with. The reviewer may set any other amount.
pub const USUAL_TOLERANCE: Paise = 300;

/// What the client's own columns say about a ledger. The agents read it; it decides nothing by itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hint {
    /// The number of the ledger in the books.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub number: String,
    /// "Contra-Asset", "Liability" and the like.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub class: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reference: String,
    /// BS, PL or OCI, as the file writes it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub statement: String,
    /// The sub-heading a person chose in the file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sub: String,
}

impl Hint {
    pub fn is_empty(&self) -> bool {
        *self == Hint::default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TbRow {
    pub name: String,
    /// The final closing balance: the closing balance in the books with the adjustments of the file.
    pub cy: Paise,
    pub py: Paise,
    /// Schedule III code, when the client's file carries one.
    pub code: Option<String>,
    /// Group or account type the ledger sits under in the client's books.
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub open: Option<Paise>,
    #[serde(default)]
    pub dr: Option<Paise>,
    #[serde(default)]
    pub cr: Option<Paise>,
    #[serde(default)]
    pub adj_dr: Paise,
    #[serde(default)]
    pub adj_cr: Paise,
    /// Operating, Investing, Financing or Cash, as the file says.
    #[serde(default)]
    pub flow: Option<String>,
    #[serde(default)]
    pub hint: Hint,
}

impl TbRow {
    /// The closing balance in the books, before the adjustments of the file.
    pub fn book(&self) -> Paise {
        self.cy - self.adj_dr + self.adj_cr
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct TbFile {
    pub rows: Vec<TbRow>,
    pub columns: Vec<(String, String)>,
    pub left_out: Vec<String>,
    pub notes: Vec<String>,
    pub has_py: bool,
}

/// What a column may hold: its key, and what the person sees in the list. A column that is not in the list is left out.
pub const ROLES: [(&str, &str); 26] = [
    ("name", "Name as per books"),
    ("cy", "Final closing balance, this year"),
    ("book", "Closing balance in the books"),
    ("debit", "Closing debit"),
    ("credit", "Closing credit"),
    ("open", "Opening balance"),
    ("open_dr", "Opening debit"),
    ("open_cr", "Opening credit"),
    ("dr", "Debit transactions"),
    ("cr", "Credit transactions"),
    ("adj_dr", "Adjustment, debit"),
    ("adj_cr", "Adjustment, credit"),
    ("final_dr", "Adjusted debit"),
    ("final_cr", "Adjusted credit"),
    ("py", "Previous year figure"),
    ("py_debit", "Previous year, debit"),
    ("py_credit", "Previous year, credit"),
    ("code", "REF CODE"),
    ("sub", "Sub-heading (mapping)"),
    ("group", "Group in the books"),
    ("number", "Ledger number"),
    ("class", "Account class"),
    ("key", "Mapping key"),
    ("reference", "Standard or reference"),
    ("statement", "Statement (BS or PL)"),
    ("flow", "Cash flow class"),
];

/// The heading of a column without spaces and signs.
fn title(rows: &[Vec<String>], head: usize, col: usize) -> String {
    rows.get(head).and_then(|r| r.get(col)).map(|t| plain(t)).unwrap_or_default()
}
fn plain(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
/// The same heading a year later: only the year in it differs, and no other column could be meant.
fn same_but_year(rows: &[Vec<String>], head: usize, kept: &str, now: &str) -> bool {
    let words = |t: &str| plain(t).chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    words(kept) == words(now) && rows.get(head).is_some_and(|r| r.iter().filter(|t| words(t) == words(now)).count() == 1)
}

/// How a file is to be read. Rows and columns count from 0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub sheet: String,
    /// The row that holds the headings.
    pub head: usize,
    /// Role to column, see `ROLES`.
    pub cols: BTreeMap<String, usize>,
    /// Take the balances before the adjustments that the file carries.
    pub before_adjustments: bool,
    /// The headings of those columns when a person last read such a file, without figures or dates.
    pub titles: BTreeMap<usize, String>,
}

impl Layout {
    /// Keeps the headings, so that the choice is used again only for a file that carries the same ones.
    pub fn with_titles(mut self, rows: &[Vec<String>]) -> Self {
        self.titles = self.cols.values().map(|i| (*i, title(rows, self.head, *i))).collect();
        self
    }
    pub fn fits(&self, rows: &[Vec<String>]) -> bool {
        let same = |i: &usize| {
            let now = title(rows, self.head, *i);
            self.titles.get(i).is_some_and(|t| !now.is_empty() && (*t == now || same_but_year(rows, self.head, t, &now)))
        };
        self.usable() && self.cols.values().all(same)
    }
    fn at(&self, role: &str) -> Option<usize> {
        self.cols.get(role).copied()
    }
    fn pair(&self, a: &str, b: &str) -> bool {
        self.at(a).is_some() || self.at(b).is_some()
    }
    /// A name, and a balance in one of the ways a file can give it.
    pub fn usable(&self) -> bool {
        self.at("name").is_some() && (self.at("cy").is_some() || self.at("book").is_some() || self.pair("debit", "credit") || self.pair("final_dr", "final_cr"))
    }
}

/// The first rows of a sheet, for the person to look at.
#[derive(Clone, Debug, Serialize)]
pub struct Glance {
    pub name: String,
    pub count: usize,
    pub rows: Vec<Vec<String>>,
}

/// A file as it stands, with what FinStruct makes of it.
#[derive(Clone, Debug, Serialize)]
pub struct Seen {
    pub sheets: Vec<Glance>,
    pub layout: Layout,
    /// False when no heading row was recognised, so the person has to say.
    pub sure: bool,
}

/// Rows of a sheet searched for headings, and shown to the person.
const TOP: usize = 40;

fn norm(s: &str) -> String {
    s.trim_start_matches('\u{feff}').to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The role a heading stands for. `both` is set when a debit or credit column may be the closing balance or the movement.
fn role(text: &str) -> Option<&'static str> {
    let n = norm(text);
    let words: Vec<&str> = n.split(' ').filter(|w| !["rs", "inr", "amount", "as", "at", "the", "of", "in", "for", "per"].contains(w) || n == *w).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let is = |list: &[&str]| list.contains(&n.as_str());
    if n.is_empty() || n.len() > 80 {
        return None;
    }
    if is(&["ref code", "refcode", "ref codes", "schedule iii code", "sch iii code", "code", "unique code"]) {
        return Some("code");
    }
    if has(&["mapping"]) && has(&["sub", "heading", "subheading"]) || is(&["sub heading", "subheading", "full lookup name", "schedule iii head", "schedule iii sub heading"]) {
        return Some("sub");
    }
    if is(&["mapping key", "map key", "mapping code", "key tag"]) {
        return Some("key");
    }
    if is(&["ind as ref", "ind as", "reference", "ref", "standard", "as ref", "accounting standard", "note ref"]) {
        return Some("reference");
    }
    if is(&["statement", "bs pl", "pl bs", "bs or pl", "fs", "fs type"]) {
        return Some("statement");
    }
    if has(&["cfs", "cashflow"]) || has(&["cash"]) && has(&["flow"]) {
        return Some("flow");
    }
    if is(&[
        "gl code",
        "gl",
        "gl no",
        "gl account",
        "ledger code",
        "ledger no",
        "account code",
        "account no",
        "account number",
        "a c code",
        "a c no",
        "sl no",
        "s no",
        "sr no",
        "acct no",
    ]) {
        return Some("number");
    }
    if is(&["account class", "class", "nature", "account nature", "account category", "category"]) {
        return Some("class");
    }
    // The three headings that the template fills by itself say nothing that the mapping does not.
    if is(&["sch iii group", "heading"]) {
        return None;
    }
    if is(&["group", "parent", "parent group", "primary group", "under", "account type", "accounttype", "ledger group", "group name"]) {
        return Some("group");
    }
    if n.starts_with("name as per books")
        || is(&[
            "ledger",
            "ledger name",
            "ledger account",
            "ledger accounts",
            "account",
            "account name",
            "accountname",
            "account head",
            "head of account",
            "particulars",
            "name",
            "name of ledger",
            "name of the ledger",
            "ledgers",
            "account description",
            "gl name",
            "gl description",
            "description of account",
        ])
    {
        return Some("name");
    }
    let (dr, cr) = (has(&["dr", "debit", "debits"]), has(&["cr", "credit", "credits"]));
    let one = if dr != cr { Some(dr) } else { None };
    let last = has(&["previous", "prev", "prior", "last", "py", "comparative", "ply"]);
    if has(&["adj", "adjustment", "adjustments", "adjs"]) && !last {
        return one.map(|d| if d { "adj_dr" } else { "adj_cr" });
    }
    if last {
        return match one {
            Some(true) => Some("py_debit"),
            Some(false) => Some("py_credit"),
            None => Some("py"),
        };
    }
    if has(&["opening", "open", "ob"]) {
        return match one {
            Some(true) => Some("open_dr"),
            Some(false) => Some("open_cr"),
            None => Some("open"),
        };
    }
    if has(&["transactions", "transaction", "movement", "movements", "turnover", "during"]) {
        return one.map(|d| if d { "dr" } else { "cr" });
    }
    if has(&["final", "adjusted"]) {
        return match one {
            Some(true) => Some("final_dr"),
            Some(false) => Some("final_cr"),
            None => Some("cy"),
        };
    }
    match one {
        Some(d)
            if has(&["closing", "unadj", "unadjusted", "balance", "net", "books", "book", "cy", "current", "this"])
                || words.len() == 1
                || words.iter().all(|w| w.parse::<u32>().is_ok() || ["dr", "cr", "debit", "credit"].contains(w)) =>
        {
            Some(if d { "debit" } else { "credit" })
        }
        Some(_) => None,
        None if has(&["unadj", "unadjusted", "book", "books"]) => Some("book"),
        None if has(&["closing", "balance", "cy"]) || is(&["current year", "this year", "amount", "net", "net dr cr"]) => Some("cy"),
        None => None,
    }
}

/// The last financial year named in a heading such as "31.03.2025", "2024-25" or "FY 25".
fn year_in(text: &str) -> Option<i32> {
    let nums: Vec<&str> = text.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty()).collect();
    let full = nums.iter().filter(|w| w.len() == 4 && (w.starts_with("20"))).filter_map(|w| w.parse::<i32>().ok()).max()?;
    // "2024-25" ends in 2025.
    let short = nums.windows(2).find(|w| w[0].len() == 4 && w[1].len() == 2).and_then(|w| w[1].parse::<i32>().ok()).map(|y| 2000 + y).filter(|y| *y == full + 1);
    Some(short.unwrap_or(full))
}

/// Reads the headings of one row. `above` is the row before it, for headings such as "Closing balance" over "Debit" and "Credit".
fn find_columns(row: &[String], above: Option<&[String]>) -> BTreeMap<String, usize> {
    let mut wide = String::new();
    let full: Vec<String> = row
        .iter()
        .enumerate()
        .map(|(i, cell)| {
            let up = above.and_then(|a| a.get(i)).map(|s| s.trim()).unwrap_or("");
            if !up.is_empty() {
                wide = up.to_string();
            }
            let n = norm(cell);
            let bare = ["debit", "credit", "dr", "cr", "debit rs", "credit rs", "dr rs", "cr rs", "balance", "amount"].contains(&n.as_str());
            if bare && !wide.is_empty() && wide.len() < 60 {
                format!("{wide} {cell}")
            } else if n.is_empty() && !up.is_empty() {
                up.to_string()
            } else {
                cell.clone()
            }
        })
        .collect();
    let mut cols: BTreeMap<String, usize> = BTreeMap::new();
    let years: Vec<Option<i32>> = full.iter().map(|t| year_in(t)).collect();
    let newest = years.iter().flatten().max().copied();
    let several = years.iter().flatten().any(|y| Some(*y) != newest);
    for (i, text) in full.iter().enumerate() {
        let mut r = role(text);
        // Only the year tells the two columns apart.
        if several && years[i].is_some() {
            let old = years[i] != newest;
            r = match r {
                None | Some("cy") | Some("book") => Some(if old { "py" } else { "cy" }),
                Some("debit") if old => Some("py_debit"),
                Some("credit") if old => Some("py_credit"),
                other => other,
            };
        }
        if let Some(r) = r {
            cols.entry(r.into()).or_insert(i);
        }
    }
    // Plain "Debit" and "Credit" beside an opening and a closing balance are the movement of the year.
    let plain = |r: &str| cols.get(r).is_some_and(|i| ["debit", "credit", "dr", "cr"].contains(&norm(&full[*i]).as_str()));
    let signed = cols.contains_key("cy") || cols.contains_key("book");
    if signed && plain("debit") && plain("credit") && (cols.contains_key("open") || cols.contains_key("open_dr")) {
        for (from, to) in [("debit", "dr"), ("credit", "cr")] {
            if let Some(i) = cols.remove(from) {
                cols.entry(to.into()).or_insert(i);
            }
        }
    }
    cols
}

pub(crate) type Cells = Vec<Vec<String>>;

/// Every sheet of the file as text.
pub(crate) fn sheets(bytes: &[u8], file_name: &str) -> Result<Vec<(String, Cells)>, String> {
    let lower = file_name.to_lowercase();
    if [".xlsx", ".xlsm", ".xls", ".xlsb"].iter().any(|e| lower.ends_with(e)) || bytes.starts_with(b"PK") {
        cells_from_excel(bytes)
    } else {
        Ok(vec![(String::new(), cells_from_csv(bytes)?)])
    }
}

/// Finds the sheet and the row that look most like the headings of a trial balance.
fn suggest(all: &[(String, Cells)]) -> (Layout, bool) {
    let mut best: Option<(usize, Layout)> = None;
    for (name, cells) in all {
        for (i, row) in cells.iter().take(TOP).enumerate() {
            let above = i.checked_sub(1).map(|a| cells[a].as_slice());
            for up in [None, above] {
                let l = Layout { sheet: name.clone(), head: i, cols: find_columns(row, up), ..Default::default() };
                if !l.usable() {
                    continue;
                }
                let n = norm(name);
                let named = n.contains("trial balance") || n.contains("mapped tb") || n.split(' ').any(|w| w == "tb");
                let score = 10 * l.cols.len() + 25 * usize::from(named) + usize::from(cells.len() > i + 2);
                if best.as_ref().is_none_or(|b| score > b.0) {
                    best = Some((score, l));
                }
            }
        }
    }
    match best {
        Some((_, l)) => (l, true),
        None => {
            let first = all.iter().find(|s| !s.1.is_empty()).or(all.first());
            (Layout { sheet: first.map(|s| s.0.clone()).unwrap_or_default(), ..Default::default() }, false)
        }
    }
}

/// Shows a file to the person before anything is read from it.
pub fn look(bytes: &[u8], file_name: &str) -> Result<Seen, String> {
    let all = sheets(bytes, file_name)?;
    let (layout, sure) = suggest(&all);
    let sheets = all.into_iter().map(|(name, rows)| Glance { name, count: rows.len(), rows: rows.into_iter().take(TOP).collect() }).collect();
    Ok(Seen { sheets, layout, sure })
}

/// What the headings of a chosen row stand for.
pub fn columns_of(rows: &[Vec<String>], head: usize) -> BTreeMap<String, usize> {
    let Some(row) = rows.get(head) else { return BTreeMap::new() };
    let above = head.checked_sub(1).and_then(|a| rows.get(a)).map(Vec::as_slice);
    let (own, both) = (find_columns(row, None), find_columns(row, above));
    if both.len() > own.len() {
        both
    } else {
        own
    }
}

fn cells_from_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.to_string(),
        // Older Tally and Excel exports are in Windows-1252; ledger names survive, amounts are plain digits.
        Err(_) => bytes.iter().map(|b| *b as char).collect(),
    };
    let mut reader = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(text.as_bytes());
    reader.records().map(|r| r.map(|r| r.iter().map(str::to_string).collect()).map_err(|e| format!("The file could not be read: {e}"))).collect()
}

fn cells_from_excel(bytes: &[u8]) -> Result<Vec<(String, Cells)>, String> {
    let mut book = calamine::open_workbook_auto_from_rs(std::io::Cursor::new(bytes.to_vec())).map_err(|e| format!("The workbook could not be read: {e}"))?;
    let mut out = Vec::new();
    for name in book.sheet_names().to_vec() {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        let (top, left) = range.start().unwrap_or((0, 0));
        // Row and column numbers stay those of the sheet.
        let mut rows: Cells = vec![Vec::new(); top as usize];
        rows.extend(range.rows().map(|r| vec![String::new(); left as usize].into_iter().chain(r.iter().map(cell_text)).collect::<Vec<_>>()));
        out.push((name, rows));
    }
    if out.is_empty() {
        return Err("The workbook has no sheets".into());
    }
    Ok(out)
}

fn cell_text(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        // Excel holds binary fractions; a cell showing 1234.10 may be stored as 1234.0999999.
        Data::Float(f) => {
            let paise = (f * 100.0).round();
            if (f * 100.0 - paise).abs() < 1e-4 * f.abs().max(1.0) && paise.abs() < 9e15 {
                format!("{:.2}", paise / 100.0)
            } else {
                f.to_string()
            }
        }
        Data::Error(e) => format!("#{e:?}"),
        other => other.to_string(),
    }
}

/// Reads a CSV or Excel trial balance and applies every check on the file.
pub fn read(bytes: &[u8], file_name: &str) -> Result<TbFile, Vec<String>> {
    read_within(bytes, file_name, 0)
}

/// Reads a file the way FinStruct suggests.
pub fn read_within(bytes: &[u8], file_name: &str, tolerance: Paise) -> Result<TbFile, Vec<String>> {
    let all = sheets(bytes, file_name).map_err(|e| vec![e])?;
    let (layout, sure) = suggest(&all);
    if !sure {
        return Err(vec![NO_HEADS.into()]);
    }
    read_cells(&all, &layout, tolerance)
}

/// Reads a file the way the person said.
pub fn read_as(bytes: &[u8], file_name: &str, layout: &Layout, tolerance: Paise) -> Result<TbFile, Vec<String>> {
    read_cells(&sheets(bytes, file_name).map_err(|e| vec![e])?, layout, tolerance)
}

const NO_HEADS: &str = "No heading row was found. Choose the row with the headings, the column with the ledger names and the column with the closing balance";

/// "Total", "Grand total (all 91 ledgers)" and the like, but not a ledger such as "Total Energies".
fn is_total(name: &str) -> bool {
    let n = norm(name);
    let n = n.strip_prefix("grand ").or(n.strip_prefix("sub ")).unwrap_or(&n);
    let mut words = n.split(' ');
    let first = words.next().unwrap_or("");
    if ["subtotal", "subtotals"].contains(&first) {
        return true;
    }
    ["total", "totals"].contains(&first)
        && (n.starts_with("total for ")
            || words.all(|w| {
                w.parse::<u64>().is_ok() || ["of", "all", "ledgers", "ledger", "rs", "inr", "in", "amount", "dr", "cr", "debit", "credit", "balance", "trial"].contains(&w)
            }))
}

fn read_cells(all: &[(String, Cells)], l: &Layout, tolerance: Paise) -> Result<TbFile, Vec<String>> {
    let cells = &all.iter().find(|s| s.0 == l.sheet).ok_or_else(|| vec![format!("The file has no sheet named \"{}\"", l.sheet)])?.1;
    if !l.usable() || l.head >= cells.len() {
        return Err(vec![NO_HEADS.into()]);
    }
    let head = &cells[l.head];
    let (pair_py, pair_open) = (l.pair("py_debit", "py_credit"), l.pair("open_dr", "open_cr"));
    let mut out = TbFile { has_py: l.at("py").is_some() || pair_py, ..Default::default() };
    for (key, what) in ROLES {
        if let Some(i) = l.at(key) {
            let title = head.get(i).map(|t| t.trim_start_matches('\u{feff}').trim()).unwrap_or("");
            out.columns.push((what.into(), if title.is_empty() { format!("Column {}", i + 1) } else { title.into() }));
        }
    }
    let errors = std::cell::RefCell::new(Vec::new());
    let (mut unequal, mut moves) = (0, 0);
    for (i, row) in cells.iter().enumerate().skip(l.head + 1) {
        let cell = |c: Option<usize>| c.and_then(|c| row.get(c)).map(|s| s.trim()).unwrap_or("");
        let name = cell(l.at("name")).split_whitespace().collect::<Vec<_>>().join(" ");
        if is_total(&name) {
            out.left_out.push(format!("Row {}: {name}", i + 1));
            continue;
        }
        let of = |k: &str| cell(l.at(k));
        let figures = ["cy", "book", "debit", "credit", "final_dr", "final_cr", "adj_dr", "adj_cr", "open", "open_dr", "open_cr", "dr", "cr", "py", "py_debit", "py_credit"];
        if figures.iter().all(|k| of(k).is_empty()) {
            if !name.is_empty() {
                out.left_out.push(format!("Row {}: {} (no amount)", i + 1, name.chars().take(120).collect::<String>()));
            }
            continue;
        }
        let amount = |k: &str| match parse_amount(of(k)) {
            Ok(v) => v,
            Err(e) => {
                errors.borrow_mut().push(format!("Row {}: {e}", i + 1));
                0
            }
        };
        let two = |d: &str, c: &str| amount(d).abs() - amount(c).abs();
        let closing = l.pair("debit", "credit").then(|| two("debit", "credit"));
        let finals = l.pair("final_dr", "final_cr").then(|| two("final_dr", "final_cr"));
        let py = if l.at("py").is_none() && pair_py { two("py_debit", "py_credit") } else { amount("py") };
        let open = if pair_open { Some(two("open_dr", "open_cr")) } else { l.at("open").map(|_| amount("open")) };
        let (dr, cr) = (l.at("dr").map(|_| amount("dr").abs()), l.at("cr").map(|_| amount("cr").abs()));
        // Three blank cells say nothing, one blank among them is nil.
        let told = ["open", "open_dr", "open_cr", "dr", "cr"].iter().any(|k| !of(k).is_empty());
        let (open, dr, cr) = if told { (open, dr, cr) } else { (None, None, None) };
        let (mut adj_dr, mut adj_cr) = (amount("adj_dr").abs(), amount("adj_cr").abs());
        let book = l.at("book").map(|_| amount("book")).or(closing);
        let last = l.at("cy").map(|_| amount("cy")).or(finals);
        let cy = match (book, last) {
            (Some(b), _) if l.before_adjustments => {
                (adj_dr, adj_cr) = (0, 0);
                b
            }
            (None, Some(f)) if l.before_adjustments => {
                let b = f - adj_dr + adj_cr;
                (adj_dr, adj_cr) = (0, 0);
                b
            }
            // The adjustments explain the step from one to the other. Where the file gives none, the difference is the adjustment.
            (Some(b), Some(f)) => {
                if !l.pair("adj_dr", "adj_cr") {
                    (adj_dr, adj_cr) = ((f - b).max(0), (b - f).max(0));
                } else if b + adj_dr - adj_cr != f {
                    errors.borrow_mut().push(format!(
                        "Row {}: \"{name}\" closes at {} in the books, and with its adjustments comes to {}, but the final balance is {}",
                        i + 1,
                        show(b),
                        show(b + adj_dr - adj_cr),
                        show(f)
                    ));
                }
                f
            }
            (Some(b), None) => b + adj_dr - adj_cr,
            (None, Some(f)) => f,
            (None, None) => 0,
        };
        if name.is_empty() {
            if cy != 0 || py != 0 {
                // A row of totals without a caption.
                let sums = [out.rows.iter().map(|r: &TbRow| r.cy.max(0)).sum::<Paise>(), out.rows.iter().map(|r| r.cy).sum::<Paise>()];
                if sums.contains(&cy) {
                    out.left_out.push(format!("Row {}: a total without a name", i + 1));
                } else {
                    errors.borrow_mut().push(format!("Row {}: an amount has no ledger name", i + 1));
                }
            }
            continue;
        }
        if let (Some(o), Some(d), Some(c)) = (open, dr, cr) {
            moves += 1;
            let books = cy - adj_dr + adj_cr;
            if o + d - c != books {
                unequal += 1;
                if unequal <= 10 {
                    out.notes.push(format!(
                        "Row {}: \"{name}\" opens at {}, and its movement leads to {}, but the books close at {}",
                        i + 1,
                        show(o),
                        show(o + d - c),
                        show(books)
                    ));
                }
            }
        }
        let some = |k: &str| Some(of(k).to_string()).filter(|c| !c.is_empty());
        let text = |k: &str| of(k).to_string();
        let hint = Hint { number: text("number"), class: text("class"), key: text("key"), reference: text("reference"), statement: text("statement"), sub: text("sub") };
        out.rows.push(TbRow { name, cy, py, code: some("code"), group: some("group"), open, dr, cr, adj_dr, adj_cr, flow: some("flow"), hint });
    }
    if unequal > 10 {
        out.notes.push(format!("and {} more ledgers whose movement does not lead to the closing balance", unequal - 10));
    }
    if moves > 0 && unequal == 0 {
        out.notes.push(format!("Opening balance and movement lead to the closing balance on all {moves} ledgers"));
    }
    accept(out, errors.into_inner(), tolerance)
}

/// The checks every trial balance passes, whether it came from a file or straight from the books.
pub fn accept(mut out: TbFile, mut errors: Vec<String>, tolerance: Paise) -> Result<TbFile, Vec<String>> {
    if out.rows.is_empty() && errors.is_empty() {
        errors.push("The file has no ledgers".into());
    }
    // A code of the client's own is no reason to refuse the file. The agents then go by the other columns.
    let mut unknown = Vec::new();
    for r in &out.rows {
        if let Some(c) = &r.code {
            if !crate::master::Master::knows(c) {
                unknown.push(format!("{c} (\"{}\")", r.name));
            }
        }
    }
    if !unknown.is_empty() {
        out.notes.push(format!("{} REF CODES are not in the list and were passed over: {}", unknown.len(), unknown.iter().take(5).cloned().collect::<Vec<_>>().join(", ")));
    }
    for (label, total) in [("This year", sum(&out.rows, |r| r.cy)), ("Last year", sum(&out.rows, |r| r.py))] {
        if total.abs() > tolerance {
            errors.push(format!("{label} does not sum to zero. Difference: ₹ {}", show(total)));
        } else if total != 0 {
            out.notes.push(format!("{label} is out by ₹ {}, within the office's tolerance of ₹ {}. It is shown and not put into any ledger", show(total), show(tolerance)));
        }
    }
    if errors.len() > 25 {
        let more = errors.len() - 25;
        errors.truncate(25);
        errors.push(format!("and {more} more"));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for r in &out.rows {
        *seen.entry(norm(&r.name)).or_default() += 1;
    }
    let mut twice: Vec<&TbRow> = out.rows.iter().filter(|r| seen[&norm(&r.name)] > 1).collect();
    twice.dedup_by_key(|r| norm(&r.name));
    for r in twice {
        out.notes.push(format!("\"{}\" appears more than once", r.name));
    }
    let none = [out.rows.iter().all(|r| r.open.is_none()), out.rows.iter().all(|r| r.dr.is_none() && r.cr.is_none())];
    if none != [false; 2] {
        let what = match none {
            [true, true] => "No opening balances and no debit and credit transactions",
            [true, false] => "No opening balances",
            _ => "No debit and credit transactions",
        };
        out.notes.push(format!("{what} in this trial balance. W1 asks for them"));
    }
    if !out.has_py {
        out.notes.push("No last year column. Comparatives will show as nil".into());
    }
    Ok(out)
}

fn sum(rows: &[TbRow], f: impl Fn(&TbRow) -> Paise) -> Paise {
    rows.iter().map(f).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_signed_file() {
        let t = read("\u{feff}Ref code,Name as per Books,Final Closing CY,Prev Year Figure\n,Cash,100.50,50\n,Capital,(100.50),-50\n,Total,0,0\n".as_bytes(), "a.csv").unwrap();
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[0].cy, 10_050);
        assert_eq!(t.left_out.len(), 1);
    }

    #[test]
    fn reads_debit_and_credit_columns_below_a_title() {
        let t = read(b"ABC Limited,,\nTrial balance,,\nParticulars,Debit,Credit\nCash,\"1,000\",\nCapital,,1000.00\n", "a.csv").unwrap();
        assert_eq!((t.rows[0].cy, t.rows[1].cy, t.has_py), (100_000, -100_000, false));
        let t = read(b"Ledger,Debit,Credit,Previous debit,Credit last year\nCash,10,,9,\nCapital,,10,,9\nOld,,,1,1\n", "a.csv").unwrap();
        assert_eq!((t.rows[0].py, t.rows[1].py, t.rows.len(), t.has_py), (900, -900, 3, true));
    }

    #[test]
    fn a_small_difference_is_accepted_only_within_the_tolerance() {
        let file = |d: &str| format!("Ledger,Closing,Last year\nCash,{d},50\nCapital,-100,-50\n");
        let at = |d: &str, t| read_within(file(d).as_bytes(), "a.csv", t);
        assert!(at("101", 0).is_err());
        let t = at("101", 100).unwrap();
        assert!(t.notes[0].contains("out by ₹ 1.00") && t.rows.len() == 2, "{:?}", t.notes);
        assert!(at("101.01", 100).is_err());
        assert!(at("104", 1_000_000).is_ok(), "the reviewer may set any amount");
    }
    #[test]
    fn refuses_what_does_not_sum_to_zero_or_cannot_be_read() {
        let e = read(b"Ledger,Closing\nCash,100\nCapital,-99\n", "a.csv").unwrap_err();
        assert!(e[0].contains("does not sum to zero") && e[0].contains("1.00"), "{e:?}");
        assert!(read(b"Ledger,Closing\nCash,abc\n", "a.csv").unwrap_err()[0].contains("Row 2"));
        assert!(read(b"hello", "a.csv").is_err());
        assert!(read(b"", "a.csv").is_err());
        assert!(read(b"PK\x03\x04junk", "a.xlsx").is_err());
        assert!(read(b"Ledger,Closing,Code\nCash,1,XX\nCap,-1,IA_EL001\n", "a.csv").unwrap().notes[0].contains("XX"));
    }

    #[test]
    fn reads_headings_over_two_rows_and_years_in_words() {
        let t = read(b"Particulars,Opening Balance,,Transactions,,Closing Balance,\n,Debit,Credit,Debit,Credit,Debit,Credit\nCash,10,,5,3,12,\nCapital,,10,3,5,,12\n", "a.csv")
            .unwrap();
        assert_eq!((t.rows[0].open, t.rows[0].dr, t.rows[0].cr, t.rows[0].cy, t.rows[1].cy), (Some(1000), Some(500), Some(300), 1200, -1200));
        let t = read(b"Ledger,31.03.2025,31.03.2026\nCash,5,7\nCapital,-5,-7\n", "a.csv").unwrap();
        assert_eq!((t.rows[0].cy, t.rows[0].py, t.has_py), (700, 500, true));
        let t = read(b"Ledger,CY Dr (2024-25),CY Cr (2024-25),PY Dr (2023-24),PY Cr (2023-24)\nCash,7,,5,\nCapital,,7,,5\n", "a.csv").unwrap();
        assert_eq!((t.rows[1].cy, t.rows[1].py), (-700, -500));
    }

    #[test]
    fn keeps_the_adjustments_of_the_file_apart() {
        let f = b"Ledger Name,Unadj Dr,Unadj Cr,Adj Dr,Adj Cr,Adjusted Dr,Adjusted Cr\nPlant,100,,,10,90,\nDepreciation,,,10,,10,\nCapital,,100,,,,100\nGrand total (all 3 ledgers),100,100,10,10,100,100\n";
        let t = read(f, "a.csv").unwrap();
        assert_eq!((t.rows[0].book(), t.rows[0].cy, t.rows[1].adj_dr, t.rows.len()), (10_000, 9_000, 1_000, 3));
        let mut l = look(f, "a.csv").unwrap().layout;
        l.before_adjustments = true;
        assert_eq!(read_as(f, "a.csv", &l, 0).unwrap().rows[0].cy, 10_000);
        let wrong = b"Ledger Name,Unadj Dr,Unadj Cr,Adj Dr,Adj Cr,Final\nPlant,100,,,10,95\nCapital,,100,5,,-95\n";
        assert!(read(wrong, "a.csv").unwrap_err()[0].contains("Row 2"));
    }

    #[test]
    fn a_ledger_may_begin_with_the_word_total() {
        let t = read(b"Ledger,Closing\nTotal Energies Marketing,5\nCapital,-5\nTotal,0\n", "a.csv").unwrap();
        assert_eq!((t.rows.len(), t.left_out.len()), (2, 1));
    }
}
