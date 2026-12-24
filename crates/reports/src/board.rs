//! The Board's report under section 134 of the Companies Act, 2013 and Rule 8 of the Companies (Accounts) Rules, 2014.
//! A one person company and a small company get the short form of Rule 8A.
use crate::decide::limit;
use crate::doc::{Block, Doc, Style};
use crate::{blocks, lines, ordinal, wording, Facts, GAP};
use finstruct_engine::{Paise, RowKind};
use serde_json::Value;

const WORDS: [&str; 13] = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

struct Sections<'a> {
    doc: &'a mut Doc,
    no: u32,
}

impl Sections<'_> {
    fn head(&mut self, title: &str) {
        self.no += 1;
        self.doc.heading(format!("{}. {title}", self.no));
    }
    fn put(&mut self, title: &str, text: impl AsRef<str>) {
        self.head(title);
        self.doc.words(text.as_ref(), 0);
    }
}

pub(crate) fn write(f: &Facts, doc: &mut Doc) {
    let full = f.decided("board_full") != Some(false);
    let close = f.year_end();
    let (fy, before) = (f.fy(0), f.fy(1));
    let first = f.first_year();
    let u = f.g.books.unit.label();
    doc.title("Board's Report");
    doc.blocks.push(Block::Contents);
    doc.para("Dear Members,");
    let annual = match f.need("agm_number") {
        Ok(v) => format!("{} Annual Report", ordinal(v.as_u64().unwrap_or(0))),
        Err(gap) => format!("Annual Report {gap}"),
    };
    doc.para(format!("Your Directors have pleasure in presenting the {annual} of the Company together with the audited financial statements for the financial year ended {close} and the Auditors' Report on them. This report is made under section 134 of the Companies Act, 2013 (\"the Act\")."));
    let mut s = Sections { doc, no: 0 };

    s.head("Financial summary and highlights");
    if first {
        s.doc.para(f.first_year_words());
    }
    s.doc.para(format!("The Company's financial performance for the year ended {close} is summarised below:"));
    highlights(f, s.doc, &fy, &before, first);
    s.doc.styled(format!("({u}, from the audited financial statements)"), Style::Italic);
    if let Some(t) = f.may_text("highlights_note") {
        s.doc.para(t);
    }
    s.put("State of the Company's affairs", f.text("state_of_affairs"));
    s.put("Change in the nature of business", f.none_or("change_in_nature", "There has been no change in the nature of business of the Company during the year."));
    if full {
        s.put("Dividend", f.text("dividend_recommended"));
        s.put("Transfer to reserves", f.text("transfer_to_reserves"));
        s.put("Employee stock options and sweat equity", f.none_or("esop", "The Company has not issued any shares under an employee stock option scheme, sweat equity shares or shares with differential voting rights during the year, and has no employee stock option scheme."));
        s.head("Share capital");
        if let Some([Some(now), last]) = share_capital(f) {
            let last = last.filter(|_| !first).map(|l| format!(" ({} as at 31 March {})", f.money(l), f.g.books.year_end - 1)).unwrap_or_default();
            s.doc.para(format!("The paid-up share capital of the Company as at {close} was {}{last}.", f.money(now)));
        }
        s.doc.words(&f.text("share_capital_note"), 0);
    }
    s.put("Material changes and commitments affecting the financial position", f.text("material_changes"));
    if full {
        s.put("Deposits", f.none_or("deposits_board", "The Company has not accepted any deposits within the meaning of Chapter V of the Act read with the Companies (Acceptance of Deposits) Rules, 2014 during the year, and no deposits were outstanding at the beginning or the end of the year."));
        s.put("Particulars of loans, guarantees and investments under section 186", f.text("loans_guarantees_186"));
    }
    s.put("Contracts and arrangements with related parties", f.text("related_party_aoc2"));
    if full {
        s.put("Subsidiaries, joint ventures and associate companies", f.text("subsidiaries_jv"));
        energy_and_exchange(f, &mut s, &fy, &before, first);
        s.put("Risk management", f.text("risk_management"));
        csr(f, &mut s, &fy);
    }
    s.head("Directors and key managerial personnel");
    s.doc.words(&f.text("director_changes"), 0);
    if full {
        s.doc.words(&f.text("kmp_details"), 0);
    }
    let met = match f.need("board_meetings") {
        Ok(v) => {
            let n = v.as_u64().unwrap_or(0);
            let words = WORDS.get(n as usize).map(|w| format!("{w} ({n})")).unwrap_or(n.to_string());
            format!(
                "During the year, {words} {} of the Board of Directors {} held, on {}.",
                if n == 1 { "meeting" } else { "meetings" },
                if n == 1 { "was" } else { "were" },
                f.phrase("board_meeting_dates")
            )
        }
        Err(gap) => gap,
    };
    s.put("Meetings of the Board", met);
    if full && f.public() {
        let listed = if f.listed() { " and Regulation 16(1)(b) of the SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015" } else { "" };
        let said = match f.need("independent_directors_declaration") {
            Ok(Value::Bool(true)) => format!("All the independent directors have given declarations under section 149(7) of the Act that they meet the criteria of independence laid down in section 149(6) of the Act{listed}. In the opinion of the Board, the independent directors possess the requisite integrity, expertise and experience."),
            Ok(_) => f.gap("Declarations of independence were not received from every independent director: change the answer once they are"),
            Err(gap) => gap,
        };
        s.put("Declaration by independent directors", said);
        // Asked from every listed company, and from a public one with the capital of Rule 8(4).
        let large = |k: &str, group: &str, key: &str| f.sum(k).is_some_and(|v| v >= limit(group, key));
        if let Some(t) = if f.listed() || large("paid_up_capital", "evaluation", "capital_min") { Some(f.text("board_evaluation")) } else { f.may_text("board_evaluation") } {
            s.put("Annual evaluation of the Board, its committees and directors", t);
        }
        let committees = large("paid_up_capital", "committees", "capital_min")
            || large("turnover_latest_audited", "committees", "turnover_min")
            || f.sum("max_borrowings_any").is_some_and(|v| v > limit("committees", "borrowings_over"));
        if let Some(t) = if f.listed() || committees { Some(f.text("remuneration_policy")) } else { f.may_text("remuneration_policy") } {
            s.put("Nomination and remuneration policy", t);
        }
    }
    if full && f.listed() {
        s.put("Particulars of remuneration of directors and employees", f.text("managerial_remuneration_ratio"));
    }
    directors_say(f, &mut s, &close);
    if full {
        s.put("Internal financial controls", f.text("ifc_board_statement"));
        if let Some(t) = if f.listed() || f.public() { Some(f.text("audit_committee")) } else { f.may_text("audit_committee") } {
            s.put("Audit committee", t);
        }
    }
    s.head("Auditors and auditors' reports");
    s.doc.sub("Statutory auditors");
    s.doc.words(&f.text("statutory_auditor_appointment"), 0);
    remarks(f, s.doc);
    if full {
        for (title, key, always) in [
            ("Secretarial auditors", "secretarial_auditor", crate::decide::secretarial_audit(f)),
            ("Internal auditors", "internal_auditor", crate::decide::internal_audit(f)),
            ("Cost records and cost audit", "cost_records", true),
        ] {
            if let Some(t) = if always { Some(f.text(key)) } else { f.may_text(key) } {
                s.doc.sub(title);
                s.doc.words(&t, 0);
            }
        }
    }
    s.put("Reporting of frauds by auditors", f.text("frauds_reported"));
    s.put("Significant and material orders passed by regulators, courts or tribunals", f.text("significant_orders"));
    if full {
        if let Some(t) = if crate::decide::vigil_mechanism(f) { Some(f.text("vigil_mechanism")) } else { f.may_text("vigil_mechanism") } {
            s.put("Vigil mechanism", t);
        }
        if f.listed() {
            s.put("Prevention of insider trading", f.text("insider_trading_code"));
        }
        s.put("Prevention of sexual harassment at the workplace", f.none_or("posh", "The Company has complied with the provisions relating to the constitution of the Internal Complaints Committee under the Sexual Harassment of Women at Workplace (Prevention, Prohibition and Redressal) Act, 2013. Complaints received during the year: Nil. Complaints disposed of during the year: Nil. Complaints pending for more than ninety days: Nil."));
        let said = match f.need("maternity_benefit") {
            Ok(Value::Bool(true)) => "The Company has complied with the provisions of the Maternity Benefit Act, 1961.".to_string(),
            Ok(_) => f.gap("The Company has not complied with the Maternity Benefit Act: change the answer, or word this paragraph yourself"),
            Err(gap) => gap,
        };
        s.put("Compliance with the Maternity Benefit Act, 1961", said);
    }
    s.put(
        "Annual return",
        format!(
            "Pursuant to sections 92(3) and 134(3)(a) of the Act, the annual return of the Company for the financial year {fy} is available on the Company's website at {}.",
            f.phrase("annual_return_url")
        ),
    );
    if full {
        if f.may("secretarial_standards") == Some(&Value::Bool(true)) {
            s.put("Compliance with secretarial standards", "The Company has complied with the applicable Secretarial Standards on Meetings of the Board of Directors (SS-1) and General Meetings (SS-2) issued by the Institute of Company Secretaries of India.");
        }
        s.put(
            "Proceedings under the Insolvency and Bankruptcy Code, 2016",
            f.none_or(
                "ibc_proceedings",
                "No application was made and no proceeding is pending against the Company under the Insolvency and Bankruptcy Code, 2016 during the year.",
            ),
        );
        s.put(
            "One-time settlement with banks or financial institutions",
            f.none_or(
                "one_time_settlement",
                "There was no one-time settlement with any bank or financial institution during the year, so there is no difference in valuation to disclose.",
            ),
        );
        if f.listed() {
            let sebi = "the SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015, forms part of the Annual Report.";
            s.put("Management discussion and analysis", format!("The Management Discussion and Analysis Report for the year, as required under Regulation 34(2)(e) of {sebi}"));
            s.put(
                "Corporate governance",
                format!("The Report on Corporate Governance, together with the certificate on compliance with the conditions of corporate governance under Schedule V of {sebi}"),
            );
            match f.need("brsr_applicable") {
                Ok(Value::Bool(true)) => {
                    s.put("Business responsibility and sustainability report", format!("The Business Responsibility and Sustainability Report under Regulation 34(2)(f) of {sebi}"))
                }
                Ok(_) => {}
                Err(gap) => s.put("Business responsibility and sustainability report", gap),
            }
        }
    }
    s.put("Acknowledgement", "Your Directors place on record their appreciation of the continued support of the shareholders, customers, suppliers, bankers, business associates and regulatory authorities, and of the contribution made by the employees of the Company at all levels.");
    let mut right = vec![
        "**For and on behalf of the Board of Directors**".into(),
        format!("**{}**", f.company()),
        String::new(),
        String::new(),
        format!("**{}**", f.text("chairman_name")),
        f.text("chairman_designation"),
        format!("DIN: {}", f.text("chairman_din")),
    ];
    let signing = f.text("board_signing");
    if signing.starts_with(GAP) {
        right.push(signing);
    } else if signing == "two" {
        right.extend([
            String::new(),
            String::new(),
            format!("**{}**", f.text("second_director_name")),
            f.text("second_director_designation"),
            format!("DIN: {}", f.text("second_director_din")),
        ]);
    }
    doc.sign(vec![format!("Place: {}", f.text("board_place")), format!("Date: {}", f.date("board_report_date"))], right);
    let own = f.may_text("board_annexures").unwrap_or_default();
    for a in blocks(&own) {
        let (title, rest) = a.split_once('\n').unwrap_or((&a, ""));
        doc.annexure(title.trim());
        doc.words(rest, 0);
    }
}

