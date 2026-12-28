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
    let others = by_equity(g);
    let subs = if g.parts.iter().filter(|p| p.relation == Relation::Subsidiary).count() == 1 { "subsidiary" } else { "subsidiaries" };
    let own = if some(Relation::Subsidiary) { &format!("and its {subs} (the Holding Company and its {subs} together referred to as \"the Group\")") } else { "(\"the Group\")" };
    format!("(hereinafter referred to as \"the Holding Company\") {own}{}", if others.is_empty() { String::new() } else { format!(", and its {others}") })
}

fn some_of(g: &Printed, r: Relation, one: &str, many: &str, indian: bool) -> Option<String> {
    match g.parts.iter().filter(|p| p.relation == r && (!indian || p.indian())).count() {
        0 => None,
        1 => Some(one.into()),
        _ => Some(many.into()),
    }
}
/// "associate and joint ventures", as many as there are.
fn by_equity(g: &Printed) -> String {
    and(&[some_of(g, Relation::Associate, "associate", "associates", false), some_of(g, Relation::Joint, "joint venture", "joint ventures", false)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>())
}
/// The Group and what is taken up by the equity method.
pub(crate) fn whole(g: &Printed) -> String {
    let others = by_equity(g);
    if others.is_empty() {
        "Group".into()
    } else {
        format!("Group and its {others}")
    }
}
/// The companies incorporated in India, to which sections 143(3)(i), 164(2) and 197 and Rule 11 apply.
fn indian(g: &Printed) -> Vec<String> {
    [
        some_of(g, Relation::Subsidiary, "subsidiary company", "subsidiary companies", true),
        some_of(g, Relation::Associate, "associate company", "associate companies", true),
        some_of(g, Relation::Joint, "joint venture company", "joint venture companies", true),
    ]
    .into_iter()
    .flatten()
    .collect()
}
pub(crate) fn directors(g: &Printed) -> String {
    let l = indian(g);
    if l.is_empty() {
        " of the Holding Company".into()
    } else {
        format!(" of the Holding Company, and the reports of the statutory auditors of its {} incorporated in India", and(&l))
    }
}
pub(crate) fn whose_directors(g: &Printed) -> String {
    if indian(g).is_empty() {
        "of the Holding Company ".into()
    } else {
        "of the companies incorporated in India to which this report relates ".into()
    }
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
        doc.para(format!("Our report under section 143(3)(i) of the Act on the adequacy and operating effectiveness of the internal financial controls with reference to the consolidated financial statements, in so far as it relates to {}, {}, incorporated in India, is based on the corresponding {} of {}. Our opinion is not modified in respect of this matter.", count(&others), names(&others), if others.len() == 1 { "report" } else { "reports" }, if others.len() == 1 { "its auditor" } else { "their auditors" }));
    }
}

/// In a report on a group the company that reports is the holding company. What the Act asks about each company is
/// told of every one incorporated in India.
pub(crate) fn rename(doc: &mut Doc, g: &Printed) {
    let l = indian(g);
    let all = if l.is_empty() { None } else { Some(format!("the Holding Company and its {} incorporated in India", and(&l))) };
    let plain = |t: &str| t.replace("the Company's", "the Holding Company's").replace("the Company", "the Holding Company").replace("The Company", "The Holding Company");
    let fix = |t: &str, wide: bool| -> String {
        let Some(all) = all.as_ref().filter(|_| wide) else { return plain(t) };
        let first = format!("T{}", &all[1..]);
        let mut t = t.to_string();
        for (from, to) in [
            ("The Company does not have", "The Company do not have"),
            ("The Company has ", "The Company have "),
            ("the Company has, in all", "the Company have, in all"),
            (
                "the Company's internal financial controls with reference to financial statements",
                "the internal financial controls with reference to financial statements of the Company",
            ),
            ("the Company has ", "the Company have "),
            ("its financial position", "their financial position"),
            ("its books of account", "their books of account"),
            ("The Company is a private company and", "The Company are private companies and"),
            ("applicable to the Company, by virtue", "applicable to the Company, by virtue"),
        ] {
            t = t.replace(from, to);
        }
        t.replace("The Company", &first).replace("the Company", all)
    };
    let (mut legal, mut annexure) = (false, false);
    for b in &mut doc.blocks {
        match b {
            Block::Title { text, .. } if text.starts_with("Annexure") => (legal, annexure) = (false, text.starts_with("Annexure B")),
            Block::Heading { text, .. } | Block::Para { text, .. } | Block::Item { text, .. } => {
                legal |= text.starts_with("Report on Other Legal");
                let about = annexure
                    && ["Our responsibility is to express", "We believe that the audit evidence", "In our opinion", "Because of"].iter().any(|s| text.starts_with(s))
                    || annexure && text.contains(", in all material respects,");
                if text.contains("he Company") {
                    let wide = legal && !text.contains("Board of Directors of the Holding Company") || about;
                    *text = if annexure && text.contains("(\"the Company\")") {
                        let add = if l.is_empty() { String::new() } else { format!(" and its {} incorporated in India", and(&l)) };
                        plain(&text.replace("(\"the Company\")", &format!("(\"the Company\"){add}")))
                    } else {
                        fix(text, wide)
                    };
                }
                if g.parts.iter().any(|p| p.audited == "other") && text.starts_with("We believe that the audit evidence") {
                    let ours = "the audit evidence we have obtained is";
                    *text = text.replace(ours, "the audit evidence we have obtained, together with the reports of the other auditors, is");
                }
                if text.starts_with("The Holding Company's Board of Directors is responsible with respect") {
                    *text = text.replace(
                        "This responsibility also includes maintenance",
                        &format!("The respective Boards of Directors of the companies included in the {} are responsible for maintenance", whole(g)),
                    );
                }
            }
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
