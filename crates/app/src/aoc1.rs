//! Form AOC-1: the salient features of each subsidiary, associate and joint venture, from the figures in the group.
//! What nobody gave is left blank.
use crate::group::Stand;
use crate::model::{Res, Year};
use finstruct_engine::{build, calc, group::Part, group::Relation, money::show, Books, Ledger, Master, Paise};
use finstruct_reports::doc::{Block, Doc, Style};

const BLANK: &str = "……………";

fn or_blank(t: &str) -> String {
    if t.trim().is_empty() {
        BLANK.into()
    } else {
        t.trim().into()
    }
}
fn rows_of(facts: Vec<(&str, Vec<String>)>) -> Vec<Vec<String>> {
    facts.into_iter().enumerate().map(|(i, (label, v))| [vec![format!("{}", i + 1), label.to_string()], v].concat()).collect()
}
fn put(d: &mut Doc, who: &[&Part], rows: Vec<Vec<String>>) {
    // Three entities to a table, so that a name is never cut on paper.
    for from in (0..who.len()).step_by(3) {
        let to = (from + 3).min(who.len());
        let mut head = vec!["No.".to_string(), "Particulars".into()];
        head.extend(who[from..to].iter().map(|p| p.name.clone()));
        let rows = rows.iter().map(|r| [r[..2].to_vec(), r[2 + from..2 + to].to_vec()].concat()).collect();
        d.blocks.push(Block::Table { head, rows, widths: [vec![6, 34], vec![60 / (to - from) as u32; to - from]].concat(), figures: (2..2 + to - from).collect(), bold: vec![] });
    }
}

/// The group's share of an associate's net assets: on the day it joined, and what it earned since, less dividends.
fn worth(p: &Part) -> Option<Paise> {
    let part = |v: Paise| calc::number(p.share.trim_end_matches('%')).ok().map(|s| (i128::from(v) * s / (100 * calc::ONE)) as Paise);
    Some(part(p.net? + p.profit[0]? + p.profit[1].unwrap_or(0) + p.oci[0] + p.oci[1])? + p.before - p.received[0] - p.received[1])
}

