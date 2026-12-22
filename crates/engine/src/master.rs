//! Schedule III lines and Ind AS 118 categories, read from `data/masters/`.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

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
}

impl MasterLine {
    /// +1 when a debit balance shows as a positive figure on the statement.
    pub fn sign(&self) -> i64 {
        match self.statement.as_str() {
            "BS" if self.side.as_deref() == Some("ASSETS") => 1,
            "BS" | "OCI" => -1,
            _ if self.group == "Income" || self.group.starts_with("Discontinued") => -1,
            _ => 1,
        }
    }
    pub fn is_debit(&self) -> bool {
        self.normal_balance.as_deref() != Some("CR")
    }
    pub fn mappable(&self) -> bool {
        matches!(self.statement.as_str(), "BS" | "PL" | "OCI")
    }
    pub fn needs_nature(&self) -> bool {
        self.sub_heading.contains("specify nature") || self.sub_heading == "Miscellaneous expenses"
    }
    /// Caption for a list: heading, then the line under it where they differ.
    pub fn label(&self) -> String {
        if self.heading == self.sub_heading {
            self.heading.clone()
        } else {
            format!("{}: {}", self.heading, self.sub_heading)
        }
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
        static MASTER: OnceLock<Master> = OnceLock::new();
        MASTER.get_or_init(|| {
            let file: MasterFile = serde_json::from_str(include_str!("../../../data/masters/DIV2.json")).expect("DIV2.json");
            let cats: CategoryFile = serde_json::from_str(include_str!("../../../data/masters/IND_AS_118.json")).expect("IND_AS_118.json");
            let mut lines = file.lines;
            lines.sort_by_key(|l| l.order);
            let index = lines.iter().enumerate().map(|(i, l)| (l.code.clone(), i)).collect();
            Master { lines, index, categories: cats.codes }
        })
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
