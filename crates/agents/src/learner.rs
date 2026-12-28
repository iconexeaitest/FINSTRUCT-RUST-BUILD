//! The learner. When a person chooses a head the agents did not propose, it offers a firm rule.
//! A rule only takes effect once the reviewer approves it (`lessons`).
use crate::words::{key, words};
use crate::{FirmRule, Item, Proposal};
use finstruct_engine::Master;

/// `confirmed` is every ledger a person has confirmed, as (name, debit, code). A rule that would
/// contradict one of them is not offered.
pub fn offer(item: &Item, chosen: &str, proposal: Option<&Proposal>, confirmed: &[(String, bool, String)]) -> Option<FirmRule> {
    if proposal.is_some_and(|p| p.code.as_deref() == Some(chosen) && p.hold.is_none()) {
        return None;
    }
    // A balance on the wrong side of its head is an exception. The firm must not learn it.
    if Master::find(chosen).is_none_or(|m| !m.signed && m.is_debit() != item.debit()) {
        return None;
    }
    let w = key(&item.name);
    if w.is_empty() {
        return None;
    }
    let against = confirmed.iter().any(|(name, debit, code)| {
        let n = words(name);
        *debit == item.debit() && code != chosen && w.split(' ').all(|x| n.iter().any(|y| y == x))
    });
    (!against).then(|| FirmRule { words: w, debit: item.debit(), code: chosen.into(), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exception_is_not_learnt() {
        let l = |name: &str, cy| Item { id: 1, name: name.into(), group: None, file_code: None, cy, py: 0, hint: Default::default() };
        assert!(offer(&l("Debtors with credit balances", -100), "IA_AS042", None, &[]).is_none());
        assert!(offer(&l("Kalyani Packaging", -100), "IA_EL037", None, &[]).is_some());
    }
}
