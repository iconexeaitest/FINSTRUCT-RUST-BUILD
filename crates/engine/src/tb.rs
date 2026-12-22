//! Reading a trial balance. A file is refused unless every amount is readable and both years sum to zero,
//! or are out by no more than the office's tolerance. An accepted difference is noted, never spread.
use crate::money::{parse_amount, show, Paise};
use calamine::{Data, Reader};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TbRow {
    pub name: String,
    pub cy: Paise,
    pub py: Paise,
    /// Schedule III code, when the client's file carries one.
    pub code: Option<String>,
    /// Group or account type the ledger sits under in the client's books.
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct TbFile {
    pub rows: Vec<TbRow>,
    pub columns: Vec<(String, String)>,
    pub left_out: Vec<String>,
    pub notes: Vec<String>,
    pub has_py: bool,
}

/// The largest difference an office may choose to accept: ₹ 3.
pub const MAX_TOLERANCE: Paise = 300;

#[derive(Default)]
struct Columns {
    name: Option<usize>,
    code: Option<usize>,
    cy: Option<usize>,
    py: Option<usize>,
    debit: Option<usize>,
    credit: Option<usize>,
    py_debit: Option<usize>,
    py_credit: Option<usize>,
    group: Option<usize>,
    /// A finer group beside the account type.
    sub_group: Option<usize>,
}

fn norm(s: &str) -> String {
    s.trim_start_matches('\u{feff}').to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

const DEBIT: [&str; 6] = ["closing debit", "debit", "dr", "closing dr", "debit balance", "net debit"];
const CREDIT: [&str; 6] = ["closing credit", "credit", "cr", "closing cr", "credit balance", "net credit"];

fn find_columns(row: &[String]) -> Columns {
    let mut c = Columns::default();
    for (i, cell) in row.iter().enumerate() {
        let n = norm(cell);
        let any = |list: &[&str]| list.contains(&n.as_str());
        // "Previous debit", "Credit last year" and the like: the same words with last year's in front or behind.
        let last = ["previous year", "last year", "prior year", "prev year", "previous", "prior", "py"].iter().find_map(|w| n.strip_prefix(w).or(n.strip_suffix(w))).map(str::trim);
        let slot = if any(&[
            "name as per books",
            "name as per books tb",
            "ledger",
            "ledger name",
            "account",
            "account name",
            "accountname",
            "particulars",
            "name",
            "name of ledger",
            "name of the ledger",
        ]) {
            &mut c.name
        } else if any(&["ref code", "refcode", "schedule iii code", "code"]) {
            &mut c.code
        } else if any(&["group", "parent", "parent group", "primary group", "under", "account type", "accounttype", "ledger group"]) {
            &mut c.group
        } else if any(&["sub type", "subtype", "sub group", "account sub type"]) {
            &mut c.sub_group
        } else if any(&["prev year figure", "previous year", "prev year", "last year", "py", "previous year figure", "closing py", "final closing py", "prior year"]) {
            &mut c.py
        } else if last.is_some_and(|l| DEBIT.contains(&l)) {
            &mut c.py_debit
        } else if last.is_some_and(|l| CREDIT.contains(&l)) {
            &mut c.py_credit
        } else if any(&["final closing cy", "final closing", "closing balance", "closing", "closing cy", "cy", "current year", "this year", "balance", "amount"]) {
            &mut c.cy
        } else if any(&DEBIT) {
            &mut c.debit
        } else if any(&CREDIT) {
            &mut c.credit
        } else {
            continue;
        };
        slot.get_or_insert(i);
    }
    c
}

impl Columns {
    fn usable(&self) -> bool {
        self.name.is_some() && (self.cy.is_some() || (self.debit.is_some() && self.credit.is_some()))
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

fn cells_from_excel(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let mut book = calamine::open_workbook_auto_from_rs(std::io::Cursor::new(bytes.to_vec())).map_err(|e| format!("The workbook could not be read: {e}"))?;
    let names = book.sheet_names().to_vec();
    let mut first = None;
    for name in names {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        let rows: Vec<Vec<String>> = range.rows().map(|r| r.iter().map(cell_text).collect()).collect();
        if rows.iter().take(20).any(|r| find_columns(r).usable()) {
            return Ok(rows);
        }
        first.get_or_insert(rows);
    }
    first.ok_or_else(|| "The workbook has no sheets".into())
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

pub fn read_within(bytes: &[u8], file_name: &str, tolerance: Paise) -> Result<TbFile, Vec<String>> {
    let lower = file_name.to_lowercase();
    let excel = [".xlsx", ".xlsm", ".xls", ".xlsb"].iter().any(|e| lower.ends_with(e)) || bytes.starts_with(b"PK");
    let cells = if excel { cells_from_excel(bytes) } else { cells_from_csv(bytes) }.map_err(|e| vec![e])?;
    let Some((at, cols)) = cells.iter().take(20).enumerate().map(|(i, r)| (i, find_columns(r))).find(|(_, c)| c.usable()) else {
        return Err(vec!["No heading row was found. The file needs a ledger name column and a closing balance column (or debit and credit columns).".into()]);
    };
    let head = &cells[at];
    let title = |i: Option<usize>| i.map(|i| head[i].trim_start_matches('\u{feff}').trim().to_string());
    let pair = cols.py_debit.is_some() && cols.py_credit.is_some();
    let mut out = TbFile { has_py: cols.py.is_some() || pair, ..Default::default() };
    for (what, i) in [
        ("Ledger", cols.name),
        ("This year", cols.cy),
        ("Debit", cols.debit),
        ("Credit", cols.credit),
        ("Last year", cols.py),
        ("Debit last year", cols.py_debit.filter(|_| cols.py.is_none())),
        ("Credit last year", cols.py_credit.filter(|_| cols.py.is_none())),
        ("Code in the file", cols.code),
        ("Group", cols.group),
    ] {
        if what == "Debit" && cols.cy.is_some() || what == "Credit" && cols.cy.is_some() {
            continue;
        }
        if let Some(t) = title(i) {
            out.columns.push((what.into(), t));
        }
    }
    let mut errors = Vec::new();
    for (i, row) in cells.iter().enumerate().skip(at + 1) {
        let cell = |c: Option<usize>| c.and_then(|c| row.get(c)).map(|s| s.trim()).unwrap_or("");
        let name = cell(cols.name).split_whitespace().collect::<Vec<_>>().join(" ");
        let mut amount = |c: Option<usize>| match parse_amount(cell(c)) {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("Row {}: {e}", i + 1));
                0
            }
        };
        let cy = if cols.cy.is_some() { amount(cols.cy) } else { amount(cols.debit).abs() - amount(cols.credit).abs() };
        let py = if cols.py.is_none() && pair { amount(cols.py_debit).abs() - amount(cols.py_credit).abs() } else { amount(cols.py) };
        let n = norm(&name);
        if ["total", "grand total", "totals", "sub total", "subtotal"].contains(&n.as_str()) || n.starts_with("total for ") {
            out.left_out.push(format!("Row {}: {name}", i + 1));
            continue;
        }
        if name.is_empty() {
            if cy != 0 || py != 0 {
                errors.push(format!("Row {}: an amount has no ledger name", i + 1));
            }
            continue;
        }
        let blank = [cols.cy, cols.debit, cols.credit, cols.py, cols.py_debit, cols.py_credit].iter().all(|c| cell(*c).is_empty());
        if blank {
            out.left_out.push(format!("Row {}: {name} (no amount)", i + 1));
            continue;
        }
        let code = Some(cell(cols.code).to_string()).filter(|c| !c.is_empty());
        // The nearest group first, as a sub-group comes from Tally.
        let group = [cols.sub_group, cols.group].iter().map(|c| cell(*c)).filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" > ");
        let group = Some(group).filter(|c| !c.is_empty());
        out.rows.push(TbRow { name, cy, py, code, group });
    }
    accept(out, errors, tolerance)
}

/// The checks every trial balance passes, whether it came from a file or straight from the books.
pub fn accept(mut out: TbFile, mut errors: Vec<String>, tolerance: Paise) -> Result<TbFile, Vec<String>> {
    if out.rows.is_empty() && errors.is_empty() {
        errors.push("The file has no ledgers".into());
    }
    for r in &out.rows {
        if let Some(c) = &r.code {
            if !crate::master::Master::find(c).is_some_and(|l| l.mappable()) {
                errors.push(format!("\"{}\": code {c} is not a line of any format", r.name));
            }
        }
    }
    for (label, total) in [("This year", sum(&out.rows, |r| r.cy)), ("Last year", sum(&out.rows, |r| r.py))] {
        if total.abs() > tolerance.min(MAX_TOLERANCE) {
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
        assert!(at("104", 1_000_000).is_err(), "never more than ₹ 3");
    }
    #[test]
    fn refuses_what_does_not_sum_to_zero_or_cannot_be_read() {
        let e = read(b"Ledger,Closing\nCash,100\nCapital,-99\n", "a.csv").unwrap_err();
        assert!(e[0].contains("does not sum to zero") && e[0].contains("1.00"), "{e:?}");
        assert!(read(b"Ledger,Closing\nCash,abc\n", "a.csv").unwrap_err()[0].contains("Row 2"));
        assert!(read(b"hello", "a.csv").is_err());
        assert!(read(b"", "a.csv").is_err());
        assert!(read(b"PK\x03\x04junk", "a.xlsx").is_err());
        assert!(read(b"Ledger,Closing,Code\nCash,1,XX\nCap,-1,IA_EL001\n", "a.csv").unwrap_err()[0].contains("XX"));
    }
}
