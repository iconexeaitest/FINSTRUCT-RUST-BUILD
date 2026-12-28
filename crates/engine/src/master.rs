//! Schedule III lines and Ind AS 118 categories, read from `data/masters/`.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

/// The profit and loss group that holds the share of associates, before tax.
pub const ASSOCIATES: &str = "Share of associates";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MasterLine {
    pub code: String,
    pub statement: String,
    pub side: Option<String>,
    pub group: String,
    pub heading: String,
    pub sub_heading: String,
    pub normal_balance: Option<String>,
    pub current: Option<bool>,
    pub cf_class: String,
    pub order: i64,
    #[serde(default)]
    pub signed: bool,
    /// Came with version 4.1. A year signed before does not show it.
    #[serde(default)]
    pub new: bool,
    /// Only the entries of a consolidation use it. No list of heads offers it.
    #[serde(default)]
    pub group_only: bool,
}

impl MasterLine {
    /// +1 when a debit balance shows as a positive figure on the statement.
    pub fn sign(&self) -> i64 {
        match self.statement.as_str() {
            "BS" if self.side.as_deref() == Some("ASSETS") => 1,
            "BS" | "OCI" => -1,
            _ if self.group == "Income" || self.group.starts_with("Discontinu") || self.group == ASSOCIATES => -1,
            _ => 1,
        }
    }
    pub fn is_debit(&self) -> bool {
        self.normal_balance.as_deref() != Some("CR")
    }
    /// Grants and donations of an entity that is not for profit: each one is named (AS 12, paragraph 23).
    pub fn is_grant(&self) -> bool {
        self.sub_heading.starts_with("Grants or donations")
    }
    pub fn mappable(&self) -> bool {
        matches!(self.statement.as_str(), "BS" | "PL" | "OCI") && !self.group_only
    }
    /// What the owners or members have in the entity, as against what it owes to others.
    pub fn is_fund(&self) -> bool {
        self.statement == "BS"
            && self.side.as_deref() != Some("ASSETS")
            && (self.group == "Equity" || self.group.to_lowercase().contains("fund") || self.group.starts_with("Reserves"))
    }
    pub fn is_cash(&self) -> bool {
        self.statement == "BS" && (self.heading == "Cash and cash equivalents" || self.cf_class == "CASH")
    }
    pub fn needs_nature(&self) -> bool {
        self.sub_heading.contains("specify nature") || self.sub_heading == "Miscellaneous expenses"
    }
    /// Caption for a list: heading, then the line under it where they differ.
    /// The name in the mapping list of the trial balance: "Current Assets > Inventories > Raw materials".
    pub fn full_name(&self) -> String {
        format!("{} > {} > {}", self.group, self.heading, self.sub_heading)
    }
    pub fn label(&self) -> String {
        if self.heading == self.sub_heading {
            self.heading.clone()
        } else {
            format!("{}: {}", self.heading, self.sub_heading)
        }
    }
}

/// The format an entity's statements follow. `Div2` also covers Ind AS 118, which reads the same trial balance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// Ind AS companies: Schedule III, Division II.
    #[default]
    Div2,
    /// Companies under Accounting Standards: Schedule III, Division I.
    Div1,
    Llp,
    /// Proprietor.
    Prop,
    /// Partnership firm.
    Part,
    /// Association of persons, society of flat owners and the like.
    Aop,
    /// Trust or other not-for-profit entity.
    Npo,
}

impl Format {
    pub const ALL: [Format; 7] = [Format::Div2, Format::Div1, Format::Llp, Format::Prop, Format::Part, Format::Aop, Format::Npo];
    pub fn name(self) -> &'static str {
        match self {
            Format::Div2 => "Schedule III, Division II",
            Format::Div1 => "Schedule III, Division I",
            Format::Llp => "LLP format",
            Format::Prop => "Non-corporate format, proprietor",
            Format::Part => "Non-corporate format, partnership firm",
            Format::Aop => "Non-corporate format, association of persons",
            Format::Npo => "Not-for-profit format",
        }
    }
    pub fn is_company(self) -> bool {
        matches!(self, Format::Div1 | Format::Div2)
    }
    /// The name of the statement of the year's result.
    pub fn result_title(self) -> &'static str {
        if self.is_non_profit() {
            "Income and Expenditure Account"
        } else {
            "Statement of Profit and Loss"
        }
    }
    /// Who signs for the entity, and the number that goes under the signature.
    pub fn signs(self) -> (&'static str, &'static str) {
        match self {
            Format::Div1 | Format::Div2 => ("Director", "DIN:"),
            Format::Llp => ("Designated partner", "DPIN:"),
            Format::Prop => ("Proprietor", ""),
            Format::Part => ("Partner", ""),
            Format::Aop => ("Member authorised to sign", ""),
            Format::Npo => ("Trustee or office bearer", ""),
        }
    }
    /// Associations and trusts draw up an income and expenditure account.
    pub fn is_non_profit(self) -> bool {
        matches!(self, Format::Aop | Format::Npo)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Operating,
    Investing,
    Financing,
    IncomeTaxes,
    Discontinued,
}

