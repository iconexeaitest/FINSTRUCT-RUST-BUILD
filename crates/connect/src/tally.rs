//! TallyPrime over its own XML gateway (F1 > Settings > Connectivity > "TallyPrime acts as: Both", port 9000).
//! Requests are exports of a collection; there is no import request in this file.
use crate::Balance;
use finstruct_engine::Paise;
use regex::Regex;
use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

/// Largest answer that is read. A ledger list of a very large company is a few megabytes.
const LIMIT: u64 = 200 * 1024 * 1024;

/// This computer, so that nothing crosses a network.
pub fn is_here(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}

/// Only this computer or the office network.
pub fn host_allowed(host: &str) -> bool {
    is_here(host) || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Undoes XML escapes. Tally also writes control characters such as `&#4;` before reserved names; those are dropped.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|e| *e <= 8) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name.strip_prefix("#x").map(|h| u32::from_str_radix(h, 16)).or_else(|| name.strip_prefix('#').map(|d| d.parse())).and_then(Result::ok).and_then(char::from_u32),
        };
        if let Some(c) = ch.filter(|c| !c.is_control()) {
            out.push(c);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn request(id: &str, kind: &str, fetch: &str, company: Option<&str>, dates: Option<(&str, &str)>) -> String {
    let company = company.map(|c| format!("<SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>", escape(c))).unwrap_or_default();
    let day = |d: &str| d.replace('-', "");
    let dates = dates.map(|(a, b)| format!("<SVFROMDATE TYPE=\"Date\">{}</SVFROMDATE><SVTODATE TYPE=\"Date\">{}</SVTODATE>", day(a), day(b))).unwrap_or_default();
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>{id}</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>{company}{dates}</STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME=\"{id}\" ISMODIFY=\"No\"><TYPE>{kind}</TYPE><FETCH>{fetch}</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>"
    )
}

fn decode(bytes: &[u8]) -> String {
    let wide = |b: &[u8], le: bool| {
        String::from_utf16_lossy(&b.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect::<Vec<_>>())
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => wide(rest, true),
        [0xFE, 0xFF, rest @ ..] => wide(rest, false),
        // UTF-16 without a mark: every second byte of the opening tag is zero.
        [b'<', 0, _, 0, ..] => wide(bytes, true),
        _ => String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string(),
    }
}

pub struct Tally {
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, serde::Serialize, PartialEq)]
pub struct Company {
    pub name: String,
    /// First day of its books, `YYYY-MM-DD`, when Tally says.
    pub books_from: Option<String>,
}

impl Tally {
    pub fn new(host: &str, port: u16) -> Result<Self, String> {
        let host = host.trim();
        if !host_allowed(host) {
            return Err("Tally must be on this computer or the office network (for example localhost or 192.168.1.20)".into());
        }
        Ok(Tally { host: host.into(), port })
    }