fn share_capital(f: &Facts) -> Option<[Option<Paise>; 2]> {
    f.g.pack.bs.lines.iter().find(|l| l.kind == RowKind::Line && l.label.to_lowercase().contains("share capital")).map(|l| [l.cy, l.py])
}

fn highlights(f: &Facts, doc: &mut Doc, fy: &str, before: &str, first: bool) {
    let p = f.g.pack;
    let line = |words: &str| {
        let hits: Vec<_> = p.pl.lines.iter().filter(|l| l.kind == RowKind::Line && l.label.to_lowercase().starts_with(words)).collect();
        (!hits.is_empty()).then(|| [Some(hits.iter().filter_map(|l| l.cy).sum::<Paise>()), Some(hits.iter().filter_map(|l| l.py).sum())])
    };
    let add = |a: Option<[Option<Paise>; 2]>, b: Option<[Option<Paise>; 2]>| -> Option<[Option<Paise>; 2]> {
        let (a, b) = (a?, b.unwrap_or([Some(0); 2]));
        Some([0, 1].map(|i| a[i].map(|x| x + b[i].unwrap_or(0))))
    };
    let (finance, wear) = (line("finance cost"), line("depreciation"));
    // The result before exceptional items is only on the statement when there are such items.
    let ordinary = f.figure("pl.pbe").or(f.figure("pl.pbt"));
    let ebitda = add(add(ordinary, finance), wear).filter(|_| finance.is_some() || wear.is_some());
    let taxes: Vec<_> = p.pl.lines.iter().skip_while(|l| l.key != "pl.pbt").skip(1).take_while(|l| l.kind == RowKind::Line).collect();
    let tax = (!taxes.is_empty()).then(|| [Some(taxes.iter().filter_map(|l| l.cy).sum::<Paise>()), Some(taxes.iter().filter_map(|l| l.py).sum())]);
    let ind_as = |k| f.figure(k).filter(|_| f.ind_as());
    let published = published(f);
    let rows = [
        ("revenue from operations", "Revenue from operations", line("revenue from operations"), false),
        ("other income", "Other income", line("other income"), false),
        ("total income", "Total income", f.figure("pl.income"), true),
        ("ebitda", "Earnings before interest, tax, depreciation and amortisation (EBITDA)", ebitda, true),
        ("finance costs", "Less: Finance costs", finance, false),
        ("depreciation", "Less: Depreciation and amortisation expense", wear, false),
        ("profit before exceptional", "Profit / (loss) before exceptional items and tax", f.figure("pl.pbe"), true),
        ("exceptional items", "Less: Exceptional items, loss / (gain)", line("exceptional items"), false),
        ("profit before tax", "Profit / (loss) before tax", f.figure("pl.pbt"), true),
        ("tax expense", "Less: Tax expense", tax, false),
        ("profit for the year", "Profit / (loss) for the year", f.figure("pl.pat"), true),
        ("other comprehensive income", "Other comprehensive income, net of tax", ind_as("oci.total"), false),
        ("total comprehensive income", "Total comprehensive income for the year", ind_as("oci.tci"), true),
    ];
    let (mut out, mut bold) = (Vec::new(), Vec::new());
    for (key, label, v, strong) in rows {
        let Some([Some(now), last]) = v else { continue };
        if strong {
            bold.push(out.len());
        }
        let mut r = vec![label.to_string(), f.amount(now)];
        if !first {
            r.push(published.iter().find(|p| p.0.starts_with(key)).map(|p| p.1.clone()).unwrap_or_else(|| last.map(|l| f.amount(l)).unwrap_or_default()));
        }
        out.push(r);
    }
    let mut head = vec!["Particulars".to_string(), format!("FY {fy}")];
    let (mut widths, mut figures) = (vec![6, 2], vec![1]);
    if !first {
        head.push(format!("FY {before}"));
        widths.push(2);
        figures.push(2);
    }
    doc.blocks.push(Block::Table { head, rows: out, widths, figures, bold });
}

