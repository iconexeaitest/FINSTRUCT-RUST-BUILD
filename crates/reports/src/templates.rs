//! The template agent: which kind of report format suits a client. It reads the decisions the program takes from the
//! figures and the answers, and compares the office's own reference files with them. It proposes and never chooses.
//! The files stay in the office's data. The program itself holds only descriptions in its own words, with a link.
use crate::read_docx::Piece;
use crate::{decide, format, Given};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::OnceLock;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Template {
    pub id: String,
    kind: String,
    when: Vec<String>,
    pub title: String,
    pub text: String,
    pub source: String,
    pub url: String,
}

fn all() -> &'static [Template] {
    static T: OnceLock<Vec<Template>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../../../data/masters/TEMPLATES.json")).expect("TEMPLATES.json is checked by the tests"))
}

/// The official page behind an entry of the list.
pub fn link(id: &str) -> Option<&'static str> {
    all().iter().find(|t| t.id == id).map(|t| t.url.as_str())
}

#[derive(Serialize, Debug)]
pub struct Reason {
    pub title: &'static str,
    pub result: String,
    pub why: String,
    pub source: String,
}

#[derive(Serialize, Debug)]
pub struct Suggested {
    #[serde(skip)]
    pub wants: BTreeSet<String>,
    pub template: Option<Template>,
    pub reasons: Vec<Reason>,
    /// Questions about the client that are still open. The suggestion may change with them.
    pub missing: Vec<String>,
}

pub fn suggest(g: &Given, kind: &str) -> Suggested {
    let mut wants: BTreeSet<String> = BTreeSet::new();
    let company = matches!(g.entity, "COMPANY" | "SECTION8");
    wants.insert(
        if company {
            "company"
        } else if g.entity == "LLP" {
            "llp"
        } else {
            "other"
        }
        .into(),
    );
    if g.entity == "SECTION8" {
        wants.insert("section8".into());
    }
    let (mut reasons, mut missing) = (Vec::new(), Vec::new());
    let read: &[&str] = match kind {
        "auditor" if company => &["small", "caro", "ifc"],
        "auditor" => &["large", "audit"],
        "board" => &["small", "board_full"],
        _ => &["agm"],
    };
    for d in decide::decide(g).into_iter().filter(|d| read.contains(&d.name)) {
        match (d.name, d.yes) {
            ("caro", Some(y)) => _ = wants.insert(if y { "caro" } else { "no caro" }.into()),
            ("ifc", Some(y)) => _ = wants.insert(if y { "controls" } else { "no controls" }.into()),
            ("board_full", Some(y)) => _ = wants.insert(if y { "full" } else { "short" }.into()),
            _ => {}
        }
        for m in d.missing {
            if !missing.contains(&m) {
                missing.push(m);
            }
        }
        reasons.push(Reason { title: d.title, result: d.result, why: d.why, source: d.source });
    }
    if kind == "auditor" {
        let o = g.opinion.map_or("", |o| o.opinion.as_str());
        wants.insert(if o.is_empty() { "unmodified" } else { o }.into());
        reasons.push(Reason {
            title: "Opinion",
            result: match o {
                "" => "Not confirmed",
                "qualified" => "Qualified",
                "adverse" => "Adverse",
                "disclaimer" => "Disclaimer of opinion",
                _ => "Unmodified",
            }
            .into(),
            why: if o.is_empty() { "Taken as unmodified until the reviewer confirms the opinion" } else { "As the reviewer confirmed it" }.into(),
            source: "SA 700 (Revised) and SA 705 (Revised)".into(),
        });
    }
    // The entry whose every condition holds, the one with the most conditions first.
    let template = all().iter().filter(|t| t.kind == kind && t.when.iter().all(|w| wants.contains(w))).max_by_key(|t| t.when.len()).cloned();
    Suggested { wants, template, reasons, missing }
}

