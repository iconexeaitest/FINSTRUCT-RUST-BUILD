//! Which reports apply to a client and why, and the answers that the figures speak against.
//! A decision with a missing fact stays open and names the fact. It is never taken by default.
use crate::dates::add_months;
use crate::{day_number, wording, Conflict, Facts, Given};
use finstruct_engine::{money::show, Format, Master, Paise, RowKind, Sheet};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Clone, Debug)]
pub struct Decision {
    pub name: &'static str,
    pub title: &'static str,
    /// Open while a fact is missing.
    pub yes: Option<bool>,
    pub result: String,
    pub why: String,
    pub source: String,
    pub missing: Vec<String>,
}

/// A limit in paise, and the law it comes from.
pub(crate) fn limit(group: &str, key: &str) -> Paise {
    wording().limits[group][key].as_i64().expect("REPORTS.json is checked by the tests") * 100
}
fn source(group: &str) -> String {
    wording().limits[group]["source"].as_str().unwrap_or("").into()
}

/// The questions about the client itself, which the decisions rest on.
pub fn profile(entity: &str) -> &'static [&'static str] {
    match entity {
        "COMPANY" | "SECTION8" => &[
            "our_role",
            "is_public",
            "is_listed",
            "is_opc",
            "is_dormant",
            "is_startup",
            "is_bank_or_insurance",
            "special_act",
            "holding_or_subsidiary",
            "holding_or_subsidiary_of_public",
            "paid_up_capital",
            "reserves_surplus",
            "turnover_prev_year",
            "turnover_latest_audited",
            "total_revenue",
            "max_borrowings_bank_fi",
            "max_borrowings_any",
        ],
        "TRUST" | "NPO" => &["our_role"],
        "LLP" => &[
            "our_role",
            "is_listed",
            "is_bank_or_insurance",
            "holding_or_subsidiary_of_larger",
            "turnover_prev_year",
            "max_borrowings_any",
            "partners_contribution",
            "audit_elected",
        ],
        _ => &["our_role", "is_listed", "is_bank_or_insurance", "holding_or_subsidiary_of_larger", "turnover_prev_year", "max_borrowings_any"],
    }
}

