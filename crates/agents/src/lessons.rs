//! What a correction teaches, and how long it is trusted. All of it is arithmetic on past answers of people: a lesson is
//! tried on finished years before anybody can approve it, it proposes and never decides, and misses take its vote away.
use crate::library::vocabulary;
use crate::words::words;
use crate::{map_ledgers, FirmRule, Item, Knowledge, Past};
use finstruct_engine::Format;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The vote of a rule in good standing.
pub const FULL: u32 = 97;
/// After a miss: below `AGREED`, so a person looks at every ledger again.
pub const DOWN: u32 = 80;
/// How many of the last uses are looked at.
const LAST: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Full,
    Down,
    Paused,
}

/// The standing by the uses since the approval, the oldest first.
pub fn judge(uses: &[bool]) -> Standing {
    match uses.iter().rev().take(LAST).filter(|hit| !**hit).count() {
        0 => Standing::Full,
        1 => Standing::Down,
        _ => Standing::Paused,
    }
}

pub fn fits(rule: &FirmRule, item: &Item) -> bool {
    let w = words(&item.name);
    rule.debit == item.debit() && !rule.words.is_empty() && rule.words.split(' ').all(|x| w.iter().any(|y| y == x))
}

/// A lesson for every client holds only accounting words, or words that two clients or more use. Any other word can be
/// the name of a person or a business, which must not reach another client's books.
pub fn for_every_client(rule: &str, clients_with: impl Fn(&str) -> usize) -> bool {
    rule.split(' ').all(|w| vocabulary().contains(w) || clients_with(w) > 1)
}

/// One finished year: the ledgers that the lesson speaks of, what a person confirmed for them, and what the memory held
/// without that year.
pub struct Case {
    pub format: Format,
    pub items: Vec<Item>,
    pub truth: HashMap<i64, String>,
    pub past: Vec<Past>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replay {
    /// Finished years with such a ledger. Nil means that the lesson could not be tried.
    pub years: usize,
    /// Ledgers that the agents had wrong or open, and have right with the lesson.
    pub right: usize,
    /// Ledgers that the lesson puts under a head that no person chose.
    pub broken: usize,
    pub same: usize,
}

pub fn replay(rule: &FirmRule, others: &[FirmRule], cases: &[Case]) -> Replay {
    let mut out = Replay { years: cases.len(), ..Default::default() };
    for case in cases {
        let run = |rules: Vec<FirmRule>| -> HashMap<i64, Option<String>> {
            // A few ledgers of a year do not sum to zero, so any difference passes here.
            let k = Knowledge { format: case.format, tolerance: i64::MAX, rules, past: case.past.clone() };
            map_ledgers(&case.items, &k).proposals.into_iter().map(|p| (p.id, p.code.filter(|_| p.hold.is_none()))).collect()
        };
        let before = run(others.to_vec());
        let after = run(others.iter().cloned().chain([rule.clone()]).collect());
        for (id, truth) in &case.truth {
            let (was, now) = (before.get(id).cloned().flatten(), after.get(id).cloned().flatten());
            if now.as_ref().is_some_and(|c| c != truth && *c == rule.code) || (was.as_ref() == Some(truth) && now.as_ref() != Some(truth)) {
                out.broken += 1;
            } else if was.as_ref() != Some(truth) && now.as_ref() == Some(truth) {
                out.right += 1;
            } else {
                out.same += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: i64, name: &str, cy: i64) -> Item {
        Item { id, name: name.into(), group: None, file_code: None, cy, py: 0, hint: Default::default() }
    }
    fn rule(words: &str, code: &str) -> FirmRule {
        FirmRule { words: words.into(), debit: false, code: code.into(), ..Default::default() }
    }

    #[test]
    fn misses_take_the_vote_away() {
        assert_eq!(judge(&[]), Standing::Full);
        assert_eq!(judge(&[true, false, true]), Standing::Down);
        assert_eq!(judge(&[false, true, false]), Standing::Paused);
        // A miss counts for ten uses.
        let mut long = vec![false];
        long.extend([true; 10]);
        assert_eq!(judge(&long), Standing::Full);
    }

    #[test]
    fn a_name_stays_with_its_client() {
        assert!(for_every_client("salary", |_| 0));
        assert!(!for_every_client("kalyani", |_| 1));
        assert!(for_every_client("swiggy", |_| 2));
    }

    #[test]
    fn a_lesson_is_tried_on_finished_years() {
        let case = |truth: &str| Case { format: Format::Div2, items: vec![item(1, "Zebu Nandini", -100)], truth: HashMap::from([(1, truth.to_string())]), past: vec![] };
        let r = rule("zebu nandini", "IA_EL037");
        assert_eq!(replay(&r, &[], &[]), Replay::default(), "not tested");
        assert_eq!(replay(&r, &[], &[case("IA_EL037")]), Replay { years: 1, right: 1, broken: 0, same: 0 });
        assert_eq!(replay(&r, &[], &[case("IA_EL037"), case("IA_EL038")]), Replay { years: 2, right: 1, broken: 1, same: 0 });
    }

    #[test]
    fn a_rule_that_was_wrong_votes_below_agreement() {
        let run = |down| {
            map_ledgers(
                &[item(1, "Zebu Nandini", -100)],
                &Knowledge { tolerance: i64::MAX, rules: vec![FirmRule { down, uses: 15, hits: 14, ..rule("zebu nandini", "IA_EL037") }], ..Default::default() },
            )
            .proposals
            .remove(0)
        };
        assert_eq!((run(false).score, run(true).score), (FULL, DOWN));
        assert!(run(true).score < crate::AGREED && run(true).votes[0].why.contains("right 14 of 15 times"));
    }
}