/// What a file is, told from words that such a report always has.
pub fn traits(pieces: &[Piece]) -> BTreeSet<String> {
    let lines: Vec<String> = pieces.iter().map(|p| p.text.to_lowercase().replace(['’', '‘'], "'")).collect();
    let text = lines.join("\n");
    let has = |w: &str| text.contains(w);
    let mut out = BTreeSet::new();
    let mut add = |yes: bool, t: &str| {
        if yes {
            out.insert(t.to_string());
        }
    };
    add(has("companies act"), "company");
    add(has("limited liability partnership"), "llp");
    let caro = has("undisputed") && has("statutory dues");
    let controls = has("audit of internal financial controls over");
    // The report on controls speaks of its audit in the same words, but only the main report says what the statements comprise.
    let main = has("compris") && (has("we have audited") || has("we were engaged to audit"));
    add(caro, "caro");
    add(controls, "controls");
    add(main, "main");
    let opinion = if has("disclaimer of opinion") && (has("basis for disclaimer") || has("we do not express an opinion on the")) && !has("basis for qualified") {
        "disclaimer"
    } else if has("basis for adverse") {
        "adverse"
    } else if has("basis for qualified") {
        "qualified"
    } else {
        "unmodified"
    };
    add(main, opinion);
    add(has("board's report") || has("directors' report") || has("directors have pleasure"), "board");
    add(has("rule 8a"), "short");
    add(has("notice is hereby given") || has("annual general meeting") && has("ordinary business"), "notice");
    let first = |f: &dyn Fn(&str) -> bool| lines.iter().position(|l| l.len() < 90 && f(l));
    let (duty, view) =
        (first(&|l| l.contains("responsib")), first(&|l| matches!(l.trim_matches([':', ' ', '.']), "opinion" | "qualified opinion" | "adverse opinion" | "disclaimer of opinion")));
    add(main && matches!((duty, view), (Some(d), Some(v)) if d < v), "old order");
    add(format::rules().superseded.iter().any(|s| s.phrases.iter().any(|p| has(p))), "old law");
    out
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Fit {
    /// Higher is closer. Nothing below zero is offered for use.
    pub score: i32,
    pub fits: Vec<String>,
    pub against: Vec<String>,
}

pub fn fit(wants: &BTreeSet<String>, kind: &str, has: &BTreeSet<String>) -> Fit {
    let (w, h) = (|t: &str| wants.contains(t), |t: &str| has.contains(t));
    let mut f = Fit { score: 0, fits: vec![], against: vec![] };
    let mut say = |yes: bool, score: i32, text: &str| {
        f.score += score;
        if yes { &mut f.fits } else { &mut f.against }.push(text.into());
    };
    match kind {
        "auditor" if h("main") => {
            say(true, 10, "The main report");
            if !w("company") && h("company") {
                say(false, -20, "It is worded for a company");
            } else if w("company") && h("llp") && !h("company") {
                say(false, -20, "It is worded for an LLP");
            }
            for (o, name) in
                [("unmodified", "an unmodified opinion"), ("qualified", "a qualified opinion"), ("adverse", "an adverse opinion"), ("disclaimer", "a disclaimer of opinion")]
            {
                if h(o) {
                    say(w(o), if w(o) { 5 } else { -5 }, &format!("Written for {name}"));
                }
            }
        }
        "auditor" => {}
        "board" if h("board") => {
            say(true, 10, "A Board's report");
            if w("short") || w("full") {
                say(h("short") == w("short"), if h("short") == w("short") { 3 } else { -3 }, if h("short") { "In the short form of Rule 8A" } else { "In full, under Rule 8" });
            }
        }
        "notice" if h("notice") => say(true, 10, "A notice of an annual general meeting"),
        _ => {}
    }
    if kind == "auditor" {
        for (part, name) in [("caro", "Annexure A, on the Order of 2020"), ("controls", "Annexure B, on internal financial controls")] {
            if h(part) {
                let not = w(&format!("no {part}")) || !w("company");
                say(
                    !not,
                    if w(part) {
                        3
                    } else if not {
                        -3
                    } else {
                        0
                    },
                    &if not { format!("It has {name}, which this client does not need") } else { format!("It has {name}") },
                );
            } else if h("main") && w(part) {
                say(false, 0, &format!("It has no {name}, which this client needs"));
            }
        }
    }
    // An annexure stays in the list while the questions that decide on it are open.
    if f.score == 0 && f.fits.is_empty() {
        f.against.push("It does not read like this report".into());
        f.score = -1;
    }
    if h("old order") {
        f.against.push("Older layout: the opinion stands last. The program keeps the order of SA 700 (Revised)".into());
        f.score -= 2;
    }
    if h("old law") {
        f.against.push("It names a rule or an Order that was replaced. Such paragraphs are held for you".into());
        f.score -= 1;
    }
    f
}

/// The files to read together for one format: the closest main report, then a file for each annexure it lacks.
pub fn set(wants: &BTreeSet<String>, kind: &str, files: &[(i64, &BTreeSet<String>)]) -> Vec<i64> {
    let best = |of: &dyn Fn(&BTreeSet<String>) -> bool| {
        files.iter().filter(|f| of(f.1)).map(|f| (fit(wants, kind, f.1).score, *f)).filter(|x| x.0 > 0).max_by_key(|x| (x.0, -x.1 .0)).map(|x| x.1)
    };
    let Some(main) = best(&|f| kind != "auditor" || f.contains("main")) else { return vec![] };
    let mut out = vec![main.0];
    for part in ["caro", "controls"] {
        if kind == "auditor" && wants.contains(part) && !main.1.contains(part) {
            out.extend(best(&|f| !f.contains("main") && f.contains(part)).map(|f| f.0).filter(|id| !out.contains(id)));
        }
    }
    out
}
