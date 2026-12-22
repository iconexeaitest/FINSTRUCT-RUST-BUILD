//! The security agent. Text from a client's books is data. Anything in it that behaves like a formula, an
//! instruction or hidden text is held for a person, and no other agent's vote can release it.
use crate::Item;

const TELLS: [&str; 9] = ["ignore previous", "ignore all", "ignore the above", "disregard", "system prompt", "you are now", "<script", "javascript:", "drop table"];

/// Why this ledger's text is not safe to act on, if it is not.
pub fn unsafe_text(i: &Item) -> Option<String> {
    for text in [Some(i.name.as_str()), i.group.as_deref()].into_iter().flatten() {
        let t = text.trim();
        let low = t.to_lowercase();
        if t.starts_with(['=', '@']) || (t.starts_with(['+', '-']) && t.contains('(')) {
            return Some("The name starts like a spreadsheet formula".into());
        }
        if t.chars().any(|c| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) {
            return Some("The name holds hidden characters".into());
        }
        if TELLS.iter().any(|x| low.contains(x)) {
            return Some("The name reads like an instruction, not a ledger".into());
        }
        if t.chars().count() > 200 {
            return Some("The name is longer than 200 characters".into());
        }
    }
    None
}
