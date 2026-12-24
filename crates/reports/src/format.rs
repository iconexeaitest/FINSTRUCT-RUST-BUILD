//! Report formats of the office's own: a person's wording taken from a Word file or from last year, set beside the
//! program's, paragraph by paragraph.
//!
//! Only wording comes in. Names, dates, amounts and note numbers become fields in curly brackets, and their values are
//! always those of this year's own paragraph. A paragraph is known by the program's text with the same fields, so when an
//! answer or the opinion changes that text, the other wording no longer applies and the program's text comes back.
use crate::doc::{own_key, Block, Doc, Own};
use crate::read_docx::Piece;
use crate::{long_date, Gap, Given, Kind, DAYS, GAP, MONTHS};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

// ---------- what the program watches for ----------

#[derive(Deserialize)]
pub struct Order {
    pub text: String,
    pub source: String,
    pub url: String,
}
#[derive(Deserialize)]
struct Alias {
    words: String,
    is: String,
}
#[derive(Deserialize)]
pub struct Superseded {
    pub phrases: Vec<String>,
    pub text: String,
    pub source: String,
    pub url: String,
}
#[derive(Deserialize)]
pub struct Rules {
    pub order: Order,
    headings: Vec<Alias>,
    pub superseded: Vec<Superseded>,
}

pub fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/REPORT_FORMATS.json")).expect("REPORT_FORMATS.json is checked by the tests"))
}

// ---------- what is kept ----------

/// One paragraph of the program with a person's wording for it. `standard` and `words` hold fields, never values.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub part: String,
    pub key: String,
    pub standard: String,
    pub words: String,
    #[serde(rename = "use")]
    pub used: bool,
    /// What reading the file left unsure. It stays until a person changes or takes the words.
    #[serde(default)]
    pub warn: Vec<String>,
}

/// A paragraph that only the person's format has. It is asked about every year before it is printed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Extra {
    pub id: String,
    pub part: String,
    /// The paragraph it stands after, or else the end of this section.
    pub after: String,
    pub section: String,
    /// A heading of the format that the program does not have.
    #[serde(default)]
    pub under: String,
    pub words: String,
    #[serde(rename = "use")]
    pub used: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Spec {
    pub items: Vec<Item>,
    pub extras: Vec<Extra>,
    #[serde(default)]
    pub not_taken: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Paragraphs that say the same as the program, as part:key.
    #[serde(default)]
    pub same: Vec<String>,
    #[serde(default)]
    pub parts: Vec<String>,
    /// The names and the year the file was read with.
    #[serde(default)]
    pub read_as: Vec<String>,
    /// Meant for every client of the office. It stays with the client it was read for until it is approved.
    #[serde(default)]
    pub office: bool,
}

impl Spec {
    /// The annexures often come as files of their own, so a second file fills up the first.
    pub fn add(&mut self, new: Spec) {
        for i in new.items {
            self.items.retain(|x| (&x.part, &x.key) != (&i.part, &i.key));
            self.same.retain(|s| *s != format!("{}:{}", i.part, i.key));
            self.items.push(i);
        }
        for e in new.extras {
            if !self.extras.iter().any(|x| x.id == e.id) {
                self.extras.push(e);
            }
        }
        for (to, from) in
            [(&mut self.not_taken, new.not_taken), (&mut self.warnings, new.warnings), (&mut self.same, new.same), (&mut self.parts, new.parts), (&mut self.read_as, new.read_as)]
        {
            for x in from {
                if !to.contains(&x) {
                    to.push(x);
                }
            }
        }
    }
}

/// A format as it is used for one report.
#[derive(Clone, Debug)]
pub struct Chosen {
    pub code: String,
    pub spec: Spec,
}

pub fn extra_key(code: &str, id: &str) -> String {
    format!("extra.{code}.{id}")
}

// ---------- fields ----------

/// The names and the year behind a text.
#[derive(Clone, Debug, Default)]
pub struct Fields {
    /// The first is the name that is printed.
    pub company: Vec<String>,
    pub year_end: i32,
    /// Answers in a person's words, with their question.
    pub answers: Vec<(String, String)>,
}

const FIXED: [&str; 5] = ["company", "year end", "last year end", "fy", "last fy"];

