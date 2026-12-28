//! Linked Excel. Every statement cell is a formula that leads back to the trial balance sheet. The file is
//! written once and recalculated, each cell is compared with the engine, and the results are then stored
//! in a second writing so that viewers that do not calculate still show figures.
mod group;
mod papers;
mod plain;
mod template;
pub use group::{worksheet, GroupEntry, GroupRow};
pub use papers::Paper;
pub use plain::{lists, List};
pub use template::{template, values};

use calamine::{Data, Reader};
use finstruct_engine::money::Unit;
use finstruct_engine::notes::{self, Cell as TableCell, How, Table};
use finstruct_engine::statements::{Line, Pack, RowKind, Sheet, Term, EQUITY_ROWS};
use finstruct_engine::wtb::{self, WtbRow};
use finstruct_engine::{Books, Look, Master, Paise};
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError};
use std::collections::{HashMap, HashSet};

pub struct Export {
    pub bytes: Vec<u8>,
    /// Statement cells compared with the engine after recalculation.
    pub compared: usize,
    pub differences: Vec<String>,
}

type Results = HashMap<(String, u32, u16), String>;
#[derive(Clone)]
struct Cell {
    sheet: &'static str,
    row: u32,
    col: u16,
}

/// The sheets that are given once more in rupees, and what their names end with.
const IN_RUPEES: [&str; 5] = ["BS", "PL", "SOCE", "CFS", "Notes"];
const RUPEES: &str = "_Rupees";

const SPARE: usize = 40;
const TB_TOP: u32 = 4;

/// Where note 3 starts: notes 1 and 2 are words, two rows each and a gap.
const NOTES_TOP: u32 = 11;

/// A workbook that carries the day it was made, not the second, so that the same figures give the same file all day and a
/// second save does not leave a second copy.
pub(crate) fn new_book() -> Workbook {
    let mut wb = Workbook::new();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    if let Ok(day) = rust_xlsxwriter::ExcelDateTime::from_timestamp(now - now % 86_400) {
        wb.set_properties(&rust_xlsxwriter::DocProperties::new().set_creation_datetime(&day));
    }
    wb
}

/// The statements in rounded figures and once more in rupees, with the workings behind the entries.
pub fn export_with(books: &Books, pack: &Pack, draft: bool, papers: &[Paper]) -> Result<Export, String> {
    // A year kept in rupees shows lakhs as its rounded set.
    let rounded;
    let books = if books.unit == Unit::Rupee {
        rounded = Books { unit: Unit::Lakh, ..books.clone() };
        &rounded
    } else {
        books
    };
    let fail = |e: XlsxError| format!("The workbook could not be written: {e}");
    let mut first = Writer::new(books, pack, draft, papers, Results::new());
    let raw = first.write().map_err(fail)?;
    let calc = formualizer::workbook::recalculate_xlsx_bytes(&raw, Default::default()).map_err(|e| format!("The workbook could not be recalculated: {e:?}"))?;
    let mut book: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(calc.bytes)).map_err(|e| format!("The recalculated workbook could not be read: {e}"))?;
    let mut results = Results::new();
    let mut differences = Vec::new();
    for name in book.sheet_names().to_vec() {
        let range = book.worksheet_range(&name).map_err(|e| e.to_string())?;
        let (r0, c0) = range.start().unwrap_or((0, 0));
        for (r, c, v) in range.used_cells() {
            let at = (name.clone(), r as u32 + r0, (c as u32 + c0) as u16);
            let text = match v {
                Data::Float(f) => f.to_string(),
                Data::Int(i) => i.to_string(),
                Data::Bool(b) => b.to_string(),
                Data::Error(e) => {
                    differences.push(format!("{name} row {}: {e:?}", at.1 + 1));
                    continue;
                }
                other => other.to_string(),
            };
            results.insert(at, text);
        }
    }
    let per = books.unit.rupees() as f64 * 100.0;
    let mut compared = 0;
    for (key, cells) in &first.cells {
        for (y, cell) in cells.iter().enumerate() {
            let Some(want) = pack.values.get(key).and_then(|v| v[y]) else { continue };
            for full in [false, true] {
                if full && !IN_RUPEES.contains(&cell.sheet) {
                    continue;
                }
                let sheet = if full { format!("{}{RUPEES}", cell.sheet) } else { cell.sheet.to_string() };
                let got = results.get(&(sheet.clone(), cell.row, cell.col)).and_then(|t| t.parse::<f64>().ok());
                // A number of shares has no unit.
                let per = if first.counts.contains(key) {
                    1.0
                } else if full {
                    100.0
                } else {
                    per
                };
                compared += 1;
                if got.is_none_or(|g| (g * per - want as f64).abs() > 0.51) {
                    differences.push(format!("{sheet} row {}: Excel gives {got:?}, the engine {}", cell.row + 1, want as f64 / per));
                }
            }
        }
    }
    // Percentages and ratios are words in the engine and formulas in Excel.
    for t in pack.notes.iter().flat_map(shown) {
        for (r, row) in t.rows.iter().enumerate() {
            for (c, cell) in row.cells.iter().enumerate() {
                let TableCell::Calc { text, .. } = cell else { continue };
                if text == "–" {
                    continue;
                }
                let at = first.tables[&t.id] + 2 + r as u32;
                let got = results.get(&("Notes".to_string(), at, 2 + c as u16));
                let per = if text.ends_with('%') { 100.0 } else { 1.0 };
                // A loss for each share stands in brackets.
                let plain = text.trim_end_matches('%').replace(',', "");
                let plain = plain.strip_prefix('(').and_then(|t| t.strip_suffix(')')).map_or(plain.clone(), |t| format!("-{t}"));
                let same = match plain.parse::<f64>().ok() {
                    Some(want) => got.and_then(|g| g.parse::<f64>().ok()).is_some_and(|g| (g * per - want).abs() < 0.0051),
                    None => got == Some(text),
                };
                compared += 1;
                if !same {
                    differences.push(format!("Notes row {}: Excel gives {got:?}, the engine {text}", at + 1));
                }
            }
        }
    }
    for (sheet, row, col, want) in &first.expected {
        let got = results.get(&(sheet.clone(), *row, *col)).and_then(|t| t.parse::<f64>().ok());
        compared += 1;
        if got.is_none_or(|g| (g - want).abs() > 0.0051) {
            differences.push(format!("{sheet} row {}: Excel gives {got:?}, the engine {want}", row + 1));
        }
    }
    for (i, m) in pack.moved.iter().enumerate() {
        let row = moved_top(pack) + i as u32;
        let got = results.get(&("PL_118".to_string(), row, 2)).and_then(|t| t.parse::<f64>().ok());
        compared += 1;
        if got.is_none_or(|g| (g * per - m.amount as f64).abs() > 0.5) {
            differences.push(format!("PL_118 row {}: Excel gives {got:?}, the engine {}", row + 1, m.amount as f64 / per));
        }
    }
    let bytes = Writer::new(books, pack, draft, papers, results).write().map_err(fail)?;
    Ok(Export { bytes, compared, differences })
}