pub fn decide(g: &Given) -> Vec<Decision> {
    let yes = |k: &str| match (k, g.entity) {
        ("is_section8", "SECTION8") => Some(true),
        ("is_section8", "COMPANY") => Some(false),
        _ => g.answers.get(k).and_then(Value::as_bool),
    };
    let sum = |k: &str| g.answers.get(k).and_then(Value::as_i64);
    let miss = |keys: &[&str]| -> Vec<String> { keys.iter().filter(|k| !g.answers.contains_key(**k) && yes(k).is_none()).map(|k| k.to_string()).collect() };
    let word = |y: Option<bool>, a: &str, b: &str| y.map_or("Open", |y| if y { a } else { b }).to_string();
    let mut out: Vec<Decision> = Vec::new();
    let mut add = |name, title, yes: Option<bool>, result: String, why: &str, source: String, missing: Vec<String>| {
        let missing = if yes.is_none() { missing } else { vec![] };
        out.push(Decision { name, title, yes, result, why: why.into(), source, missing })
    };
    let any = |keys: &[&str]| keys.iter().any(|k| yes(k) == Some(true));
    let known = |keys: &[&str]| keys.iter().all(|k| yes(k).is_some());

    if !matches!(g.entity, "COMPANY" | "SECTION8") {
        let facts = ["is_listed", "is_bank_or_insurance", "holding_or_subsidiary_of_larger"];
        let all = [&facts[..], &["turnover_prev_year", "max_borrowings_any"]].concat();
        let (t, b) = (sum("turnover_prev_year"), sum("max_borrowings_any"));
        if matches!(g.entity, "TRUST" | "NPO") {
            add(
                "audit",
                "Audit",
                Some(true),
                "By the law it is formed under".into(),
                "The law under which a trust or a society is registered, its deed and the Income-tax Act decide this",
                String::new(),
                vec![],
            );
            return out;
        }
        let llp = g.entity == "LLP";
        let group = if llp { "llp" } else { "nce" };
        let over = |tk: &str, bk: &str| Some(t? > limit(group, tk) || b? > limit(group, bk));
        let first = if llp { over("l1_turnover_over", "l1_borrowings_over") } else { over("turnover_max", "borrowings_max") };
        let large = if any(&facts) {
            Some(true)
        } else if known(&facts) {
            first
        } else {
            None
        };
        let name = match (large, llp) {
            (None, _) => "Open",
            (Some(true), true) => "Level I",
            (Some(true), false) => "Large",
            (Some(false), false) => "Micro, small or medium",
            (Some(false), true) if over("l2_turnover_over", "l2_borrowings_over") == Some(true) => "Level II",
            (Some(false), true) if over("l3_turnover_over", "l3_borrowings_over") == Some(true) => "Level III",
            _ => "Level IV",
        };
        add(
            "large",
            "Size",
            large,
            name.into(),
            "Listing, banking or insurance, holding or subsidiary, last year's turnover and the highest borrowings",
            source(group),
            miss(&all),
        );
        add(
            "cash_flow",
            "Cash flow statement",
            large,
            word(large, "Needed", "May be left out"),
            if llp { "AS 3 applies to a Level I LLP only" } else { "AS 3 applies to a large entity only" },
            source(group),
            miss(&all),
        );
        if llp {
            let need = t.zip(sum("partners_contribution")).map(|(t, c)| t > limit("llp_audit", "turnover_max") && c > limit("llp_audit", "contribution_max"));
            add(
                "audit",
                "Audit",
                need,
                word(need, "Needed", "Not needed, unless the partners choose it"),
                "Audit is needed when both the turnover and the contribution are above the limits",
                source("llp_audit"),
                miss(&["turnover_prev_year", "partners_contribution"]),
            );
        }
        return out;
    }

    // ---- small company, section 2(85)
    let out_of_it = ["is_public", "holding_or_subsidiary", "is_section8", "special_act"];
    let from = wording().limits["small_company"]["from"].as_str().and_then(crate::date).map(day_number).unwrap_or(0);
    let small_facts = [&out_of_it[..], &["paid_up_capital", "turnover_prev_year"]].concat();
    let (small, why) = if any(&out_of_it) {
        (Some(false), "A public company, a holding or subsidiary, a section 8 company and one under a special Act cannot be a small company")
    } else if day_number((g.books.year_end, 3, 31)) < from {
        (None, "This year closed before the present limits came in. The earlier limits are not in this version")
    } else if let (true, Some(c), Some(t)) = (known(&out_of_it), sum("paid_up_capital"), sum("turnover_prev_year")) {
        (
            Some(c <= limit("small_company", "capital") && t <= limit("small_company", "turnover")),
            "Paid-up capital and last year's turnover against the limits of ₹ 10 crore and ₹ 100 crore",
        )
    } else {
        (None, "Paid-up capital, last year's turnover and the kind of company decide this")
    };
    add("small", "Small company", small, word(small, "Yes", "No"), why, source("small_company"), miss(&small_facts));
    let small_open = || if small.is_none() { miss(&small_facts) } else { vec![] };

    // ---- cash flow statement
    let light = ["is_opc", "is_dormant", "is_startup"];
    let (cf, why) = if g.books.format == Format::Div2 {
        (Some(true), "An Ind AS company always presents a cash flow statement")
    } else if any(&light) || small == Some(true) {
        (Some(false), "A one person, small or dormant company and a private start-up may leave it out")
    } else if known(&light) && small.is_some() {
        (Some(true), "No exemption applies")
    } else {
        (None, "A one person, small or dormant company and a private start-up may leave it out")
    };
    add("cash_flow", "Cash flow statement", cf, word(cf, "Needed", "May be left out"), why, "Section 2(40), Companies Act, 2013".into(), [miss(&light), small_open()].concat());

    // ---- CARO 2020
    let hard = ["is_bank_or_insurance", "is_section8", "is_opc"];
    let tests = ["paid_up_capital", "reserves_surplus", "max_borrowings_bank_fi", "total_revenue"];
    let public = ["is_public", "holding_or_subsidiary_of_public"];
    let (caro, why) = if any(&hard) || small == Some(true) {
        (Some(false), "The Order leaves out banking, insurance and section 8 companies, one person companies and small companies")
    } else if !known(&hard) || small.is_none() {
        (None, "The kind of company and the three size tests decide this")
    } else if any(&public) {
        (Some(true), "A public company, or a holding or subsidiary of one, has no exemption")
    } else if let (true, [Some(c), Some(r), Some(b), Some(t)]) = (known(&public), tests.map(sum)) {
        let within = c + r <= limit("caro", "paid_up_plus_reserves_max") && b <= limit("caro", "borrowings_max") && t <= limit("caro", "total_revenue_max");
        (
            Some(!within),
            if within {
                "A private company within all three limits: capital with reserves, borrowings and total revenue"
            } else {
                "A private company above at least one of the three limits: capital with reserves, borrowings or total revenue"
            },
        )
    } else {
        (None, "The kind of company and the three size tests decide this")
    };
    add("caro", "Annexure A, CARO 2020", caro, word(caro, "Applies", "Does not apply"), why, source("caro"), [miss(&hard), miss(&public), miss(&tests), small_open()].concat());

    // ---- internal financial controls
    let (ifc, why) = if yes("is_public") == Some(true) {
        (Some(true), "A public company has no exemption")
    } else if yes("is_opc") == Some(true) || small == Some(true) {
        (Some(false), "A private company that is a one person or a small company is exempt")
    } else if let (true, true, Some(t), Some(b)) = (known(&["is_public", "is_opc"]), small.is_some(), sum("turnover_latest_audited"), sum("max_borrowings_any")) {
        let within = t < limit("ifc", "turnover_max") && b <= limit("ifc", "borrowings_max");
        (Some(!within), "Turnover below ₹ 50 crore and borrowings up to ₹ 25 crore together give a private company the exemption")
    } else {
        (None, "Turnover and the highest borrowings of a private company decide this")
    };
    let need = [miss(&["is_public", "is_opc", "turnover_latest_audited", "max_borrowings_any"]), small_open()].concat();
    add("ifc", "Annexure B, internal financial controls", ifc, word(ifc, "Applies", "Does not apply"), why, source("ifc"), need);

    // ---- the Board's report and the AGM
    let opc = yes("is_opc");
    let full = if opc == Some(true) || small == Some(true) {
        Some(false)
    } else if opc.is_some() && small.is_some() {
        Some(true)
    } else {
        None
    };
    add(
        "board_full",
        "Board's report",
        full,
        word(full, "In full", "In the short form"),
        "A one person company and a small company may use the short form",
        "Section 134(3) and Rule 8A, Companies (Accounts) Rules, 2014".into(),
        [miss(&["is_opc"]), small_open()].concat(),
    );
    let agm = opc.map(|o| !o);
    add(
        "agm",
        "Annual general meeting",
        agm,
        word(agm, "Needed", "Not needed"),
        "Every company other than a one person company holds one",
        "Section 96, Companies Act, 2013".into(),
        miss(&["is_opc"]),
    );
    if g.answers.get("our_role").and_then(Value::as_str) == Some("audit_drafting") {
        add(
            "s144",
            "Drafting by the auditor",
            Some(true),
            "Take care".into(),
            "An auditor may not keep the books of the company it audits. Management remains responsible for the statements, and the Board approves them before the audit report is dated",
            "Section 144, Companies Act, 2013".into(),
            vec![],
        );
    }
    let mut seen = std::collections::HashSet::new();
    for d in &mut out {
        seen.clear();
        d.missing.retain(|k| seen.insert(k.clone()));
    }
    out
}

