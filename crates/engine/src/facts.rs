//! Facts a trial balance cannot hold. Each is asked for, never estimated.
use crate::books::Books;
use crate::money::{parse_amount, show, Paise};
use crate::statements::{Pack, RowKind};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Amount,
    Count,
    Text,
    /// Six amounts separated by `|`.
    Ageing,
}

#[derive(Clone, Debug, Serialize)]
pub struct Ask {
    pub key: String,
    pub label: String,
    pub why: String,
    pub kind: Kind,
    pub group: &'static str,
    pub value: Option<String>,
    pub problem: Option<String>,
}

pub const AGEING: [&str; 6] = ["Not due", "Under 6 months", "6 months to 1 year", "1 to 2 years", "2 to 3 years", "Over 3 years"];

fn gross_receivables(b: &Books) -> Paise {
    let by = b.by_code();
    ["IA_AS041", "IA_AS042", "IA_AS043", "IA_AS044", "IA_AS057", "IA_AS074", "IA_AS025", "IA_AS075", "IA_AS076"].iter().filter_map(|c| by.get(c)).map(|v| v[0]).sum()
}

/// Turns what a person typed into the stored form, or says what is wrong with it.
pub fn clean(kind: Kind, text: &str) -> Result<String, String> {
    let t = text.trim();
    match kind {
        Kind::Text if t.is_empty() => Err("Write the answer, or say that it does not apply".into()),
        Kind::Text => Ok(t.chars().take(4000).collect()),
        Kind::Amount if t.is_empty() => Err("Enter an amount. For nil, enter 0".into()),
        Kind::Amount => parse_amount(t).map(|v| v.to_string()),
        Kind::Count => t.replace(',', "").parse::<i64>().ok().filter(|v| *v >= 0).map(|v| v.to_string()).ok_or_else(|| "Enter a whole number".into()),
        Kind::Ageing => {
            let parts: Vec<&str> = t.split('|').collect();
            if parts.len() != AGEING.len() {
                return Err("Fill all six boxes. For nil, enter 0".into());
            }
            Ok(parts.iter().map(|p| parse_amount(p).map(|v| v.to_string())).collect::<Result<Vec<_>, _>>()?.join("|"))
        }
    }
}

/// Every fact this year needs, with its answer where there is one.
pub fn asks(books: &Books, pack: &Pack) -> Vec<Ask> {
    let mut out = Vec::new();
    let mut add = |key: &str, label: &str, why: &str, kind: Kind, group: &'static str| {
        out.push(Ask { key: key.into(), label: label.into(), why: why.into(), kind, group, value: books.facts.get(key).cloned(), problem: None });
    };
    add("note.corporate", "Note 1: corporate information", "Schedule III and Ind AS 1 need it in words", Kind::Text, "Notes");
    add("note.policies", "Note 2: material accounting policies", "Ind AS 1 needs it in words", Kind::Text, "Notes");
    let gross = gross_receivables(books);
    if gross != 0 {
        add("ageing.receivables", "Trade receivables ageing, before the allowance", "Schedule III asks for the ageing", Kind::Ageing, "Notes");
    }
    let by = books.by_code();
    if ["IA_EL037", "IA_EL023"].iter().any(|c| by.get(c).is_some_and(|v| v[0] != 0)) {
        add("msme.interest", "Interest due to micro and small suppliers", "The MSMED Act needs it disclosed, even when nil", Kind::Amount, "Notes");
    }
    add("note.contingent", "Contingent liabilities and commitments", "Not in a trial balance. Say nil if there are none", Kind::Text, "Notes");
    add("note.related", "Related parties and transactions", "Ind AS 24. Not in a trial balance", Kind::Text, "Notes");
    add("eps.shares.cy", "Weighted average equity shares, this year", "Needed for earnings per share", Kind::Count, "Earnings per share");
    add("eps.shares.py", "Weighted average equity shares, last year", "Needed for earnings per share", Kind::Count, "Earnings per share");
    for s in [&pack.cfs, &pack.soce] {
        let group = if s.id == "cf" { "Last year's cash flow" } else { "Last year's opening equity" };
        let mut head = "";
        for l in &s.lines {
            if l.kind == RowKind::Group {
                head = &l.label;
            }
            if l.py_fact && l.key != "soce.IA_EL006.open" {
                let label = if s.id == "cf" { l.label.clone() } else { format!("{head}: opening balance last year") };
                add(&format!("py:{}", l.key), &label, "From last year's signed statements", Kind::Amount, group);
            }
        }
    }
    for a in &mut out {
        if a.key == "ageing.receivables" {
            if let Some(v) = &a.value {
                let total: Paise = v.split('|').filter_map(|p| p.parse::<Paise>().ok()).sum();
                if total != gross {
                    a.problem = Some(format!("The ageing adds to {}, but receivables before the allowance are {}", show(total), show(gross)));
                }
            }
        }
    }
    out
}