    fn ask(&self, body: &str, seconds: u64) -> Result<String, String> {
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(4)).timeout(Duration::from_secs(seconds)).redirects(0).build();
        // UTF-16 is Tally's own default, and keeps rupee signs and Indian-language names whole.
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(body.encode_utf16().flat_map(u16::to_le_bytes));
        let answer = agent.post(&format!("http://{}:{}/", self.host, self.port)).set("Content-Type", "text/xml; charset=utf-16").send_bytes(&bytes).map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("Tally answered with error {code}"),
            ureq::Error::Transport(t) if matches!(t.kind(), ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Dns) => {
                format!(
                    "Tally did not answer at {}:{}. Open TallyPrime, then F1 > Settings > Connectivity, and let it act as Both or Server on port {}",
                    self.host, self.port, self.port
                )
            }
            ureq::Error::Transport(t) if t.to_string().contains("timed out") => "Tally took too long to answer. Check that no Tally screen is waiting for a key".into(),
            ureq::Error::Transport(t) => format!("The connection to Tally broke: {}", t.kind()),
        })?;
        let mut buf = Vec::new();
        answer.into_reader().take(LIMIT).read_to_end(&mut buf).map_err(|e| format!("Tally's answer stopped part way: {e}"))?;
        let text = decode(&buf);
        if !text.contains("<ENVELOPE") && !text.contains("<RESPONSE") {
            return Err("The program at that address is not Tally".into());
        }
        if let Some(e) = tag(&text, "LINEERROR") {
            return Err(format!("Tally says: {e}"));
        }
        if !text.contains("</ENVELOPE>") && !text.contains("</RESPONSE>") {
            return Err("Tally's answer stopped part way. Nothing was imported".into());
        }
        Ok(text)
    }

    /// Companies open in Tally now.
    pub fn companies(&self) -> Result<Vec<Company>, String> {
        let text = self.ask(&request("FSCompanies", "Company", "NAME,BOOKSFROM", None, None), 15)?;
        let mut out: Vec<Company> = elements(&text, "COMPANY")
            .into_iter()
            .map(|(name, body)| Company { name, books_from: tag(&body, "BOOKSFROM").and_then(|d| iso(&d)) })
            .filter(|c| !c.name.is_empty())
            .collect();
        out.dedup();
        Ok(out)
    }

    /// Group name to its parent.
    fn groups(&self, company: &str) -> Result<HashMap<String, String>, String> {
        let text = self.ask(&request("FSGroups", "Group", "NAME,PARENT", Some(company), None), 30)?;
        Ok(elements(&text, "GROUP").into_iter().map(|(n, b)| (n, tag(&b, "PARENT").unwrap_or_default())).collect())
    }

    /// Every ledger with its balance for one financial year.
    pub fn trial_balance(&self, company: &str, year_end: i32) -> Result<Vec<Balance>, String> {
        let (from, to) = crate::year_dates(year_end);
        let groups = self.groups(company)?;
        let text =
            self.ask(&request("FSLedgers", "Ledger", "NAME,PARENT,CLOSINGBALANCE,TBALCLOSING,TBALOPENING,TBALDEBITS,TBALCREDITS", Some(company), Some((&from, &to))), 180)?;
        balances(&text, &groups)
    }
}

/// `20250401` or `1-Apr-2025` as `2025-04-01`.
fn iso(d: &str) -> Option<String> {
    if d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) {
        return Some(format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..]));
    }
    let p: Vec<&str> = d.split('-').collect();
    let [day, month, year] = p[..] else { return None };
    let m = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|m| month.to_lowercase().starts_with(m))? + 1;
    let y: i32 = year.parse().ok()?;
    Some(format!("{}-{m:02}-{:02}", if y < 100 { 2000 + y } else { y }, day.parse::<u32>().ok()?))
}

fn tag(text: &str, name: &str) -> Option<String> {
    let open = Regex::new(&format!(r"(?s)<{name}(?:\s[^>]*)?>(.*?)</{name}>")).unwrap();
    open.captures(text).map(|c| plain(&c[1])).filter(|v| !v.is_empty())
}