pub(crate) fn not_needed(f: &Facts, kind: &str) -> Option<String> {
    let result = |n: &str| f.decisions.iter().find(|d| d.name == n).and_then(|d| d.yes);
    match kind {
        "auditor" => {
            if f.need("our_role").is_ok_and(|v| v == "drafting") {
                return Some("The firm only drafts these statements. Another firm audits them and writes this report".into());
            }
            if f.g.entity == "LLP" && f.decided("audit") == Some(false) && f.may("audit_elected") != Some(&Value::Bool(true)) {
                return Some("This LLP is within the limits of Rule 24, so no audit is needed. If the partners chose one, answer that the accounts are audited".into());
            }
            None
        }
        _ if !f.is_company() => Some("Only a company has this report".into()),
        "notice" if result("agm") == Some(false) => Some("A one person company does not hold an annual general meeting".into()),
        _ => None,
    }
}

/// Lines of a statement whose caption has these words, this year and last.
fn sum_of(s: &Sheet, words: &[&str]) -> [Paise; 2] {
    let mut out = [0, 0];
    for l in s.lines.iter().filter(|l| l.kind == RowKind::Line) {
        let label = l.label.to_lowercase();
        if words.iter().any(|w| label.contains(w)) {
            out[0] += l.cy.unwrap_or(0);
            out[1] += l.py.unwrap_or(0);
        }
    }
    out
}

