//! Reads a fixed asset register kept in Excel, one row an asset, into the rows of two workings: depreciation in the
//! books and depreciation for income tax. It takes what was typed and works nothing out from the register's own
//! results, except the capitalised cost and the residual value of each asset. Ledgers are left for a person to choose.
use crate::calc::{day, number, serial, show_day, ONE};
use crate::money::{parse_amount, show, Paise};
use crate::tb::{sheets, Cells};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

type Row = BTreeMap<String, String>;

#[derive(Debug, Default, Serialize)]
pub struct Register {
    /// Rows of the table `register` of the working `fa`.
    pub assets: Vec<Row>,
    /// Rows of the table `blocks` of the working `itdep`.
    pub blocks: Vec<Row>,
    /// What was left out or needs a look.
    pub notes: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Life {
    pub name: String,
    pub group: String,
    pub years: u32,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Block {
    pub name: String,
    pub what: String,
    pub rate: String,
}
/// Useful lives and tax blocks to choose from.
#[derive(Debug, Serialize, Deserialize)]
pub struct Lists {
    pub source: String,
    pub lives: Vec<Life>,
    pub blocks: Vec<Block>,
}

pub fn lists() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/ASSETS.json")).expect("ASSETS.json"))
}

/// Column, and the headings it goes by. The first list that matches wins, and a heading is used once.
const COLUMNS: [(&str, &[&str]); 17] = [
    ("id", &["asset id", "asset code", "asset no", "asset number", "tag no"]),
    ("name", &["asset name description", "asset name", "description of asset", "asset description", "name of asset", "asset", "description", "particulars"]),
    ("category", &["asset type category", "asset category", "asset class", "class of asset", "category", "asset type"]),
    ("block", &["it category label", "it block", "block of assets", "income tax block", "block"]),
    ("bought", &["date of acquisition", "acquisition date", "date of purchase", "purchase date"]),
    ("used", &["date put to use", "put to use date", "put to use", "put to use on", "date of put to use"]),
    ("cost", &["capitalised cost", "capitalized cost", "cost", "original cost", "gross block", "total asset cost"]),
    ("residual", &["residual value max 5", "residual value", "salvage value", "scrap value", "residual value user input"]),
    ("sold", &["disposal sale date", "date of sale", "sale date", "disposal date", "date of disposal"]),
    ("price", &["disposal sale value", "sale value", "sale price", "sale proceeds", "disposal value"]),
    ("life", &["useful life sch ii yrs", "useful life", "useful life yrs", "useful life years", "life in years", "life"]),
    ("tax_rate", &["it wdv rate", "it rate", "income tax rate"]),
    ("method", &["method sch ii", "method", "depreciation method"]),
    ("shift", &["shift"]),
    ("open_dep", &["opg acc depn sch ii", "opening accumulated depreciation", "opening acc depreciation", "opening depreciation", "opg acc depn"]),
    ("wdv", &["opening wdv it act", "opening wdv", "it opening wdv", "opening wdv income tax"]),
    ("status", &["asset status", "status"]),
];

fn norm(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn columns(row: &[String]) -> BTreeMap<&'static str, usize> {
    let heads: Vec<String> = row.iter().map(|c| norm(c)).collect();
    let mut out = BTreeMap::new();
    for (key, names) in COLUMNS {
        if let Some(i) = names.iter().find_map(|n| heads.iter().enumerate().position(|(i, h)| h == n && !out.values().any(|v| *v == i))) {
            out.insert(key, i);
        }
    }
    out
}

/// A day number, or a date as text.
fn date(t: &str) -> Result<Option<i64>, String> {
    let t = t.trim();
    if t.is_empty() {
        return Ok(None);
    }
    match t.split('.').next().unwrap_or("").parse::<i64>() {
        Ok(n) if (32_874..80_000).contains(&n) && !t.contains(['-', '/']) => Ok(Some(n)),
        _ => day(t.split([' ', 'T']).next().unwrap_or("")).map(Some),
    }
}

fn money(p: Paise) -> String {
    if p == 0 {
        String::new()
    } else {
        show(p)
    }
}

/// A share of 1 or of 100, as per cent.
fn percent(t: &str) -> Result<String, String> {
    if t.trim().is_empty() {
        return Ok(String::new());
    }
    let n = number(t.trim().trim_end_matches('%'))?;
    // 1 is 100 per cent only where the whole column is written as fractions, which is how Excel stores it.
    let n = if n <= ONE && !t.contains('%') { n * 100 } else { n };
    Ok(plain(n))
}
fn plain(n: i128) -> String {
    let frac = format!("{:09}", n % ONE);
    let frac = frac[..6].trim_end_matches('0');
    format!("{}{}{frac}", n / ONE, if frac.is_empty() { "" } else { "." })
}

/// Reads the register for the year that ends on 31 March of `year`.
pub fn read(bytes: &[u8], file_name: &str, year: i32) -> Result<Register, String> {
    let all = sheets(bytes, file_name)?;
    let best = |rows: &Cells| rows.iter().take(15).enumerate().map(|(i, r)| (i, columns(r))).max_by_key(|(i, c)| (c.len(), std::cmp::Reverse(*i)));
    let found = all.iter().filter_map(|(n, rows)| best(rows).map(|(h, c)| (n, rows, h, c))).max_by_key(|x| x.3.len());
    let Some((_, rows, head, cols)) = found.filter(|f| f.3.contains_key("name") && f.3.contains_key("cost") && (f.3.contains_key("used") || f.3.contains_key("bought"))) else {
        return Err("No asset register was found. It needs a row of headings with the asset name, its cost and the date it was put to use".into());
    };
    let (start, end) = (serial(i64::from(year) - 1, 4, 1), serial(i64::from(year), 3, 31));
    let mut out = Register::default();
    // Block: rate, opening value, full, half, sale, assets left.
    let mut blocks: BTreeMap<String, (String, [Paise; 4], usize)> = BTreeMap::new();
    for r in rows.iter().skip(head + 1) {
        let at = |k: &str| cols.get(k).and_then(|i| r.get(*i)).map(|s| s.trim()).unwrap_or("");
        let name = [at("id"), at("name")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        // The row of column numbers below the headings, blank rows and totals.
        if at("name").is_empty() || at("name").parse::<f64>().is_ok() || norm(at("name")).starts_with("total") {
            continue;
        }
        let paise = |k: &str| if at(k).is_empty() { Ok(0) } else { parse_amount(at(k)).map_err(|e| format!("{name}: {e}")) };
        let day = |k: &str| date(at(k)).map_err(|e| format!("{name}: {e}"));
        let (cost, open_dep, wdv, price) = (paise("cost")?, paise("open_dep")?, paise("wdv")?, paise("price")?);
        if cost == 0 && wdv == 0 {
            continue;
        }
        let (bought, sold) = (day("bought")?, day("sold")?);
        let used = day("used")?.or(bought);
        if sold.is_some_and(|d| d < start) {
            out.notes.push(format!("{name} was sold before the year and is left out"));
            continue;
        }
        if sold.is_some_and(|d| d > end) {
            out.notes.push(format!("{name} was sold after the year, so it is shown as held"));
        }
        let sold = sold.filter(|d| *d <= end);
        if sold.is_none() && ["disposed", "sold", "scrapped", "written off"].contains(&norm(at("status")).as_str()) {
            out.notes.push(format!("{name} is marked {} but has no date of sale in the year. Check it", at("status").to_lowercase()));
        }
        let Some(used) = used else {
            return Err(format!("{name}: write the date it was put to use"));
        };
        if bought.unwrap_or(used) > end {
            out.notes.push(format!("{name} was bought after the year and is left out"));
            continue;
        }
        if used > end {
            out.notes.push(format!("{name} was not put to use by the end of the year, so it has no charge. It belongs in capital work-in-progress"));
            continue;
        }
        let new = used.max(bought.unwrap_or(used)) >= start && open_dep == 0;
        let mut row = Row::new();
        let mut put = |k: &str, v: String| {
            if !v.is_empty() {
                row.insert(k.into(), v);
            }
        };
        put("name", name.clone());
        put("category", at("category").into());
        put("kind", if norm(at("category")).contains("intangible") { "Intangible" } else { "Tangible" }.into());
        if new {
            put("add", money(cost));
            put("add_date", show_day(used));
        } else {
            put("open_cost", money(cost));
            put("open_dep", money(open_dep));
        }
        if let Some(d) = sold {
            put("sale", money(cost));
            put("sale_dep", money(open_dep));
            put("sale_date", show_day(d));
            put("price", money(price));
        }
        put("method", if norm(at("method")).contains("wdv") || norm(at("method")).contains("written") { "WDV" } else { "SLM" }.into());
        put("life", at("life").strip_suffix(".00").unwrap_or(at("life")).into());
        if cost > 0 && cols.contains_key("residual") {
            put("residual", plain(i128::from(paise("residual")?) * 100 * ONE / i128::from(cost)));
        }
        if let Some(s) = ["Double", "Triple"].into_iter().find(|s| norm(at("shift")).starts_with(&s.to_lowercase())) {
            put("shift", s.into());
        }
        out.assets.push(row);
        if at("block").is_empty() {
            continue;
        }
        let rate = percent(at("tax_rate")).map_err(|e| format!("{name}: {e}"))?;
        let b = blocks.entry(at("block").into()).or_insert_with(|| (rate, [0; 4], 0));
        // The half rate is for an asset bought in the year and used for less than 180 days, the first and last day counted.
        let bought_now = bought.unwrap_or(used) >= start;
        match () {
            _ if wdv != 0 || !new => b.1[0] += wdv,
            _ if bought_now && end - used + 1 < 180 => b.1[2] += cost,
            _ => b.1[1] += cost,
        }
        if sold.is_some() {
            b.1[3] += price;
        } else {
            b.2 += 1;
        }
    }
    if out.assets.is_empty() {
        return Err("The register has headings but no asset with a cost".into());
    }
    if !cols.contains_key("open_dep") {
        out.notes.push("The register has no column for opening depreciation. Fill it in".into());
    }
    for (name, (rate, [open, full, half, sale], left)) in blocks {
        let mut row = Row::from([("name".into(), name.clone()), ("rate".into(), rate)]);
        for (k, v) in [("open", open), ("add_full", full), ("add_half", half), ("sale", sale)] {
            if v != 0 {
                row.insert(k.into(), show(v));
            }
        }
        if left == 0 {
            row.insert("empty".into(), "Yes".into());
            out.notes.push(format!("No asset is left in the block {name}, so it has no depreciation and the balance is a capital gain or loss"));
        }
        out.blocks.push(row);
    }
    Ok(out)
}
