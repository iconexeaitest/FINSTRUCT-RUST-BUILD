//! The built-in assistant. It finds the passage that answers a typed question and gives it word for word with its source.
//! It never makes a sentence of its own, and it says that it does not know when the words of the question are not covered.
use crate::words::singular;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Passage {
    /// help, library, policy, question, date, check, figure or next.
    pub kind: &'static str,
    pub title: String,
    pub text: String,
    /// Steps or points that belong to the text.
    pub points: Vec<String>,
    pub source: String,
    /// Where to go in the program.
    pub screen: Option<String>,
    /// The entry of the library.
    pub entry: Option<String>,
    /// Words that people use for it. They count like its title and are not shown.
    #[serde(skip)]
    pub words: String,
    /// Its weight against the others, 100 as usual. The client's own framework weighs more.
    #[serde(skip)]
    pub weight: u32,
}

#[derive(Debug, Serialize)]
pub struct Answer {
    pub known: bool,
    pub best: Option<Passage>,
    pub others: Vec<Passage>,
}

/// Words that carry no subject.
const SKIP: &[&str] = &[
    "a",
    "an",
    "the",
    "of",
    "to",
    "in",
    "on",
    "for",
    "from",
    "at",
    "by",
    "with",
    "and",
    "or",
    "if",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "do",
    "does",
    "did",
    "can",
    "could",
    "may",
    "might",
    "must",
    "shall",
    "should",
    "will",
    "would",
    "has",
    "have",
    "had",
    "i",
    "me",
    "my",
    "we",
    "our",
    "us",
    "you",
    "your",
    "it",
    "its",
    "this",
    "that",
    "these",
    "those",
    "there",
    "what",
    "which",
    "who",
    "whom",
    "when",
    "where",
    "why",
    "how",
    "much",
    "many",
    "need",
    "want",
    "please",
    "tell",
    "about",
    "get",
    "use",
    "find",
    "mean",
    "meaning",
    "explain",
    "give",
    "make",
    "take",
    "go",
    "s",
    "t",
    "as",
    "so",
    "then",
    "than",
    "into",
    "up",
    "out",
    "any",
    "some",
    "all",
    "here",
    "just",
    "like",
    "am",
    "etc",
    "them",
    "they",
    "themselves",
    "itself",
    "order",
    "his",
    "her",
    "happen",
    "happens",
    "one",
    "work",
];
/// Words that people use for the same thing.
const SAME: &[&[&str]] = &[
    &["debtor", "receivable"],
    &["creditor", "payable"],
    &["sale", "revenue", "turnover"],
    &["staff", "employee"],
    &["deadline", "due", "last"],
    &["submit", "send"],
    &["upload", "import", "read", "load", "bring"],
    &["export", "save", "download"],
    &["error", "wrong", "mistake"],
    &["change", "edit", "correct", "modify"],
    &["ngo", "trust", "society", "charity"],
    &["firm", "partnership"],
    &["proprietor", "proprietorship", "individual"],
    &["tb", "trial"],
    &["roc", "registrar"],
    &["itr", "return"],
    &["p&l", "profit"],
    &["director", "board"],
    &["stock", "inventory"],
    &["add", "new", "create"],
    &["offline", "internet"],
    &["begin", "start"],
    &["forgot", "forget", "forgotten"],
    &["combine", "consolidate", "merge", "together"],
];

/// The stem on both sides is cut the same way, so that "posting" meets "posted" and "file" meets "filing".
fn stem(word: &str) -> String {
    let w = singular(word);
    let cut = ["ing", "ed"].iter().find_map(|e| w.strip_suffix(e)).filter(|s| s.len() > 2 || *s == "ag").unwrap_or(&w);
    let cut = cut.strip_suffix('e').filter(|s| s.len() > 1).unwrap_or(cut);
    let b = cut.as_bytes();
    let twice = b.len() > 3 && b[b.len() - 1] == b[b.len() - 2] && !matches!(b[b.len() - 1], b'l' | b's');
    if twice { &cut[..cut.len() - 1] } else { cut }.to_string()
}