/// First row of the list of ledgers that move between the two formats.
fn moved_top(pack: &Pack) -> u32 {
    5 + pack.pl118.lines.len() as u32 + 4
}

/// The tables of a note that a person did not leave out.
fn shown(n: &Sheet) -> impl Iterator<Item = &Table> {
    n.tables.iter().filter(|t| t.left_out.is_none())
}

fn figures(r: &notes::Row) -> impl Iterator<Item = (usize, &Line, bool)> {
    r.cells.iter().enumerate().filter_map(|(i, c)| match c {
        TableCell::Figure { line, count, .. } => Some((i, line, *count)),
        _ => None,
    })
}

/// Facts that the changes in equity use and that are not an opening balance: dividends, and tax by item.
fn more_facts(pack: &Pack) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for t in pack.soce.lines.iter().flat_map(|l| &l.terms) {
        let Term::Fact { cy, py, .. } = t else { continue };
        for (key, year) in [(cy, "this year"), (py, "last year")] {
            if !out.iter().any(|o| o.0 == *key) {
                let item = key.split('.').nth(1).and_then(Master::find);
                out.push((key.clone(), item.map_or(format!("Dividends paid, {year}"), |m| format!("Tax on: {}, {year}", m.sub_heading))));
            }
        }
    }
    out
}

struct Styles {
    title: Format,
    sub: Format,
    head: Format,
    head_num: Format,
    text: Format,
    group: Format,
    bold: Format,
    note: Format,
    input: Format,
    wrap: Format,
}

struct Writer<'a> {
    books: &'a Books,
    pack: &'a Pack,
    draft: bool,
    papers: &'a [Paper<'a>],
    results: Results,
    /// True while the set in rupees is written.
    full: bool,
    tb: Vec<WtbRow>,
    /// Cells outside the statements that must equal the engine: sheet, row, column, value.
    expected: Vec<(String, u32, u16, f64)>,
    cells: HashMap<String, [Cell; 2]>,
    ledger_row: HashMap<i64, u32>,
    fact_row: HashMap<String, u32>,
    tables: HashMap<String, u32>,
    /// Lines that count shares and are not amounts.
    counts: HashSet<String>,
    st: Styles,
}

fn base() -> Format {
    Format::new().set_font_name("Arial").set_font_size(12)
}

/// Excel allows two conditions in a format, so the Indian grouping is picked by sign.
fn amount(value: Paise, unit: Unit, look: &Look) -> String {
    let shown = value / unit.rupees() / 100;
    let z = ["0", "0.0", "0.00"][look.decimals.min(2) as usize];
    let (open, close) = if look.minus { ("-", "") } else { ("(", ")") };
    let nil = if look.zero { z } else { "\"-\"" };
    if shown.abs() < 100_000 || unit == Unit::Million {
        format!("#,##{z};{open}#,##{z}{close};{nil}")
    } else if value > 0 {
        format!("[>=10000000]##\\,##\\,##\\,##{z};[>=100000]##\\,##\\,##{z};#,##{z}")
    } else {
        format!("[<=-10000000]{open}##\\,##\\,##\\,##{z}{close};[<=-100000]{open}##\\,##\\,##{z}{close};#,##{z}")
    }
}

fn col_name(c: u16) -> String {
    rust_xlsxwriter::utility::column_number_to_name(c)
}

