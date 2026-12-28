//! A balance sheet or profit and loss as another program prepared it. It is used to compare, never as a source of figures.
use finstruct_engine::{money::parse_amount, Paise};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub label: String,
    pub depth: u32,
    /// Has rows under it, or is a total.
    pub total: bool,
    pub amount: Paise,
}

pub(crate) const NAMES: [&str; 5] = ["account_name", "name", "label", "title", "total_label"];

pub(crate) fn text(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v.get(k)?.as_str().map(str::trim).filter(|s| !s.is_empty())).map(Into::into)
}

/// A figure from JSON, taken from its digits and never through binary fractions.
pub(crate) fn figure(v: &Value) -> Option<Result<Paise, String>> {
    match v {
        Value::Number(n) => {
            // JSON writers print 1234.1 as 1234.0999999999999 at times; two places are what the books hold.
            let s = n.to_string();
            Some(parse_amount(&s).or_else(|e| n.as_f64().map(|f| format!("{f:.2}")).ok_or(e).and_then(|s| parse_amount(&s))))
        }
        Value::String(s) if !s.trim().is_empty() => Some(parse_amount(s)),
        _ => None,
    }
}

/// Walks nested report JSON. A node with a name and a figure is a row, whatever the lists are called.
pub fn from_json(v: &Value) -> Result<Vec<Row>, String> {
    fn walk(v: &Value, depth: u32, out: &mut Vec<Row>) -> Result<(), String> {
        match v {
            Value::Array(a) => a.iter().try_for_each(|x| walk(x, depth, out)),
            Value::Object(o) => {
                let kids = o.values().any(|x| x.as_array().is_some_and(|a| a.iter().any(Value::is_object)));
                let label = text(v, &NAMES);
                let amount = ["total", "amount", "balance", "closing_balance"].iter().find_map(|k| figure(v.get(k)?));
                let mut next = depth;
                if let (Some(label), Some(amount)) = (label, amount) {
                    let amount = amount.map_err(|e| format!("\"{label}\": {e}"))?;
                    out.push(Row { label, depth, total: kids, amount });
                    next += 1;
                }
                o.values().filter(|x| x.is_array() || x.is_object()).try_for_each(|x| walk(x, next, out))
            }
            _ => Ok(()),
        }
    }
    let mut out = Vec::new();
    walk(v, 0, &mut out)?;
    if out.is_empty() {
        return Err("The report came back empty, or in a layout this version does not know".into());
    }
    Ok(out)
}

/// Reads a report exported to Excel or CSV: the first words in a row, and the first figure after them.
pub fn from_file(bytes: &[u8], name: &str) -> Result<Vec<Row>, String> {
    crate::unpacks(bytes)?;
    let cells: Vec<Vec<String>> = if bytes.starts_with(b"PK") || name.to_lowercase().ends_with(".xls") {
        use calamine::{Data, Reader};
        let mut book = calamine::open_workbook_auto_from_rs(std::io::Cursor::new(bytes.to_vec())).map_err(|e| format!("The workbook could not be read: {e}"))?;
        let sheet = book.worksheet_range_at(0).ok_or("The workbook has no sheets")?.map_err(|e| e.to_string())?;
        sheet
            .rows()
            .map(|r| {
                r.iter()
                    .map(|c| match c {
                        Data::Empty => String::new(),
                        Data::Float(f) => format!("{f:.2}"),
                        o => o.to_string(),
                    })
                    .collect()
            })
            .collect()
    } else {
        let text = String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string();
        csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(text.as_bytes())
            .records()
            .map(|r| r.map(|r| r.iter().map(Into::into).collect()).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?
    };
    let mut out = Vec::new();
    for row in &cells {
        let Some(at) = row.iter().position(|c| c.chars().any(char::is_alphabetic)) else { continue };
        let Some(amount) = row[at + 1..].iter().filter(|c| c.chars().any(|c| c.is_ascii_digit())).find_map(|c| parse_amount(c).ok().filter(|_| c.contains('.') || c.contains(',')))
        else {
            continue;
        };
        let label = row[at].trim().to_string();
        let total = label.to_lowercase().starts_with("total");
        out.push(Row { depth: at as u32, total, label, amount });
    }
    if out.is_empty() {
        return Err("No line with a caption and a figure was found in the file".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn nested_json_becomes_rows() {
        let v = json!({"code": 0, "page_context": {"page": 1}, "balance_sheet": [{"name": "Assets", "total": 150.5, "account_transactions": [{"name": "Cash", "total": 100.25}, {"name": "Bank", "total": "50.25"}]}]});
        let r = from_json(&v).unwrap();
        assert_eq!(
            r.iter().map(|r| (r.label.as_str(), r.depth, r.total, r.amount)).collect::<Vec<_>>(),
            [("Assets", 0, true, 15_050), ("Cash", 1, false, 10_025), ("Bank", 1, false, 5_025)]
        );
        assert!(from_json(&json!({"code": 0})).is_err());
    }
    #[test]
    fn exported_file_becomes_rows() {
        let r = from_file(b"ABC Limited,,\nAs at 31 Mar 2026,,\nTrade receivables,11,\"1,090.00\"\nTotal,,\"2,000.50\"\n", "bs.csv").unwrap();
        assert_eq!(r, [Row { label: "Trade receivables".into(), depth: 0, total: false, amount: 109_000 }, Row { label: "Total".into(), depth: 0, total: true, amount: 200_050 }]);
    }
}