/// Two short forms are written out, so that both ways of asking meet.
fn plain(text: &str) -> String {
    text.to_lowercase().replace("p&l", "profit loss").replace("agm", "annual general meeting").replace(['\'', '’'], "")
}

fn tokens(text: &str) -> Vec<String> {
    let t = plain(text);
    // A full stop inside a number belongs to it; everywhere else it ends a word.
    t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(stem).collect()
}

struct Words {
    title: HashSet<String>,
    text: HashSet<String>,
    points: HashSet<String>,
    pairs: HashSet<(String, String)>,
    /// Each phrase that people use for it, without its small words.
    phrases: Vec<Vec<String>>,
}

fn words_of(p: &Passage, skip: &HashSet<String>) -> Words {
    // "Balances other than cash" is not about cash.
    let heads: Vec<String> = tokens(p.title.split(" other than ").next().unwrap_or(""));
    let mut pairs = HashSet::new();
    let mut pair = |t: &[String]| pairs.extend(t.windows(2).map(|w| (w[0].clone(), w[1].clone())));
    pair(&heads);
    let mut title: HashSet<String> = heads.into_iter().collect();
    let mut phrases = Vec::new();
    for part in p.words.split(';').filter(|t| !t.is_empty()) {
        let t = tokens(part);
        pair(&t);
        phrases.push(t.iter().filter(|w| !skip.contains(*w)).cloned().collect::<Vec<_>>());
        title.extend(t);
    }
    let text = tokens(&p.text);
    pair(&text);
    Words {
        title,
        text: text.into_iter().collect(),
        points: p.points.iter().flat_map(|t| tokens(t)).collect(),
        pairs,
        phrases: phrases.into_iter().filter(|t| !t.is_empty()).collect(),
    }
}

/// The share of the question that a passage must cover, and the higher share for a figure.
const FLOOR: f64 = 0.62;
const FIGURE_FLOOR: f64 = 0.85;