pub(crate) struct Figures {
    pub inventories: Paise,
    pub fixed: Paise,
    pub intangible: Paise,
    pub borrowings: Paise,
    pub loans: Paise,
    pub finance_costs: Paise,
    pub cash_profit: [Paise; 2],
}

pub(crate) fn figures(g: &Given) -> Figures {
    let (bs, pl) = (&g.pack.bs, &g.pack.pl);
    let dep = sum_of(pl, &["depreciation", "amortisation", "impairment"]);
    Figures {
        inventories: sum_of(bs, &["inventor"])[0],
        fixed: sum_of(bs, &["property, plant and equipment"])[0],
        intangible: sum_of(bs, &["intangible assets"])[0],
        borrowings: sum_of(bs, &["borrowings"])[0],
        loans: sum_of(bs, &["loans"])[0],
        finance_costs: sum_of(pl, &["finance cost"])[0],
        cash_profit: [g.pack.cy("pl.pat") + dep[0], g.pack.py("pl.pat").unwrap_or(0) + dep[1]],
    }
}

#[derive(Serialize)]
pub struct Suggestion {
    pub key: &'static str,
    pub value: Paise,
    pub why: &'static str,
}

/// Figures of the statements that may answer a question. A person still has to take them.
pub fn suggestions(g: &Given) -> Vec<Suggestion> {
    let (bs, pl) = (&g.pack.bs, &g.pack.pl);
    let sales = sum_of(pl, &["revenue from operations"]);
    let mut out = vec![Suggestion { key: "turnover_prev_year", value: sales[1], why: "Revenue from operations of last year in these statements" }];
    if matches!(g.entity, "COMPANY" | "SECTION8") {
        out.extend([
            Suggestion { key: "paid_up_capital", value: sum_of(bs, &["share capital"])[0], why: "Share capital in the balance sheet" },
            Suggestion { key: "reserves_surplus", value: sum_of(bs, &["other equity", "reserves and surplus"])[0], why: "Reserves in the balance sheet, with this year's result" },
            Suggestion { key: "total_revenue", value: g.pack.cy("pl.income"), why: "Total income in the statement of profit and loss" },
            Suggestion { key: "turnover_latest_audited", value: sales[1], why: "Revenue of last year, if those are the latest audited statements" },
        ]);
    }
    if g.entity == "LLP" {
        out.push(Suggestion {
            key: "partners_contribution",
            value: sum_of(bs, &["partners' capital", "partners' contribution"])[0],
            why: "Partners' capital in the balance sheet",
        });
    }
    out.retain(|s| s.value != 0);
    out
}

/// The balance of the heads whose caption has these words, this year and last, debit positive.
fn heads(g: &Given, words: &[&str]) -> [Paise; 2] {
    let by = g.books.by_code();
    let mut out = [0, 0];
    for m in Master::of(g.books.format).lines.iter().filter(|m| m.mappable()) {
        let label = m.sub_heading.to_lowercase();
        if let Some(v) = by.get(m.code.as_str()).filter(|_| words.iter().any(|w| label.contains(w))) {
            out[0] += v[0];
            out[1] += v[1];
        }
    }
    out
}

/// Why section 135 seems to apply: a limit that the figures of last year reach.
fn csr_reached(g: &Given) -> Option<String> {
    let bs = |names: &[&str]| sum_of(&g.pack.bs, names)[1];
    let sales = sum_of(&g.pack.pl, &["revenue from operations"])[1].max(g.answers.get("turnover_prev_year").and_then(Value::as_i64).unwrap_or(0));
    [
        ("Net profit before tax", g.pack.py("pl.pbt").unwrap_or(0), "profit_min"),
        ("Turnover", sales, "turnover_min"),
        ("Net worth", bs(&["share capital", "other equity", "reserves and surplus"]), "net_worth_min"),
    ]
    .into_iter()
    .find(|(_, v, k)| *v >= limit("csr", k))
    .map(|(name, v, k)| format!("{name} of last year was ₹ {}, and section 135 starts at ₹ {}", show(v), show(limit("csr", k))))
}