/// Last year's figures as they were printed, where a person gave them: "label: amount" on each line.
fn published(f: &Facts) -> Vec<(String, String)> {
    let text = f.may_text("highlights_py_published").unwrap_or_default();
    let good = |v: &str| v.chars().any(|c| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_digit() || ",.()-".contains(c));
    lines(&text).iter().filter_map(|l| l.split_once(':')).map(|(l, v)| (l.trim().to_lowercase(), v.trim().to_string())).filter(|x| good(&x.1)).collect()
}

fn energy_and_exchange(f: &Facts, s: &mut Sections, fy: &str, before: &str, first: bool) {
    s.head("Conservation of energy, technology absorption, foreign exchange earnings and outgo");
    s.doc.para("The particulars required under section 134(3)(m) of the Act read with Rule 8(3) of the Companies (Accounts) Rules, 2014 are given below:");
    s.doc.sub("Conservation of energy");
    parts(
        f,
        s.doc,
        &[
            ("Steps taken and their effect", "energy_conservation"),
            ("Use of other sources of energy", "energy_sources"),
            ("Capital spent on equipment that saves energy", "energy_investment"),
        ],
    );
    s.doc.sub("Technology absorption");
    parts(
        f,
        s.doc,
        &[
            ("Efforts made", "technology_absorption"),
            ("Benefits", "technology_benefits"),
            ("Technology imported in the last three years", "technology_imported"),
            ("Expenditure on research and development", "rnd_spending"),
        ],
    );
    s.doc.sub("Foreign exchange earnings and outgo");
    let show = |k: &str| match f.need(k) {
        Ok(v) => match v.as_i64().unwrap_or(0) {
            0 => "Nil".into(),
            v => f.amount(v),
        },
        Err(gap) => gap,
    };
    let mut head = vec![format!("Particulars, {}", f.g.books.unit.label()), format!("FY {fy}")];
    let mut rows = vec![vec!["Foreign exchange earnings".to_string(), show("forex_earnings")], vec!["Foreign exchange outgo".into(), show("forex_outgo")]];
    let (mut widths, mut figures) = (vec![6, 2], vec![1]);
    if !first {
        head.push(format!("FY {before}"));
        rows[0].push(show("forex_earnings_py"));
        rows[1].push(show("forex_outgo_py"));
        widths.push(2);
        figures.push(2);
    }
    s.doc.blocks.push(Block::Table { head, rows, widths, figures, bold: vec![] });
}

