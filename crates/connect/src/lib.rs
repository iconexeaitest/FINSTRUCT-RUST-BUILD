//! Direct connections to the client's books. They only read: nothing here can change a company in Tally or Zoho.
//! What comes back passes the same checks as a file (`finstruct_engine::tb::accept`).
pub mod pages;
pub mod report;
pub mod tally;
pub mod zoho;

use finstruct_engine::Paise;

/// The most that a file may hold once it is unpacked. A trial balance of 100,000 ledgers takes a tenth of it.
const UNPACKED: u64 = 200 * 1024 * 1024;

/// Stops a small file that unpacks to a huge one before a reader takes it into memory. The bytes are counted as they
/// come out, because the sizes that a file states can be false. A file that is not a zip passes.
pub fn unpacks(bytes: &[u8]) -> Result<(), String> {
    use std::io::Read;
    let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else { return Ok(()) };
    let mut left = UNPACKED + 1;
    for i in 0..z.len() {
        let part = z.by_index(i).map_err(|e| format!("The workbook could not be read: {e}"))?;
        left -= std::io::copy(&mut part.take(left), &mut std::io::sink()).map_err(|e| format!("The workbook could not be read: {e}"))?;
        if left == 0 {
            return Err("This file unpacks to more than 200 MB, so it was not opened. Save the trial balance alone in a new workbook".into());
        }
    }
    Ok(())
}

/// One ledger as the books hold it, debit positive.
#[derive(Clone, Debug, PartialEq)]
pub struct Balance {
    pub name: String,
    /// Group, nearest first: "Chennai debtors > Sundry Debtors".
    pub group: Option<String>,
    pub amount: Paise,
    /// Opening balance, debits and credits of the year, where the books give them.
    pub moves: Option<[Paise; 3]>,
}

/// Joins two years into one trial balance. A ledger is matched by name and group, in order where both repeat.
pub fn two_years(this: Vec<Balance>, last: Option<Vec<Balance>>, source: &str, tolerance: Paise) -> Result<finstruct_engine::tb::TbFile, Vec<String>> {
    use finstruct_engine::tb::{accept, TbFile, TbRow};
    let has_py = last.is_some();
    if let Some(l) = &last {
        let moved = this.iter().filter(|b| b.amount != 0).count();
        if moved > 0 && *l == this {
            return Err(vec![format!("{source} gave the same balances for both years, so it did not follow the dates. Nothing was imported")]);
        }
    }
    let mut out = TbFile { has_py, columns: vec![("Source".into(), source.into())], ..Default::default() };
    let mut waiting: Vec<Option<Balance>> = last.unwrap_or_default().into_iter().map(Some).collect();
    let mut take =
        |b: &Balance| waiting.iter_mut().find(|w| w.as_ref().is_some_and(|w| w.name == b.name && w.group == b.group)).and_then(Option::take).map(|w| w.amount).unwrap_or(0);
    let mut nil = 0;
    let mut push = |out: &mut TbFile, b: Balance, cy: Paise, py: Paise| {
        if cy == 0 && py == 0 && b.moves.is_none_or(|m| m == [0; 3]) {
            nil += 1;
        } else {
            out.rows.push(TbRow { name: b.name, cy, py, group: b.group, open: b.moves.map(|m| m[0]), dr: b.moves.map(|m| m[1]), cr: b.moves.map(|m| m[2]), ..Default::default() });
        }
    };
    for b in this {
        let py = take(&b);
        let cy = b.amount;
        push(&mut out, b, cy, py);
    }
    // In last year's books only.
    for b in waiting.into_iter().flatten() {
        let py = b.amount;
        push(&mut out, Balance { moves: None, ..b }, 0, py);
    }
    if nil > 0 {
        out.left_out.push(format!("{nil} ledgers with no balance in either year"));
    }
    accept(out, Vec::new(), tolerance)
}

/// The financial year ending on 31 March of `year`, as (first day, last day).
pub fn year_dates(year_end: i32) -> (String, String) {
    (format!("{}-04-01", year_end - 1), format!("{year_end}-03-31"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(name: &str, amount: i64) -> Balance {
        Balance { name: name.into(), group: None, amount, moves: None }
    }
    #[test]
    fn years_join_by_ledger() {
        let t = two_years(vec![b("Cash", 5), b("Capital", -5), b("Old", 0)], Some(vec![b("Capital", -7), b("Loan", 7), b("Old", 0)]), "Tally", 0).unwrap();
        let got: Vec<_> = t.rows.iter().map(|r| (r.name.as_str(), r.cy, r.py)).collect();
        assert_eq!(got, [("Cash", 5, 0), ("Capital", -5, -7), ("Loan", 0, 7)]);
        assert!(t.left_out[0].starts_with("1 ledger"));
    }
    #[test]
    fn a_source_that_ignores_the_dates_is_refused() {
        let v = || vec![b("Cash", 5), b("Capital", -5)];
        assert!(two_years(v(), Some(v()), "Tally", 0).unwrap_err()[0].contains("did not follow the dates"));
        assert!(two_years(vec![b("Cash", 5)], None, "Tally", 0).unwrap_err()[0].contains("sum to zero"));
    }
}