/// Whether this year's or last year's figures reach the limits of a rule for public and private companies.
fn reaches(f: &Facts, rule: &str) -> bool {
    let any = |names: &[&str], s: &Sheet| sum_of(s, names).into_iter().max().unwrap_or(0);
    let has = |key: &str, v: Paise| v >= limit(rule, key);
    let sales = any(&["revenue from operations"], &f.g.pack.pl);
    has("loans_min", f.sum("max_borrowings_bank_fi").unwrap_or(0))
        || (if f.public() { has("capital_min", any(&["share capital"], &f.g.pack.bs)) || has("turnover_min", sales) } else { has("private_turnover_min", sales) })
}
pub(crate) fn secretarial_audit(f: &Facts) -> bool {
    f.listed() || reaches(f, "secretarial_audit")
}
pub(crate) fn internal_audit(f: &Facts) -> bool {
    f.listed() || reaches(f, "internal_audit")
}
pub(crate) fn vigil_mechanism(f: &Facts) -> bool {
    f.listed() || f.sum("max_borrowings_bank_fi").unwrap_or(0) > limit("vigil_mechanism", "loans_over")
}

/// What was due and what was spent on CSR: the answers, or else the note to the accounts.
fn csr_figures(g: &Given) -> Option<(Paise, Paise)> {
    let of = |answer: &str, row: &str| g.answers.get(answer).and_then(Value::as_i64).or(g.books.amount_fact(row));
    Some((of("csr_obligation", "t.csr.required.0")?, of("csr_spent", "t.csr.spent.0")?))
}

/// The highest pay of one key person in the related party note, with the name.
fn highest_pay(g: &Given) -> Option<(String, Paise)> {
    let rows = |k: &str| g.books.facts.get(k).map(|t| t.lines().map(|l| l.split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>()).collect::<Vec<_>>()).unwrap_or_default();
    let managers: Vec<String> =
        rows("list.parties").into_iter().filter(|r| r.get(1).is_some_and(|k| k.to_lowercase().contains("key"))).filter_map(|r| r.into_iter().next()).collect();
    rows("list.dealings")
        .into_iter()
        .filter(|r| r.len() > 2 && managers.contains(&r[0]) && r[1].to_lowercase().contains("remuneration"))
        .filter_map(|r| Some((r[0].clone(), r[2].parse().ok()?)))
        .max_by_key(|r| r.1)
}