/// The parts of Rule 8(3), each with the words of its answer.
fn parts(f: &Facts, doc: &mut Doc, list: &[(&str, &str)]) {
    for (i, (title, key)) in list.iter().enumerate() {
        doc.item(["(i)", "(ii)", "(iii)", "(iv)"][i], format!("{title}: {}", f.text(key)), 0);
    }
}

fn csr(f: &Facts, s: &mut Sections, fy: &str) {
    s.head("Corporate social responsibility");
    match f.need("csr_applicable") {
        Err(gap) => s.doc.para(gap),
        Ok(Value::Bool(true)) => {
            s.doc.para(format!("The provisions of section 135 of the Act apply to the Company for the financial year {fy}."));
            let money = |k: &str| f.need(k).map(|v| v.as_i64().unwrap_or(0));
            match (money("csr_obligation"), money("csr_spent")) {
                (Ok(due), Ok(spent)) => {
                    let left = if due > spent { format!(", leaving {} unspent", f.money(due - spent)) } else { String::new() };
                    s.doc.para(format!(
                        "The obligation for the year, two per cent of the average net profits of the three preceding financial years, was {} and the amount spent was {}{left}.",
                        f.money(due),
                        f.money(spent)
                    ));
                }
                (a, b) => [a.err(), b.err()].into_iter().flatten().for_each(|gap| s.doc.para(gap)),
            }
            s.doc.words(&f.text("csr_details"), 0);
        }
        Ok(_) => {
            s.doc.para(format!(
                "The provisions of section 135 of the Act relating to corporate social responsibility are not applicable to the Company for the financial year {fy}."
            ));
            s.doc.words(&f.may_text("csr_details").unwrap_or_default(), 0);
        }
    }
}

