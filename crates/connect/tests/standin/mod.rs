//! Small servers that answer the way TallyPrime and Zoho Books do, from the synthetic trial balance.
#![allow(dead_code)]
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

struct L {
    name: String,
    code: String,
    v: [i64; 2],
    m: [i64; 3],
}

fn ledgers() -> Vec<L> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/data/meridian.csv");
    let t = finstruct_engine::tb::read(&std::fs::read(path).unwrap(), "a.csv").unwrap();
    t.rows.into_iter().map(|r| L { name: r.name, code: r.code.unwrap(), v: [r.cy, r.py], m: [r.open.unwrap(), r.dr.unwrap(), r.cr.unwrap()] }).collect()
}

/// Tally's group for a Schedule III code, the way a bookkeeper would have set it.
fn group(code: &str) -> &'static str {
    let n: u32 = code[5..].parse().unwrap();
    match &code[3..5] {
        "AS" => match n {
            1..=18 => "Fixed Assets",
            24 => "Investments",
            35..=39 => "Stock-in-Hand",
            42 | 45 => "Sundry Debtors",
            46 => "Cash-in-Hand",
            47 => "Bank Accounts",
            48 | 50 => "Deposits (Asset)",
            53 | 59 => "Loans & Advances (Asset)",
            61 => "Duties & Taxes",
            _ => "Current Assets",
        },
        "EL" => match n {
            1 => "Capital Account",
            2 | 3 => "Reserves & Surplus",
            6 => "\u{4} Primary",
            17 | 33 => "Secured Loans",
            20 => "Unsecured Loans",
            32 => "Bank OD A/c",
            37 => "MSME suppliers",
            38 => "Sundry Creditors",
            45 => "Duties & Taxes",
            27 | 29 | 48..=50 => "Provisions",
            _ => "Current Liabilities",
        },
        "PL" => match n {
            1..=3 => "Sales Accounts",
            4..=9 => "Indirect Incomes",
            10 => "Purchase Accounts",
            12 | 13 | 27 => "Direct Expenses",
            _ => "Indirect Expenses",
        },
        _ => "Indirect Expenses",
    }
}

fn read_request(s: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&buf[..end]).to_string();
        let length: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok())).unwrap_or(0);
        while buf.len() < end + 4 + length {
            let n = s.read(&mut chunk).ok()?;
            buf.extend_from_slice(&chunk[..n]);
        }
        return Some((head, buf[end + 4..].to_vec()));
    }
}

fn serve(port: u16, kind: &'static str, answer: impl Fn(&str, &[u8]) -> (u16, Vec<u8>) + Send + 'static) -> u16 {
    let l = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let Some((head, body)) = read_request(&mut s) else { continue };
            let (code, out) = answer(&head, &body);
            let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len());
            let _ = s.write_all(&out);
        }
    });
    port
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;").replace('\u{4}', "&#4;")
}

fn rupees(p: i64) -> String {
    format!("{}{}.{:02}", if p < 0 { "-" } else { "" }, p.abs() / 100, p.abs() % 100)
}