/// Answers that the figures, or another answer, speak against. The person corrects one of them or says why both stand.
pub(crate) fn conflicts(f: &Facts, kind: &str) -> Vec<Conflict> {
    let g = f.g;
    let mut out: Vec<Conflict> = Vec::new();
    let mut add = |id: &str, bad: bool, text: String| {
        if bad {
            out.push(Conflict { id: id.into(), text, why: g.answers.get(&format!("why.{id}")).and_then(Value::as_str).map(Into::into) });
        }
    };
    let said = |k: &str, s: &str| g.answers.get(k).is_some_and(|v| v["status"] == s);
    let is = |k: &str, s: &str| g.answers.get(k).is_some_and(|v| v == s);
    let fig = figures(g);
    let rs = |v: Paise| format!("₹ {}", show(v));
    let day = |k: &str| f.day(k).map(day_number);
    let close = day_number((g.books.year_end, 3, 31));
    match kind {
        "auditor" => {
            let caro = f.decisions.iter().any(|d| d.name == "caro" && d.yes == Some(true));
            for (key, none, name, value) in [
                ("caro_ii_a", "negative", "inventory", fig.inventories),
                ("caro_i_a_ppe", "negative", "property, plant and equipment", fig.fixed),
                ("caro_i_a_intangibles", "negative", "intangible assets", fig.intangible),
                ("caro_ix_a", "negative", "borrowings", fig.borrowings),
            ] {
                let clause = wording().caro.iter().find(|c| c.key == key).map(|c| c.cited()).unwrap_or_default();
                add(key, caro && said(key, none) && value != 0, format!("Clause {clause} says there is no {name}. The balance sheet has {}", rs(value)));
                add(key, caro && said(key, "affirmative") && value == 0, format!("Clause {clause} reports on {name}. The balance sheet has none"));
            }
            add(
                "caro_iii_c",
                caro && said("caro_iii_c", "negative") && fig.loans != 0,
                format!("Clause 3(iii)(c) says that no loans were given. The balance sheet has loans of {}", rs(fig.loans)),
            );
            let [now, last] = sum_of(&g.pack.bs, &["loans"]);
            add(
                "caro_iii_a",
                caro && said("caro_iii_a", "negative") && now > last,
                format!("Clause 3(iii)(a) says that no loan was given in the year. Loans in the balance sheet rose from {} to {}", rs(last), rs(now)),
            );
            add(
                "caro_iii_a",
                caro && said("caro_iii_a", "affirmative") && now == 0 && last == 0,
                "Clause 3(iii)(a) reports on loans given. The balance sheet has no loans in either year".into(),
            );
            let [capital, before] = sum_of(&g.pack.bs, &["share capital"]);
            let raised = heads(g, &["securities premium", "debentures and bonds", "bonds and debentures"]);
            let none_raised = capital <= before && -raised[0] <= -raised[1];
            for (key, what) in [("caro_x_a", "a public offer"), ("caro_x_b", "a preferential allotment or private placement")] {
                let clause = if key == "caro_x_a" { "3(x)(a)" } else { "3(x)(b)" };
                add(
                    key,
                    caro && said(key, "affirmative") && none_raised,
                    format!("Clause {clause} reports on money raised by {what}. Share capital, premium and debentures did not rise in the year"),
                );
            }
            add(
                "caro_xvi_a",
                caro && said("caro_xvi_a", "affirmative") && said("caro_xvi_b", "affirmative"),
                "Clause 3(xvi)(a) says the Company is registered with the Reserve Bank as a finance company. Clause 3(xvi)(b) says it did no such business".into(),
            );
            let out_of = said("caro_xx_a", "not_applicable") || said("caro_xx_b", "not_applicable");
            if let Some(why) = csr_reached(g).filter(|_| caro && out_of) {
                add("caro_xx_applies", true, format!("Clause 3(xx) says that section 135 does not apply. {why}"));
            }
            if let Some((due, spent)) = csr_figures(g) {
                for (key, clause) in [("caro_xx_a", "3(xx)(a)"), ("caro_xx_b", "3(xx)(b)")] {
                    add(
                        key,
                        caro && said(key, "affirmative") && spent >= due,
                        format!("Clause {clause} says that unspent CSR money was transferred. {} was due and {} was spent, so nothing was unspent", rs(due), rs(spent)),
                    );
                }
                add(
                    "caro_xx",
                    caro && said("caro_xx_a", "negative") && said("caro_xx_b", "negative") && spent < due,
                    format!("Clause 3(xx) says that no CSR money was unspent. {} was due and {} was spent", rs(due), rs(spent)),
                );
            }
            add(
                "other_information",
                said("other_information", "nothing_to_report") && day("board_report_date").zip(day("report_date")).is_some_and(|(b, r)| b > r),
                "The auditor has nothing to report on the Board's report, which is dated later than the auditor's report. Choose Not yet received".into(),
            );
            let profit = g.pack.cy("pl.pbt");
            if let Some((who, pay)) = highest_pay(g).filter(|_| said("managerial_remuneration", "compliant")) {
                add(
                    "managerial_remuneration",
                    pay > (profit + pay).max(0) / 20,
                    format!("The remuneration of {who} is {}. That is more than about 5 per cent of the profit, which needs a special resolution (section 197)", rs(pay)),
                );
            }
            let loss = fig.cash_profit.iter().any(|p| *p < 0);
            add(
                "caro_xvii",
                caro && said("caro_xvii", "affirmative") && loss,
                format!(
                    "Clause 3(xvii) says there was no cash loss. The result before depreciation is {} this year and {} last year",
                    rs(fig.cash_profit[0]),
                    rs(fig.cash_profit[1])
                ),
            );
            let paid = g.pack.cfs.lines.iter().any(|l| l.label.to_lowercase().starts_with("dividend") && l.label.to_lowercase().contains("paid") && l.cy.unwrap_or(0) != 0);
            add("dividend", is("dividend", "none") && paid, "The report says that no dividend was paid. The cash flow statement shows one".into());
            add("report_date", day("report_date").is_some_and(|d| d <= close), "The auditor's report is dated on or before the year end".into());
            add(
                "approval",
                day("report_date").zip(day("board_approval_date")).is_some_and(|(r, a)| r < a),
                "The auditor's report is dated before the Board approved the statements".into(),
            );
            if let Some(o) = g.opinion {
                add(
                    "going_concern",
                    caro && !o.going_concern.is_empty() && said("caro_xix", "affirmative"),
                    "The report has a paragraph on going concern, and clause 3(xix) says that there is no uncertainty".into(),
                );
            }
        }
        "board" => {
            let charged = heads(g, &["corporate social responsibility"])[0];
            let amount = |k: &str| g.answers.get(k).and_then(Value::as_i64);
            let applies = f.yes("csr_applicable") == Some(true);
            if let Some(why) = csr_reached(g).filter(|_| f.yes("csr_applicable") == Some(false)) {
                add("csr_applicable", true, format!("The report says that section 135 does not apply. {why}"));
            }
            if let Some(spent) = amount("csr_spent").filter(|_| applies) {
                add("csr_spent", charged != 0 && spent != charged, format!("The report says {} was spent on CSR. The books show {}", rs(spent), rs(charged)));
            }
            if let (true, Some(said), Some(note)) = (applies, amount("csr_obligation"), g.books.amount_fact("t.csr.required.0")) {
                add("csr_obligation", said != note, format!("The report says {} was to be spent on CSR. The note to the accounts says {}", rs(said), rs(note)));
            }
            let full = f.decided("board_full") != Some(false);
            let none = amount("forex_earnings") == Some(0) && amount("forex_outgo") == Some(0);
            let traded = heads(g, &["foreign currency transactions", "foreign exchange", "exchange differences regarded"]).iter().any(|v| *v != 0)
                || g.books.facts.get("list.currency").is_some_and(|t| !t.trim().is_empty());
            add(
                "forex",
                full && none && traded,
                "The report shows no foreign exchange earned or spent. The books have exchange differences or balances in foreign currency".into(),
            );
            // Goods or services sold abroad earn foreign exchange, unless they are paid for in rupees.
            let sold: Paise = g
                .books
                .ledgers
                .iter()
                .filter(|l| l.cy < 0 && l.code.contains("_PL"))
                .filter(|l| {
                    let n = l.name.to_lowercase();
                    n.contains("export") && !["incentive", "benefit", "drawback", "duty", "scheme", "freight", "gain", "loss", "exchange"].iter().any(|w| n.contains(w))
                })
                .map(|l| -l.cy)
                .sum();
            add(
                "forex_earnings",
                full && amount("forex_earnings") == Some(0) && sold != 0,
                format!("The report shows no foreign exchange earned. The books have export income of {}", rs(sold)),
            );
            let words = |k: &str| g.answers.get(k).and_then(Value::as_str).map(str::to_lowercase).unwrap_or_default();
            let printed =
                ["csr_details", "related_party_aoc2", "managerial_remuneration_ratio", "secretarial_auditor", "subsidiaries_jv", "energy_conservation", "technology_absorption"];
            add(
                "annexed",
                printed.iter().any(|k| words(k).contains("annex")) && words("board_annexures").is_empty(),
                "The report says that something is annexed, and no annexure is entered".into(),
            );
            let address = |t: &str| t.contains("www.") || t.contains("http") || t.contains(".com") || t.contains(".in/");
            add(
                "web_address",
                ["csr_details", "remuneration_policy", "vigil_mechanism"].iter().map(|k| words(k)).any(|t| t.contains("website") && !address(&t)),
                "The report says that a policy is on the website, without its web address".into(),
            );
            add("board_date", day("board_report_date").is_some_and(|d| d <= close), "The Board's report is dated on or before the year end".into());
            add(
                "board_before_audit",
                day("board_report_date").zip(day("report_date")).is_some_and(|(b, r)| b < r),
                "The Board's report is dated before the auditor's report, which it has to deal with".into(),
            );
        }
        _ => {
            let special = g.answers.get("special_business").and_then(Value::as_str).unwrap_or("").to_lowercase();
            let turnover = g.answers.get("turnover_prev_year").and_then(Value::as_i64);
            let ordinary = g.answers.get("ordinary_business_extra").and_then(Value::as_str).unwrap_or("").to_lowercase();
            add(
                "rotation",
                f.yes("is_public") == Some(true) && ![&ordinary, &special].iter().any(|t| t.contains("rotation") || t.contains("retir")),
                "The notice has no item on a director who retires by rotation. In a public company one third of those liable retire at each annual general meeting (section 152(6))".into(),
            );
            add(
                "cost_audit",
                special.contains("cost auditor") && turnover.is_some_and(|t| t < limit("cost_audit", "turnover_min")),
                "The notice has an item on the cost auditor. A cost audit starts at a turnover of ₹ 100 crore, or ₹ 50 crore in the regulated sectors (Rule 4)".into(),
            );
            let costs = g.answers.get("cost_records").and_then(Value::as_str).unwrap_or("").to_lowercase();
            let keeps = !costs.is_empty() && !["not ", "no cost", "nil", "does not"].iter().any(|w| costs.contains(w));
            add(
                "cost_auditor_pay",
                keeps && !special.contains("cost auditor") && turnover.is_some_and(|t| t >= limit("cost_audit", "turnover_min")),
                "The Company keeps cost records and its turnover was ₹ 100 crore or more. A cost audit may apply, and the members then ratify the remuneration of the cost auditor (section 148(3), Rule 14)".into(),
            );
            add(
                "pay_unnamed",
                crate::blocks(&special).iter().any(|b| {
                    b.contains("remuneration") && !["₹", "rs.", "rs ", "lakh", "crore", "rupees", "per cent", "%"].iter().any(|w| b.replace("directors ", "").contains(w))
                }),
                "An item of special business is about remuneration and gives no amount. Members cannot approve what they are not told (section 102)".into(),
            );
            let (agm, notice) = (day("agm_date"), day("notice_date"));
            let consent = f.yes("short_notice_consent") == Some(true);
            // G.S.R. 466(E) of 5 June 2015 puts 14 days in place of 21 for a section 8 company.
            let least = if g.entity == "SECTION8" { 14 } else { 21 };
            add(
                "notice_days",
                agm.zip(notice).is_some_and(|(a, n)| a - n - 1 < least) && !consent,
                format!("There are fewer than {least} clear days between the notice and the meeting (section 101)"),
            );
            let last = day_number((g.books.year_end, 9, 30));
            add("agm_late", agm.is_some_and(|a| a > last) && !g.books.no_last_year(), "The meeting is more than six months after the year end (section 96)".into());
            add("agm_early", agm.is_some_and(|a| a <= close), "The meeting is on or before the year end".into());
            let gap = f.day("previous_agm_date").map(|d| day_number(add_months(d, 15)));
            add("agm_gap", agm.zip(gap).is_some_and(|(a, g)| a > g), "More than 15 months have passed since the last meeting (section 96)".into());
            let (from, to) = (day("evoting_from"), day("evoting_to"));
            add("evoting_end", agm.zip(to).is_some_and(|(a, t)| t != a - 1), "Remote e-voting must close on the day before the meeting (Rule 20)".into());
            add("evoting_days", from.zip(to).is_some_and(|(a, b)| b - a + 1 < 3), "Remote e-voting must stay open for at least three days (Rule 20)".into());
            add(
                "cutoff",
                agm.zip(day("cutoff_date")).is_some_and(|(a, c)| c < a - 7 || c >= a),
                "The cut-off date must fall within the seven days before the meeting (Rule 20)".into(),
            );
            let shut = day("book_closure_from").zip(day("book_closure_to"));
            add("closure", shut.is_some_and(|(a, b)| b < a || b - a + 1 > 30), "The register may be closed for at most 30 days at a time (section 91)".into());
        }
    }
    out
}
