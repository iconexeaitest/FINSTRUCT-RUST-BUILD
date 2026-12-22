//! What may leave this computer when the office turns an outside model on. Only words that are in the
//! accounting masters pass. Everything else, such as a party, a place or a number, becomes a mark.
use crate::library::vocabulary;
use crate::words::words;

/// Joining words that say nothing about anyone.
const PLAIN: [&str; 12] = ["of", "and", "the", "on", "for", "to", "in", "from", "a", "an", "at", "by"];

/// Banks and lenders the library knows by name. They help the offline agents and are not sent out.
const BRANDS: [&str; 8] = ["axis", "bajaj", "canara", "hdfc", "icici", "kotak", "mahindra", "tata"];

/// "Kalyani Packaging Co - creditor" becomes "[name] creditor". The client's own name is never let through.
pub fn mask(text: &str, client: &str) -> String {
    let own: Vec<String> = client.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(Into::into).collect();
    let known = vocabulary();
    let mut out: Vec<String> = Vec::new();
    let raw: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    for w in raw {
        let low = w.to_lowercase();
        let mark = if w.chars().any(|c| c.is_ascii_digit()) {
            "[no]".to_string()
        } else if PLAIN.contains(&low.as_str()) || low.len() > 1 && !own.contains(&low) && !BRANDS.contains(&low.as_str()) && words(&low).iter().any(|s| known.contains(s)) {
            low
        } else {
            "[name]".into()
        };
        if out.last() != Some(&mark) || !mark.starts_with('[') {
            out.push(mark);
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_numbers_never_pass() {
        let m = |t| mask(t, "Meridian Interest Limited");
        assert_eq!(m("Kalyani Traders - creditors"), "[name] creditors");
        assert_eq!(m("HDFC Bank A/c 50200012345678"), "[name] bank a [name] [no]");
        assert_eq!(m("PAN AABCM1234F"), "[name] [no]");
        assert_eq!(m("Interest on Meridian loan"), "[name] on [name] loan");
        assert_eq!(m("Salaries and wages"), "salaries and wages");
        assert_eq!(m("மின்சாரம் charges"), "[name] charges");
    }
}
