//! Zoho Books over its web API, with a read-only sign-in that the client's Zoho administrator creates.
//! Zoho documents the chart of accounts. It does not document its report addresses, so an answer in an
//! unknown layout is refused with what was received, and the trial balance must still sum to zero.
use crate::report::{self, figure, text, Row, NAMES};
use crate::Balance;
use finstruct_engine::Paise;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

/// What to paste when Zoho asks for the scope. Every one ends in READ.
pub const SCOPES: &str = "ZohoBooks.settings.READ,ZohoBooks.accountants.READ,ZohoBooks.reports.READ";
pub const REGIONS: [(&str, &str); 5] = [("in", "India"), ("com", "United States"), ("eu", "Europe"), ("com.au", "Australia"), ("jp", "Japan")];

pub struct Bases {
    pub accounts: String,
    pub api: String,
}

impl Bases {
    pub fn region(region: &str) -> Result<Self, String> {
        if !REGIONS.iter().any(|r| r.0 == region) {
            return Err("Choose the region your Zoho account is in".into());
        }
        Ok(Bases { accounts: format!("https://accounts.zoho.{region}"), api: format!("https://www.zohoapis.{region}/books/v3") })
    }
    /// A stand-in on this computer, for tests.
    pub fn stand_in(address: &str) -> Result<Self, String> {
        let ok = address.strip_prefix("http://127.0.0.1:").is_some_and(|p| p.parse::<u16>().is_ok());
        ok.then(|| Bases { accounts: address.into(), api: format!("{address}/books/v3") }).ok_or_else(|| "The stand-in must be http://127.0.0.1:<port>".into())
    }
}

pub struct Zoho {
    api: String,
    token: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Organisation {
    pub id: String,
    pub name: String,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(60)).redirects(0).build()
}

/// Never repeats what was sent: a request can carry a secret.
fn problem(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(429, _) => "Zoho's limit on requests is reached. Wait a minute and try again".into(),
        ureq::Error::Status(code, r) => {
            let said = r.into_json::<Value>().ok().and_then(|v| text(&v, &["message", "error"])).unwrap_or_default();
            match code {
                401 => "Zoho did not accept the sign-in. Connect again".into(),
                _ if said.is_empty() => format!("Zoho answered with error {code}"),
                _ => format!("Zoho says: {said}"),
            }
        }
        ureq::Error::Transport(t) => format!("Zoho could not be reached ({})", t.kind()),
    }
}

fn token(b: &Bases, form: &[(&str, &str)]) -> Result<Value, String> {
    let v: Value =
        agent().post(&format!("{}/oauth/v2/token", b.accounts)).send_form(form).map_err(problem)?.into_json().map_err(|_| "Zoho's sign-in answer could not be read".to_string())?;
    match text(&v, &["error"]).as_deref() {
        Some("invalid_code") => Err("The code has expired or was used before. Generate a new one in the Zoho API console".into()),
        Some("invalid_client") => Err("Zoho does not know this client ID in this region".into()),
        Some("invalid_client_secret") => Err("The client secret is not right".into()),
        Some(e) => Err(format!("Zoho says: {e}")),
        None => Ok(v),
    }
}

/// Trades the short-lived code for a refresh token, which is the secret to keep.
pub fn first_sign_in(b: &Bases, id: &str, secret: &str, code: &str) -> Result<String, String> {
    let v = token(b, &[("grant_type", "authorization_code"), ("client_id", id), ("client_secret", secret), ("code", code)])?;
    text(&v, &["refresh_token"]).ok_or_else(|| "Zoho sent no refresh token. Generate a new code and try again".into())
}

impl Zoho {
    pub fn sign_in(b: &Bases, id: &str, secret: &str, refresh: &str) -> Result<Self, String> {
        let v = token(b, &[("grant_type", "refresh_token"), ("client_id", id), ("client_secret", secret), ("refresh_token", refresh)])?;
        Ok(Zoho { api: b.api.clone(), token: text(&v, &["access_token"]).ok_or("Zoho sent no access token")? })
    }

    fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        let mut r = agent().get(&format!("{}/{path}", self.api)).set("Authorization", &format!("Zoho-oauthtoken {}", self.token));
        for (k, v) in query {
            r = r.query(k, v);
        }
        let v: Value = r.call().map_err(problem)?.into_json().map_err(|_| "Zoho's answer could not be read".to_string())?;
        match v.get("code").and_then(Value::as_i64) {
            Some(0) | None => Ok(v),
            Some(_) => Err(format!("Zoho says: {}", text(&v, &["message"]).unwrap_or_else(|| "no reason given".into()))),
        }
    }

    pub fn organisations(&self) -> Result<Vec<Organisation>, String> {
        let v = self.get("organizations", &[])?;
        let list = v["organizations"].as_array().cloned().unwrap_or_default();
        Ok(list.iter().filter_map(|o| Some(Organisation { id: id_text(o.get("organization_id")?)?, name: text(o, &["name"])? })).collect())
    }

    /// Account name to its type ("accounts_receivable"), from the documented chart of accounts.
    fn account_types(&self, org: &str) -> Result<HashMap<String, String>, String> {
        let mut out = HashMap::new();
        for page in 1..=100 {
            let v = self.get("chartofaccounts", &[("organization_id", org), ("page", &page.to_string()), ("per_page", "200")])?;
            for a in v["chartofaccounts"].as_array().into_iter().flatten() {
                if let (Some(n), Some(t)) = (text(a, &["account_name"]), text(a, &["account_type"])) {
                    out.insert(n, t);
                }
            }
            if !v["page_context"]["has_more_page"].as_bool().unwrap_or(false) {
                break;
            }
        }
        Ok(out)
    }

    pub fn trial_balance(&self, org: &str, year_end: i32) -> Result<Vec<Balance>, String> {
        let types = self.account_types(org)?;
        let v = self.report(org, "trialbalance", year_end)?;
        balances(&v, &types)
    }

    /// A report as Zoho lays it out. `name` is the last part of its address.
    pub fn statement(&self, org: &str, name: &str, year_end: i32) -> Result<Vec<Row>, String> {
        report::from_json(&self.report(org, name, year_end)?)
    }

    fn report(&self, org: &str, name: &str, year_end: i32) -> Result<Value, String> {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            return Err("A report name has letters, digits, - and _ only".into());
        }
        let (from, to) = crate::year_dates(year_end);
        self.get(&format!("reports/{name}"), &[("organization_id", org), ("from_date", &from), ("to_date", &to), ("cash_based", "false")])
    }
}

fn id_text(v: &Value) -> Option<String> {
    v.as_str().map(Into::into).or_else(|| v.as_i64().map(|n| n.to_string()))
}

/// Every account with a debit or a credit. If Zoho rolled sub-accounts into their parent, the two would be
/// counted twice, the total would not be zero, and the import is refused.
fn balances(v: &Value, types: &HashMap<String, String>) -> Result<Vec<Balance>, String> {
    const DEBIT: [&str; 6] = ["closing_debit", "net_debit", "debit_total", "debit_amount", "debit_balance", "debit"];
    const CREDIT: [&str; 6] = ["closing_credit", "net_credit", "credit_total", "credit_amount", "credit_balance", "credit"];
    fn walk(v: &Value, types: &HashMap<String, String>, seen: &mut Vec<String>, out: &mut Vec<Balance>) -> Result<(), String> {
        let list: Vec<&Value> = match v {
            Value::Array(a) => a.iter().collect(),
            Value::Object(o) => {
                let kids: Vec<&Value> = o.values().filter(|x| x.as_array().is_some_and(|a| a.iter().any(Value::is_object)) || x.is_object()).collect();
                if let Some(name) = text(v, &NAMES).filter(|_| kids.is_empty() || types.contains_key(&text(v, &NAMES).unwrap_or_default())) {
                    let pick = |keys: &[&str]| keys.iter().find_map(|k| figure(v.get(k)?)).transpose().map_err(|e| format!("\"{name}\": {e}"));
                    let (dr, cr): (Option<Paise>, Option<Paise>) = (pick(&DEBIT)?, pick(&CREDIT)?);
                    if dr.is_some() || cr.is_some() {
                        let group = types.get(&name).map(|t| t.replace('_', " "));
                        out.push(Balance { name, group, amount: dr.unwrap_or(0) - cr.unwrap_or(0), moves: None });
                    } else if kids.is_empty() && seen.len() < 12 {
                        seen.extend(o.keys().cloned());
                    }
                }
                kids
            }
            _ => return Ok(()),
        };
        list.into_iter().try_for_each(|x| walk(x, types, seen, out))
    }
    let (mut seen, mut out) = (Vec::new(), Vec::new());
    walk(v, types, &mut seen, &mut out)?;
    if out.is_empty() {
        seen.dedup();
        return Err(format!(
            "Zoho sent the trial balance in a layout this version does not know. Fields seen: {}. Export the trial balance from Zoho and open the file instead",
            if seen.is_empty() { "none".into() } else { seen.join(", ") }
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn a_stand_in_can_only_be_this_computer() {
        assert!(Bases::stand_in("http://127.0.0.1:9100").is_ok());
        for bad in ["http://127.0.0.1:9100@evil.com", "http://evil.com:80", "http://127.0.0.1.evil.com:80"] {
            assert!(Bases::stand_in(bad).is_err(), "{bad}");
        }
        assert!(Bases::region("evil.com/").is_err());
    }
    #[test]
    fn accounts_are_read_and_section_totals_are_not() {
        let types = HashMap::from([("Accounts Receivable".to_string(), "accounts_receivable".to_string())]);
        let v = json!({"trialbalance": [{"name": "Assets", "total_debit": 10, "accounts": [{"account_name": "Accounts Receivable", "net_debit": 10.5, "net_credit": 0}]}, {"name": "Equity", "accounts": [{"account_name": "Capital", "net_debit": "", "net_credit": "10.50"}]}]});
        let b = balances(&v, &types).unwrap();
        assert_eq!(
            b,
            [
                Balance { name: "Accounts Receivable".into(), group: Some("accounts receivable".into()), amount: 1050, moves: None },
                Balance { name: "Capital".into(), group: None, amount: -1050, moves: None }
            ]
        );
        let e = balances(&json!({"trialbalance": [{"account_name": "Cash", "worth": 5}]}), &types).unwrap_err();
        assert!(e.contains("worth"), "{e}");
    }
}
