//! What the statements are built from.
use crate::master::{Category, Format, Master};
use crate::money::{div_round, show, Paise, Unit};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Facts the program sets itself, beside those a person enters: which notes the year has, and the kind of entity.
pub const LAYOUT: &str = "layout";
pub const LAYOUT_NOW: &str = "4.1";
pub const ENTITY: &str = "entity";

/// A trial balance ledger whose head a person has confirmed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ledger {
    pub id: i64,
    pub name: String,
    pub code: String,
    /// Ind AS 118 category a person chose; `None` follows the head.
    pub category: Option<Category>,
    /// Cash flow line a person chose (see `cashflow::choices`); `None` follows the head.
    #[serde(default)]
    pub flow: Option<String>,
    pub cy: Paise,
    pub py: Paise,
    #[serde(default, skip_serializing_if = "Moves::none")]
    pub moves: Moves,
}

/// What lies behind the final closing balance of a ledger, as far as the client's file gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moves {
    pub open: Option<Paise>,
    pub dr: Option<Paise>,
    pub cr: Option<Paise>,
    /// Adjustments the file already carries. They are part of `cy`.
    pub adj_dr: Paise,
    pub adj_cr: Paise,
}
impl Moves {
    fn none(&self) -> bool {
        *self == Moves::default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntryLine {
    pub name: String,
    pub code: String,
    pub cy: Paise,
    pub py: Paise,
}

/// A posted entry. Each year of it sums to zero.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub no: i64,
    pub narration: String,
    pub lines: Vec<EntryLine>,
}

/// Moves an amount between two lines of the cash flow (Ind AS 7, paragraph 43). Net cash never changes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reclass {
    pub description: String,
    pub to_line: String,
    pub from_line: String,
    pub amount: Paise,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Books {
    pub company: String,
    #[serde(default)]
    pub format: Format,
    /// Calendar year in which the financial year ends, on 31 March.
    pub year_end: i32,
    pub unit: Unit,
    pub ledgers: Vec<Ledger>,
    pub entries: Vec<Entry>,
    pub reclass: Vec<Reclass>,
    pub facts: BTreeMap<String, String>,
    /// How far the trial balance may be out, in paise, by the office's setting. The difference is shown, never spread.
    #[serde(default)]
    pub tolerance: Paise,
    #[serde(default)]
    pub look: Look,
    /// The entities behind consolidated statements. Nothing for an entity on its own, whose fingerprint must not change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<crate::group::Printed>,
    /// Who signs as auditor. It is no figure, so it stays out of the fingerprint of the books.
    #[serde(skip)]
    pub signer: Signer,
    /// How opening balances and movements came in when the client's file did not hold them. No figure either.
    #[serde(skip)]
    pub moves_note: String,
}

/// The member of ICAI who signs one client year. What is not known stays empty and is printed as a blank to fill in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Signer {
    /// Partner, Proprietor or Individual.
    pub role: String,
    pub firm: String,
    pub firm_no: String,
    pub name: String,
    pub member_no: String,
    /// The Unique Document Identification Number of ICAI for the audit of this year.
    pub udin: String,
    pub place: String,
    pub date: String,
}

/// How figures are printed, and the office that signs. It never changes an amount: those stay in paise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// 0, 1 or 2.
    pub decimals: u8,
    /// A minus sign in place of brackets.
    pub minus: bool,
    /// 0.00 in place of a dash for nil.
    pub zero: bool,
    /// Say below each statement that rounded lines may not add up to a rounded total.
    pub footnote: bool,
    pub firm: String,
    pub firm_no: String,
    pub place: String,
    /// How the member of ICAI signs: partner (also when empty), proprietor or individual.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signs_as: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signer: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub member_no: String,
}
impl Default for Look {
    fn default() -> Self {
        Look {
            decimals: 2,
            minus: false,
            zero: false,
            footnote: false,
            firm: String::new(),
            firm_no: String::new(),
            place: String::new(),
            signs_as: String::new(),
            signer: String::new(),
            member_no: String::new(),
        }
    }
}

impl Look {
    /// A figure as the statements print it in a unit: rounded half away from zero, grouped, with brackets or a minus sign.
    pub fn text(&self, unit: Unit, v: Paise) -> String {
        let ten = 10_i64.pow(u32::from(self.decimals.min(2)));
        let h = div_round(v, unit.rupees() * 100 / ten).abs();
        // `show` groups the Indian way and prints two decimals.
        let whole = show(h / ten * 100);
        let whole = whole.trim_end_matches(".00");
        let whole = if unit == Unit::Million { western(h / ten) } else { whole.to_string() };
        let t = if ten == 1 { whole } else { format!("{whole}.{:0w$}", h % ten, w = usize::from(self.decimals)) };
        match (h, v < 0) {
            (0, _) if self.zero => t,
            (0, _) => "–".into(),
            (_, true) if self.minus => format!("-{t}"),
            (_, true) => format!("({t})"),
            _ => t,
        }
    }
}

