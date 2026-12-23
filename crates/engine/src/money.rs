//! Amounts are whole paise in an `i64`, debit positive and credit negative.

pub type Paise = i64;

/// Largest amount accepted from a file: ₹9,00,000 crore. Leaves room to add ten thousand of them.
pub(crate) const LIMIT: i128 = 9_000_000_000_000_000 / 10;

/// Reads an amount as Indian books write it: `1,23,456.50`, `(500)`, `-500`, `500 Cr`, `₹ 500`, `-` or blank for nil.
pub fn parse_amount(text: &str) -> Result<Paise, String> {
    let mut s = text.trim().replace(['\u{a0}', '\u{2212}'], " ").trim().to_string();
    if text.trim().starts_with('\u{2212}') {
        s.insert(0, '-');
    }
    let lower = s.to_lowercase();
    let mut negative = false;
    let mut side = None;
    for (suffix, credit) in [("cr.", true), ("cr", true), ("dr.", false), ("dr", false)] {
        if lower.ends_with(suffix) {
            side = Some(credit);
            s.truncate(s.len() - suffix.len());
            break;
        }
    }
    s = s.replace(['₹', ',', ' '], "");
    for prefix in ["Rs.", "Rs", "INR"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
        }
    }
    if s.starts_with('(') && s.ends_with(')') {
        negative = true;
        s = s[1..s.len() - 1].to_string();
    }
    if let Some(rest) = s.strip_prefix('-') {
        negative = !negative;
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest.to_string();
    }
    if s.is_empty() {
        return Ok(0);
    }
    let (whole, frac) = s.split_once('.').unwrap_or((&s, ""));
    if !(whole.chars().all(|c| c.is_ascii_digit()) && frac.chars().all(|c| c.is_ascii_digit())) || (whole.is_empty() && frac.is_empty()) {
        return Err(format!("\"{}\" is not an amount", text.trim()));
    }
    if frac.trim_end_matches('0').len() > 2 {
        return Err(format!("\"{}\" has more than two decimals", text.trim()));
    }
    let digits = format!("{whole}{:0<2}", &frac[..frac.len().min(2)]);
    let value: i128 = digits.parse().map_err(|_| format!("\"{}\" is too large", text.trim()))?;
    if value > LIMIT {
        return Err(format!("\"{}\" is too large", text.trim()));
    }
    let mut v = value as i64;
    if negative {
        v = -v;
    }
    match side {
        Some(true) => Ok(-v),
        _ => Ok(v),
    }
}

/// Divides and rounds half away from zero.
pub fn div_round(value: i64, by: i64) -> i64 {
    let (v, b) = (value as i128, by as i128);
    let magnitude = (v.abs() + b.abs() / 2) / b.abs();
    (magnitude * v.signum() * b.signum()) as i64
}

/// Indian grouping with two decimals and brackets for a negative, in rupees.
pub fn show(value: Paise) -> String {
    let abs = value.unsigned_abs();
    let whole = (abs / 100).to_string();
    let grouped = if whole.len() > 3 {
        let (head, tail) = whole.split_at(whole.len() - 3);
        let mut parts: Vec<&str> = Vec::new();
        let mut end = head.len();
        while end > 0 {
            let start = end.saturating_sub(2);
            parts.push(&head[start..end]);
            end = start;
        }
        parts.reverse();
        format!("{},{tail}", parts.join(","))
    } else {
        whole
    };
    let text = format!("{grouped}.{:02}", abs % 100);
    if value < 0 {
        format!("({text})")
    } else {
        text
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Rupee,
    Hundred,
    Thousand,
    Lakh,
    Million,
    Crore,
}

impl Unit {
    pub fn rupees(self) -> i64 {
        match self {
            Unit::Rupee => 1,
            Unit::Hundred => 100,
            Unit::Thousand => 1_000,
            Unit::Lakh => 100_000,
            Unit::Million => 1_000_000,
            Unit::Crore => 10_000_000,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Unit::Rupee => "₹",
            Unit::Hundred => "₹ hundred",
            Unit::Thousand => "₹ thousand",
            Unit::Lakh => "₹ lakh",
            Unit::Million => "₹ million",
            Unit::Crore => "₹ crore",
        }
    }
    /// Schedule III, general instructions: crore needs a total income of ₹100 crore. From there on, hundreds and thousands may not be used.
    pub fn allowed(self, total_income: Paise) -> bool {
        let large = total_income >= 100 * 10_000_000 * 100;
        match self {
            Unit::Crore => large,
            Unit::Hundred | Unit::Thousand => !large,
            _ => true,
        }
    }
    /// The amount in hundredths of the unit, as printed.
    pub fn hundredths(self, value: Paise) -> i64 {
        div_round(value, self.rupees())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_amounts_as_books_write_them() {
        for (text, want) in [
            ("1,23,456.50", 12_345_650),
            ("(500)", -50_000),
            ("-500.5", -50_050),
            ("500 Cr", -50_000),
            ("1,000.00 Dr", 100_000),
            ("₹ 12", 1_200),
            ("-", 0),
            ("", 0),
            ("0.10", 10),
            ("12.3400", 1_234),
            ("\u{2212}7", -700),
        ] {
            assert_eq!(parse_amount(text), Ok(want), "{text}");
        }
        for bad in ["abc", "1.234", "12a", "1.2.3", "99999999999999999999"] {
            assert!(parse_amount(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rounds_half_away_from_zero() {
        assert_eq!([div_round(15, 10), div_round(-15, 10), div_round(14, 10), div_round(-14, 10), div_round(0, 10)], [2, -2, 1, -1, 0]);
        assert_eq!([div_round(-491, -100), div_round(491, -100)], [5, -5]);
    }

    #[test]
    fn groups_the_indian_way() {
        assert_eq!(show(123_456_789_00), "12,34,56,789.00");
        assert_eq!(show(-99_950), "(999.50)");
    }

    #[test]
    fn crore_needs_a_hundred_crore_of_income() {
        assert!(!Unit::Crore.allowed(60 * 10_000_000 * 100));
        assert!(Unit::Crore.allowed(381 * 10_000_000 * 100));
        assert!(!Unit::Thousand.allowed(381 * 10_000_000 * 100) && Unit::Thousand.allowed(60 * 10_000_000 * 100));
    }
}