/// Each `<KIND NAME="...">...</KIND>` as (name, body).
fn elements(text: &str, kind: &str) -> Vec<(String, String)> {
    let re = Regex::new(&format!(r#"(?s)<{kind}\s[^>]*?NAME="([^"]*)"[^>]*?(?:/>|>(.*?)</{kind}>)"#)).unwrap();
    re.captures_iter(text).map(|c| (plain(&c[1]), c.get(2).map(|m| m.as_str().to_string()).unwrap_or_default())).collect()
}

/// Tally writes a debit as a negative amount. A foreign currency ledger reads "-$100 @ 80/$ = -8000.00".
fn amount(text: &str) -> Result<Paise, String> {
    let t = text.rsplit('=').next().unwrap_or(text).trim();
    let digits: String = t.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    if t.is_empty() {
        return Ok(0);
    }
    if digits.is_empty() {
        return Err(format!("\"{t}\" is not an amount"));
    }
    let v = finstruct_engine::money::parse_amount(&digits)?;
    Ok(if t.ends_with("Dr") {
        v.abs()
    } else if t.ends_with("Cr") {
        -v.abs()
    } else {
        -v
    })
}

fn balances(text: &str, groups: &HashMap<String, String>) -> Result<Vec<Balance>, String> {
    let mut by_tb = Vec::new();
    let mut by_closing = Vec::new();
    let mut saw_tb = false;
    for (name, body) in elements(text, "LEDGER") {
        let read = |t: &str| tag(&body, t).map(|v| amount(&v).map_err(|e| format!("Ledger \"{name}\": {e}"))).transpose();
        let (tb, closing) = (read("TBALCLOSING")?, read("CLOSINGBALANCE")?);
        saw_tb |= tb.is_some();
        // Kept only when they lead to the closing balance, because releases differ in what they send.
        let moves = [read("TBALOPENING")?, read("TBALDEBITS")?, read("TBALCREDITS")?];
        let moves = moves.iter().any(Option::is_some).then(|| [moves[0].unwrap_or(0), moves[1].unwrap_or(0).abs(), moves[2].unwrap_or(0).abs()]);
        let mut chain = Vec::new();
        let mut at = tag(&body, "PARENT").unwrap_or_default();
        while !at.is_empty() && at != "Primary" && chain.len() < 12 && !chain.contains(&at) {
            let up = groups.get(&at).cloned().unwrap_or_default();
            chain.push(at);
            at = up;
        }
        let group = Some(chain.join(" > ")).filter(|g| !g.is_empty());
        by_tb.push(Balance { name: name.clone(), group: group.clone(), amount: tb.unwrap_or(0), moves });
        by_closing.push(Balance { name, group, amount: closing.unwrap_or(0), moves });
    }
    if by_closing.is_empty() {
        return Err("Tally sent no ledgers. Check that the company is open in Tally".into());
    }
    // The trial balance figure is the one wanted. Releases that do not send it send the closing balance.
    let sum = |v: &[Balance]| v.iter().map(|b| b.amount).sum::<Paise>();
    let mut out = if saw_tb && (sum(&by_tb) == 0 || sum(&by_closing) != 0) { by_tb } else { by_closing };
    if !out.iter().all(|b| b.moves.map_or(b.amount == 0, |m| m[0] + m[1] - m[2] == b.amount)) {
        out.iter_mut().for_each(|b| b.moves = None);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_this_computer_or_the_office_network() {
        for ok in ["localhost", "127.0.0.1", "192.168.1.20", "10.0.0.5"] {
            assert!(host_allowed(ok));
        }
        for bad in ["8.8.8.8", "tally.example.com", "192.168.1.20.nip.io", "localhost@evil.com", "", "[::1]"] {
            assert!(!host_allowed(bad), "{bad}");
        }
    }
    #[test]
    fn amounts_follow_tallys_sign() {
        assert_eq!(amount("-1234.50"), Ok(123_450));
        assert_eq!(amount("1234.50"), Ok(-123_450));
        assert_eq!(amount("-$100.00 @ \u{20b9} 80/$ = -\u{20b9} 8000.00"), Ok(800_000));
        assert_eq!(amount("500.00 Cr"), Ok(-50_000));
        assert_eq!(amount(""), Ok(0));
        assert!(amount("abc").is_err());
    }
    #[test]
    fn ledgers_come_with_their_groups() {
        let groups = HashMap::from([
            ("Chennai debtors".to_string(), "Sundry Debtors".to_string()),
            ("Sundry Debtors".to_string(), "Current Assets".to_string()),
            ("Current Assets".to_string(), "Primary".to_string()),
        ]);
        let x = r#"<ENVELOPE><LEDGER NAME="Raman &amp; Co" RESERVEDNAME=""><PARENT TYPE="String">Chennai debtors</PARENT><CLOSINGBALANCE TYPE="Amount">-10.00</CLOSINGBALANCE></LEDGER><LEDGER NAME="Profit &amp; Loss A/c" RESERVEDNAME="Profit &amp; Loss A/c"><PARENT TYPE="String">&#4; Primary</PARENT><CLOSINGBALANCE TYPE="Amount">10.00</CLOSINGBALANCE></LEDGER></ENVELOPE>"#;
        let v = balances(x, &groups).unwrap();
        assert_eq!(v[0], Balance { name: "Raman & Co".into(), group: Some("Chennai debtors > Sundry Debtors > Current Assets".into()), amount: 1000, moves: None });
        assert_eq!(v[1], Balance { name: "Profit & Loss A/c".into(), group: None, amount: -1000, moves: None });
    }
    #[test]
    fn dates_and_encodings() {
        assert_eq!((iso("20250401").unwrap(), iso("1-Apr-25").unwrap()), ("2025-04-01".into(), "2025-04-01".into()));
        let wide: Vec<u8> = "<A>\u{20b9}</A>".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&wide), "<A>\u{20b9}</A>");
    }
}