pub fn answer(question: &str, passages: &[Passage]) -> Answer {
    let skip: HashSet<String> = SKIP.iter().map(|w| w.to_string()).collect();
    let raw: Vec<String> = question.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(Into::into).collect();
    // Every question word has its own stem and the stems that mean the same.
    let same: Vec<Vec<String>> = SAME.iter().map(|g| g.iter().map(|w| stem(w)).collect()).collect();
    let mut asked: Vec<(String, Vec<String>)> = Vec::new();
    let plain = plain(question);
    for w in plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !skip.contains(*w)) {
        let s = stem(w);
        if !asked.iter().any(|a| a.0 == s) {
            let more = same.iter().filter(|g| g.contains(&s)).flatten().filter(|x| **x != s).cloned().collect();
            asked.push((s, more));
        }
    }
    if asked.is_empty() {
        return Answer { known: false, best: None, others: vec![] };
    }
    let sets: Vec<Words> = passages.iter().map(|p| words_of(p, &skip)).collect();
    let has = |s: &Words, w: &String| s.title.contains(w) || s.text.contains(w) || s.points.contains(w);
    let n = sets.len() as f64;
    // A word that few passages have says more than one that all have. One that none has says most, and is missed.
    let worth: HashMap<&String, f64> = asked.iter().map(|(w, _)| (w, (1.0 + n / (1.0 + sets.iter().filter(|s| has(s, w)).count() as f64)).ln())).collect();
    let all: f64 = worth.values().sum();
    // "How do I" and "where" ask for a way, not for a figure of the client.
    let way = matches!(raw.first().map(String::as_str), Some("how" | "where" | "why" | "who" | "when" | "can" | "should"))
        && !matches!(raw.get(1).map(String::as_str), Some("much" | "many"));
    let mut hits: Vec<(f64, usize)> = sets
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let place = |w: &String| {
                if s.title.contains(w) {
                    1.0
                } else if s.text.contains(w) {
                    0.8
                } else if s.points.contains(w) {
                    0.7
                } else {
                    0.0
                }
            };
            let cover: f64 = asked.iter().map(|(w, more)| worth[w] * more.iter().map(|m| place(m) * 0.9).fold(place(w), f64::max)).sum::<f64>() / all;
            let floor = if passages[i].kind == "figure" { FIGURE_FLOOR } else { FLOOR };
            if cover < floor || (way && passages[i].kind == "figure") {
                return None;
            }
            let near = asked.windows(2).filter(|w| s.pairs.contains(&(w[0].0.clone(), w[1].0.clone()))).count() as f64 / asked.len() as f64;
            // Of two passages that cover the question, the one whose title says little else comes first.
            let title: HashSet<String> = tokens(&passages[i].title).into_iter().filter(|w| !skip.contains(w)).collect();
            let exact = title.iter().filter(|t| asked.iter().any(|(w, more)| w == *t || more.contains(t))).count() as f64 / title.len().max(1) as f64;
            // A phrase that stands whole in the question, and the words that the shown text itself holds.
            let phrase = s.phrases.iter().filter(|t| t.iter().all(|w| asked.iter().any(|a| a.0 == *w))).map(|t| t.len()).max().unwrap_or(0) as f64 / asked.len() as f64;
            let own = asked.iter().filter(|(w, more)| s.text.contains(w) || more.iter().any(|m| s.text.contains(m))).map(|(w, _)| worth[w]).sum::<f64>() / all;
            Some(((cover + near * 0.3 + exact * 0.25 + phrase.min(1.0) * 0.3 + own * 0.3) * f64::from(passages[i].weight) / 100.0, i))
        })
        .collect();
    hits.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut found = hits.into_iter().map(|(_, i)| passages[i].clone());
    let best = found.next();
    Answer { known: best.is_some(), best, others: found.take(4).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(kind: &'static str, title: &str, text: &str, words: &str) -> Passage {
        Passage { kind, title: title.into(), text: text.into(), words: words.into(), weight: 100, source: "Help".into(), ..Default::default() }
    }
    fn all() -> Vec<Passage> {
        vec![
            p("help", "Review and lock", "The reviewer signs and locks the year.", "sign;lock;udin"),
            p("help", "Mapping", "Give each ledger its head.", "map a ledger;head"),
            p("figure", "Trade receivables", "Trade receivables: ₹ 1,00,000.00 at 31 March 2026.", "debtors"),
        ]
    }

    #[test]
    fn a_question_gets_a_passage_word_for_word() {
        let a = answer("Who is signing the year?", &all());
        assert_eq!(a.best.unwrap().text, "The reviewer signs and locks the year.");
        assert_eq!(answer("how do I map ledgers", &all()).best.unwrap().title, "Mapping");
    }

    #[test]
    fn what_is_not_there_is_not_known() {
        for q in ["What is the weather in Chennai?", "", "how do i", "Who won the cricket match?", "lock the bicycle"] {
            let a = answer(q, &all());
            assert!(!a.known && a.best.is_none() && a.others.is_empty(), "{q}: {a:?}");
        }
    }

    #[test]
    fn a_title_does_not_answer_for_what_it_leaves_out() {
        let all = [p("figure", "Bank balances other than cash", "Bank balances: ₹ 60.00", "balance"), p("figure", "Cash and cash equivalents", "Cash: ₹ 329.00", "balance")];
        assert_eq!(answer("What is the cash balance?", &all).best.unwrap().title, "Cash and cash equivalents");
        assert!(!answer("What is the cash balance?", &all[..1]).known);
    }

    #[test]
    fn a_figure_is_given_only_when_it_is_asked_for() {
        assert_eq!(answer("What are the trade receivables?", &all()).best.unwrap().kind, "figure");
        assert_eq!(answer("How much are the debtors", &all()).best.unwrap().kind, "figure");
        assert!(!answer("What are the trade receivables of Kaveri Limited?", &all()).known);
        assert!(!answer("How do I show trade receivables", &all()).known);
    }
}
