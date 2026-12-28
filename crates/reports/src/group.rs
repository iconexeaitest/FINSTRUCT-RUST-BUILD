//! What a report on a group says that a report on one company does not: SA 600, clause 3(xxi) of CARO and section 129(3).
use crate::doc::{Block, Doc};
use crate::{and, Facts};
use finstruct_engine::group::{Printed, Relation, Shown};
use finstruct_engine::Paise;

fn count(l: &[&Shown]) -> String {
    let n = |r: Relation, one: &str, many: &str| match l.iter().filter(|s| s.relation == r).count() {
        0 => None,
        1 => Some(format!("one {one}")),
        n => Some(format!("{n} {many}")),
    };
    and(&[n(Relation::Subsidiary, "subsidiary", "subsidiaries"), n(Relation::Associate, "associate", "associates"), n(Relation::Joint, "joint venture", "joint ventures")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>())
}
fn names(l: &[&Shown]) -> String {
    and(&l.iter().map(|s| s.name.clone()).collect::<Vec<_>>())
}

/// "the Holding Company" with those it stands together with.
pub(crate) fn defined(g: &Printed) -> String {
    let some = |r: Relation| g.parts.iter().any(|p| p.relation == r);
    let others = and(&[(Relation::Associate, "associates"), (Relation::Joint, "joint ventures")].into_iter().filter(|x| some(x.0)).map(|x| x.1.to_string()).collect::<Vec<_>>());
    let own = if some(Relation::Subsidiary) { "and its subsidiaries (the Holding Company and its subsidiaries together referred to as \"the Group\")" } else { "(\"the Group\")" };
    format!("(hereinafter referred to as \"the Holding Company\") {own}{}", if others.is_empty() { String::new() } else { format!(", and its {others}") })
}

/// Whether this report rests on the work of other auditors.
pub(crate) fn relies(g: &Printed) -> bool {
    g.parts.iter().any(|p| p.audited == "other")
}

/// SA 600: what others audited, how large it is, and that the opinion rests on their reports.
pub(crate) fn other_auditors(f: &Facts, g: &Printed, doc: &mut Doc) {
    let close = f.year_end();
    let parts: Vec<&Shown> = g.parts.iter().filter(|p| p.relation != Relation::Parent).collect();
    for p in parts.iter().filter(|p| p.audited.is_empty()) {
        doc.para(f.gap(format!("Who audited {} (C4, Entities)", p.name)));
    }
    let share = |l: &[&Shown]| l.iter().map(|p| p.profit[0] + p.oci[0]).sum::<Paise>();
    for (state, others) in [("other", true), ("unaudited", false)] {
        let of = |equity: bool| parts.iter().filter(|p| p.audited == state && p.by_equity() == equity).copied().collect::<Vec<_>>();
        let (subs, equity) = (of(false), of(true));
        if subs.is_empty() && equity.is_empty() {
            continue;
        }
        let mut says = Vec::new();
        if !subs.is_empty() {
            let sum = |k: usize| subs.iter().map(|p| p.size[k]).sum::<Paise>();
            let cash = sum(2);
            says.push(format!(
                "We did not audit the financial statements of {}, {}, whose financial statements reflect total assets of {} as at {close}, total revenues of {} and net cash {} of {} for the year ended on that date, before consolidation adjustments, as considered in the consolidated financial statements.",
                count(&subs), names(&subs), f.money(sum(0)), f.money(sum(1)), if cash < 0 { "outflows" } else { "inflows" }, f.money(cash.abs())
            ));
        }
        if !equity.is_empty() {
            let v = share(&equity);
            says.push(format!(
                "The consolidated financial statements {}include the Group's share of net {} of {} for the year in respect of {}, {}, whose financial statements have not been audited by us.",
                if subs.is_empty() { "" } else { "also " }, if v < 0 { "loss" } else { "profit" }, f.money(v.abs()), count(&equity), names(&equity)
            ));
        }
        let legal = "and our report in terms of sub-section (3) of section 143 of the Act, in so far as it relates to them,";
        says.push(if others {
            format!("These financial statements have been audited by other auditors, whose reports have been furnished to us by the management. Our opinion on the consolidated financial statements, in so far as it relates to the amounts and disclosures included in respect of these entities, {legal} is based solely on the reports of the other auditors.")
        } else {
            let weight = match f.text("group_unaudited").as_str() {
                "no" => " In our opinion and according to the information and explanations given to us by the management, these financial statements are not material to the Group.".to_string(),
                "yes" => " These financial statements are material to the Group.".into(),
                gap => format!(" {gap}"),
            };
            format!("These financial statements are unaudited and have been furnished to us by the management. Our opinion on the consolidated financial statements, in so far as it relates to the amounts and disclosures included in respect of these entities, {legal} is based solely on such unaudited financial statements.{weight}")
        });
        doc.para(says.join(" "));
    }
}

/// The annexure on CARO in a report on a group holds clause 3(xxi) only.
pub(crate) fn caro(f: &Facts, g: &Printed, doc: &mut Doc, close: &str) {
    doc.annexure("Annexure A to the Independent Auditor's Report");
    doc.styled(format!("(Referred to in paragraph 1 under 'Report on Other Legal and Regulatory Requirements' section of our report to the Members of {} of even date on the Consolidated Financial Statements for the year ended {close})", f.company()), crate::doc::Style::Under);
    let indian: Vec<&Shown> = g.parts.iter().filter(|p| p.relation == Relation::Parent || p.indian()).collect();
    for p in indian.iter().filter(|p| p.caro.is_empty()) {
        doc.para(f.gap(format!("Remarks of the auditor of {} under CARO, or none (C4, Entities)", p.name)));
    }
    let none = |t: &str| ["none", "nil"].contains(&t.trim_end_matches('.').to_lowercase().as_str());
    let with: Vec<&&Shown> = indian.iter().filter(|p| !p.caro.is_empty() && !none(&p.caro)).collect();
    let told = "In our opinion and according to the information and explanations given to us,";
    if with.is_empty() {
        doc.item("(xxi)", format!("{told} the respective auditors have given no qualification or adverse remark in their reports under the Order on the companies incorporated in India that are included in the consolidated financial statements."), 0);
        return;
    }
    doc.item("(xxi)", format!("{told} the following companies incorporated in India and included in the consolidated financial statements have qualifications or adverse remarks by their respective auditors in the reports under the Order:"), 0);
    let kind = |p: &Shown| match p.relation {
        Relation::Parent => "Holding Company",
        Relation::Subsidiary => "Subsidiary",
        Relation::Associate => "Associate",
        Relation::Joint => "Joint venture",
    };
    doc.blocks.push(Block::Table {
        head: ["No.", "Name", "CIN", "Relation", "Clause and remark"].map(String::from).to_vec(),
        rows: with
            .iter()
            .enumerate()
            .map(|(i, p)| {
                vec![
                    (i + 1).to_string(),
                    p.name.clone(),
                    if p.cin.is_empty() { f.gap(format!("CIN of {} (C4, Entities)", p.name)) } else { p.cin.clone() },
                    kind(p).into(),
                    p.caro.clone(),
                ]
            })
            .collect(),
        widths: vec![1, 5, 5, 3, 7],
        figures: vec![],
        bold: vec![],
    });
}

/// Section 143(3)(i) covers the Indian companies of the group, and rests on the reports of their auditors.
pub(crate) fn controls(g: &Printed, doc: &mut Doc) {
    let others: Vec<&Shown> = g.parts.iter().filter(|p| p.audited == "other" && p.indian()).collect();
    if !others.is_empty() {
        doc.sub("Other Matters");
        doc.para(format!("Our report under section 143(3)(i) of the Act on the adequacy and operating effectiveness of the internal financial controls with reference to the consolidated financial statements, in so far as it relates to {}, {}, incorporated in India, is based on the corresponding reports of the auditors of such companies. Our opinion is not modified in respect of this matter.", count(&others), names(&others)));
    }
}

/// In a report on a group the company that reports is the holding company.
pub(crate) fn rename(doc: &mut Doc) {
    let fix = |t: &mut String| {
        if t.contains("he Company") {
            *t = t.replace("the Company", "the Holding Company").replace("The Company", "The Holding Company");
        }
    };
    for b in &mut doc.blocks {
        match b {
            Block::Heading { text, .. } | Block::Para { text, .. } | Block::Item { text, .. } => fix(text),
            _ => {}
        }
    }
}

/// Section 129(3) and Rule 8(1) in the Board's report of the parent.
pub(crate) fn board(f: &Facts, g: &Printed) -> String {
    let mut l = vec!["In accordance with section 129(3) of the Act, the Company has prepared consolidated financial statements, which form part of the annual report. A statement of the salient features of the financial statements of the subsidiaries, associates and joint ventures in Form AOC-1 is attached to them.".to_string()];
    for p in g.parts.iter().filter(|p| p.relation != Relation::Parent) {
        let kind = match p.relation {
            Relation::Associate => "associate",
            Relation::Joint => "joint venture",
            _ => "subsidiary",
        };
        let (word, v) = if p.profit[0] < 0 { ("loss", -p.profit[0]) } else { ("profit", p.profit[0]) };
        l.push(if p.by_equity() {
            format!("{} ({kind}, {}%): the Group's share of its {word} for the year was {}.", p.name, p.share, f.money(v))
        } else {
            format!(
                "{} ({kind}, {}%): total income of {} and a {word} after tax of {} for the year, before consolidation adjustments.",
                p.name,
                p.share,
                f.money(p.size[1]),
                f.money(v)
            )
        });
    }
    l.extend(g.left_out.iter().map(|(name, why)| format!("{name} is not consolidated: {why}")));
    l.join("\n")
}
