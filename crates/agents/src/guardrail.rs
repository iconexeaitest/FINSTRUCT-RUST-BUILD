//! The guardrail agent. It checks what the other agents produced before a person sees it. It can only
//! hold or remove a proposal, never improve one.
use crate::{Item, Proposal, AGREED};
use finstruct_engine::Master;
use std::collections::HashSet;

/// Repairs by holding, and returns what it had to hold.
pub fn check(items: &[Item], proposals: &mut Vec<Proposal>, master: &Master) -> Vec<String> {
    let mut caught = Vec::new();
    let known: HashSet<i64> = items.iter().map(|i| i.id).collect();
    let mut seen = HashSet::new();
    proposals.retain(|p| {
        let keep = known.contains(&p.id) && seen.insert(p.id);
        if !keep {
            caught.push(format!("Removed a proposal for ledger {} that does not exist or was proposed twice", p.id));
        }
        keep
    });
    for i in items.iter().filter(|i| !seen.contains(&i.id)) {
        caught.push(format!("\"{}\" had no proposal", i.name));
        proposals.push(Proposal {
            id: i.id,
            code: None,
            score: 0,
            votes: vec![],
            hold: Some("No agent answered for this ledger".into()),
            note: None,
            category: None,
            category_why: None,
            category_ask: None,
        });
    }
    for p in proposals.iter_mut() {
        let bad = match p.code.as_deref() {
            Some(c) if !master.get(c).is_some_and(|l| l.mappable()) => Some("An agent proposed a head that is not in this format"),
            Some(c) if !p.votes.iter().any(|v| v.code == c) => Some("The head has no vote behind it"),
            None if p.hold.is_none() => Some("No head was proposed"),
            _ => None,
        };
        if let Some(why) = bad {
            caught.push(format!("Ledger {}: {why}", p.id));
            (p.code, p.hold, p.score) = (None, Some(why.into()), 0);
        }
        if p.hold.is_some() && p.score >= AGREED {
            p.score = AGREED - 1;
        }
    }
    caught
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Vote;
    #[test]
    fn invented_missing_and_repeated_proposals_are_caught() {
        let item = |id| Item { id, name: format!("L{id}"), group: None, file_code: None, cy: 0, py: 0, hint: Default::default() };
        let vote = |c: &str| Vote { agent: 'L', code: c.into(), score: 90, why: String::new() };
        let p = |id, code: &str, votes| Proposal { id, code: Some(code.into()), score: 95, votes, hold: None, note: None, category: None, category_why: None, category_ask: None };
        let items = [item(1), item(2), item(3), item(4)];
        let mut v = vec![
            p(1, "IA_AS046", vec![vote("IA_AS046")]),
            p(1, "IA_AS047", vec![]),
            p(9, "IA_AS046", vec![]),
            p(2, "MADE_UP", vec![vote("MADE_UP")]),
            p(3, "IA_AS046", vec![vote("IA_AS047")]),
        ];
        assert_eq!(check(&items, &mut v, Master::div2()).len(), 5);
        assert_eq!(v.len(), 4);
        assert!(v[0].hold.is_none());
        assert!(v[1..].iter().all(|x| x.hold.is_some() && x.code.is_none()));
    }
}