fn directors_say(f: &Facts, s: &mut Sections, close: &str) {
    s.head("Directors' responsibility statement");
    s.doc.para("Pursuant to section 134(3)(c) read with section 134(5) of the Act, the Directors, to the best of their knowledge and belief, confirm that:");
    let result = if f.profit() < 0 { "loss" } else { "profit" };
    let mut l = vec![
        "in the preparation of the annual accounts, the applicable accounting standards had been followed along with proper explanation relating to material departures".to_string(),
        format!("the Directors had selected such accounting policies and applied them consistently and made judgments and estimates that are reasonable and prudent so as to give a true and fair view of the state of affairs of the Company as at {close} and of the {result} of the Company for the year ended on that date"),
        "the Directors had taken proper and sufficient care for the maintenance of adequate accounting records in accordance with the provisions of the Act for safeguarding the assets of the Company and for preventing and detecting fraud and other irregularities".into(),
        "the Directors had prepared the annual accounts on a going concern basis".into(),
    ];
    if f.listed() {
        l.push("the Directors had laid down internal financial controls to be followed by the Company and such internal financial controls are adequate and were operating effectively".into());
    }
    l.push(
        "the Directors had devised proper systems to ensure compliance with the provisions of all applicable laws and such systems were adequate and operating effectively".into(),
    );
    let n = l.len();
    for (i, x) in l.into_iter().enumerate() {
        let end = if i + 1 == n {
            "."
        } else if i + 2 == n {
            "; and"
        } else {
            ";"
        };
        s.doc.item(format!("({})", (b'a' + i as u8) as char), x + end, 0);
    }
}