impl Fields {
    pub fn of(g: &Given) -> Self {
        let mut f = Fields { company: vec![g.books.company.clone()], year_end: g.books.year_end, answers: vec![] };
        f.add_answers(g.answers);
        if let Some(o) = g.opinion {
            [&o.basis, &o.emphasis, &o.going_concern, &o.other, &o.board].into_iter().for_each(|t| f.add("opinion", t));
        }
        f
    }
    pub fn add_answers(&mut self, answers: &BTreeMap<String, Value>) {
        for (k, v) in answers {
            match crate::question(k).map(|q| q.kind) {
                // A note number is found by the word before it.
                Some(Kind::Text) if k != "pending_litigation_note" => self.add(k, v.as_str().unwrap_or("")),
                Some(Kind::Status) => self.add(k, v["words"].as_str().unwrap_or("")),
                _ => {}
            }
        }
    }
    fn add(&mut self, key: &str, text: &str) {
        let lines = crate::lines(text);
        let mut put = |t: &str| {
            let t = t.trim().trim_end_matches([':', '.']).trim_matches(['"', '“', '”']).trim();
            let plain = ["none", "nil", "not applicable", "company", "the company", "yes", "no"].contains(&t.to_lowercase().as_str());
            if t.chars().count() >= 4 && !plain && !t.contains(" | ") && !self.answers.iter().any(|a| a.1 == t) {
                self.answers.push((key.into(), t.into()));
                // A reason is printed in the middle of a sentence.
                let low: String = t.chars().take(1).flat_map(char::to_lowercase).chain(t.chars().skip(1)).collect();
                if low != t {
                    self.answers.push((key.into(), low));
                }
            }
        };
        if lines.len() > 1 {
            put(&lines.join(" "));
        }
        for l in &lines {
            put(l);
            // "Label: words" can stand in two places.
            if let Some((a, b)) = l.split_once(':').filter(|x| x.1.trim().chars().count() > 12) {
                put(a);
                put(b);
            }
        }
    }
    fn fixed(&self, name: &str) -> Option<String> {
        let y = self.year_end;
        let fy = |y: i32| format!("{}-{:02}", y - 1, y % 100);
        Some(match name {
            "company" => self.company.first()?.clone(),
            "year end" => format!("31 March {y}"),
            "last year end" => format!("31 March {}", y - 1),
            "fy" => fy(y),
            "last fy" => fy(y - 1),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
struct Tok {
    kind: &'static str,
    /// What the value is, however it is written: a date as one form, an answer by its question.
    id: String,
    value: String,
}
#[derive(Clone, Debug)]
enum Seg {
    Text(String),
    /// A field that is already in curly brackets.
    Slot(String),
    Tok(Tok),
}

fn fold(c: char) -> char {
    match c {
        '‘' | '’' | 'ʼ' | '`' | '´' => '\'',
        '“' | '”' | '„' => '"',
        '–' | '—' | '‑' | '−' => '-',
        c => c,
    }
}
/// The words alone, for telling whether two texts say the same.
fn norm(t: &str) -> String {
    t.replace("**", "").chars().map(fold).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}
fn low(t: &str) -> String {
    norm(t).to_lowercase()
}

fn cut(text: &str, f: &Fields) -> Vec<Seg> {
    let mut segs = Vec::new();
    let mut rest = text;
    while let Some((a, b)) = rest.find('{').and_then(|a| rest[a..].find('}').map(|b| (a, a + b))) {
        segs.push(Seg::Text(rest[..a].into()));
        segs.push(Seg::Slot(rest[a + 1..b].trim().into()));
        rest = &rest[b + 1..];
    }
    segs.push(Seg::Text(rest.into()));
    let mut needles: Vec<(&'static str, &str, &str)> = f.company.iter().map(|c| ("company", "", c.as_str())).collect();
    needles.extend(f.answers.iter().map(|(k, v)| (if k == "cin" { "cin" } else { "answer" }, k.as_str(), v.as_str())));
    // A registered office that names the town goes before the town.
    needles.sort_by_key(|n| std::cmp::Reverse(n.2.len()));
    for (kind, id, t) in needles.into_iter().filter(|n| n.2.chars().count() >= 3) {
        segs = segs
            .into_iter()
            .flat_map(|s| match s {
                Seg::Text(s) => literal(&s, t, kind, id),
                s => vec![s],
            })
            .collect();
    }
    segs.into_iter()
        .flat_map(|s| match s {
            Seg::Text(s) => scan(&s, f.year_end),
            s => vec![s],
        })
        .filter(|s| !matches!(s, Seg::Text(t) if t.is_empty()))
        .collect()
}

fn literal(s: &str, needle: &str, kind: &'static str, id: &str) -> Vec<Seg> {
    let (mut out, mut from, mut at) = (Vec::new(), 0, 0);
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    // A name is often in capitals on the first page of a report.
    let any_case = kind == "company";
    while let Some(i) = if any_case { find_any_case(&s[at..], needle) } else { s[at..].find(needle).map(|i| (i, i + needle.len())) } {
        let (a, b) = (at + i.0, at + i.1);
        if letter(s[..a].chars().next_back()) || letter(s[b..].chars().next()) {
            at = a + s[a..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        out.push(Seg::Text(s[from..a].into()));
        out.push(Seg::Tok(Tok { kind, id: id.into(), value: s[a..b].into() }));
        (from, at) = (b, b);
    }
    out.push(Seg::Text(s[from..].into()));
    out
}
fn find_any_case(s: &str, needle: &str) -> Option<(usize, usize)> {
    let n: Vec<char> = needle.chars().map(|c| fold(c).to_ascii_lowercase()).collect();
    s.char_indices().find_map(|(i, _)| {
        let mut end = i;
        let mut it = s[i..].char_indices();
        for want in &n {
            let (at, c) = it.next()?;
            if fold(c).to_ascii_lowercase() != *want {
                return None;
            }
            end = i + at + c.len_utf8();
        }
        Some((i, end))
    })
}

const COUNTS: [&str; 14] = ["no", "nil", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

/// Reads forward over letters. Every step that fits returns the place after it.
struct Look<'a>(&'a [char]);
impl Look<'_> {
    fn digits(&self, i: usize) -> usize {
        self.0[i.min(self.0.len())..].iter().take_while(|c| c.is_ascii_digit()).count()
    }
    fn number(&self, i: usize, n: usize) -> i32 {
        self.0[i..i + n].iter().collect::<String>().parse().unwrap_or(0)
    }
    fn spaces(&self, mut i: usize) -> usize {
        while self.0.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        i
    }
    fn word(&self, i: usize) -> (String, usize) {
        let n = self.0[i.min(self.0.len())..].iter().take_while(|c| c.is_alphabetic()).count();
        (self.0[i.min(self.0.len())..i + n].iter().collect::<String>().to_lowercase(), i + n)
    }
    fn is(&self, i: usize, set: &[char]) -> usize {
        i + usize::from(self.0.get(i).is_some_and(|c| set.contains(c)))
    }
    fn month(&self, i: usize) -> Option<(u32, usize)> {
        let (w, e) = self.word(i);
        let m = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(&w) || ((3..=4).contains(&w.len()) && m.get(..w.len()).is_some_and(|m| m.eq_ignore_ascii_case(&w))))?;
        Some((m as u32 + 1, self.is(e, &['.'])))
    }
    /// A year, or a place left open for one in a blank format.
    fn year(&self, i: usize) -> Option<(Option<i32>, usize)> {
        if self.digits(i) == 4 {
            let y = self.number(i, 4);
            return (1900..2100).contains(&y).then_some((Some(y), i + 4));
        }
        let open = |c: &char| matches!(c, 'x' | 'X' | '_' | '.' | '*' | '0'..='9');
        match self.0.get(i)? {
            a @ ('<' | '[') => {
                let end = if *a == '<' { '>' } else { ']' };
                self.0[i..].iter().take(30).position(|c| *c == end).map(|n| (None, i + n + 1))
            }
            _ => {
                let n = self.0[i..].iter().take_while(|c| open(c)).count();
                (n >= 4 && self.0[i..i + n].iter().filter(|c| !c.is_ascii_digit()).count() >= 2).then_some((None, i + n))
            }
        }
    }
    fn day(&self, i: usize) -> Option<(u32, usize)> {
        let n = self.digits(i);
        let d = (1..=2).contains(&n).then(|| self.number(i, n)).filter(|d| (1..=31).contains(d))?;
        let (w, e) = self.word(self.spaces(i + n));
        Some((d as u32, if ["st", "nd", "rd", "th"].contains(&w.as_str()) { e } else { i + n }))
    }
    fn date(&self, i: usize) -> Option<((Option<i32>, u32, u32), usize)> {
        let (w, e) = self.word(i);
        if DAYS.iter().any(|d| d.eq_ignore_ascii_case(&w)) {
            let at = self.spaces(self.is(self.spaces(self.is(e, &[','])), &[',']));
            // A second weekday is no date, and following a long row of them would never end.
            let again = DAYS.iter().any(|d| d.eq_ignore_ascii_case(&self.word(at).0));
            return if at > e && !again { self.date(at) } else { None };
        }
        if let Some((d, e)) = self.day(i) {
            let mut at = self.spaces(self.is(e, &[',', '-']));
            let (w, e2) = self.word(at);
            if w == "day" {
                let (w, e3) = self.word(self.spaces(e2));
                at = self.spaces(if w == "of" { e3 } else { e2 });
            }
            if let Some((m, e)) = self.month(at) {
                let (y, e) = self.year(self.spaces(self.is(self.spaces(e), &[',', '-'])))?;
                return Some(((y, m, d), e));
            }
        }
        if let Some((m, e)) = self.month(i) {
            let (d, e) = self.day(self.spaces(e))?;
            let (y, e) = self.year(self.spaces(self.is(self.spaces(e), &[','])))?;
            return Some(((y, m, d), e));
        }
        // 31-03-2026 and 2026-03-31.
        let a = self.digits(i);
        let sep = *self.0.get(i + a).filter(|c| matches!(c, '-' | '/' | '.'))?;
        let b = self.digits(i + a + 1);
        let c = i + a + 1 + b + 1;
        if self.0.get(c - 1) != Some(&sep) || !(1..=2).contains(&b) {
            return None;
        }
        let (n, m) = (self.digits(c), self.number(i + a + 1, b) as u32);
        let (y, d, e) = match (a, n) {
            (4, 1 | 2) => (self.number(i, 4), self.number(c, n), c + n),
            (1 | 2, 4) => (self.number(c, 4), self.number(i, a), c + 4),
            _ => return None,
        };
        ((1..=12).contains(&m) && (1..=31).contains(&d) && (1900..2100).contains(&y)).then_some(((Some(y), m, d as u32), e))
    }
}

/// Finds dates, years, amounts, note numbers and counts. A date that belongs to a notification is part of the law.
fn scan(s: &str, year_end: i32) -> Vec<Seg> {
    let c: Vec<char> = s.chars().collect();
    let l = Look(&c);
    let text = |a: usize, b: usize| c[a..b].iter().collect::<String>();
    let (mut out, mut from, mut i) = (Vec::new(), 0, 0);
    while i < c.len() {
        if !c[i].is_alphanumeric() && c[i] != '₹' || i > 0 && c[i].is_alphanumeric() && c[i - 1].is_alphanumeric() {
            i += 1;
            continue;
        }
        let mut hit: Option<(usize, usize, &'static str, String)> = None;
        let near = || text(i.saturating_sub(90), i).to_lowercase();
        if let Some(((y, m, d), e)) = l.date(i) {
            let before = near();
            if before.trim_end().ends_with("dated") && ["notification", "g.s.r", "s.o", "order"].iter().any(|w| before.contains(w)) && y.is_some() {
                i = e;
                continue;
            }
            let march = (m, d) == (3, 31);
            hit = Some(match y {
                None if march => (i, e, "year end", String::new()),
                Some(y) if march && y == year_end => (i, e, "year end", String::new()),
                Some(y) if march && y == year_end - 1 => (i, e, "last year end", String::new()),
                y => (i, e, "date", long_date((y.unwrap_or(0), m, d))),
            });
        } else if c[i].is_ascii_digit() {
            let n = l.digits(i);
            let b = l.digits(i + n + 1);
            let dash = c.get(i + n).is_some_and(|x| matches!(x, '-' | '–' | '/'));
            let next = |a: i32, b_: i32| if b == 2 { b_ == (a + 1) % 100 } else { b_ == a + 1 };
            if n == 4 && dash && (b == 2 || b == 4) && next(l.number(i, 4), l.number(i + 5, b)) {
                let (y, before) = (l.number(i, 4) + 1, near());
                let assessment = ["ay", "a.y.", "assessment year"].iter().any(|w| before.trim_end().ends_with(w));
                let kind = if assessment {
                    "year"
                } else if y == year_end {
                    "fy"
                } else if y == year_end - 1 {
                    "last fy"
                } else {
                    "year"
                };
                hit = Some((i, i + 5 + b, kind, y.to_string()));
            } else if n == 4 && (1990..2100).contains(&l.number(i, 4)) && !lawful(&c[..i].iter().copied().map(fold).collect::<Vec<_>>()) {
                hit = Some((i, i + 4, "year", text(i, i + 4)));
            } else if n <= 3 {
                let (w, e) = l.word(i + n);
                if ["st", "nd", "rd", "th"].contains(&w.as_str()) {
                    hit = Some((i, e, "nth", text(i, i + n)));
                }
            }
        } else if let Some(at) = if c[i] == '₹' {
            Some(i + 1)
        } else {
            let (w, e) = l.word(i);
            ["rs", "inr", "rupees"].contains(&w.as_str()).then(|| l.is(e, &['.']))
        } {
            let at = l.spaces(at);
            let mut e = at + c[at.min(c.len())..].iter().take_while(|x| x.is_ascii_digit() || matches!(x, ',' | '.')).count();
            while e > at && !c[e - 1].is_ascii_digit() {
                e -= 1;
            }
            if e > at {
                let (w, e2) = l.word(l.spaces(e));
                if ["crore", "crores", "lakh", "lakhs", "million", "billion", "thousand"].contains(&w.as_str()) {
                    e = e2;
                } else if c.get(e) == Some(&'/') && c.get(e + 1) == Some(&'-') {
                    e += 2;
                }
                hit = Some((i, e, "amount", text(at, e)));
            }
        } else {
            let (w, e) = l.word(i);
            if w == "note" || w == "notes" {
                let (no, e2) = l.word(l.spaces(e));
                let at = l.spaces(if no == "no" || no == "nos" || no == "number" { l.is(e2, &['.']) } else { e });
                let n = l.digits(at);
                if n > 0 && n < 4 {
                    let mut e = at + n;
                    while c.get(e) == Some(&'.') && l.digits(e + 1) > 0 {
                        e += 1 + l.digits(e + 1);
                    }
                    hit = Some((at, e, "note", text(at, e)));
                }
            } else if COUNTS.contains(&w.as_str()) && c.get(e) == Some(&' ') && c.get(e + 1) == Some(&'(') && l.digits(e + 2) > 0 && c.get(e + 2 + l.digits(e + 2)) == Some(&')') {
                let e = e + 3 + l.digits(e + 2);
                hit = Some((i, e, "count", text(i, e)));
            } else if c.len() >= i + 21 && c.get(i + 21).is_none_or(|x| !x.is_alphanumeric()) {
                let t = text(i, i + 21);
                let shape: String = t
                    .chars()
                    .map(|c| {
                        if c.is_ascii_digit() {
                            '9'
                        } else if c.is_ascii_uppercase() {
                            'A'
                        } else {
                            '-'
                        }
                    })
                    .collect();
                if shape == "A99999AA9999AAA999999" {
                    hit = Some((i, i + 21, "cin", t));
                }
            }
        }
        match hit {
            Some((a, b, kind, id)) => {
                out.push(Seg::Text(text(from, a)));
                out.push(Seg::Tok(Tok { kind, id, value: text(a, b) }));
                (from, i) = (b, b);
            }
            None => i += 1,
        }
    }
    out.push(Seg::Text(text(from, c.len())));
    out
}

/// A text with fields in place of its names, dates and numbers, and what they were.
#[derive(Clone, Debug)]
pub struct Split {
    pub pattern: String,
    values: Vec<(String, Tok)>,
}

pub fn split(text: &str, f: &Fields) -> Split {
    let (mut pattern, mut values): (String, Vec<(String, Tok)>) = (String::new(), Vec::new());
    for s in cut(text, f) {
        match s {
            Seg::Text(t) => pattern.push_str(&t),
            Seg::Slot(n) => pattern.push_str(&format!("{{{n}}}")),
            Seg::Tok(t) => {
                let name = if FIXED.contains(&t.kind) { t.kind.to_string() } else { format!("{} {}", t.kind, values.iter().filter(|v| v.1.kind == t.kind).count() + 1) };
                pattern.push_str(&format!("{{{name}}}"));
                values.push((name, t));
            }
        }
    }
    Split { pattern, values }
}

impl Split {
    fn has(&self, name: &str) -> bool {
        self.values.iter().any(|v| v.0 == name)
    }
}

fn slots(words: &str) -> Vec<String> {
    words.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0.trim().to_string()).collect()
}

/// A text of the person with the field names of the program's paragraph. False when a field was put by its order alone.
fn as_fields(text: &str, f: &Fields, std: Option<&Split>) -> (String, bool) {
    let segs = cut(text, f);
    let (mut out, mut sure) = (String::new(), true);
    let distinct = |l: &mut dyn Iterator<Item = &Tok>, kind: &str| {
        let mut v: Vec<String> = Vec::new();
        for t in l.filter(|t| t.kind == kind) {
            if !v.contains(&t.id) {
                v.push(t.id.clone());
            }
        }
        v
    };
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for s in &segs {
        match s {
            Seg::Text(t) => out.push_str(t),
            Seg::Slot(n) => out.push_str(&format!("{{{n}}}")),
            Seg::Tok(t) if FIXED.contains(&t.kind) => out.push_str(&format!("{{{}}}", t.kind)),
            Seg::Tok(t) => {
                let of: Vec<&(String, Tok)> = std.map(|s| s.values.iter().filter(|v| v.1.kind == t.kind).collect()).unwrap_or_default();
                // The same value, or for last year's text the value at the same place.
                let same: Vec<&&(String, Tok)> = of.iter().filter(|v| v.1.id == t.id).collect();
                let name = if same.is_empty() && t.kind != "answer" {
                    let mine = distinct(&mut segs.iter().filter_map(|s| if let Seg::Tok(t) = s { Some(t) } else { None }), t.kind);
                    let theirs = distinct(&mut of.iter().map(|v| &v.1), t.kind);
                    sure &= mine.len() < 2;
                    (mine.len() == theirs.len()).then(|| mine.iter().position(|x| *x == t.id)).flatten().and_then(|i| of.iter().find(|v| v.1.id == theirs[i])).map(|v| v.0.clone())
                } else {
                    let n = seen.entry(format!("{}{}", t.kind, t.id)).or_default();
                    *n += 1;
                    same.get(*n - 1).or(same.last()).map(|v| v.0.clone())
                };
                match name {
                    Some(n) => out.push_str(&format!("{{{n}}}")),
                    None => out.push_str(&t.value),
                }
            }
        }
    }
    // "M/s" before the name of the client is a way of writing, not a name.
    for m in ["M/s. ", "M/s ", "M/S. ", "M/S ", "Messrs. ", "Messrs "] {
        out = out.replace(&format!("{m}{{company}}"), "{company}");
    }
    (out, sure)
}

/// The words with this year's values. None when a field has no value this year.
fn fill(words: &str, std: Option<&Split>, f: &Fields) -> Option<String> {
    let mut out = String::new();
    for (i, p) in words.split('{').enumerate() {
        match p.split_once('}').filter(|_| i > 0) {
            Some((name, rest)) => {
                let name = name.trim();
                out.push_str(&match std.and_then(|s| s.values.iter().find(|v| v.0 == name)) {
                    Some(v) => v.1.value.clone(),
                    None => f.fixed(name)?,
                });
                out.push_str(rest);
            }
            None if i > 0 => return None,
            None => out.push_str(p),
        }
    }
    Some(out)
}

// ---------- what stands against a wording ----------

/// Words that turn a sentence round.
const TURNS: [&str; 28] = [
    "not",
    "no",
    "none",
    "nil",
    "nor",
    "neither",
    "never",
    "except",
    "unless",
    "without",
    "cannot",
    "unable",
    "fail",
    "failed",
    "qualified",
    "adverse",
    "disclaimer",
    "disclaim",
    "disclaimed",
    "inapplicable",
    "profit",
    "loss",
    "surplus",
    "deficit",
    "delay",
    "default",
    "defaulted",
    "material",
];

fn turns(t: &str) -> Vec<String> {
    let mut v: Vec<String> = words_of(t)
        .into_iter()
        .filter(|w| TURNS.contains(&w.as_str()))
        .map(|w| match w.as_str() {
            "none" | "nil" => "no".into(),
            "cannot" => "not".into(),
            "failed" => "fail".into(),
            "disclaimed" | "disclaimer" => "disclaim".into(),
            "defaulted" => "default".into(),
            _ => w,
        })
        .collect();
    v.sort();
    v
}

/// The clauses and paragraphs that a text names: "3(ix)(a)", "2(h)".
fn cites(t: &str) -> BTreeSet<String> {
    let t = low(t).replace(' ', "");
    ["clause", "paragraph"]
        .iter()
        .flat_map(|w| t.match_indices(w).map(move |(i, _)| i + w.len()))
        .filter_map(|i| {
            let r = t[i..].trim_start_matches('s');
            let e = r.char_indices().find(|(_, c)| !(c.is_ascii_digit() || matches!(c, '(' | ')') || "ivxabcdefgh".contains(*c))).map_or(r.len(), |x| x.0);
            let e = r[..e].rfind(')').map(|x| x + 1)?;
            r.starts_with(|c: char| c.is_ascii_digit()).then(|| r[..e].to_string())
        })
        .collect()
}

const LAW: [&str; 49] = [
    "section",
    "sections",
    "subsection",
    "subsections",
    "sec",
    "clause",
    "clauses",
    "subclause",
    "rule",
    "rules",
    "regulation",
    "regulations",
    "paragraph",
    "paragraphs",
    "para",
    "paras",
    "schedule",
    "article",
    "articles",
    "sa",
    "sas",
    "as",
    "ias",
    "ifrs",
    "standard",
    "standards",
    "ss",
    "sqc",
    "act",
    "order",
    "code",
    "ethics",
    "directions",
    "guidelines",
    "form",
    "annexure",
    "annexures",
    "appendix",
    "part",
    "chapter",
    "mgt",
    "aoc",
    "adt",
    "dir",
    "caro",
    "sq",
    "sre",
    "srs",
    "sae",
];

/// Numbers in a text that are neither a field nor a reference to the law nor in the program's own paragraph.
fn loose(words: &str, standard: &str) -> Vec<String> {
    let blank = |t: &str| {
        let mut out = String::new();
        for (i, p) in t.split('{').enumerate() {
            out.push_str(if i == 0 { p } else { p.split_once('}').map_or(p, |x| x.1) });
            out.push('\u{1}');
        }
        out
    };
    let runs = |t: &str| -> Vec<(usize, String)> {
        let c: Vec<char> = t.chars().collect();
        let mut v = Vec::new();
        let mut i = 0;
        while i < c.len() {
            let n = c[i..].iter().take_while(|x| x.is_ascii_digit()).count();
            if n > 0 {
                v.push((i, c[i..i + n].iter().collect()));
            }
            i += n.max(1);
        }
        v
    };
    let (text, own) = (blank(words), blank(standard));
    let allowed: BTreeSet<String> = runs(&own).into_iter().map(|r| r.1).collect();
    let c: Vec<char> = text.chars().map(fold).collect();
    let around = |i: usize, n: usize| c[i.saturating_sub(14)..(i + n + 14).min(c.len())].iter().filter(|c| **c != '\u{1}').collect::<String>().trim().to_string();
    let mut out = Vec::new();
    for (i, n) in runs(&text) {
        let after: String = c[i + n.len()..].iter().take(14).collect::<String>().trim_start().to_lowercase();
        let counted = ["%", "per cent", "percent", "crore", "lakh", "million", "day", "month", "year", "director", "meeting"].iter().any(|w| after.starts_with(w));
        let mark = i > 0 && c[i - 1] == '(' && after.starts_with(')') && n.len() < 3 && {
            let k: usize = n.parse().unwrap_or(0);
            k == 1 || text.contains(&format!("({})", k.saturating_sub(1)))
        };
        if allowed.contains(&n) || mark || (!counted && lawful(&c[..i])) {
            continue;
        }
        out.push(around(i, n.len()));
    }
    out
}

/// Whether a number after these letters belongs to a reference such as "sections 177 and 188" or "Act, 2013".
fn lawful(before: &[char]) -> bool {
    let mut b = before;
    loop {
        while b.last().is_some_and(|c| c.is_ascii_digit() || matches!(c, ' ' | ',' | '.' | '-' | '/' | '(' | ')' | '\'' | '"' | '&' | ':')) {
            b = &b[..b.len() - 1];
        }
        let n = b.iter().rev().take_while(|c| c.is_alphabetic()).count();
        if n == 0 {
            return false;
        }
        let w: String = b[b.len() - n..].iter().collect::<String>().to_lowercase();
        let rest = &b[..b.len() - n];
        let joined: String = b[b.len().saturating_sub(5)..].iter().collect::<String>().to_lowercase();
        if LAW.contains(&w.as_str()) || joined.ends_with("g.s.r") || joined.ends_with("s.o") || w == "gsr" || (w == "in" && rest.ends_with(&['e', 'd', ' '])) {
            return true;
        }
        let bracket = before.get(b.len()) == Some(&')') && w.len() < 6;
        let number = rest.iter().rev().find(|c| **c != ' ').is_some_and(|c| c.is_ascii_digit() || *c == ')');
        if !(bracket || w == "no" || (["and", "or", "to"].contains(&w.as_str()) && number)) {
            return false;
        }
        b = rest;
    }
}

/// Why these words cannot be used, and what a person should look at before using them.
#[derive(Default, Debug, Serialize, PartialEq)]
pub struct Against {
    pub stops: Vec<String>,
    pub asks: Vec<String>,
    /// The law has moved on, with the place to read it.
    pub old: bool,
}

pub fn against(words: &str, std: Option<&Split>, f: &Fields) -> Against {
    let mut a = Against::default();
    let standard = std.map_or("", |s| s.pattern.as_str());
    if norm(words).is_empty() {
        a.stops.push("There are no words".into());
    }
    if words.matches('{').count() != words.matches('}').count() {
        a.stops.push("A curly bracket is not closed".into());
    }
    let mine = slots(words);
    for s in &mine {
        if !FIXED.contains(&s.as_str()) && !std.is_some_and(|x| x.has(s)) {
            a.stops.push(format!("{{{s}}} has no value here. Take it out"));
        }
    }
    for (n, t) in std.map(|s| s.values.as_slice()).unwrap_or_default() {
        if mine.contains(n) {
            continue;
        }
        if FIXED.contains(&t.kind) {
            a.asks.push(format!("The program's paragraph names {{{n}}} and yours does not"));
        } else {
            a.stops.push(format!("The program's paragraph states {{{n}}}, now “{}”. Put {{{n}}} in", t.value));
        }
    }
    a.asks.dedup();
    let mut left = String::new();
    for s in cut(words, f) {
        match s {
            // A name of this client, or the year itself, can only be a field.
            Seg::Tok(t) => a.stops.push(format!("“{}” belongs to one client or year. Put a field in curly brackets in its place, or take it out", t.value)),
            Seg::Slot(_) => left.push_str("{x}"),
            Seg::Text(t) => left.push_str(&t),
        }
    }
    for n in loose(&left, standard) {
        a.stops.push(format!("The number in “{n}” is no reference to the law. Take it out or put a field in its place"));
    }
    let plain: String = left.replace("{x}", " ");
    if plain.contains(['<', '>'])
        || (plain.contains("__") && !standard.contains("__"))
        || plain.contains("....")
        || words_of(&plain).iter().any(|w| w.len() > 1 && w.chars().all(|c| c == 'x'))
        || plain.contains("[or")
    {
        a.stops.push("A place to fill in is still open in these words".into());
    }
    for n in ["Mr", "Mrs", "Ms", "Dr", "Shri", "Smt", "M/s", "Ltd", "Pvt", "Limited", "LLP", "& Co", "& Associates", "DIN", "Membership No"] {
        let at = |t: &str| {
            t.match_indices(n).any(|(i, _)| {
                let rest = &t[i + n.len()..];
                !t[..i].ends_with(char::is_alphanumeric)
                    && !rest.starts_with(char::is_alphanumeric)
                    && !(n == "Limited" && (rest.starts_with(" Liab") || rest.starts_with(" liab")))
            })
        };
        if at(&plain) && !at(standard) {
            a.stops.push(format!("“{n}” names a person or a firm. Take the name out: names come from the answers"));
        }
    }
    let l = low(words);
    for s in &rules().superseded {
        if s.phrases.iter().any(|p| l.contains(p.as_str())) {
            a.old = true;
            a.stops.push(format!("{}. Source: {}", s.text, s.source));
        }
    }
    if std.is_some() {
        if turns(words) != turns(standard) {
            a.asks.push("One of the two says “not”, “except”, “loss” or a word like it, and the other does not. Read both".into());
        }
        let (c, d) = (cites(words), cites(standard));
        if !c.is_subset(&d) {
            a.asks.push("Your words name another clause or paragraph than the program's paragraph".into());
        }
        let s = low(standard);
        for w in ["cash flow", "changes in equity", "comprehensive income", "standalone", "consolidated"] {
            if l.contains(w) != s.contains(w) {
                a.asks.push(format!("Only {} “{w}”. Read both", if l.contains(w) { "yours says" } else { "the program's paragraph says" }));
            }
        }
    }
    a.stops.dedup();
    a
}

// ---------- the program's own paragraphs ----------

/// One paragraph of the program that a person may word in another way.
#[derive(Clone, Debug)]
pub struct Std {
    pub part: &'static str,
    pub section: String,
    pub key: String,
    pub text: String,
    pub split: Split,
    /// It is the person's own answer, or not answered yet, so there is no wording of the program in it.
    pub answer: bool,
}

pub fn key_of(kind: &str, pattern: &str) -> String {
    own_key(kind, &norm(pattern)).rsplit('.').next().unwrap_or("").into()
}

/// The part of a report and the section each block is in.
struct Places {
    kind: &'static str,
    part: &'static str,
    section: String,
}
impl Places {
    fn new(kind: &str) -> Self {
        let kind = match kind {
            "board" => "board",
            "notice" => "notice",
            _ => "main",
        };
        Places { kind, part: kind, section: String::new() }
    }
    fn at(&mut self, b: &Block, f: &Fields) {
        match b {
            Block::Title { text, listed } => {
                self.section = if *listed && self.kind != "main" { plain_head(text, f) } else { String::new() };
                if self.kind == "main" && *listed {
                    self.part = match () {
                        _ if text.starts_with("Annexure A") => "caro",
                        _ if text.starts_with("Annexure B") => "ifc",
                        _ => "other",
                    };
                }
            }
            Block::Heading { text, .. } => self.section = plain_head(text, f),
            _ => {}
        }
    }
}

fn plain_head(t: &str, f: &Fields) -> String {
    norm(&split(unmark(t).1, f).pattern)
}

pub fn standards(kind: &str, doc: &Doc, f: &Fields) -> Vec<Std> {
    let mut p = Places::new(kind);
    let mut out = Vec::new();
    for b in &doc.blocks {
        p.at(b, f);
        let (Block::Para { text, .. } | Block::Item { text, .. }) = b else { continue };
        let s = split(text, f);
        out.push(Std { part: p.part, section: p.section.clone(), key: key_of(kind, &s.pattern), text: text.clone(), answer: only_values(text, f), split: s });
    }
    out
}

/// The text is a person's answer, whole, or has a question open.
fn only_values(text: &str, f: &Fields) -> bool {
    text.contains(GAP) || {
        let segs = cut(text, f);
        segs.iter().any(|s| matches!(s, Seg::Tok(t) if t.kind == "answer")) && !segs.iter().any(|s| matches!(s, Seg::Text(t) if t.contains(char::is_alphabetic)))
    }
}

/// The mark of a list item and what follows it.
fn unmark(t: &str) -> (&str, &str) {
    let cut = |n: usize| (&t[..n], &t[n..]);
    if let Some(i) = t.find('\t').filter(|i| t[..*i].chars().count() <= 8) {
        return cut(i + 1);
    }
    if let Some(c) = t.chars().next().filter(|c| "•-–·*".contains(*c)) {
        let n = c.len_utf8() + t[c.len_utf8()..].len() - t[c.len_utf8()..].trim_start().len();
        return cut(n);
    }
    let inner = t.trim_start_matches('(');
    let n = inner.chars().take_while(char::is_ascii_alphanumeric).count();
    let short = &inner[..n];
    let mark = n > 0 && (n < 3 && short.bytes().all(|b| b.is_ascii_digit()) || n == 1 || short.to_lowercase().chars().all(|c| "ivx".contains(c)));
    let after = &inner[n..];
    let closed = after.starts_with(')') || (after.starts_with('.') && !t.starts_with('('));
    if mark && closed && (after.len() == 1 || after[1..].starts_with(char::is_whitespace)) {
        return cut(t.len() - after[1..].trim_start().len());
    }
    cut(0)
}

// ---------- reading a file beside them ----------

fn words_of(t: &str) -> Vec<String> {
    low(t).split(|c: char| !c.is_alphanumeric() && c != '{').filter(|w| !w.is_empty()).map(Into::into).collect()
}

struct Bag(BTreeSet<String>, BTreeSet<String>);
impl Bag {
    fn new(t: &str) -> Self {
        let w = words_of(t);
        Bag(w.iter().cloned().collect(), w.windows(2).map(|p| p.join(" ")).collect())
    }
    fn like(&self, o: &Bag) -> f64 {
        let share =
            |a: &BTreeSet<String>, b: &BTreeSet<String>| if a.is_empty() || b.is_empty() { 0.0 } else { 2.0 * a.intersection(b).count() as f64 / (a.len() + b.len()) as f64 };
        if self.1.is_empty() || o.1.is_empty() {
            return share(&self.0, &o.0);
        }
        (share(&self.0, &o.0) + share(&self.1, &o.1)) / 2.0
    }
}

fn head_like(a: &str, b: &str) -> f64 {
    let w = |t: &str| -> BTreeSet<String> {
        words_of(t).into_iter().filter(|w| !["the", "of", "for", "and", "on", "a", "to", "s", "in", "with"].contains(&w.as_str())).map(|w| w.chars().take(8).collect()).collect()
    };
    let (a, b) = (w(a), w(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    2.0 * a.intersection(&b).count() as f64 / (a.len() + b.len()) as f64
}

/// The names a report gives its client, and the year it is for, as far as the text says so.
pub fn found_in(pieces: &[Piece]) -> (Vec<String>, Option<i32>) {
    let mut names: Vec<String> = Vec::new();
    let mut years: BTreeMap<i32, usize> = BTreeMap::new();
    for p in pieces {
        let t = p.text.lines().next_back().unwrap_or("");
        let l = low(t);
        let at = ["to the members of ", "the members of ", "to the partners of ", "to the shareholders of ", "to the trustees of ", "to the members, "]
            .iter()
            .find(|w| l.starts_with(**w))
            .map(|w| w.len());
        let after = at.and_then(|n| t.get(n..)).map(|x| x.trim_end_matches(['.', ',']));
        let inside = ["statements of ", "statement of ", "report to the Members of "].iter().find_map(|w| {
            let i = p.text.find(w)? + w.len();
            let e = p.text[i..].find(['(', ',']).or_else(|| p.text[i..].find(" of even"))?;
            Some(p.text[i..i + e].split(" of even").next().unwrap_or("").trim())
        });
        // "<Company name>" in a blank format.
        let blank = p.text.char_indices().filter(|(_, c)| matches!(c, '<' | '[')).find_map(|(i, c)| {
            let e = p.text[i..].find(if c == '<' { '>' } else { ']' })? + i + 1;
            let t = p.text[i..e].to_lowercase();
            (e - i < 40 && (t.contains("company name") || t.contains("name of the company"))).then(|| &p.text[i..e])
        });
        for n in [after, inside, blank].into_iter().flatten() {
            let n = n.trim_start_matches("M/s.").trim_start_matches("M/s").trim();
            let low = n.to_lowercase();
            let fits = (3..=120).contains(&n.chars().count()) && !low.starts_with("the ") && n.chars().next().is_some_and(|c| !c.is_lowercase() || low.starts_with('x'));
            if fits && !names.iter().any(|x| x.to_lowercase() == low) {
                names.push(n.into());
            }
        }
        for s in scan(&p.text, 0) {
            if let Seg::Tok(Tok { kind: "date", id, .. }) = s {
                if let Some(y) = id.strip_prefix("31 March ").and_then(|y| y.parse().ok()).filter(|y| *y > 0) {
                    *years.entry(y).or_default() += 1;
                }
            }
        }
    }
    (names, years.into_iter().max_by_key(|(y, n)| (*n, *y)).map(|x| x.0))
}

/// Lines below the text: place, date and who signs. The program prints its own.
fn signing(t: &str) -> bool {
    let l = low(t);
    let l = l.trim_start_matches(['(', '<', '[']);
    t.chars().count() < 90
        && ([
            "place",
            "date:",
            "date :",
            "dated:",
            "udin",
            "membership",
            "m. no",
            "m.no",
            "mem. no",
            "firm reg",
            "firm's reg",
            "frn",
            "f.r.n",
            "chartered accountant",
            "signature",
            "din:",
            "din :",
            "partner",
            "proprietor",
        ]
        .iter()
        .any(|w| l.starts_with(w))
            || (l.starts_with("for ") && !l.ends_with(['.', ':', ';']) && t.chars().count() < 70))
}

/// Which part an annexure is: its first lines name the internal financial controls, or it is the one on the Order.
fn annexure(pieces: &[Piece], i: usize) -> Option<&'static str> {
    let t = low(&pieces[i].text);
    if !t.trim_start_matches(['"', '(', '\'']).starts_with("annexure") || t.chars().count() > 200 || t.ends_with('.') {
        return None;
    }
    let next: String = pieces[i..].iter().take(4).map(|p| low(&p.text)).collect::<Vec<_>>().join(" ");
    Some(if next.contains("internal financial control") { "ifc" } else { "caro" })
}

/// Lines that a copy from another program broke in the middle become one paragraph again.
fn mend(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for p in pieces {
        let small = ["the", "of", "and", "to", "our", "in", "a", "an", "with", "by", "for", "on", "is", "as", "or"];
        if let Some(last) = out.last_mut().filter(|l| !l.head && !p.head && l.text.chars().count() > 40) {
            let end = last.text.rsplit(char::is_whitespace).next().unwrap_or("").to_string();
            let broken = !last.text.ends_with(['.', ':', ';', '!', '?', '"', '”'])
                && unmark(&p.text).0.is_empty()
                && (p.text.starts_with(char::is_lowercase) || small.contains(&end.as_str()));
            if broken {
                last.text = format!("{} {}", last.text, p.text);
                continue;
            }
        }
        out.push(p);
    }
    out
}

const BY_ORDER: &str = "Two or more dates or numbers were put in by their order. Read them in the preview";
/// From here on two paragraphs are close enough to be used without a person reading both first.
const CLOSE: f64 = 0.8;

struct Mine {
    part: &'static str,
    section: Option<String>,
    under: String,
    text: String,
    bag: Bag,
}

/// Sets the paragraphs of a file beside those of the program. `f` holds the names and the year of the file and of this
/// year, `now` those of this year alone.
pub fn compare(kind: &str, pieces: Vec<Piece>, doc: &Doc, f: &Fields, now: &Fields) -> Spec {
    let std = standards(kind, doc, now);
    let mut spec = Spec::default();
    let mut heads: Vec<(&'static str, String, String)> = Vec::new();
    let mut p = Places::new(kind);
    for b in &doc.blocks {
        p.at(b, now);
        if let Block::Title { text, .. } | Block::Heading { text, .. } = b {
            heads.push((p.part, plain_head(text, now), p.section.clone()));
        }
    }
    let exact: BTreeMap<(&str, String), usize> = std.iter().enumerate().rev().map(|(i, s)| ((s.part, norm(&s.text)), i)).collect();
    let bags: Vec<Bag> = std.iter().map(|s| Bag::new(&s.split.pattern)).collect();

    // ---- where each paragraph of the file stands
    let pieces = mend(pieces);
    let mut part = Places::new(kind).kind;
    let (mut section, mut under): (Option<String>, String) = (Some(String::new()), String::new());
    let (mut mine, mut order, mut signed): (Vec<Mine>, Vec<String>, bool) = (Vec::new(), Vec::new(), false);
    let mut absent: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, p) in pieces.iter().enumerate() {
        if kind == "auditor" {
            if let Some(x) = annexure(&pieces, i) {
                (part, section, under, signed) = (x, Some(String::new()), String::new(), false);
                continue;
            }
        }
        let body = unmark(&p.text).1;
        let (len, is) = (p.text.chars().count(), |t: &str| exact.contains_key(&(part, norm(t))));
        let known = is(&p.text) || is(body);
        if !known && (signing(&p.text) || signed && len < 60) {
            signed = true;
            continue;
        }
        signed = false;
        // An annexure that this year's report does not have has nothing to stand beside.
        if !std.iter().any(|s| s.part == part) {
            *absent.entry(part).or_insert(0) += 1;
            continue;
        }
        if !spec.parts.iter().any(|x| x == part) {
            spec.parts.push(part.into());
        }
        let pattern = split(body, f).pattern;
        // The Order has clauses, not headings. A number alone on its line says nothing.
        if part == "caro" && body.is_empty() {
            continue;
        }
        if part != "caro" && !known && (p.head || (len < 120 && !p.text.ends_with(['.', ';', ',', ':']) && body.split_whitespace().count() < 15)) {
            if low(&p.text) == "contents" {
                continue;
            }
            let alias = rules().headings.iter().find(|a| low(&a.words) == low(body)).map(|a| a.is.as_str());
            let best = heads
                .iter()
                .filter(|h| h.0 == part)
                .map(|h| (if alias.is_some_and(|a| h.1.contains(a)) { 1.0 } else { head_like(&h.1, &pattern) }, h))
                .fold(None::<(f64, &(&str, String, String))>, |a, b| if a.is_none_or(|a| b.0 > a.0) { Some(b) } else { a });
            if let Some((_, h)) = best.filter(|b| b.0 >= if p.head { 0.5 } else { 0.66 }) {
                (section, under) = (Some(h.2.clone()), String::new());
                if part == "main" {
                    order.push(low(&h.2));
                }
                continue;
            }
            let bag = Bag::new(&pattern);
            if p.head && !std.iter().zip(&bags).any(|(s, b)| s.part == part && !s.answer && b.like(&bag) >= 0.6) {
                let head = body.trim_end_matches(':');
                (section, under) = (None, as_fields(head, f, None).0);
                // It is printed as it stands, so it is held to the same rules as the words below it.
                if !against(&under, None, now).stops.is_empty() {
                    spec.not_taken.push(format!("The heading “{head}”"));
                    under.clear();
                }
                continue;
            }
        }
        if !known && only_values(body, f) {
            continue;
        }
        // One quotation mark alone is left over from a copy.
        let marks = ['"', '“', '”'];
        let lone = p.text.matches(marks).count() == 1 && (p.text.starts_with(marks) || p.text.ends_with(marks));
        let text = if lone && !known { p.text.trim_matches(marks).to_string() } else { p.text.clone() };
        mine.push(Mine { part, section: section.clone(), under: under.clone(), text, bag: Bag::new(&pattern) });
    }
    for (part, n) in absent {
        spec.not_taken.push(format!(
            "{}: {n} paragraphs. This year's report of this client has no such annexure",
            if part == "ifc" { "The annexure on internal financial controls" } else { "The annexure on the Order (CARO)" }
        ));
    }
    let at = |w: &str| order.iter().position(|o| o.ends_with(w) && !o.starts_with("basis"));
    let duty = order.iter().position(|o| o.starts_with("auditor's respons"));
    if duty.zip(at("opinion")).is_some_and(|(d, o)| o > d) {
        let o = &rules().order;
        spec.warnings.push(format!("{}. Source: {}", o.text, o.source));
    }

    // ---- which paragraph of the program each one is
    let mut to: Vec<Option<(usize, f64)>> =
        mine.iter().map(|m| exact.get(&(m.part, norm(&m.text))).or_else(|| exact.get(&(m.part, norm(unmark(&m.text).1)))).map(|i| (*i, 1.0))).collect();
    let mut taken: BTreeSet<(&str, String)> = to.iter().flatten().map(|(i, _)| (std[*i].part, std[*i].key.clone())).collect();
    let places: BTreeSet<(&str, String)> = std.iter().map(|s| (s.part, s.section.clone())).collect();
    for (part, sec) in &places {
        let a: Vec<usize> = (0..mine.len()).filter(|i| to[*i].is_none() && mine[*i].part == *part && mine[*i].section.as_ref() == Some(sec)).collect();
        let b: Vec<usize> =
            (0..std.len()).filter(|j| std[*j].part == *part && std[*j].section == *sec && !std[*j].answer && !taken.contains(&(std[*j].part, std[*j].key.clone()))).collect();
        for (i, j, s) in in_order(&a, &b, 0.42, &|i, j| mine[i].bag.like(&bags[j])) {
            to[i] = Some((j, s));
            taken.insert((std[j].part, std[j].key.clone()));
        }
    }
    // What is left may stand in another section of the older layouts, if the words are close enough.
    let mut rest: Vec<(f64, usize, usize)> = Vec::new();
    for i in (0..mine.len()).filter(|i| to[*i].is_none()) {
        for j in (0..std.len()).filter(|j| std[*j].part == mine[i].part && !std[*j].answer) {
            let s = mine[i].bag.like(&bags[j]);
            if s >= 0.6 {
                rest.push((s, i, j));
            }
        }
    }
    rest.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    for (s, i, j) in rest {
        let k = (std[j].part, std[j].key.clone());
        if to[i].is_none() && !taken.contains(&k) {
            to[i] = Some((j, s));
            taken.insert(k);
        }
    }

    // ---- what is kept of it
    let mut last: BTreeMap<&str, String> = BTreeMap::new();
    for (m, t) in mine.iter().zip(&to) {
        if let Some((j, score)) = t {
            let s = &std[*j];
            last.insert(m.part, s.key.clone());
            let id = format!("{}:{}", s.part, s.key);
            let (mark, body) = (unmark(&s.text).0, if exact.contains_key(&(m.part, norm(&m.text))) { m.text.as_str() } else { unmark(&m.text).1 });
            let (mut words, sure) = as_fields(body, f, Some(&s.split));
            if !mark.is_empty() && unmark(&words).0.is_empty() {
                words = format!("{mark}{words}");
            }
            if norm(&m.text) == norm(&s.text) || differs_in_values_only(&words, &s.split.pattern) {
                if !spec.same.contains(&id) {
                    spec.same.push(id);
                }
            } else if !s.answer && !spec.items.iter().any(|i| i.part == s.part && i.key == s.key) {
                let mut warn = if sure { vec![] } else { vec![BY_ORDER.to_string()] };
                if *score < CLOSE {
                    warn.push("The two paragraphs are not close to each other. Read both".into());
                }
                let a = against(&words, Some(&s.split), now);
                spec.items.push(Item {
                    part: s.part.into(),
                    key: s.key.clone(),
                    standard: s.split.pattern.clone(),
                    used: warn.is_empty() && a.stops.is_empty() && a.asks.is_empty(),
                    words,
                    warn,
                });
            }
            continue;
        }
        let words = as_fields(unmark(&m.text).1, f, None).0;
        // A row of a table that lost its lines, a page number, a bracketed hint.
        if words_of(&words).len() < 4 {
            spec.not_taken.push(words);
            continue;
        }
        let id = key_of(kind, &format!("{} {words}", m.part))[..8].to_string();
        let answered = m.section.as_ref().is_some_and(|x| {
            let mut own = std.iter().filter(|s| s.part == m.part && s.section == *x).peekable();
            own.peek().is_some() && own.all(|s| s.answer)
        });
        if !spec.extras.iter().any(|e| e.id == id) {
            spec.extras.push(Extra {
                id,
                part: m.part.into(),
                after: last.get(m.part).cloned().unwrap_or_default(),
                section: m.section.clone().unwrap_or_default(),
                under: m.under.clone(),
                words,
                used: false,
                note: if answered { "The program prints your answer in this section. Write this year's words there, under Questions".into() } else { String::new() },
            });
        }
    }
    spec
}

/// The words are the program's, with another name or answer in the places of its fields.
fn differs_in_values_only(words: &str, pattern: &str) -> bool {
    let (words, pattern) = (norm(words), norm(pattern));
    let fixed: Vec<&str> = pattern.split('{').enumerate().map(|(i, p)| if i == 0 { p } else { p.split_once('}').map_or(p, |x| x.1) }).collect();
    let (Some(mut rest), Some(last)) = (words.strip_prefix(fixed[0]), fixed.last()) else { return false };
    if fixed.len() == 1 {
        return rest.is_empty();
    }
    for p in &fixed[1..fixed.len() - 1] {
        let Some(at) = rest.find(p) else { return false };
        rest = &rest[at + p.len()..];
    }
    rest.ends_with(last)
}

/// The best pairs of two lists that keep the order of both.
fn in_order(a: &[usize], b: &[usize], floor: f64, like: &dyn Fn(usize, usize) -> f64) -> Vec<(usize, usize, f64)> {
    let s: Vec<Vec<f64>> = a.iter().map(|i| b.iter().map(|j| like(*i, *j)).collect()).collect();
    let mut best = vec![vec![0.0_f64; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let pair = if s[i][j] >= floor { s[i][j] + best[i + 1][j + 1] } else { 0.0 };
            best[i][j] = pair.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if s[i][j] >= floor && best[i][j] == s[i][j] + best[i + 1][j + 1] {
            out.push((a[i], b[j], s[i][j]));
            (i, j) = (i + 1, j + 1);
        } else if best[i][j] == best[i + 1][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Paragraphs that a person worded last year, one by one, as a format. `f` is that year's.
pub fn from_own(kind: &str, doc: &Doc, f: &Fields) -> Spec {
    let mut spec = Spec::default();
    let mut p = Places::new(kind);
    let own: BTreeMap<usize, &str> = doc.own.iter().map(|o| (o.block, o.standard.as_str())).collect();
    for (i, b) in doc.blocks.iter().enumerate() {
        p.at(b, f);
        let (Some(standard), Block::Para { text, .. } | Block::Item { text, .. }) = (own.get(&i), b) else { continue };
        if only_values(standard, f) {
            continue;
        }
        let s = split(standard, f);
        let (words, sure) = as_fields(text, f, Some(&s));
        let a = against(&words, Some(&s), f);
        let warn = if sure { vec![] } else { vec![BY_ORDER.to_string()] };
        let item =
            Item { part: p.part.into(), key: key_of(kind, &s.pattern), standard: s.pattern.clone(), used: warn.is_empty() && a.stops.is_empty() && a.asks.is_empty(), words, warn };
        if !spec.items.iter().any(|x| x.part == item.part && x.key == item.key) {
            spec.items.push(item);
        }
        if !spec.parts.iter().any(|x| x == p.part) {
            spec.parts.push(p.part.into());
        }
    }
    spec
}

/// The person's words for a paragraph, typed on the screen, with fields in place of this year's values.
pub fn typed(words: &str, std: Option<&Split>, now: &Fields) -> String {
    as_fields(words, now, std).0
}

/// A paragraph kept with a format, as a split that a check can read.
pub fn kept(pattern: &str, now: Option<&Std>) -> Split {
    now.map(|s| s.split.clone()).unwrap_or_else(|| Split {
        pattern: pattern.into(),
        values: slots(pattern)
            .into_iter()
            .map(|n| {
                let kind = FIXED.iter().find(|f| **f == n).copied().unwrap_or("answer");
                (n.clone(), Tok { kind, id: n.clone(), value: format!("{{{n}}}") })
            })
            .collect(),
    })
}

/// The words as they read this year, for the screen.
pub fn preview(words: &str, std: Option<&Split>, now: &Fields) -> String {
    fill(words, std, now).unwrap_or_else(|| words.into())
}

// ---------- using it ----------

/// Puts a person's words in: first those for this client's year, then those of the chosen format. What fits neither
/// stays as the program wrote it. Order, headings, tables and signatures are never touched.
pub(crate) fn apply(doc: &mut Doc, kind: &str, answers: &BTreeMap<String, Value>, chosen: Option<&Chosen>, f: &Fields) -> Vec<Gap> {
    let (mut p, mut gaps, mut out) = (Places::new(kind), Vec::new(), Vec::new());
    // The key and the section behind every new block, for placing the extras.
    let mut where_: Vec<(&'static str, String, String)> = Vec::new();
    for mut b in std::mem::take(&mut doc.blocks) {
        if chosen.is_some() {
            p.at(&b, f);
        }
        let mut key = String::new();
        if let Block::Para { text, .. } | Block::Item { text, .. } = &mut b {
            let own = answers.get(&own_key(kind, text)).and_then(Value::as_str);
            let split = chosen.filter(|_| !text.contains(GAP)).map(|_| split(text, f));
            key = split.as_ref().map(|s| key_of(kind, &s.pattern)).unwrap_or_default();
            if let Some(own) = own {
                doc.own.push(Own { block: out.len(), standard: std::mem::replace(text, own.into()) });
            } else if let Some(words) = chosen
                .and_then(|c| c.spec.items.iter().find(|i| i.used && i.part == p.part && i.key == key))
                .filter(|_| !only_values(text, f))
                .and_then(|i| fill(&i.words, split.as_ref(), f))
            {
                doc.formed.push(Own { block: out.len(), standard: std::mem::replace(text, words) });
            }
        }
        where_.push((p.part, p.section.clone(), key));
        out.push(b);
    }
    doc.blocks = out;
    let Some(c) = chosen else { return gaps };
    // From the last to the first, so that a place found stays right.
    let mut put: Vec<(usize, &Extra)> = c.spec.extras.iter().filter(|e| e.used && where_.iter().any(|w| w.0 == e.part)).map(|e| (place(doc, &where_, e), e)).collect();
    put.sort_by_key(|x| x.0);
    let mut added = 0;
    let mut under = String::new();
    for (at, e) in put {
        let (text, open) = match answers.get(&extra_key(&c.code, &e.id)).and_then(Value::as_str) {
            Some("out") => continue,
            Some("true") => (fill(&e.words, None, f), false),
            _ => (None, true),
        };
        let start = preview(&e.words, None, f).replace("**", "").chars().filter(|c| !matches!(c, '[' | ']')).take(90).collect::<String>();
        let text = text.unwrap_or_else(|| {
            let label = format!("Is this paragraph of your format true this year? “{}…”", start.trim());
            let t = format!("{GAP}{label}]");
            gaps.push(Gap { key: None, label });
            t
        });
        let mut blocks = Vec::new();
        if !e.under.is_empty() && e.under != under {
            blocks.push(Block::Heading { level: 2, text: preview(&e.under, None, f) });
        }
        under = e.under.clone();
        blocks.push(Block::Para { text, level: 0, style: Default::default() });
        for b in blocks {
            let i = at + added;
            doc.own.iter_mut().chain(&mut doc.formed).filter(|o| o.block >= i).for_each(|o| o.block += 1);
            if !open && matches!(b, Block::Para { .. }) {
                doc.formed.push(Own { block: i, standard: String::new() });
            }
            doc.blocks.insert(i, b);
            added += 1;
        }
    }
    doc.formed.sort_by_key(|o| o.block);
    gaps
}

/// The block before which an extra paragraph goes.
fn place(doc: &Doc, at: &[(&'static str, String, String)], e: &Extra) -> usize {
    let part = |i: &usize| at[*i].0 == e.part;
    let end = |i: usize| {
        let deep = |b: &Block| if let Block::Para { level, .. } | Block::Item { level, .. } = b { *level } else { 0 };
        let own = deep(&doc.blocks[i]);
        // A table or the lines under an item belong to it.
        i + 1 + doc.blocks[i + 1..].iter().take_while(|b| matches!(b, Block::Table { .. }) || deep(b) > own).count()
    };
    let after = (0..at.len()).filter(part).find(|i| !e.after.is_empty() && at[*i].2 == e.after);
    let text = |i: &usize| matches!(doc.blocks[*i], Block::Para { .. } | Block::Item { .. } | Block::Table { .. } | Block::Heading { .. });
    let section = || (0..at.len()).filter(part).filter(|i| !e.section.is_empty() && at[*i].1 == e.section).rfind(text);
    let last = || (0..at.len()).filter(part).take_while(|i| !matches!(doc.blocks[*i], Block::Sign { .. })).filter(text).last();
    after.map(end).or_else(|| section().or_else(last).map(|i| i + 1)).unwrap_or(at.len())
}