pub fn doc(y: &Year, s: &Stand, mut d: Doc) -> Res<Doc> {
    d.wide = true;
    d.styled("Statement of salient features of the financial statements of subsidiaries, associates and joint ventures", Style::Under);
    d.styled("Section 129(3), first proviso, of the Companies Act, 2013 and rule 5 of the Companies (Accounts) Rules, 2014. Amounts in rupees", Style::Under);
    let of = |r: &[Relation]| s.members.iter().enumerate().filter(|(_, m)| r.contains(&m.part.relation)).map(|(i, m)| (i, &m.part)).collect::<Vec<_>>();
    let (subs, others) = (of(&[Relation::Subsidiary]), of(&[Relation::Associate, Relation::Joint]));
    if subs.is_empty() && others.is_empty() {
        return Err("The group has no subsidiary, associate or joint venture yet".into());
    }
    let master = Master::of(y.kind());
    let period = |p: &Part| if p.year_end.trim().is_empty() { "Same as the holding company".to_string() } else { format!("Year ended {}", p.year_end) };

    d.sub("Part A: Subsidiaries");
    if subs.is_empty() {
        d.para("The company has no subsidiary.");
    } else {
        // The statements of each subsidiary on its own, in rupees, give the figures.
        let own: Vec<_> = subs
            .iter()
            .map(|(i, p)| {
                let cells = s.outcome.cells.iter().filter(|c| c.part == *i);
                let ledgers = cells
                    .enumerate()
                    .map(|(n, c)| Ledger {
                        id: n as i64 + 1,
                        name: c.name.clone(),
                        code: c.code.clone(),
                        category: None,
                        flow: None,
                        cy: c.inr[0],
                        py: c.inr[1],
                        moves: Default::default(),
                    })
                    .collect();
                let b = Books { company: p.name.clone(), ledgers, entries: vec![], reclass: vec![], facts: Default::default(), group: None, ..y.books() };
                let pack = build(&b);
                let sum = |f: &dyn Fn(&str, &str, &str) -> bool| -> Paise {
                    b.ledgers.iter().filter(|l| master.get(&l.code).is_some_and(|m| f(&m.statement, &m.heading.to_lowercase(), &m.code))).map(|l| l.cy).sum()
                };
                let capital = -sum(&|st, h, _| st == "BS" && h.contains("share capital"));
                let equity = pack.cy("bs.assets") + sum(&|st, _, code| st == "BS" && code.contains("_EL") && !master.get(code).is_some_and(|m| m.is_fund()));
                [
                    capital,
                    equity - capital,
                    pack.cy("bs.assets"),
                    pack.cy("bs.assets") - equity,
                    sum(&|st, h, _| st == "BS" && h.contains("investments")),
                    -sum(&|st, h, _| st == "PL" && h.contains("revenue from operations")),
                    pack.cy("pl.pbt"),
                    pack.cy("pl.pbt") - pack.cy("pl.pat"),
                    pack.cy("pl.pat"),
                ]
            })
            .collect();
        let each = |f: &dyn Fn(&Part) -> String| subs.iter().map(|(_, p)| f(p)).collect::<Vec<_>>();
        let figure = |k: usize| own.iter().map(|v| show(v[k])).collect::<Vec<_>>();
        let abroad = |p: &Part| !p.currency.is_empty() && p.currency != "INR";
        let who: Vec<&Part> = subs.iter().map(|x| x.1).collect();
        put(
            &mut d,
            &who,
            rows_of(vec![
                ("Date since when it is a subsidiary", each(&|p| or_blank(&p.acquired))),
                ("Reporting period, if different", each(&period)),
                ("Reporting currency", each(&|p| if abroad(p) { p.currency.clone() } else { "INR".into() })),
                ("Exchange rate on the last day of the year, ₹", each(&|p| if abroad(p) { or_blank(&p.rates.close) } else { "Not applicable".into() })),
                ("Share capital", figure(0)),
                ("Reserves and surplus", figure(1)),
                ("Total assets", figure(2)),
                ("Total liabilities", figure(3)),
                ("Investments", figure(4)),
                ("Turnover", figure(5)),
                ("Profit before taxation", figure(6)),
                ("Provision for taxation", figure(7)),
                ("Profit after taxation", figure(8)),
                ("Proposed dividend", each(&|p| p.proposed.map_or(BLANK.into(), show))),
                ("Extent of shareholding, %", each(&|p| or_blank(&p.share))),
            ]),
        );
    }
    let said = |k: &str| or_blank(s.answers[k].as_str().unwrap_or(""));
    d.para(format!("Subsidiaries that have not commenced operations: {}", said("subs_idle")));
    d.para(format!("Subsidiaries liquidated or sold during the year: {}", said("subs_sold")));

    d.sub("Part B: Associates and joint ventures");
    if others.is_empty() {
        d.para("The company has no associate or joint venture.");
    } else {
        let each = |f: &dyn Fn(&Part) -> String| others.iter().map(|(_, p)| f(p)).collect::<Vec<_>>();
        let share = |p: &Part| calc::number(p.share.trim_end_matches('%')).ok().zip(p.profit[0]).map(|(s, v)| (i128::from(v) * s / (100 * calc::ONE)) as Paise);
        let parent = s.members.iter().find(|m| m.part.relation == Relation::Parent);
        let held = |p: &Part| parent.map_or(0, |m| m.part.rows.iter().filter(|r| p.invest.contains(&r.name)).map(|r| r.cy).sum::<Paise>());
        let who: Vec<&Part> = others.iter().map(|x| x.1).collect();
        put(
            &mut d,
            &who,
            rows_of(vec![
                (
                    "Latest audited balance sheet date",
                    each(&|p| {
                        if p.audited == "ours" || p.audited == "other" {
                            if p.year_end.trim().is_empty() {
                                format!("31-03-{}", y.year_end)
                            } else {
                                p.year_end.clone()
                            }
                        } else {
                            BLANK.into()
                        }
                    }),
                ),
                ("Date since when it is an associate or a joint venture", each(&|p| or_blank(&p.acquired))),
                ("Number of shares held on the last day of the year", each(&|p| or_blank(&p.shares_held))),
                ("Amount of investment", each(&|p| show(held(p)))),
                ("Extent of holding, %", each(&|p| or_blank(&p.share))),
                ("How there is significant influence", each(&|p| or_blank(&p.control))),
                ("Reason why it is not consolidated", each(&|_| "Accounted for using the equity method".into())),
                ("Net worth attributable to shareholding", each(&|p| worth(p).map_or(BLANK.into(), show))),
                ("Profit or loss for the year, considered in consolidation", each(&|p| share(p).map_or(BLANK.into(), show))),
                ("Profit or loss for the year, not considered in consolidation", each(&|p| share(p).zip(p.profit[0]).map_or(BLANK.into(), |(a, all)| show(all - a)))),
            ]),
        );
    }
    d.para(format!("Associates or joint ventures that have not commenced operations: {}", said("others_idle")));
    d.para(format!("Associates or joint ventures liquidated or sold during the year: {}", said("others_sold")));
    if !s.left_out.is_empty() {
        d.sub("Entities that are not consolidated");
        d.blocks.push(Block::Table {
            head: vec!["Entity".into(), "Reason".into()],
            rows: s.left_out.iter().map(|x| vec![x.1.clone(), x.2.clone()]).collect(),
            widths: vec![40, 60],
            figures: vec![],
            bold: vec![],
        });
    }
    let [left, right] = [0, 1].map(|i| y.books().signatures().into_iter().map(|l| l[i].clone()).collect::<Vec<_>>());
    d.blocks.push(Block::Sign { left, right });
    Ok(d)
}
