//! The agent that looks for changed due dates. It reads one page of a Government or regulator site, or a text that a
//! person pasted, and finds sentences that name a listed form with a date and words of an extension. It sends nothing
//! but the address, keeps nothing, and decides nothing: a person reads the sentence and takes the date over or not.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::Duration;
use url::Url;

#[derive(Deserialize, Serialize)]
pub struct Page {
    pub id: String,
    pub name: String,
    pub url: String,
}
#[derive(Deserialize)]
struct Name {
    /// Rows of DATES.json. Empty for a form that is not in the list of the program.
    #[serde(default)]
    rows: Vec<String>,
    #[serde(default)]
    law: String,
    #[serde(default)]
    what: String,
    say: Vec<String>,
}
#[derive(Deserialize)]
struct Data {
    hosts: Vec<String>,
    endings: Vec<String>,
    pages: Vec<Page>,
    names: Vec<Name>,
    others: Vec<Name>,
}
struct Known {
    data: Data,
    names: Vec<(Regex, usize, bool)>,
}

fn known() -> &'static Known {
    static ALL: OnceLock<Known> = OnceLock::new();
    ALL.get_or_init(|| {
        let data: Data = serde_json::from_str(include_str!("../../../data/masters/PAGES.json")).expect("PAGES.json is checked by the tests");
        let names = [(&data.names, true), (&data.others, false)]
            .into_iter()
            .flat_map(|(list, listed)| list.iter().enumerate().flat_map(move |(i, n)| n.say.iter().map(move |s| (say(s), i, listed))))
            .collect();
        Known { data, names }
    })
}
/// "AOC-4" is also written AOC 4 and AOC4. A letter or a figure after it makes it another form.
fn say(words: &str) -> Regex {
    let parts: Vec<String> = words.split([' ', '-']).map(regex::escape).collect();
    re(&format!(r"(?i)(?:^|[^a-z0-9]){}(?:$|[^a-z0-9])", parts.join(r"[\s\-–]*")))
}
fn re(t: &str) -> Regex {
    Regex::new(t).expect("a pattern of this file")
}
macro_rules! once {
    ($t:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| re($t))
    }};
}

pub fn pages() -> &'static [Page] {
    &known().data.pages
}

const MCA: &str = "The site of the Ministry of Corporate Affairs lets no program read it";
const PASTE: &str = "Open the page yourself, copy the text of the circular and paste it here";

/// An address on the list of hosts, encrypted, with no name or password in it.
pub fn allowed(address: &str) -> Result<Url, String> {
    let u = Url::parse(address.trim()).map_err(|_| "Enter the full address of the page, starting with https://")?;
    let host = u.domain().unwrap_or("").to_lowercase();
    if address.len() > 500 || u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return Err("Only a plain address that starts with https:// is read".into());
    }
    let d = &known().data;
    if d.hosts.contains(&host) || d.endings.iter().any(|e| host.ends_with(e.as_str()) && host.len() > e.len()) {
        Ok(u)
    } else {
        Err(format!("Only sites of the Government (.gov.in, .nic.in) and icai.org are read{}. {PASTE}", if host.is_empty() { String::new() } else { format!(", not {host}") }))
    }
}

/// Nothing is kept between two calls: the program has no cookies. A redirect comes back, to be checked here.
pub fn agent() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(25)).redirects(0).user_agent("Mozilla/5.0 (compatible; DateReader/1.0)")
}

const MOST: u64 = 3 * 1024 * 1024;

/// The text of one page, and the address where it was in the end.
pub fn read(address: &str) -> Result<(String, String), String> {
    // The stand-in for tests is asked in a debug build only.
    read_by(&agent().build(), address, std::env::var("FINSTRUCT_PAGES_STANDIN").ok().filter(|_| cfg!(debug_assertions)).as_deref())
}