fn western(v: i64) -> String {
    let s = v.to_string();
    let first = (s.len() - 1) % 3 + 1;
    let mut out = s[..first].to_string();
    for i in (first..s.len()).step_by(3) {
        out.push(',');
        out.push_str(&s[i..i + 3]);
    }
    out
}

impl Books {
    /// The client's answer to "Do you want to print ratios?" was no.
    pub fn ratios_left_out(&self) -> bool {
        self.facts.get("ratios.print").is_some_and(|v| v == "no")
    }
    /// The notes of version 4.1. A year signed in version 4.0 opens without this mark and prints as it was signed.
    pub fn new_layout(&self) -> bool {
        self.facts.get(LAYOUT).is_some_and(|v| v == LAYOUT_NOW)
    }
    /// A company licensed under section 8 has a surplus, not a profit.
    pub fn section8(&self) -> bool {
        self.new_layout() && self.facts.get(ENTITY).is_some_and(|v| v == "SECTION8")
    }
    /// The result of the year is a surplus or a deficit.
    pub fn surplus(&self) -> bool {
        self.format.is_non_profit() || self.section8()
    }
    /// The books hold borrowings, in either year.
    pub fn has_debt(&self) -> bool {
        let codes = crate::disclosures::Heads::debt_of(self.format);
        self.by_code().iter().any(|(c, v)| *v != [0, 0] && codes.contains(c))
    }
    /// The books provide for gratuity, leave or another benefit that is paid after the year.
    pub fn provides_benefits(&self) -> bool {
        crate::more::benefits(self).is_some()
    }
    /// The format has a line for tax. A proprietor pays the tax of the business as a person.
    pub fn taxed(&self) -> bool {
        crate::plain::has_tax(self.format)
    }
    /// The books hold deferred tax, in either year.
    pub fn has_deferred_tax(&self) -> bool {
        let master = Master::of(self.format);
        self.by_code().iter().any(|(c, v)| *v != [0, 0] && master.get(c).is_some_and(|l| l.sub_heading.to_lowercase().contains("deferred tax")))
    }
    /// The name of the statement of the year's result. Section 2(40) of the Companies Act names it for a section 8 company.
    pub fn result_title(&self) -> &'static str {
        if self.surplus() {
            Format::Npo.result_title()
        } else {
            self.format.result_title()
        }
    }
    /// What the trial balance is out by, `[this year, last year]`. Nil unless a tolerance let it in.
    pub fn difference(&self) -> [Paise; 2] {
        self.ledgers.iter().fold([0; 2], |a, l| [a[0] + l.cy, a[1] + l.py])
    }
    /// Said below each statement: the notes are part of it.
    pub fn with_notes(&self, pack: &crate::statements::Pack) -> Option<String> {
        let last = pack.notes.iter().filter_map(|n| n.note).max()?;
        self.new_layout().then(|| format!("The accompanying notes 1 to {last} form part of these {}financial statements.", if self.group.is_some() { "consolidated " } else { "" }))
    }
    /// What must be said below the statements: an accepted difference, and rounding where the office wants it.
    pub fn footnotes(&self) -> Vec<String> {
        let mut out = Vec::new();
        let d = self.difference();
        if d != [0, 0] {
            out.push(format!(
                "The trial balance is out by ₹ {} this year and ₹ {} last year, within the limit of ₹ {} the office accepts. Assets differ from equity and liabilities by the same amount. No ledger was changed.",
                show(d[0]),
                show(d[1]),
                show(self.tolerance)
            ));
        }
        if self.look.footnote {
            out.push("Figures are rounded after they are added, so a total may differ from the sum of the lines above it in the last digit.".into());
        }
        out
    }
    /// Balance per code, `[this year, last year]`, ledgers and posted entries together.
    pub fn by_code(&self) -> HashMap<&str, [Paise; 2]> {
        let mut map: HashMap<&str, [Paise; 2]> = HashMap::new();
        for (code, cy, py) in self.ledgers.iter().map(|l| (&l.code, l.cy, l.py)).chain(self.entries.iter().flat_map(|e| e.lines.iter().map(|l| (&l.code, l.cy, l.py)))) {
            let slot = map.entry(code.as_str()).or_default();
            slot[0] += cy;
            slot[1] += py;
        }
        map
    }
    /// Ind AS 118 is the format in force for years beginning on or after 1 April 2027. Only Ind AS companies follow it.
    pub fn new_format_applies(&self) -> bool {
        self.format == Format::Div2 && self.year_end >= 2028
    }
    /// What a ledger and the posted entries on it bring, `[this year, last year]`. Where two ledgers share a
    /// name and head, the entries go with the first.
    pub fn with_entries(&self, id: i64) -> [Paise; 2] {
        let Some(l) = self.ledgers.iter().find(|l| l.id == id) else { return [0; 2] };
        self.entry_lines(l).fold([l.cy, l.py], |a, (_, x)| [a[0] + x.cy, a[1] + x.py])
    }
    /// The posted entry lines on a ledger, each with its place among all entry lines.
    pub fn entry_lines<'a>(&'a self, l: &'a Ledger) -> impl Iterator<Item = (usize, &'a EntryLine)> {
        let first = self.ledgers.iter().find(|x| x.name == l.name && x.code == l.code).is_some_and(|x| x.id == l.id);
        self.entries.iter().flat_map(|e| &e.lines).enumerate().filter(move |(_, x)| first && x.name == l.name && x.code == l.code)
    }
    /// The trial balance gives nothing for last year. A person has to say why, because nil is not assumed.
    pub fn no_last_year(&self) -> bool {
        self.ledgers.iter().all(|l| l.py == 0) && self.ledgers.iter().any(|l| l.cy != 0)
    }
    /// AS 3 leaves out small entities. A person says so, with the reason; an Ind AS company always has a cash flow.
    pub fn cash_flow_left_out(&self) -> Option<&str> {
        self.facts.get("cf.omit").filter(|_| self.format != Format::Div2).map(String::as_str)
    }
    /// An amount a person entered as a fact, in paise.
    pub fn amount_fact(&self, key: &str) -> Option<Paise> {
        self.facts.get(key)?.parse().ok()
    }
    /// The signature block below every statement, the auditor on the left and the entity on the right, row by row.
    /// The files all take it from here, so that Excel, Word and PDF carry the same words.
    pub fn signatures(&self) -> Vec<[String; 2]> {
        let by = &self.signer;
        let known = |what: &str, v: &str| format!("{what} {v}").trim_end().to_string();
        let (signer, id) = self.format.signs();
        let blank = String::new;
        let mut left = vec!["As per our report of even date".to_string()];
        if by.role == "Individual" {
            left.extend([blank(), blank(), blank(), known("Name:", &by.name), "Chartered Accountant".into()]);
        } else {
            left.push(if by.firm.is_empty() { "Firm:".into() } else { format!("For {}", by.firm) });
            left.extend(["Chartered Accountants".into(), known("Firm registration number:", &by.firm_no), blank(), blank(), blank()]);
            left.extend([known("Name:", &by.name), if by.role.is_empty() { "Partner".into() } else { by.role.clone() }]);
        }
        left.extend([known("Membership number:", &by.member_no), known("UDIN:", &by.udin)]);
        left.push(if by.place.is_empty() && by.date.is_empty() { "Place and date:".into() } else { format!("{}   {}", known("Place:", &by.place), known("Date:", &by.date)) });
        let own = if self.format.is_company() { "For and on behalf of the Board".into() } else { format!("For {}", self.company) };
        let mut right = vec![own, blank(), blank(), blank(), signer.into(), id.into()];
        if self.format != Format::Prop {
            right.extend([blank(), blank(), signer.into(), id.into()]);
        }
        if self.new_layout() {
            right.truncate(1);
            for (key, office, number) in self.who_signs() {
                let said = self.facts.get(key).map_or("", |t| t.trim());
                // The first director and a sole owner always have a place to sign. Of the others only those who are there.
                if key != SIGNS[0].0 && no_one(said) {
                    continue;
                }
                let said = if no_one(said) { "" } else { said };
                let mut parts = said.splitn(2, ',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
                right.extend([blank(), blank()]);
                right.push(parts.next().unwrap_or_else(|| office.into()));
                right.push(parts.next().map_or_else(|| if said.is_empty() { number.into() } else { office.into() }, |t| labelled(&t, office, number)));
            }
        }
        let rows = left.len().max(right.len());
        left.resize(rows, blank());
        right.resize(rows, blank());
        left.into_iter().zip(right).map(|(a, b)| [a, b]).collect()
    }
    /// Who signs for the entity: the fact that holds the name, the office, and the number that goes with it.
    pub fn who_signs(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let (office, number) = self.format.signs();
        let mut out = vec![(SIGNS[0].0, office, number)];
        if self.format != Format::Prop {
            out.push((SIGNS[1].0, office, number));
        }
        if self.format.is_company() {
            out.extend(SIGNS[2..].iter().copied());
        }
        out
    }
    /// The title of a page. In a group's statements it says that they are consolidated.
    pub fn titled(&self, title: &str) -> String {
        match title.strip_prefix("Notes to the ") {
            _ if self.group.is_none() || title.starts_with("Consolidated") => title.into(),
            Some(rest) => format!("Notes to the consolidated {rest}"),
            None => format!("Consolidated {title}"),
        }
    }
    /// Ledgers whose balance is on the wrong side for their head and that no posted entry has cleared. One that only
    /// an entry made is among them, with nothing from the trial balance and an id of its own.
    pub fn wrong_side(&self) -> Vec<Ledger> {
        // In a group the entries that take balances out stand on ledgers of their own. The proofs of the group test them.
        if self.group.is_some() {
            return vec![];
        }
        let master = Master::of(self.format);
        let mut posted: BTreeMap<(&str, &str), Paise> = BTreeMap::new();
        for x in self.entries.iter().flat_map(|e| &e.lines) {
            *posted.entry((&x.name, &x.code)).or_default() += x.cy;
        }
        let known: BTreeSet<(&str, &str)> = self.ledgers.iter().map(|l| (l.name.as_str(), l.code.as_str())).collect();
        let made = posted.keys().filter(|k| !known.contains(*k)).map(|(name, code)| Ledger {
            id: entry_only(name, code),
            name: (*name).into(),
            code: (*code).into(),
            category: None,
            flow: None,
            cy: 0,
            py: 0,
            moves: Moves::default(),
        });
        self.ledgers
            .iter()
            .cloned()
            .chain(made)
            .filter(|l| {
                let Some(m) = master.get(&l.code) else { return false };
                if m.signed || self.facts.contains_key(&format!("net:{}", l.id)) {
                    return false;
                }
                let left = l.cy + posted.get(&(l.name.as_str(), l.code.as_str())).copied().unwrap_or(0);
                if m.is_debit() {
                    left < 0
                } else {
                    left > 0
                }
            })
            .collect()
    }
}

