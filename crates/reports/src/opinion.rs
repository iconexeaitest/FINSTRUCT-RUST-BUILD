//! What the figures and the answers suggest about the audit opinion. It only suggests: the reviewer decides the opinion,
//! and the report prints what the reviewer confirmed.
use crate::decide::figures;
use crate::Given;
use finstruct_engine::{money::show, Paise};
use serde::{Deserialize, Serialize};

pub const OPINIONS: [&str; 4] = ["unmodified", "qualified", "adverse", "disclaimer"];

/// The opinion as a person confirmed it.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Decision {
    pub opinion: String,
    pub basis: String,
    pub emphasis: String,
    pub going_concern: String,
    pub other: String,
    /// What the Board says about it in its own report, section 134(3)(f).
    pub board: String,
    pub by: String,
    pub at: String,
    /// The books it was given on. A later change of a figure asks for a new confirmation.
    pub print: String,
}

impl Decision {
    /// Checks what a person entered.
    pub fn check(&self) -> Result<(), String> {
        if !OPINIONS.contains(&self.opinion.as_str()) {
            return Err("Choose the opinion".into());
        }
        if self.opinion != "unmodified" && self.basis.trim().is_empty() {
            return Err("A modified opinion needs its basis: the matter and its effect (SA 705)".into());
        }
        if self.opinion == "unmodified" && !self.basis.trim().is_empty() {
            return Err("An unmodified opinion has no basis for a modification. Take the text out or choose another opinion".into());
        }
        let all = [&self.basis, &self.emphasis, &self.going_concern, &self.other, &self.board];
        if all.iter().any(|t| t.contains("[note number]")) {
            return Err("Put the number of the note in place of [note number]".into());
        }
        if all.iter().any(|t| t.chars().count() > 20_000) {
            return Err("That is too long".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Sign {
    pub text: String,
    /// It may cast doubt on going concern.
    pub going_concern: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Proposal {
    pub signs: Vec<Sign>,
    pub going_concern: String,
    pub cautions: Vec<String>,
}

pub fn propose(g: &Given) -> Proposal {
    let rs = |v: Paise| format!("₹ {}", show(v.abs()));
    let f = figures(g);
    let who = if matches!(g.entity, "COMPANY" | "SECTION8") { "Company" } else { "entity" };
    let mut signs: Vec<Sign> = Vec::new();
    let mut add = |on: bool, going_concern: bool, text: String| {
        if on {
            signs.push(Sign { text, going_concern });
        }
    };
    let both = |k: &str| (g.pack.cy(k), g.pack.py(k).filter(|_| !g.books.no_last_year()));
    let (worth, before) = both("bs.equity");
    let (result, last) = both("pl.pat");
    let negative = worth < 0;
    add(negative, true, format!("The net worth of the {who} is negative by {}: the losses have used up the whole of the owners' funds.", rs(worth)));
    add(!negative && before.is_some_and(|b| worth < b), true, format!("The net worth fell from {} to {}.", before.map(rs).unwrap_or_default(), rs(worth)));
    add(result < 0, true, format!("The {who} made a loss of {} during the year.", rs(result)));
    add(result < 0 && last.is_some_and(|l| l < 0), false, "It also made a loss in the year before.".into());
    if let (Some(a), Some(l)) = (
        g.pack.sheets().find_map(|s| s.get("bs.ca").or(s.get("bs.sum.assets-current-assets"))),
        g.pack.sheets().find_map(|s| s.get("bs.cl").or(s.get("bs.sum.equity-liab-current-liabilities"))),
    ) {
        let (a, l) = (a.cy.unwrap_or(0), l.cy.unwrap_or(0));
        add(l > a, true, format!("Current liabilities of {} are more than current assets of {}.", rs(l), rs(a)));
    }
    add(f.cash_profit[0] < 0, true, format!("There was a cash loss of {}, the result before depreciation and amortisation.", rs(f.cash_profit[0])));
    let before_finance = g.pack.cy("pl.income") - g.pack.cy("pl.expenses") + f.finance_costs;
    add(
        f.finance_costs > 0 && before_finance < f.finance_costs,
        true,
        format!("The result before finance costs, {}, does not cover finance costs of {}.", show(before_finance), rs(f.finance_costs)),
    );
    let said = |k: &str, s: &[&str]| g.answers.get(k).and_then(|v| v["status"].as_str()).is_some_and(|x| s.contains(&x));
    add(said("caro_ix_a", &["qualified"]) || said("caro_ix_b", &["qualified"]), true, "Clause 3(ix) reports a default in repayment or a wilful defaulter.".into());
    let uncertain = said("caro_xix", &["negative", "qualified"]);
    add(uncertain, true, "Clause 3(xix) reports a material uncertainty about meeting liabilities within a year.".into());
    add(said("caro_vii_a", &["negative", "qualified"]), false, "Clause 3(vii)(a) reports statutory dues in arrears.".into());
    add(said("caro_xi_a", &["negative", "qualified"]), false, "Clause 3(xi)(a) reports a fraud. Consider its effect on the opinion.".into());
    add(said("caro_xviii", &["negative", "qualified"]), false, "Clause 3(xviii) reports that an auditor resigned.".into());
    add(g.answers.get("pending_litigation").is_some_and(|v| v == "not_disclosed"), false, "The effect of pending litigation is not disclosed. Consider a modified opinion.".into());
    add(
        g.answers.get("foreseeable_losses").is_some_and(|v| v == "not_provided"),
        false,
        "Foreseeable losses on long-term contracts are not provided for. Consider a modified opinion.".into(),
    );

    let doubts: Vec<&str> = signs.iter().filter(|s| s.going_concern).map(|s| s.text.as_str()).collect();
    let going_concern = if negative || uncertain || doubts.len() >= 2 {
        format!(
            "We draw attention to Note [note number] to the financial statements, which indicates the following: {} As stated in the note, these events or conditions, along with other matters set out there, indicate that a material uncertainty exists that may cast significant doubt on the {who}'s ability to continue as a going concern.",
            doubts.join(" ")
        )
    } else {
        String::new()
    };
    let mut cautions = Vec::new();
    if !going_concern.is_empty() {
        cautions.push("If the notes do not disclose the uncertainty properly, SA 570 asks for a qualified or an adverse opinion in place of this paragraph.".into());
    }
    if g.books.difference() != [0, 0] {
        cautions.push("The trial balance has a small difference that the settings accept. It is disclosed under the statements.".into());
    }
    Proposal { signs, going_concern, cautions }
}