pub fn read_by(agent: &ureq::Agent, address: &str, stand_in: Option<&str>) -> Result<(String, String), String> {
    use std::io::Read;
    let mut at = allowed(address)?;
    at.set_fragment(None);
    for _ in 0..5 {
        let ask = stand_in.map_or_else(|| at.to_string(), |s| format!("{s}/{}{}", at.domain().unwrap_or(""), at.path()));
        let r = match agent.get(&ask).set("accept", "text/html, text/plain").call() {
            Ok(r) => r,
            Err(ureq::Error::Status(403, _)) if at.domain().is_some_and(|h| h.ends_with("mca.gov.in")) => return Err(format!("{MCA}. {PASTE}")),
            Err(ureq::Error::Status(s, _)) => return Err(format!("The page answered with an error ({s}). {PASTE}")),
            Err(_) => return Err(format!("The page could not be reached. {PASTE}")),
        };
        if (300..400).contains(&r.status()) {
            let to = r.header("location").and_then(|l| at.join(l).ok()).ok_or_else(|| format!("The page sends on to nowhere. {PASTE}"))?;
            at = allowed(to.as_str()).map_err(|_| format!("The page sends on to {}, which is not read. {PASTE}", to.host_str().unwrap_or("another site")))?;
            at.set_fragment(None);
            continue;
        }
        let kind = r.content_type().to_lowercase();
        if !kind.starts_with("text/") && kind != "application/xhtml+xml" {
            return Err(format!("This address is a file, not a page. {PASTE}"));
        }
        let mut all = Vec::new();
        r.into_reader().take(MOST + 1).read_to_end(&mut all).map_err(|_| format!("The page did not arrive whole. {PASTE}"))?;
        if all.len() as u64 > MOST {
            return Err(format!("The page is larger than 3 MB, so it was not read. {PASTE}"));
        }
        let raw = String::from_utf8_lossy(&all);
        return Ok((if kind == "text/plain" { raw.into_owned() } else { plain(&raw) }, at.to_string()));
    }
    Err(format!("The page sends on too often. {PASTE}"))
}