impl<'a> Writer<'a> {
    fn new(books: &'a Books, pack: &'a Pack, draft: bool, papers: &'a [Paper<'a>], results: Results) -> Self {
        let st = Styles {
            title: base().set_font_size(14).set_bold(),
            sub: base().set_font_color("6B5E66"),
            head: base().set_bold().set_border_bottom(FormatBorder::Medium).set_text_wrap().set_align(FormatAlign::Bottom),
            head_num: base().set_bold().set_border_bottom(FormatBorder::Medium).set_text_wrap().set_align(FormatAlign::Right),
            text: base().set_text_wrap().set_align(FormatAlign::Top),
            group: base().set_bold(),
            bold: base().set_bold().set_text_wrap(),
            note: base().set_align(FormatAlign::Center).set_align(FormatAlign::Top),
            input: base().set_background_color("FFFAE8"),
            wrap: base().set_text_wrap().set_align(FormatAlign::Top),
        };
        Writer {
            books,
            pack,
            draft,
            papers,
            results,
            full: false,
            tb: wtb::rows(books),
            expected: Vec::new(),
            cells: HashMap::new(),
            ledger_row: HashMap::new(),
            fact_row: HashMap::new(),
            tables: HashMap::new(),
            counts: HashSet::new(),
            st,
        }
    }

    fn unit(&self) -> Unit {
        if self.full {
            Unit::Rupee
        } else {
            self.books.unit
        }
    }
    fn sheet(&self, name: &str) -> String {
        if self.full && IN_RUPEES.contains(&name) {
            format!("{name}{RUPEES}")
        } else {
            name.into()
        }
    }
    /// In the set in rupees every figure is the rounded cell times the divisor, so the two sets cannot part.
    fn linked(&self, l: &Line, y: usize, sheet: &str) -> Option<String> {
        if !self.full {
            return self.line_formula(l, y, sheet);
        }
        self.pack.values.get(&l.key)?[y]?;
        let c = &self.cells[&l.key][y];
        let times = if self.counts.contains(&l.key) { "" } else { "*Divisor" };
        Some(format!("={}!{}{}{times}", c.sheet, col_name(c.col), c.row + 1))
    }

    fn year(&self, back: i32) -> i32 {
        self.books.year_end - back
    }

    fn header(&self, ws: &mut Worksheet, title: &str, unit: bool) -> Result<(), XlsxError> {
        ws.write_formula_with_format(0, 0, self.formula(ws, 0, 0, "=UPPER(Cover!$B$3)"), &self.st.title)?;
        ws.write_with_format(1, 0, title, &self.st.title)?;
        if unit {
            ws.write_with_format(2, 0, format!("Amounts in {}, unless stated otherwise", self.unit().label()), &self.st.sub)?;
        }
        ws.set_screen_gridlines(false);
        ws.set_paper_size(9);
        ws.set_print_fit_to_pages(1, 0);
        ws.set_header(if self.draft { "&R&\"Arial,Regular\"&10Draft, not signed" } else { "" });
        ws.set_footer("&L&\"Arial,Regular\"&10&A&R&\"Arial,Regular\"&10Page &P of &N");
        Ok(())
    }

    fn formula(&self, ws: &Worksheet, row: u32, col: u16, text: &str) -> Formula {
        let f = Formula::new(text);
        match self.results.get(&(ws.name(), row, col)) {
            Some(v) => f.set_result(v),
            None => f,
        }
    }

    /// Decides where every line sits before anything is written, because lines refer to lines on later sheets.
    fn place(&mut self) {
        let pack = self.pack;
        let put = |cells: &mut HashMap<String, [Cell; 2]>, sheet: &'static str, lines: &[Line], top: u32| -> u32 {
            for (i, l) in lines.iter().enumerate() {
                let row = top + i as u32;
                cells.insert(l.key.clone(), [Cell { sheet, row, col: 2 }, Cell { sheet, row, col: 3 }]);
            }
            top + lines.len() as u32
        };
        put(&mut self.cells, "BS", &pack.bs.lines, 5);
        let end = put(&mut self.cells, "PL", &pack.pl.lines, 5);
        put(&mut self.cells, "PL", &pack.oci.lines, end + 2);
        put(&mut self.cells, "CFS", &pack.cfs.lines, 5);
        put(&mut self.cells, "PL_118", &pack.pl118.lines, 5);
        put(&mut self.cells, "PL_118_Reco", &pack.recon.lines, 5);
        let mut row = NOTES_TOP;
        for n in &pack.notes {
            row = put(&mut self.cells, "Notes", &n.lines, row + 1) + 1;
            for t in shown(n) {
                // A title, the column heads, then the rows.
                self.tables.insert(t.id.clone(), row);
                for (r, i, line, count) in t.rows.iter().enumerate().flat_map(|(r, x)| figures(x).map(move |(i, l, c)| (r, i, l, c))) {
                    let cell = Cell { sheet: "Notes", row: row + 2 + r as u32, col: 2 + i as u16 };
                    self.cells.insert(line.key.clone(), [cell.clone(), cell]);
                    if count {
                        self.counts.insert(line.key.clone());
                    }
                }
                row += 3 + t.rows.len() as u32;
            }
        }
        // Changes in equity is a grid: components across, movements down, one block for each year.
        let mut col = 0;
        for l in &pack.soce.lines {
            if l.kind == RowKind::Group {
                col += 1;
                continue;
            }
            let r = EQUITY_ROWS.iter().position(|(r, _)| l.key.ends_with(&format!(".{r}"))).expect("equity row") as u32;
            self.cells.insert(l.key.clone(), [Cell { sheet: "SOCE", row: 6 + r, col }, Cell { sheet: "SOCE", row: 15 + r, col }]);
        }
        for (i, l) in self.tb.iter().enumerate() {
            if let Some(id) = l.id {
                self.ledger_row.insert(id, TB_TOP + i as u32);
            }
        }
        let mut row = 4;
        for s in [&pack.cfs, &pack.soce] {
            for l in s.lines.iter().filter(|l| l.py_fact) {
                self.fact_row.insert(format!("py:{}", l.key), row);
                row += 1;
            }
        }
        for (key, _) in more_facts(pack) {
            self.fact_row.insert(key, row);
            row += 1;
        }
        for k in ["eps.shares.cy", "eps.shares.py", "eps.dilutive.cy", "eps.dilutive.py"] {
            self.fact_row.insert(k.into(), row);
            row += 1;
        }
    }

    fn cell_ref(&self, key: &str, year: usize, from: &str) -> String {
        let c = &self.cells[key][year];
        let at = format!("{}{}", col_name(c.col), c.row + 1);
        let sheet = self.sheet(c.sheet);
        if sheet == from {
            at
        } else {
            format!("{sheet}!{at}")
        }
    }

    /// The formula for one line and year. `None` when last year is not known.
    fn line_formula(&self, l: &Line, y: usize, sheet: &str) -> Option<String> {
        self.pack.values.get(&l.key)?[y]?;
        if y == 1 && l.py_fact {
            return Some(format!("=Facts!$C${}/Divisor", self.fact_row[&format!("py:{}", l.key)] + 1));
        }
        let (mut raw, mut refs) = (String::new(), String::new());
        for t in &l.terms {
            let sign = |k: i64| if k < 0 { "-" } else { "+" };
            match t {
                Term::Code { code, prev, k } => {
                    let c = if y + *prev as usize == 0 { "CY" } else { "PY" };
                    let s = sign(*k);
                    raw += &format!("{s}SUMIFS(TB_{c},TB_CODE,\"{code}\")");
                }
                // The ledger as the client's file has it, before our entries.
                Term::Ledger { id, k } => {
                    let r = self.ledger_row[id] + 1;
                    raw +=
                        &if y == 0 { format!("{}(Trial_Balance!$K${r}+Trial_Balance!$R${r}-Trial_Balance!$S${r})", sign(*k)) } else { format!("{}Trial_Balance!$T${r}", sign(*k)) };
                }
                Term::Item { id, prev, k } => raw += &format!("{}Trial_Balance!${}${}", sign(*k), ["N", "O"][y + *prev as usize], self.ledger_row[id] + 1),
                Term::Line { key, prev, k } => refs += &format!("{}{}", sign(*k), self.cell_ref(key, y + *prev as usize, sheet)),
                Term::Fact { cy, py, k, .. } => {
                    let key = if y == 0 { cy } else { py };
                    // A cell of a note table is typed where it stands. Other facts have a row on the Facts sheet.
                    raw += &match self.fact_row.get(key) {
                        Some(r) => format!("{}Facts!$C${}", sign(*k), r + 1),
                        None => self.typed(&l.key, self.books.amount_fact(key).unwrap_or(0) * k),
                    };
                }
                Term::Fixed { amount } => raw += &self.typed(&l.key, *amount),
                Term::Part { of, by, k } => refs += &format!("{}{}/{by}", sign(*k), self.cell_ref(of, y, sheet)),
                Term::Mean { a, b, k } => refs += &format!("{}({}+{})/2", sign(*k), self.cell_ref(a, y, sheet), self.cell_ref(b, y, sheet)),
                Term::Reclass if y == 0 => raw += &format!("+SUMIFS(RC_AMOUNT,RC_TO,\"{0}\")-SUMIFS(RC_AMOUNT,RC_FROM,\"{0}\")", l.label),
                Term::Reclass => {}
            }
        }
        if self.counts.contains(&l.key) && !raw.is_empty() {
            return Some(format!("={}{refs}", raw.strip_prefix('+').unwrap_or(&raw)));
        }
        let trim = |s: &str| s.strip_prefix('+').unwrap_or(s).to_string();
        Some(match (raw.is_empty(), refs.is_empty()) {
            (true, true) => "=0".into(),
            (true, false) => format!("={}", trim(&refs)),
            (false, true) => format!("=({})/Divisor", trim(&raw)),
            (false, false) => format!("=({})/Divisor{refs}", trim(&raw)),
        })
    }

    /// A figure a person entered, in rupees, or a number of shares.
    fn typed(&self, key: &str, v: i64) -> String {
        if self.counts.contains(key) {
            format!("{v:+}")
        } else {
            format!("{}{}.{:02}", if v < 0 { "-" } else { "+" }, v.abs() / 100, v.abs() % 100)
        }
    }

    fn figure(&self, kind: RowKind, value: Paise) -> Format {
        let f = base().set_num_format(amount(value, self.unit(), &self.books.look)).set_align(FormatAlign::Top);
        match kind {
            RowKind::Subtotal => f.set_bold().set_border_top(FormatBorder::Thin),
            RowKind::Total => f.set_bold().set_border_top(FormatBorder::Thin).set_border_bottom(FormatBorder::Double),
            _ => f,
        }
    }

    fn statement(&self, ws: &mut Worksheet, s: &Sheet) -> Result<(), XlsxError> {
        let name = ws.name();
        for l in &s.lines {
            let row = self.cells[&l.key][0].row;
            let heading = matches!(l.kind, RowKind::Section | RowKind::Group);
            ws.write_with_format(row, 0, &l.label, if heading || l.kind != RowKind::Line { &self.st.bold } else { &self.st.text })?;
            if l.label.chars().count() > 58 {
                ws.set_row_height(row, 32)?;
            }
            if heading {
                continue;
            }
            if let Some(n) = l.note {
                ws.write_with_format(row, 1, n, &self.st.note)?;
            }
            let v = self.pack.values[&l.key];
            for (y, amount) in v.iter().enumerate() {
                let col = 2 + y as u16;
                match self.linked(l, y, &name) {
                    Some(f) => ws.write_formula_with_format(row, col, self.formula(ws, row, col, &f), &self.figure(l.kind, amount.unwrap_or(0)))?,
                    None => ws.write_with_format(row, col, "not given", &base().set_italic().set_font_color("A86400").set_align(FormatAlign::Right))?,
                };
            }
            let nil = v[0].unwrap_or(0) == 0 && v[1].unwrap_or(0) == 0;
            if nil && l.kind == RowKind::Line && s.id == "cf" {
                ws.set_row_hidden(row)?;
            }
        }
        Ok(())
    }

    fn columns(&self, ws: &mut Worksheet, row: u32, as_at: bool) -> Result<(), XlsxError> {
        ws.set_column_width(0, 62)?;
        ws.set_column_width(1, 8)?;
        ws.set_column_width_pixels(2, 170)?;
        ws.set_column_width_pixels(3, 170)?;
        ws.write_with_format(row, 0, "Particulars", &self.st.head)?;
        ws.write_with_format(row, 1, "Note", &self.st.head)?;
        for y in 0..2 {
            let label = if as_at { format!("As at\n31 March {}", self.year(y)) } else { format!("Year ended\n31 March {}", self.year(y)) };
            ws.write_with_format(row, 2 + y as u16, label, &self.st.head_num)?;
        }
        ws.set_row_height(row, 34)?;
        Ok(())
    }

    /// The notes that belong under a statement, then the space for signatures. What is printed ends there.
    fn sign_block(&self, ws: &mut Worksheet, mut row: u32, last_col: u16) -> Result<(), XlsxError> {
        let exact = self.unit() == Unit::Rupee && self.books.look.decimals == 2;
        let notes: Vec<String> = self.books.footnotes().into_iter().chain(self.books.with_notes(self.pack)).filter(|t| !(exact && t.starts_with("Figures are rounded"))).collect();
        for t in &notes {
            // Across the sheet, so that a long line is not cut where the page ends.
            ws.merge_range(row, 0, row, 3, t, &self.st.sub.clone().set_text_wrap().set_align(FormatAlign::Top))?;
            ws.set_row_height(row, (t.chars().count() / 105 + 1) as f64 * 15.0)?;
            row += 1;
        }
        row += u32::from(!notes.is_empty());
        for texts in self.books.signatures() {
            for (col, text) in [0, 2].into_iter().zip(texts) {
                if !text.is_empty() {
                    ws.write_with_format(row, col, text, &self.st.sub)?;
                }
            }
            row += 1;
        }
        ws.set_print_area(0, 0, row, last_col)?;
        Ok(())
    }

    fn write(&mut self) -> Result<Vec<u8>, XlsxError> {
        self.place();
        let (b, p) = (self.books, self.pack);
        let mut wb = new_book();
        let year = b.year_end;

        let mut ws = Worksheet::new();
        ws.set_name("Cover")?;
        ws.set_screen_gridlines(false);
        ws.set_column_width(0, 34)?;
        ws.set_column_width(1, 70)?;
        ws.set_paper_size(9).set_print_fit_to_pages(1, 1).set_print_area(0, 0, 14, 1)?;
        ws.write_with_format(0, 0, "Financial statements, linked workbook", &self.st.title)?;
        for (r, l, v) in [
            (2, if b.format.is_company() { "Company" } else { "Entity" }, b.company.clone()),
            (3, "Year ended", format!("31 March {year}")),
            (
                4,
                "Framework",
                match b.format {
                    finstruct_engine::Format::Div2 if b.new_format_applies() => "Ind AS, with Ind AS 118 (draft). Division II for comparison".into(),
                    finstruct_engine::Format::Div2 => "Ind AS, Schedule III Division II".into(),
                    f => format!("Accounting Standards, {}", f.name()),
                },
            ),
            (5, "Amounts in", b.unit.label().into()),
            (7, "Status", if self.draft { "Draft, not signed" } else { "Signed off and locked in FinStruct" }.into()),
        ] {
            ws.write_with_format(r, 0, l, &self.st.sub)?;
            ws.write_with_format(r, 1, v, &self.st.bold)?;
        }
        ws.write_with_format(6, 0, "Divisor (rupees in one unit)", &self.st.sub)?;
        ws.write_with_format(6, 1, b.unit.rupees() as f64, &base().set_align(FormatAlign::Left))?;
        for (i, t) in [
            "How the sheets connect",
            "Trial_Balance holds the ledgers and their mapping, Entries the adjustments. Notes add them by Schedule III head.",
            "BS and PL read the notes, and the other statements read the same sheets. Change a figure or a mapping and every statement follows.",
            "Yellow cells may be typed in. Every other figure is a formula. Sheets whose name ends in _Rupees give the same statements in rupees.",
            "PL_118 is the Ind AS 118 format, not for issue. PL_118_Reco reconciles it with PL for both years.",
        ]
        .iter()
        .take(if p.pl118.lines.is_empty() { 4 } else { 5 })
        .enumerate()
        {
            ws.merge_range(9 + i as u32, 0, 9 + i as u32, 1, t, if i == 0 { &self.st.group } else { &self.st.wrap })?;
            if i == 2 {
                ws.set_row_height(11, 32)?;
            }
        }
        wb.push_worksheet(ws);
        wb.define_name("Divisor", "=Cover!$B$7")?;

        for full in [false, true] {
            self.full = full;
            let mut ws = Worksheet::new();
            ws.set_name(self.sheet("BS"))?;
            self.header(&mut ws, &b.titled(&format!("Balance Sheet as at 31 March {year}")), true)?;
            self.columns(&mut ws, 4, true)?;
            self.statement(&mut ws, &p.bs)?;
            self.sign_block(&mut ws, 5 + p.bs.lines.len() as u32 + 2, 3)?;
            ws.set_print_fit_to_pages(1, 1);
            wb.push_worksheet(ws);

            let mut ws = Worksheet::new();
            ws.set_name(self.sheet("PL"))?;
            self.header(&mut ws, &b.titled(&format!("{} for the year ended 31 March {year}", b.result_title())), true)?;
            self.columns(&mut ws, 4, false)?;
            self.statement(&mut ws, &p.pl)?;
            if !p.oci.lines.is_empty() {
                ws.write_with_format(5 + p.pl.lines.len() as u32 + 1, 0, "Other comprehensive income", &self.st.group)?;
                self.statement(&mut ws, &p.oci)?;
            }
            let row = 5 + (p.pl.lines.len() + p.oci.lines.len()) as u32 + 3;
            let eps = [("Basic", p.eps.basic), ("Diluted", p.eps.diluted)];
            let eps = if b.format.is_company() { &eps[..] } else { &[] };
            if !eps.is_empty() {
                ws.write_with_format(row, 0, "Earnings per equity share (₹)", &self.st.group)?;
            }
            for (i, (label, v)) in eps.iter().enumerate() {
                let r = row + 1 + i as u32;
                ws.write_with_format(r, 0, *label, &self.st.text)?;
                for (y, value) in v.iter().enumerate() {
                    let col = 2 + y as u16;
                    if value.is_none() {
                        ws.write_with_format(r, col, "not given", &base().set_italic().set_font_color("A86400").set_align(FormatAlign::Right))?;
                        continue;
                    }
                    let suffix = ["cy", "py"][y];
                    let shares = format!("Facts!$C${}", self.fact_row[&format!("eps.shares.{suffix}")] + 1);
                    let extra = format!("Facts!$C${}", self.fact_row[&format!("eps.dilutive.{suffix}")] + 1);
                    let pat = format!("PL!{}{}", col_name(self.cells["pl.pat"][y].col), self.cells["pl.pat"][y].row + 1);
                    let basic = format!("ROUND({pat}*Divisor/{shares},2)");
                    let f = if i == 0 {
                        format!("={basic}")
                    } else {
                        format!("=IF({basic}<0,MIN({basic},ROUND({pat}*Divisor/({shares}+{extra}),2)),ROUND({pat}*Divisor/({shares}+{extra}),2))")
                    };
                    ws.write_formula_with_format(r, col, self.formula(&ws, r, col, &f), &base().set_num_format("#,##0.00;(#,##0.00)"))?;
                }
            }
            self.sign_block(&mut ws, if eps.is_empty() { row - 1 } else { row + 5 }, 3)?;
            ws.set_print_fit_to_pages(1, 1);
            wb.push_worksheet(ws);

            if !p.soce.lines.is_empty() {
                wb.push_worksheet(self.equity()?);
            }

            let mut ws = Worksheet::new();
            ws.set_name(self.sheet("CFS"))?;
            self.header(&mut ws, &format!("{} for the year ended 31 March {year} (indirect method)", p.cfs.title), true)?;
            self.columns(&mut ws, 4, false)?;
            self.statement(&mut ws, &p.cfs)?;
            self.sign_block(&mut ws, 5 + p.cfs.lines.len() as u32 + 2, 3)?;
            ws.set_print_fit_to_pages(1, 1);
            if !p.cfs.lines.is_empty() {
                wb.push_worksheet(ws);
            }

            wb.push_worksheet(self.notes()?);
        }
        self.full = false;
        if let Some(ws) = self.policies()? {
            wb.push_worksheet(ws);
        }
        if !p.pl118.lines.is_empty() {
            self.new_format(&mut wb)?;
        }
        self.data_sheets(&mut wb)?;
        for i in 0..self.papers.len() {
            let ws = self.paper(i)?;
            wb.push_worksheet(ws);
        }
        wb.push_worksheet(self.checks()?);
        wb.save_to_buffer()
    }

    /// The Ind AS 118 statement and its reconciliation with Division II.
    fn new_format(&self, wb: &mut Workbook) -> Result<(), XlsxError> {
        let (b, p) = (self.books, self.pack);
        let year = b.year_end;
        let mut ws = Worksheet::new();
        ws.set_name("PL_118")?;
        self.header(
            &mut ws,
            &format!("Statement of Profit or Loss for the year ended 31 March {year}, Ind AS 118 ({}not for issue)", if b.new_format_applies() { "draft, " } else { "preview, " }),
            true,
        )?;
        self.columns(&mut ws, 4, false)?;
        self.statement(&mut ws, &p.pl118)?;
        let mut row = moved_top(p) - 2;
        ws.write_with_format(row, 0, "What moved between the two formats, this year", &self.st.title)?;
        ws.write_with_format(row + 1, 0, "Ledger", &self.st.head)?;
        ws.write_with_format(row + 1, 1, "", &self.st.head)?;
        ws.write_with_format(row + 1, 2, "Amount", &self.st.head_num)?;
        ws.write_with_format(row + 1, 3, "Ind AS 118", &self.st.head_num)?;
        row += 2;
        for m in &p.moved {
            ws.write_with_format(row, 0, format!("{} (was {})", m.ledger, m.from), &self.st.text)?;
            let mut f: String = m.id.map(|id| format!("-Trial_Balance!$N${}", self.ledger_row[&id] + 1)).unwrap_or_default();
            for i in m.entries.iter().filter(|_| m.id.is_none()) {
                f += &format!("-Entries!$E${}", 5 + i);
            }
            ws.write_formula_with_format(row, 2, self.formula(&ws, row, 2, &format!("=({f})/Divisor")), &self.figure(RowKind::Line, m.amount))?;
            ws.write_with_format(row, 3, format!("{:?}", m.to).replace("IncomeTaxes", "Income taxes"), &base().set_align(FormatAlign::Right))?;
            row += 1;
        }
        ws.set_print_area(0, 0, row, 3)?;
        wb.push_worksheet(ws);

        let mut ws = Worksheet::new();
        ws.set_name("PL_118_Reco")?;
        self.header(&mut ws, &format!("Division II reconciled with Ind AS 118, years ended 31 March {year} and {}", year - 1), true)?;
        self.columns(&mut ws, 4, false)?;
        self.statement(&mut ws, &p.recon)?;
        ws.set_print_area(0, 0, 5 + p.recon.lines.len() as u32, 3)?;
        wb.push_worksheet(ws);
        Ok(())
    }

    fn equity(&self) -> Result<Worksheet, XlsxError> {
        let mut ws = Worksheet::new();
        ws.set_name(self.sheet("SOCE"))?;
        self.header(&mut ws, &self.books.titled(&format!("Statement of Changes in Equity for the year ended 31 March {}", self.books.year_end)), true)?;
        ws.set_landscape();
        ws.set_print_fit_to_pages(1, 1);
        ws.set_column_width(0, 46)?;
        let s = &self.pack.soce;
        for (y, top) in [(0usize, 4u32), (1, 13)] {
            ws.write_with_format(top, 0, format!("Year ended 31 March {}", self.year(y as i32)), &self.st.group)?;
            ws.write_with_format(top + 1, 0, "Particulars", &self.st.head)?;
            ws.set_row_height(top + 1, 66)?;
            let mut col = 0;
            for l in &s.lines {
                if l.kind == RowKind::Group {
                    col += 1;
                    ws.set_column_width_pixels(col, 150)?;
                    ws.write_with_format(top + 1, col, l.label.split(" (").next().unwrap_or(&l.label), &self.st.head_num)?;
                    continue;
                }
                let c = &self.cells[&l.key][y];
                let close = l.key.ends_with(".close");
                if col == 1 {
                    ws.write_with_format(c.row, 0, &l.label, if close { &self.st.bold } else { &self.st.text })?;
                    ws.set_row_height(c.row, 32)?;
                }
                let kind = if close { RowKind::Total } else { RowKind::Line };
                match self.linked(l, y, "SOCE") {
                    Some(f) => ws.write_formula_with_format(c.row, c.col, self.formula(&ws, c.row, c.col, &f), &self.figure(kind, self.pack.values[&l.key][y].unwrap_or(0)))?,
                    None => ws.write_with_format(c.row, c.col, "not given", &base().set_italic().set_font_color("A86400").set_align(FormatAlign::Right))?,
                };
            }
        }
        self.sign_block(&mut ws, 23, s.lines.iter().filter(|l| l.kind == RowKind::Group).count().max(3) as u16)?;
        Ok(ws)
    }

    fn notes(&self) -> Result<Worksheet, XlsxError> {
        let mut ws = Worksheet::new();
        ws.set_name(self.sheet("Notes"))?;
        self.header(&mut ws, &self.books.titled(&format!("Notes to the financial statements for the year ended 31 March {}", self.books.year_end)), true)?;
        self.columns(&mut ws, 4, true)?;
        let cols = 2 + self.pack.notes.iter().flat_map(shown).map(|t| t.cols.len()).max().unwrap_or(0) as u16;
        for c in 4..cols {
            ws.set_column_width_pixels(c, 130)?;
        }
        ws.set_landscape();
        ws.set_repeat_rows(0, 4)?;
        self.fact_note(&mut ws, 5, "note.corporate", "1. Corporate information")?;
        self.fact_note(
            &mut ws,
            8,
            "note.policies",
            if self.books.format == finstruct_engine::Format::Div2 { "2. Material accounting policies" } else { "2. Significant accounting policies" },
        )?;
        let mut last = NOTES_TOP;
        for n in &self.pack.notes {
            let row = self.cells[&n.lines[0].key][0].row;
            ws.write_with_format(row - 1, 0, format!("{}. {}", n.note.unwrap_or(0), n.title), &self.st.group)?;
            if n.title == finstruct_engine::CONTINGENT {
                last = self.fact_note(&mut ws, row - 1, "note.contingent", &format!("{}. {}", n.note.unwrap_or(0), n.title))?;
                continue;
            }
            self.statement(&mut ws, n)?;
            last = row + n.lines.len() as u32 + 1;
            for t in shown(n) {
                last = self.table(&mut ws, t)?;
            }
        }
        for (key, title) in [("note.shares", "Equity share capital: rights attached to the shares"), ("note.contingent", "Contingent liabilities and commitments")] {
            if key == "note.shares" && !self.books.format.is_company() || key == "note.contingent" && self.books.new_layout() {
                continue;
            }
            last = self.fact_note(&mut ws, last, key, title)?;
        }
        ws.set_print_area(0, 0, last, cols.max(4) - 1)?;
        Ok(ws)
    }

    /// One table of a note. Yellow cells were typed by a person; the rest are formulas. Returns the row after it.
    fn table(&self, ws: &mut Worksheet, t: &Table) -> Result<u32, XlsxError> {
        let top = self.tables[&t.id];
        ws.write_with_format(top, 0, &t.title, &self.st.bold)?;
        ws.write_with_format(top + 1, 0, "Particulars", &self.st.head)?;
        ws.write_with_format(top + 1, 1, "", &self.st.head)?;
        ws.set_row_height(top + 1, 34)?;
        for (i, c) in t.cols.iter().enumerate() {
            let words = t.rows.iter().any(|r| matches!(r.cells.get(i), Some(TableCell::Text { .. } | TableCell::Words { .. })));
            ws.write_with_format(top + 1, 2 + i as u16, c, if words { &self.st.head } else { &self.st.head_num })?;
        }
        let asked = base().set_italic().set_font_color("A86400").set_align(FormatAlign::Right).set_background_color("FFFAE8");
        for (r, row) in t.rows.iter().enumerate() {
            let at = top + 2 + r as u32;
            ws.write_string_with_format(at, 0, &row.label, if row.kind == RowKind::Line { &self.st.text } else { &self.st.bold })?;
            for (i, c) in row.cells.iter().enumerate() {
                let col = 2 + i as u16;
                match c {
                    TableCell::Blank => {}
                    TableCell::Text { text } => {
                        ws.write_string_with_format(at, col, text, &self.st.wrap)?;
                    }
                    TableCell::Words { text, need, .. } => {
                        let style = self.st.wrap.clone().set_background_color("FFFAE8");
                        ws.write_string_with_format(at, col, text.as_deref().unwrap_or(if *need { "To be filled" } else { "" }), &style)?;
                    }
                    TableCell::Calc { how, text } if text != "–" => {
                        let here = self.sheet("Notes");
                        let of = |k: &str| self.cell_ref(k, 0, &here);
                        let beside = |c: u16| format!("{}{}", col_name(col - c), at + 1);
                        let (f, style) = match how {
                            How::Share { over, under } => (format!("IF({1}=0,\"n/a\",{0}/{1})", of(over), of(under)), "#,##0.00%"),
                            How::Times { over, under } => (format!("IF({1}=0,\"n/a\",{0}/{1})", of(over), of(under)), "#,##0.00"),
                            How::Each { over, under, basic } => {
                                let scale = if self.full { "" } else { "*Divisor" };
                                let per = |n: &str| format!("ROUND({}{scale}/{},2)", of(over), of(n));
                                let v = per(under);
                                let v = basic.as_ref().map_or(v.clone(), |b| format!("IF({v}<0,MIN({v},{}),{v})", per(b)));
                                (format!("IF({}=0,\"n/a\",{v})", of(under)), "#,##0.00;(#,##0.00)")
                            }
                            How::Change { now, was } => (format!("IF({1}=0,\"n/a\",({0}-{1})/{1})", of(now), of(was)), "#,##0.00%"),
                            How::Drift => (format!("IFERROR(({0}-{1})/{1},\"n/a\")", beside(2), beside(1)), "#,##0.00%"),
                        };
                        ws.write_formula_with_format(at, col, self.formula(ws, at, col, &format!("={f}")), &base().set_num_format(style).set_align(FormatAlign::Right))?;
                    }
                    TableCell::Calc { .. } => {
                        ws.write_with_format(at, col, "To be filled", &base().set_align(FormatAlign::Right))?;
                    }
                    TableCell::Figure { line, count, fact } => match self.linked(line, 0, "Notes") {
                        Some(f) => {
                            let v = self.pack.values[&line.key][0].unwrap_or(0);
                            let mut style = if *count {
                                self.figure(row.kind, 0).set_num_format(amount(v * 100, Unit::Rupee, &Look { decimals: 0, ..self.books.look.clone() }))
                            } else {
                                self.figure(row.kind, v)
                            };
                            if fact.is_some() || line.terms.iter().any(|t| matches!(t, Term::Fixed { .. })) {
                                style = style.set_background_color("FFFAE8");
                            }
                            ws.write_formula_with_format(at, col, self.formula(ws, at, col, &f), &style)?;
                        }
                        None => {
                            ws.write_with_format(at, col, "To be filled", &asked)?;
                        }
                    },
                }
            }
        }
        Ok(top + 3 + t.rows.len() as u32)
    }

    /// A note that a person gave in words or amounts. Returns the row after it.
    /// The accounting policies by subject, one below the other. A single cell could not show them all.
    fn policies(&self) -> Result<Option<Worksheet>, XlsxError> {
        let Some(text) = self.books.facts.get("note.policies").filter(|t| t.contains("**")) else { return Ok(None) };
        let mut ws = Worksheet::new();
        // One column can not be split over pages: it has the width of the paper.
        ws.set_name("Policies")?.set_column_width(0, 88)?;
        ws.write_with_format(0, 0, &self.books.company, &self.st.bold)?;
        ws.write_with_format(1, 0, "Accounting policies", &self.st.bold)?;
        ws.set_paper_size(9).set_print_fit_to_pages(1, 0).set_repeat_rows(0, 1)?.set_print_area(0, 0, text.lines().count() as u32 + 3, 0)?;
        ws.set_footer("&L&\"Arial,Regular\"&10&A&R&\"Arial,Regular\"&10Page &P of &N");
        for (i, l) in text.lines().enumerate() {
            let row = i as u32 + 3;
            match l.strip_prefix("**").and_then(|l| l.strip_suffix("**")) {
                Some(title) => ws.write_with_format(row, 0, title, &self.st.group)?,
                None => ws.write_with_format(row, 0, l, &self.st.wrap)?.set_row_height(row, (l.chars().count() / 84 + 1) as f64 * 16.0)?,
            };
        }
        Ok(Some(ws))
    }
    fn fact_note(&self, ws: &mut Worksheet, mut last: u32, key: &str, title: &str) -> Result<u32, XlsxError> {
        ws.write_with_format(last, 0, title, &self.st.group)?;
        last += 1;
        match self.books.facts.get(key) {
            None => {
                ws.write_with_format(last, 0, "Not given", &base().set_italic().set_font_color("A86400"))?;
            }
            Some(v) if v.contains("**") => {
                ws.write_with_format(last, 0, "On the sheet Policies", &base().set_italic())?;
            }
            Some(v) => {
                let lines: usize = v.lines().map(|l| l.chars().count() / 95 + 1).sum();
                ws.merge_range(last, 0, last, 3, v, &self.st.wrap)?;
                ws.set_row_height(last, (lines as f64 * 16.0).min(400.0))?;
            }
        }
        Ok(last + 2)
    }

    fn data_sheets(&self, wb: &mut Workbook) -> Result<(), XlsxError> {
        let b = self.books;
        let num = |v: Paise, input: bool| {
            let f = base().set_num_format(amount(v, Unit::Rupee, &Look::default()));
            if input {
                f.set_background_color("FFFAE8")
            } else {
                f
            }
        };
        self.trial_balance(wb)?;

        // Entries
        let mut ws = Worksheet::new();
        ws.set_name("Entries")?;
        self.header(&mut ws, "Posted entries, in rupees (debit positive, credit in brackets)", false)?;
        for (c, (h, w)) in
            [("Code", 12.0), ("Entry", 9.0), ("Ledger", 58.0), ("Narration", 60.0), ("This year", 26.0), ("Last year", 26.0), ("Row on Trial_Balance", 16.0)].iter().enumerate()
        {
            ws.write_with_format(3, c as u16, *h, if c > 3 { &self.st.head_num } else { &self.st.head })?;
            ws.set_column_width(c as u16, *w)?;
        }
        let mut r = 4;
        for e in &b.entries {
            for l in &e.lines {
                ws.write_with_format(r, 0, &l.code, &self.st.input)?;
                ws.write_with_format(r, 1, format!("E-{:02}", e.no), &self.st.input)?;
                ws.write_string_with_format(r, 2, &l.name, &self.st.input)?;
                ws.write_string_with_format(r, 3, &e.narration, &self.st.input)?;
                ws.write_with_format(r, 4, l.cy as f64 / 100.0, &num(l.cy, true))?;
                ws.write_with_format(r, 5, l.py as f64 / 100.0, &num(l.py, true))?;
                let at = self.tb.iter().position(|t| t.name == l.name && t.code == l.code).unwrap_or(0) as u32;
                ws.write_with_format(r, 6, TB_TOP + at + 1, &self.st.input)?;
                r += 1;
            }
        }
        let end = r + SPARE as u32;
        for r in r..end {
            for c in 0..7 {
                ws.write_blank(r, c, &self.st.input)?;
            }
        }
        ws.set_landscape().set_repeat_rows(3, 3)?.set_print_area(0, 0, end - SPARE as u32, 6)?;
        ws.set_freeze_panes(4, 0)?;
        wb.push_worksheet(ws);
        for (n, c) in [("EN_CY", "E"), ("EN_PY", "F"), ("EN_ROW", "G")] {
            wb.define_name(n, &format!("=Entries!${c}$5:${c}${end}"))?;
        }

        // Cash flow reclassifications
        let mut ws = Worksheet::new();
        ws.set_name("CFS_Reclass")?;
        self.header(&mut ws, "Non-cash items and moves within the cash flow, in rupees ", false)?;
        for (c, (h, w)) in [("Description", 56.0), ("From line", 56.0), ("To line", 56.0), ("Amount", 24.0), ("Reason", 50.0)].iter().enumerate() {
            ws.write_with_format(3, c as u16, *h, if c == 3 { &self.st.head_num } else { &self.st.head })?;
            ws.set_column_width(c as u16, *w)?;
        }
        let caption = |k: &str| self.pack.cfs.get(k).map_or(k.to_string(), |l| l.label.clone());
        for i in 0..b.reclass.len() + SPARE {
            let r = 4 + i as u32;
            if let Some(x) = b.reclass.get(i) {
                ws.write_string_with_format(r, 0, &x.description, &self.st.input)?;
                ws.write_with_format(r, 1, caption(&x.from_line), &self.st.input)?;
                ws.write_with_format(r, 2, caption(&x.to_line), &self.st.input)?;
                ws.write_with_format(r, 3, x.amount as f64 / 100.0, &num(x.amount, true))?;
                ws.write_string_with_format(r, 4, &x.reason, &self.st.input)?;
            } else {
                for c in 0..5 {
                    ws.write_blank(r, c, &self.st.input)?;
                }
            }
        }
        ws.set_landscape().set_repeat_rows(3, 3)?.set_print_area(0, 0, 4 + b.reclass.len() as u32, 4)?;
        wb.push_worksheet(ws);
        let end = 4 + b.reclass.len() + SPARE;
        for (n, c) in [("RC_FROM", "B"), ("RC_TO", "C"), ("RC_AMOUNT", "D")] {
            wb.define_name(n, &format!("=CFS_Reclass!${c}$5:${c}${end}"))?;
        }

        // Facts
        let mut ws = Worksheet::new();
        ws.set_name("Facts")?;
        self.header(&mut ws, "Facts entered by a person: last year's amounts in rupees, and share counts", false)?;
        for (c, (h, w)) in [("Statement", 34.0), ("Fact", 74.0), ("Answer", 28.0)].iter().enumerate() {
            ws.write_with_format(3, c as u16, *h, if c == 2 { &self.st.head_num } else { &self.st.head })?;
            ws.set_column_width(c as u16, *w)?;
        }
        for s in [&self.pack.cfs, &self.pack.soce] {
            let mut head = "";
            for l in &s.lines {
                if l.kind == RowKind::Group {
                    head = &l.label;
                }
                let Some(r) = self.fact_row.get(&format!("py:{}", l.key)).copied().filter(|_| l.py_fact) else { continue };
                ws.write_with_format(r, 0, if s.id == "cf" { "Cash flow, last year" } else { "Equity, opening last year" }, &base())?;
                ws.write_with_format(r, 1, if s.id == "cf" { &l.label } else { head }, &base())?;
                match b.amount_fact(&format!("py:{}", l.key)) {
                    Some(v) => ws.write_with_format(r, 2, v as f64 / 100.0, &num(v, true))?,
                    None => ws.write_blank(r, 2, &self.st.input)?,
                };
            }
        }
        for (key, label) in more_facts(self.pack) {
            let r = self.fact_row[&key];
            ws.write_with_format(r, 0, "Equity and other comprehensive income", &base())?;
            ws.write_with_format(r, 1, label, &base())?;
            match b.amount_fact(&key) {
                Some(v) => ws.write_with_format(r, 2, v as f64 / 100.0, &num(v, true))?,
                None => ws.write_blank(r, 2, &self.st.input)?,
            };
        }
        for (k, label) in [
            ("eps.shares.cy", "Weighted average equity shares, this year"),
            ("eps.shares.py", "Weighted average equity shares, last year"),
            ("eps.dilutive.cy", "Potential equity shares, this year"),
            ("eps.dilutive.py", "Potential equity shares, last year"),
        ] {
            if !b.format.is_company() {
                break;
            }
            let r = self.fact_row[k];
            ws.write_with_format(r, 0, "Earnings per share", &base())?;
            ws.write_with_format(r, 1, label, &base())?;
            match b.facts.get(k).and_then(|v| v.parse::<f64>().ok()) {
                Some(v) => ws.write_with_format(r, 2, v, &self.st.input.clone().set_num_format("#,##0"))?,
                None => ws.write_blank(r, 2, &self.st.input)?,
            };
        }
        ws.set_repeat_rows(3, 3)?.set_print_area(0, 0, self.fact_row.values().copied().max().unwrap_or(3) + 1, 2)?;
        wb.push_worksheet(ws);
        Ok(())
    }

    fn checks(&self) -> Result<Worksheet, XlsxError> {
        let mut ws = Worksheet::new();
        ws.set_name("Checks")?;
        self.header(&mut ws, "Checks: every difference must be nil", false)?;
        ws.set_column_width(0, 70)?;
        for (c, h) in ["Check", "This year", "Last year", "Result"].iter().enumerate() {
            ws.write_with_format(3, c as u16, *h, if c == 0 { &self.st.head } else { &self.st.head_num })?;
            if c > 0 {
                ws.set_column_width(c as u16, 20)?;
            }
        }
        let r = |k: &str, y: usize| self.cell_ref(k, y, "Checks");
        let cash: Vec<String> = Master::of(self.books.format).statement("BS").filter(|m| m.is_cash()).map(|m| m.code.clone()).collect();
        let cash = |c: &str| cash.iter().map(|k| format!("SUMIFS(TB_{c},TB_CODE,\"{k}\")")).collect::<Vec<_>>().join("+");
        let adds = |y: usize| EQUITY_ROWS.iter().map(|(k, _)| format!("{}{}", if *k == "close" { "-" } else { "+" }, r(&format!("soce.total.{k}"), y))).collect::<String>();
        let with = |on: bool, f: &dyn Fn(usize) -> String, last: bool| on.then(|| (f(0), last.then(|| f(1))));
        let (soce, cfs) = (!self.pack.soce.lines.is_empty(), !self.pack.cfs.lines.is_empty());
        let last = self.pack.py("soce.total.close").is_some();
        // The label, the difference in both years where last year is known, and how far the accepted trial balance difference may carry.
        let unit = self.books.unit.rupees() as f64;
        let rows: Vec<(&str, String, Option<String>, f64)> = [
            ("Trial balance sums to zero", with(true, &|y| ["SUM(TB_CY)", "SUM(TB_PY)"][y].into(), true), 1.0),
            ("Entries are balanced", with(true, &|y| ["SUM(EN_CY)", "SUM(EN_PY)"][y].into(), true), 0.0),
            ("Total assets less total equity and liabilities", with(true, &|y| format!("{}-{}", r("bs.assets", y), r("bs.el", y)), true), 1.0 / unit),
            ("Profit in the current format less profit in Ind AS 118", with(!self.pack.pl118.lines.is_empty(), &|y| format!("{}-{}", r("pl.pat", y), r("p118.pat", y)), true), 0.0),
            ("Changes in equity less equity in the balance sheet", with(soce, &|y| format!("{}-{}", r("soce.total.close", y), r("bs.equity", y)), last), 0.0),
            ("Cash flow less cash and bank", with(cfs, &|y| format!("{}-({})/Divisor", r("cf.close", y), cash(["CY", "PY"][y])), self.pack.py("cf.close").is_some()), 2.0 / unit),
            ("Total equity: the rows less the closing balance", with(soce, &adds, last), 0.0),
        ]
        .into_iter()
        .filter_map(|(label, f, carry)| f.map(|(cy, py)| (label, cy, py, carry)))
        .collect();
        for (i, (label, cy, py, carry)) in rows.iter().enumerate() {
            let row = 4 + i as u32;
            let x = row + 1;
            ws.write_with_format(row, 0, *label, &self.st.text)?;
            ws.write_formula_with_format(row, 1, self.formula(&ws, row, 1, &format!("=ROUND({},2)", cy.trim_start_matches('+'))), &self.figure(RowKind::Line, 0))?;
            match py {
                Some(f) => ws.write_formula_with_format(row, 2, self.formula(&ws, row, 2, &format!("=ROUND({},2)", f.trim_start_matches('+'))), &self.figure(RowKind::Line, 0))?,
                None => ws.write_with_format(row, 2, "not given", &base().set_italic().set_font_color("A86400").set_align(FormatAlign::Right))?,
            };
            // The trial balance, the balance sheet and the cash flow may carry the difference the office accepted.
            let allowed = self.books.tolerance as f64 / 100.0 * carry;
            let result = if allowed > 0.0 {
                format!("=IF(AND(B{x}=0,N(C{x})=0),\"OK\",IF(AND(ABS(B{x})<={allowed}+0.005,ABS(N(C{x}))<={allowed}+0.005),\"WITHIN TOLERANCE\",\"CHECK\"))")
            } else {
                format!("=IF(AND(B{x}=0,N(C{x})=0),\"OK\",\"CHECK\")")
            };
            ws.write_formula_with_format(row, 3, self.formula(&ws, row, 3, &result), &base().set_bold().set_align(FormatAlign::Right))?;
        }
        ws.set_print_area(0, 0, 4 + rows.len() as u32, 3)?;
        Ok(ws)
    }
}