/// Section 134(1) asks two directors, and the chief financial officer and the company secretary where there is one.
const SIGNS: [(&str, &str, &str); 4] =
    [("sign.first", "", ""), ("sign.second", "", ""), ("sign.cfo", "Chief Financial Officer", ""), ("sign.cs", "Company Secretary", "Membership number:")];

/// "Director, 01234567" is printed as "Director, DIN: 01234567".
fn labelled(said: &str, usual: &str, label: &str) -> String {
    let (office, number) = said.rsplit_once(',').map_or((usual, said), |(a, b)| (a, b.trim()));
    let bare = !label.is_empty() && number.chars().any(|c| c.is_ascii_digit()) && !number.contains([' ', ':']);
    if bare {
        [office, &format!("{label} {number}")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
    } else {
        said.into()
    }
}

/// "None", "Nil", "No one is appointed" and the like.
pub(crate) fn no_one(said: &str) -> bool {
    let t = said.trim().to_lowercase();
    ["none", "nil", "no", "not", "n/a", "there"].contains(&t.split([' ', ',', '.', ';']).next().unwrap_or(""))
}

/// The id of a ledger that only our entries hold: below zero, always the same, and small enough for a screen.
pub fn entry_only(name: &str, code: &str) -> i64 {
    let h = name.bytes().chain([0]).chain(code.bytes()).fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    -((h >> 12) as i64) - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_is_printed_as_the_office_chose() {
        let l = |decimals, minus, zero| Look { decimals, minus, zero, ..Look::default() };
        assert_eq!(l(2, false, false).text(Unit::Rupee, 123_456_789), "12,34,567.89");
        assert_eq!(l(2, false, false).text(Unit::Lakh, -1_234_567_800), "(123.46)");
        assert_eq!(l(0, true, false).text(Unit::Thousand, -1_234_567_800), "-12,346");
        assert_eq!(l(1, false, false).text(Unit::Million, 123_456_789_000_000), "1,234,567.9");
        assert_eq!((l(2, false, false).text(Unit::Crore, 5), l(1, false, true).text(Unit::Crore, 5)), ("–".into(), "0.0".into()));
    }
}