/// The words of a page. What a person does not see on it is left out.
pub fn plain(html: &str) -> String {
    let t = once!(r"(?is)<!--.*?-->|<script\b.*?</script\s*>|<style\b.*?</style\s*>|<noscript\b.*?</noscript\s*>").replace_all(html, " ");
    let t = once!(r"\s+").replace_all(&t, " ");
    let t = once!(r"(?i)</?(?:p|div|li|ul|ol|tr|td|th|table|h[1-6]|br|section|article|title|option)\b[^>]*>").replace_all(&t, "\n");
    let mut t = once!(r"<[^>]*>").replace_all(&t, "").into_owned();
    for (a, b) in
        [("&nbsp;", " "), ("&#160;", " "), ("&ndash;", "–"), ("&#8211;", "–"), ("&rsquo;", "'"), ("&#39;", "'"), ("&quot;", "\""), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")]
    {
        t = t.replace(a, b);
    }
    t
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Find {
    pub sentence: String,
    /// The new last day, as yyyy-mm-dd.
    pub date: String,
    /// The day before the change, when the sentence says it.
    pub from: Option<String>,
    /// The year end the sentence speaks of, or none when it does not say.
    pub year_end: Option<i32>,
    /// Only the additional fee is waived.
    pub fee_only: bool,
    /// Number of the circular or notification.
    pub paper: Option<String>,
    /// The rows of DATES.json that the sentence can mean. A person chooses.
    pub rows: Vec<String>,
    /// Law and name of a form that is not in the list of the program.
    pub other: Option<(String, String)>,
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// Every date in a sentence, with where it begins and ends.
fn days(t: &str) -> Vec<(usize, usize, String)> {
    const M: &str = "(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
    static R: OnceLock<[Regex; 3]> = OnceLock::new();
    let [figures, day_first, month_first] = R.get_or_init(|| {
        [
            re(r"\b(\d{1,2})[./-](\d{1,2})[./-](20\d\d)\b"),
            re(&format!(r"(?i)\b(\d{{1,2}})\s*(?:st|nd|rd|th)?\s*(?:day\s+of\s+)?{M}\b\.?,?\s*(20\d\d)\b")),
            re(&format!(r"(?i)\b{M}\b\.?\s+(\d{{1,2}})(?:st|nd|rd|th)?,?\s+(20\d\d)\b")),
        ]
    });
    let month = |m: &str| MONTHS.iter().position(|x| m.to_lowercase().starts_with(x)).map(|i| i as u32 + 1);
    let mut out = Vec::new();
    let mut add = |c: regex::Captures, d: usize, m: Option<u32>| {
        let (d, y): (u32, i32) = (c[d].parse().unwrap_or(0), c[3].parse().unwrap_or(0));
        let long = |m| match m {
            2 => 28 + u32::from(y % 4 == 0),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        if let (Some(m), Some(at)) = (m.filter(|m| (1..=12).contains(m) && (1..=long(*m)).contains(&d)), c.get(0)) {
            out.push((at.start(), at.end(), format!("{y:04}-{m:02}-{d:02}")));
        }
    };
    figures.captures_iter(t).for_each(|c| {
        let m = c[2].parse().ok();
        add(c, 1, m)
    });
    day_first.captures_iter(t).for_each(|c| {
        let m = month(&c[2]);
        add(c, 1, m)
    });
    month_first.captures_iter(t).for_each(|c| {
        let m = month(&c[1]);
        add(c, 2, m)
    });
    out.sort();
    out
}

/// The financial year a sentence names, by the year in which it ends. An assessment year begins where it ends.
fn year(t: &str) -> Option<i32> {
    let c = once!(r"(?i)\b(financial year|previous year|f\.?\s?y\.?|assessment year|a\.?\s?y\.?|tax year)\s*:?\s*(20\d\d)\s*[-–]\s*(?:20)?\d\d\b").captures(t)?;
    let y: i32 = c[2].parse().ok()?;
    Some(if c[1].to_lowercase().starts_with('a') { y } else { y + 1 })
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        // A full stop ends a sentence when a capital follows and the word before it is not a short form.
        let mut from = 0;
        for m in once!(r"[.;]\s+[A-Z(]").find_iter(&line) {
            let before = line[from..m.start()].rsplit(' ').next().unwrap_or("").to_lowercase();
            if before.len() > 4
                || (before.len() > 2
                    && !["nos", "cir", "sec", "dtd", "ltd", "pvt", "oct", "nov", "dec", "jan", "feb", "mar", "apr", "aug", "sep", "sept"].contains(&before.as_str()))
            {
                out.push(line[from..=m.start()].to_string());
                from = m.end() - 1;
            }
        }
        out.push(line[from..].to_string());
    }
    // A pasted text breaks its lines in the middle of a sentence. Two lines are read as one when the first has no end.
    let mut joined: Vec<String> = Vec::new();
    for s in out {
        match joined.last_mut() {
            Some(l) if !s.is_empty() && !l.is_empty() && !l.ends_with(['.', ';', ':']) && s.starts_with(|c: char| c.is_lowercase() || c.is_ascii_digit()) && l.len() < 1500 => {
                l.push(' ');
                l.push_str(&s);
            }
            _ => joined.push(s),
        }
    }
    joined
}

/// Reads a text for changed dates.
pub fn find(text: &str) -> Vec<Find> {
    let more = once!(r"(?i)\b(extend(?:s|ed|ing)?|extension|further time|relax(?:ed|ation)|without (?:levy|payment) of|up to which)\b");
    let paper = once!(r"(?i)\b((?:general\s+)?circular|notification)\s*(?:nos?\.?|number)?\s*:?\s*(\d{1,3}\s?/\s?20\d\d(?:-\d\d)?(?:[-–][a-z ]{2,14})?)");
    let named = |t: &str| paper.captures(t).map(|c| format!("{} {}", c[1].split_whitespace().collect::<Vec<_>>().join(" "), c[2].replace(' ', "").trim_end_matches('-')));
    let mut papers: Vec<String> = text.lines().filter_map(named).collect();
    papers.sort();
    papers.dedup();
    let mut out: Vec<Find> = Vec::new();
    for s in sentences(text).into_iter().filter(|s| more.is_match(s)) {
        let hits: Vec<_> = known().names.iter().filter(|n| n.0.is_match(&s)).collect();
        // The day of the circular itself is not a last day.
        let found: Vec<_> =
            days(&s).into_iter().filter(|d| !once!(r"(?i)(?:dated|dtd\.?|dt\.?|issued on|year end(?:ed|ing)(?: on)?|as on)\s*(?:the\s*)?$").is_match(&s[..d.0])).collect();
        if hits.is_empty() || found.is_empty() {
            continue;
        }
        let to = found.iter().rfind(|d| once!(r"(?i)\b(?:to|till|until|upto|by|on or before)\s*(?:the\s*)?$").is_match(&s[..d.0]));
        let from = found.iter().find(|d| once!(r"(?i)\bfrom\s*(?:the\s*)?$").is_match(&s[..d.0])).map(|d| d.2.clone());
        let Some(date) = to.map(|d| d.2.clone()).or_else(|| found.iter().map(|d| d.2.clone()).max()).filter(|d| from.as_ref() != Some(d)) else { continue };
        let mut rows: Vec<String> = Vec::new();
        for r in hits.iter().filter(|h| h.2).flat_map(|h| &known().data.names[h.1].rows) {
            if !rows.contains(r) {
                rows.push(r.clone());
            }
        }
        let other = hits.iter().find(|h| !h.2).filter(|_| rows.is_empty()).map(|h| (known().data.others[h.1].law.clone(), known().data.others[h.1].what.clone()));
        let f = Find {
            date,
            from,
            year_end: year(&s),
            fee_only: once!(r"(?i)\b(?:additional|late)\s+fees?\b").is_match(&s),
            paper: named(&s).or_else(|| papers.first().filter(|_| papers.len() == 1).cloned()),
            rows,
            other,
            sentence: s.chars().take(700).collect(),
        };
        if !out.contains(&f) && out.len() < 40 {
            out.push(f);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_hosts_over_https() {
        for good in ["https://www.incometax.gov.in/iec/foportal/", "https://egazette.nic.in/x?id=5", "https://www.icai.org/post/1"] {
            assert!(allowed(good).is_ok(), "{good}");
        }
        for bad in [
            "http://www.gst.gov.in/",
            "https://gov.in.example.com/",
            "https://evilgov.in/",
            "https://.gov.in/",
            "https://a@www.gst.gov.in/",
            "https://www.gst.gov.in:8443/",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://localhost/",
            "https://noticai.org/",
            "https://www.gst.gov.in@evil.example/",
            "file:///etc/passwd",
            "gst",
        ] {
            assert!(allowed(bad).is_err(), "{bad}");
        }
        assert!(pages().iter().all(|p| allowed(&p.url).is_ok()));
    }

    #[test]
    fn made_up_pages_are_read_as_a_person_would() {
        let mca = find(&plain(include_str!("../tests/pages/registrar.html")));
        assert_eq!(mca.len(), 2, "{mca:#?}");
        assert_eq!((mca[0].date.as_str(), mca[0].year_end, mca[0].fee_only, mca[0].paper.as_deref()), ("2027-01-15", Some(2026), true, Some("General Circular 99/2026")));
        assert_eq!((mca[0].rows.as_slice(), mca[1].rows.as_slice(), mca[1].date.as_str()), (&["aoc4".to_string(), "aoc4_opc".into()][..], &["mgt7".to_string()][..], "2027-02-15"));
        let tax = find(include_str!("../tests/pages/tax.txt"));
        assert_eq!(tax.len(), 2, "{tax:#?}");
        assert_eq!(
            (tax[0].from.as_deref(), tax[0].date.as_str(), tax[0].year_end, tax[0].rows.as_slice()),
            (Some("2026-10-31"), "2026-11-30", Some(2026), &["tax_audit".to_string()][..])
        );
        assert_eq!((tax[1].date.as_str(), tax[1].rows.len(), tax[1].fee_only), ("2026-12-15", 5, false));
        let gst = find("The due date for furnishing FORM GSTR-9 for FY 2025-26 is extended upto 31.01.2027.");
        assert_eq!((gst[0].rows.len(), gst[0].other.as_ref().map(|o| o.1.as_str()), gst[0].date.as_str()), (0, Some("Annual return (GSTR-9)"), "2027-01-31"));
    }

    #[test]
    fn what_is_no_change_is_not_reported() {
        for t in [
            "The due date for AOC-4 is 30 days from the meeting.",
            "The last date for filing GSTR-3B is extended to 24.10.2026.",
            "Requests to extend the due date of AOC-4 were not accepted.",
            "Circular dated 5 October 2026 on the extension of AOC-4.",
        ] {
            assert_eq!(find(t), [], "{t}");
        }
    }

    /// A site that sends on, that refuses, and that sends too much.
    #[test]
    fn a_redirect_stays_on_the_list() {
        use std::io::{Read, Write};
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", door.local_addr().unwrap());
        let heard = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let ear = heard.clone();
        std::thread::spawn(move || {
            for mut c in door.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = c.read(&mut buf).unwrap_or(0);
                let t = String::from_utf8_lossy(&buf[..n]).to_string();
                ear.lock().unwrap().push_str(&t);
                let path = t.split(' ').nth(1).unwrap_or("").to_string();
                let (line, head, body) = match path.as_str() {
                    "/www.gst.gov.in/on" => ("302 Found", "location: https://news.gst.gov.in/page\r\nset-cookie: a=b\r\n", String::new()),
                    "/www.gst.gov.in/off" => ("302 Found", "location: https://evil.example/page\r\n", String::new()),
                    "/www.gst.gov.in/round" => ("302 Found", "location: /round\r\n", String::new()),
                    "/www.gst.gov.in/big" => ("200 OK", "content-type: text/html\r\n", "x".repeat(MOST as usize + 9)),
                    "/www.gst.gov.in/file" => ("200 OK", "content-type: application/pdf\r\n", "%PDF".into()),
                    "/www.mca.gov.in/" => ("403 Forbidden", "", String::new()),
                    _ => ("200 OK", "content-type: text/html\r\n", "<p>Read</p>".into()),
                };
                let _ = write!(c, "HTTP/1.1 {line}\r\n{head}content-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            }
        });
        let get = |u: &str| read_by(&agent().build(), u, Some(&base));
        let (text, at) = get("https://www.gst.gov.in/on").unwrap();
        assert_eq!((text.trim(), at.as_str()), ("Read", "https://news.gst.gov.in/page"));
        assert!(!heard.lock().unwrap().to_lowercase().contains("cookie: a"));
        for (page, says) in [("off", "evil.example, which is not read"), ("round", "too often"), ("big", "3 MB"), ("file", "a file, not a page")] {
            assert!(get(&format!("https://www.gst.gov.in/{page}")).unwrap_err().contains(says), "{page}");
        }
        assert!(get("https://www.mca.gov.in/").unwrap_err().contains("paste it here"));
        assert!(!heard.lock().unwrap().contains("evil"));
    }
}