pub fn tally(port: u16) -> u16 {
    serve(port, "text/xml; charset=utf-16", |_, body| {
        let ask = String::from_utf16_lossy(&body[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
        let inner = if ask.contains("<ID>FSCompanies</ID>") {
            r#"<COMPANY NAME="Meridian Home Appliances Limited" RESERVEDNAME=""><BOOKSFROM TYPE="Date">20240401</BOOKSFROM></COMPANY>"#.to_string()
        } else if ask.contains("<ID>FSGroups</ID>") {
            [
                ("Sundry Debtors", "Current Assets"),
                ("MSME suppliers", "Sundry Creditors"),
                ("Sundry Creditors", "Current Liabilities"),
                ("Bank Accounts", "Current Assets"),
                ("Bank OD A/c", "Loans (Liability)"),
            ]
            .iter()
            .map(|(n, p)| format!(r#"<GROUP NAME="{}" RESERVEDNAME=""><PARENT TYPE="String">{}</PARENT></GROUP>"#, xml(n), xml(p)))
            .collect()
        } else if !ask.contains("<SVCURRENTCOMPANY>Meridian Home Appliances Limited</SVCURRENTCOMPANY>") {
            return (200, b"<ENVELOPE><BODY><DATA><LINEERROR>Could not find Company!</LINEERROR></DATA></BODY></ENVELOPE>".to_vec());
        } else {
            let y = usize::from(!ask.contains("<SVTODATE TYPE=\"Date\">20260331</SVTODATE>"));
            // Tally writes a debit as a negative amount.
            ledgers()
                .iter()
                .map(|l| {
                    format!(
                        r#"<LEDGER NAME="{}" RESERVEDNAME=""><PARENT TYPE="String">{}</PARENT><CLOSINGBALANCE TYPE="Amount">{}</CLOSINGBALANCE>{}</LEDGER>"#,
                        xml(&l.name),
                        xml(group(&l.code)),
                        rupees(-l.v[y]),
                        // The older year is sent without its movement.
                        if y == 0 {
                            format!("<TBALOPENING>{}</TBALOPENING><TBALDEBITS>{}</TBALDEBITS><TBALCREDITS>{}</TBALCREDITS>", rupees(-l.m[0]), rupees(-l.m[1]), rupees(l.m[2]))
                        } else {
                            String::new()
                        }
                    )
                })
                .collect()
        };
        let text = format!("<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>{inner}</COLLECTION></DATA></BODY></ENVELOPE>");
        let mut out = vec![0xFF, 0xFE];
        out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        (200, out)
    })
}

fn zoho_type(code: &str) -> &'static str {
    let n: u32 = code[5..].parse().unwrap();
    match (&code[3..5], n) {
        ("AS", 1..=11) => "fixed_asset",
        ("AS", 35..=39) => "stock",
        ("AS", 42) => "accounts_receivable",
        ("AS", 46) => "cash",
        ("AS", 47) => "bank",
        ("AS", _) => "other_current_asset",
        ("EL", 1..=6) => "equity",
        ("EL", 17 | 20 | 22 | 27 | 29) => "long_term_liability",
        ("EL", 37 | 38) => "accounts_payable",
        ("EL", _) => "other_current_liability",
        ("PL", 1..=9) => "income",
        ("PL", 10..=13) => "cost_of_goods_sold",
        _ => "expense",
    }
}

fn number(p: i64) -> Value {
    serde_json::from_str(&rupees(p)).unwrap()
}

pub const CLIENT: (&str, &str, &str) = ("1000.TESTCLIENT", "test-secret", "1000.testcode");

pub fn zoho(port: u16) -> u16 {
    serve(port, "application/json", |head, body| {
        let line = head.lines().next().unwrap_or("").to_string();
        let path = line.split(' ').nth(1).unwrap_or("").to_string();
        let form = String::from_utf8_lossy(body).to_string();
        let has = |k: &str, v: &str| form.split('&').any(|p| p == format!("{k}={v}"));
        if path == "/oauth/v2/token" {
            let v = if !has("client_id", CLIENT.0) {
                json!({"error": "invalid_client"})
            } else if !has("client_secret", CLIENT.1) {
                json!({"error": "invalid_client_secret"})
            } else if has("grant_type", "authorization_code") {
                if has("code", CLIENT.2) {
                    json!({"access_token": "short", "refresh_token": "1000.keep", "expires_in": 3600})
                } else {
                    json!({"error": "invalid_code"})
                }
            } else if has("refresh_token", "1000.keep") {
                json!({"access_token": "short", "expires_in": 3600})
            } else {
                json!({"error": "invalid_code"})
            };
            return (200, v.to_string().into_bytes());
        }
        if !head.contains("Zoho-oauthtoken short") {
            return (401, json!({"code": 57, "message": "You are not authorized to perform this operation"}).to_string().into_bytes());
        }
        let y = usize::from(!path.contains("to_date=2026-03-31"));
        let all = ledgers();
        let v = if path.starts_with("/books/v3/organizations") {
            json!({"code": 0, "organizations": [{"organization_id": "60000000001", "name": "Meridian Home Appliances Limited"}]})
        } else if path.starts_with("/books/v3/chartofaccounts") {
            let page: usize = if path.contains("&page=2&") { 1 } else { 0 };
            let rows: Vec<Value> = all.chunks(50).nth(page).unwrap().iter().map(|l| json!({"account_name": l.name, "account_type": zoho_type(&l.code)})).collect();
            json!({"code": 0, "chartofaccounts": rows, "page_context": {"has_more_page": page == 0}})
        } else if path.starts_with("/books/v3/reports/trialbalance") {
            let rows: Vec<Value> = all.iter().map(|l| json!({"account_name": l.name, "net_debit": number(l.v[y].max(0)), "net_credit": number((-l.v[y]).max(0))})).collect();
            json!({"code": 0, "trialbalance": [{"name": "All accounts", "accounts": rows}]})
        } else if path.starts_with("/books/v3/reports/balancesheet") {
            let side = |s: &str, k: i64| {
                let rows: Vec<Value> = all.iter().filter(|l| l.code.starts_with(s)).map(|l| json!({"name": l.name, "total": number(k * l.v[y])})).collect();
                let profit: i64 = if s == "IA_EL" { -all.iter().filter(|l| !l.code.starts_with("IA_AS") && !l.code.starts_with("IA_EL")).map(|l| l.v[y]).sum::<i64>() } else { 0 };
                let mut rows = rows;
                if profit != 0 {
                    rows.push(json!({"name": "Current Year Earnings", "total": number(profit)}));
                }
                let total: i64 = all.iter().filter(|l| l.code.starts_with(s)).map(|l| k * l.v[y]).sum::<i64>() + profit;
                json!({"name": if s == "IA_AS" { "Assets" } else { "Liabilities & Equities" }, "total": number(total), "account_transactions": rows})
            };
            json!({"code": 0, "balance_sheet": [side("IA_AS", 1), side("IA_EL", -1)]})
        } else if path.starts_with("/books/v3/reports/profitandloss") {
            let part = |name: &str, f: &dyn Fn(&L) -> bool, k: i64| {
                let rows: Vec<Value> = all.iter().filter(|l| f(l)).map(|l| json!({"name": l.name, "total": number(k * l.v[y])})).collect();
                json!({"name": name, "total": number(all.iter().filter(|l| f(l)).map(|l| k * l.v[y]).sum()), "account_transactions": rows})
            };
            let income = |l: &L| l.code.starts_with("IA_PL") && l.code[5..].parse::<u32>().unwrap() <= 9;
            let cost = |l: &L| (l.code.starts_with("IA_PL") || l.code.starts_with("IA_OC")) && !income(l);
            let net: i64 = -all.iter().filter(|l| income(l) || cost(l)).map(|l| l.v[y]).sum::<i64>();
            json!({"code": 0, "profit_and_loss": [part("Operating Income", &income, -1), part("Operating Expense", &cost, 1), {"name": "Net Profit/Loss", "total": number(net)}]})
        } else {
            return (404, json!({"code": 5, "message": "Invalid URL Passed"}).to_string().into_bytes());
        };
        (200, v.to_string().into_bytes())
    })
}