/// What the auditors said and what the Board answers, section 134(3)(f).
fn remarks(f: &Facts, doc: &mut Doc) {
    let Some(d) = f.g.opinion else {
        doc.para(f.gap("The audit opinion: the reviewer confirms it"));
        return;
    };
    let own: Vec<&str> = wording().caro.iter().filter(|c| f.g.answers.get(&c.key).is_some_and(|v| v["status"] == "qualified")).map(|c| c.clause.as_str()).collect();
    let extra = [("Material uncertainty related to going concern", &d.going_concern), ("Emphasis of matter", &d.emphasis), ("Other matter", &d.other)];
    let quiet = extra.iter().all(|e| e.1.is_empty());
    if d.opinion == "unmodified" && quiet && own.is_empty() {
        doc.para("The Statutory Auditors' Report on the financial statements does not contain any qualification, reservation, adverse remark or disclaimer.");
        if let Some(t) = f.may_text("auditor_remarks_reply") {
            doc.words(&t, 0);
        }
        return;
    }
    if d.opinion == "unmodified" {
        doc.para("The opinion of the Statutory Auditors on the financial statements is not modified.");
    } else {
        let kind = match d.opinion.as_str() {
            "qualified" => "a qualified opinion",
            "adverse" => "an adverse opinion",
            _ => "a disclaimer of opinion",
        };
        doc.para(format!("The Statutory Auditors' Report on the financial statements contains {kind}. The Statutory Auditors state its basis as follows:"));
        doc.words(&d.basis, 1);
    }
    for (head, text) in extra.iter().filter(|e| !e.1.is_empty()) {
        doc.para(format!("{head}:"));
        doc.words(text, 1);
    }
    if !own.is_empty() {
        doc.para(format!("The Auditors have remarks under these clauses of paragraph 3 of the Companies (Auditor's Report) Order, 2020: {}.", own.join(", ")));
    }
    doc.para("Explanation of the Board under section 134(3)(f) of the Act:");
    if d.board.is_empty() {
        let said = f.text("auditor_remarks_reply");
        if said.starts_with(GAP) {
            doc.para(said);
        } else {
            doc.words(&said, 1);
        }
    } else {
        doc.words(&d.board, 1);
    }
}
