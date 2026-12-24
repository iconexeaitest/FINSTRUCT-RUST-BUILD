//! Ledger names as sets of plain words, so that "Trade Receivables (Note 7)" and "trade receivable" compare equal.

const SKIP: [&str; 21] = ["of", "and", "the", "on", "for", "to", "in", "from", "a", "an", "at", "ltd", "pvt", "limited", "note", "fy", "being", "all", "classes", "net", "block"];

/// Words in order, without plurals, joining words, note references and numbers.
pub fn words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut raw: Vec<String> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    let mut i = 0;
    while i + 1 < raw.len() {
        let joined = match (raw[i].as_str(), raw[i + 1].as_str()) {
            ("non", n @ ("current" | "operating")) => Some(format!("non{n}")),
            ("long", "term") => Some("longterm".into()),
            ("short", "term") => Some("shortterm".into()),
            // "Diesel for generator" is fuel, "Diesel generator" is a machine.
            ("diesel", "for") => Some("dieselfor".into()),
            ("co", "operative") => Some("cooperative".into()),
            _ => None,
        };
        if let Some(j) = joined {
            raw[i] = j;
            raw.remove(i + 1);
        }
        i += 1;
    }
    raw.iter().flat_map(|w| full(w)).filter(|w| !SKIP.contains(&w.as_str()) && !w.chars().all(|c| c.is_ascii_digit())).map(|w| singular(&w)).collect()
}

/// Short forms that offices type in ledger names. One that can stand for two things is left as it is.
fn full(w: &str) -> Vec<String> {
    let words: &[&str] = match w {
        "accum" | "acc" | "accu" => &["accumulated"],
        "adv" => &["advance"],
        "bldg" | "bldgs" => &["building"],
        "cap" => &["capital"],
        "chgs" | "chrgs" => &["charge"],
        "contbn" | "contrib" | "contr" => &["contribution"],
        "crs" => &["creditor"],
        "cust" => &["customer"],
        "depn" | "deprn" | "depre" => &["depreciation"],
        "cwip" => &["capital", "work", "progress"],
        "dieselfor" => &["diesel", "fuel"],
        "dir" => &["director"],
        "disc" => &["discount"],
        "div" => &["dividend"],
        "drs" => &["debtor"],
        "elec" => &["electrical"],
        "equip" | "eqpt" => &["equipment"],
        "exp" | "exps" => &["expense"],
        "fd" | "fdr" => &["fixed", "deposit"],
        "fg" => &["finished", "goods"],
        "furn" => &["furniture"],
        "ins" => &["insurance"],
        "int" | "intt" => &["interest"],
        "mach" | "machy" => &["machinery"],
        "maint" => &["maintenance"],
        "mf" => &["mutual", "fund"],
        "mgmt" => &["management"],
        "misc" => &["miscellaneous"],
        "prof" => &["professional"],
        "prov" => &["provision"],
        "recd" => &["received"],
        "rm" => &["raw", "material"],
        "stationary" => &["stationery"],
        "tel" => &["telephone"],
        "tl" => &["term", "loan"],
        "wip" => &["work", "progress"],
        w => return vec![w.into()],
    };
    words.iter().map(|w| w.to_string()).collect()
}

pub(crate) fn singular(w: &str) -> String {
    match w {
        "software" | "gst" | "less" | "cess" | "loss" | "gross" | "business" | "goods" | "canvas" | "gas" | "premises" | "bonus" | "surplus" => return w.into(),
        "losses" => return "loss".into(),
        "traveling" => return "travelling".into(),
        "amortization" => return "amortisation".into(),
        "taxes" => return "tax".into(),
        "machineries" => return "machinery".into(),
        "stocks" => return "stock".into(),
        _ => {}
    }
    if let Some(stem) = w.strip_suffix("ies").filter(|s| s.len() > 2) {
        return format!("{stem}y");
    }
    match w.strip_suffix('s') {
        Some(stem) if w.len() > 3 && !stem.ends_with('s') && !stem.ends_with('u') && !stem.ends_with('i') => stem.into(),
        _ => w.into(),
    }
}

/// The name reduced to one line, for exact comparison.
pub fn key(text: &str) -> String {
    words(text).join(" ")
}

/// Share of words two names have in common, 0 to 100.
pub fn similar(a: &[String], b: &[String]) -> u32 {
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let common = a.iter().filter(|w| b.contains(w)).count();
    (200 * common / (a.len() + b.len())).min(100) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_reduce_to_words() {
        assert_eq!(key("Lease liabilities - non current (Note 16)"), "lease liability noncurrent");
        assert_eq!(key("Salaries, wages and bonus"), "salary wage bonus");
        assert_eq!(key("Loss on sale of goods"), "loss sale goods");
        assert_eq!(similar(&words("Trade receivables"), &words("Trade receivable")), 100);
    }
}