impl Category {
    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(text.to_string())).ok()
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct CategoryRule {
    pub cat: Category,
    pub why: String,
    pub ask: Option<String>,
}

#[derive(Deserialize)]
struct MasterFile {
    lines: Vec<MasterLine>,
}
#[derive(Deserialize)]
struct CategoryFile {
    codes: HashMap<String, CategoryRule>,
}

pub struct Master {
    pub lines: Vec<MasterLine>,
    index: BTreeMap<String, usize>,
    categories: HashMap<String, CategoryRule>,
}

impl Master {
    pub fn div2() -> &'static Master {
        Self::of(Format::Div2)
    }
    pub fn of(format: Format) -> &'static Master {
        static MASTERS: [OnceLock<Master>; 7] = [const { OnceLock::new() }; 7];
        MASTERS[format as usize].get_or_init(|| {
            Self::read(match format {
                Format::Div2 => include_str!("../../../data/masters/DIV2.json"),
                Format::Div1 => include_str!("../../../data/masters/DIV1.json"),
                Format::Llp => include_str!("../../../data/masters/LLP.json"),
                Format::Prop => include_str!("../../../data/masters/PROP.json"),
                Format::Part => include_str!("../../../data/masters/PART.json"),
                Format::Aop => include_str!("../../../data/masters/AOP.json"),
                Format::Npo => include_str!("../../../data/masters/NPO.json"),
            })
        })
    }
    /// The head a code stands for in any format. A code that two formats share has the same class in both.
    pub fn find(code: &str) -> Option<&'static MasterLine> {
        Format::ALL.into_iter().find_map(|f| Self::of(f).get(code))
    }
    fn read(text: &str) -> Master {
        let file: MasterFile = serde_json::from_str(text).expect("a master in data/masters");
        let cats: CategoryFile = serde_json::from_str(include_str!("../../../data/masters/IND_AS_118.json")).expect("IND_AS_118.json");
        let mut lines = file.lines;
        for l in lines.iter_mut().filter(|l| l.statement == "IE") {
            // An income and expenditure account is built like a profit and loss account.
            l.statement = "PL".into();
            if l.heading == "Tax expense" {
                l.group = l.heading.clone();
            }
        }
        lines.sort_by_key(|l| l.order);
        let index = lines.iter().enumerate().map(|(i, l)| (l.code.clone(), i)).collect();
        Master { lines, index, categories: cats.codes }
    }
    /// A REF CODE as the office writes it: EL001, AS004, PL045.
    pub fn ref_code<'a>(&self, l: &'a MasterLine) -> &'a str {
        let short = l.code.split_once('_').map_or(l.code.as_str(), |x| x.1);
        // Where two lists share a number, the longer code tells them apart.
        if self.lines.iter().filter(|o| o.code.ends_with(short) && o.code.split_once('_').is_some_and(|x| x.1 == short)).count() > 1 {
            &l.code
        } else {
            short
        }
    }
    /// The line for a REF CODE, long or short, in this format.
    pub fn by_ref(&self, text: &str) -> Option<&MasterLine> {
        let t = text.trim().to_uppercase();
        self.get(&t).or_else(|| self.lines.iter().find(|l| self.ref_code(l) == t)).filter(|l| l.mappable())
    }
    /// The line a sub-heading names: the full name with its group, or the sub-heading alone when only one line has it.
    pub fn by_name(&self, text: &str) -> Option<&MasterLine> {
        let n = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let t = n(text);
        if t.is_empty() {
            return None;
        }
        let open = || self.lines.iter().filter(|l| l.mappable());
        open().find(|l| n(&l.full_name()) == t).or_else(|| {
            let mut same = open().filter(|l| n(&l.sub_heading) == t || n(&l.label()) == t);
            same.next().filter(|_| same.next().is_none())
        })
    }
    /// A code of any format, long or short.
    pub fn knows(text: &str) -> bool {
        Self::find(text).is_some_and(|l| l.mappable()) || Format::ALL.into_iter().any(|f| Self::of(f).by_ref(text).is_some())
    }
    pub fn get(&self, code: &str) -> Option<&MasterLine> {
        self.index.get(code).map(|i| &self.lines[*i])
    }
    /// The Ind AS 118 category a profit and loss code normally falls in, with the reason.
    pub fn category(&self, code: &str) -> CategoryRule {
        self.categories.get(code).cloned().unwrap_or(CategoryRule { cat: Category::Operating, why: "Not investing, financing or tax, so operating".into(), ask: None })
    }
    pub fn statement<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a MasterLine> {
        self.lines.iter().filter(move |l| l.statement == id)
    }
}
