//! The Independent Auditor's Report under the 700 series of the Standards on Auditing, with Annexure A (CARO 2020) and
//! Annexure B (internal financial controls) for a company.
use crate::doc::{Doc, Style};
use crate::{and, blocks, lines, wording, Facts};
use serde_json::Value;

/// The words that change with the opinion.
struct Opinion<'a> {
    kind: &'a str,
    /// "", "Qualified ", "Adverse " or "Disclaimer of ".
    head: &'static str,
}

fn head(kind: &str) -> &'static str {
    match kind {
        "qualified" => "Qualified ",
        "adverse" => "Adverse ",
        "disclaimer" => "Disclaimer of ",
        _ => "",
    }
}

fn paras(doc: &mut Doc, text: &str) {
    lines(text).into_iter().for_each(|l| doc.para(l));
}

pub(crate) fn write(f: &Facts, doc: &mut Doc) {
    let company = f.is_company();
    let (name, noun, to, close) = (f.company().to_string(), f.noun(), f.addressee(), f.year_end());
    let kind = f.g.opinion.map_or("unmodified", |o| o.opinion.as_str());
    let o = Opinion { kind, head: head(kind) };
    let standalone = company && f.may("report_on_standalone") == Some(&Value::Bool(true));
    let (title, fs) = if standalone { ("Standalone Financial Statements", "standalone financial statements") } else { ("Financial Statements", "financial statements") };
    let group = f.g.books.group.as_ref();
    let (title, fs) = if group.is_some() { ("Consolidated Financial Statements", "consolidated financial statements") } else { (title, fs) };
    let result = f.result_title();
    let ind_as = f.ind_as();
    let mut parts = vec![format!("the Balance Sheet as at {close}"), format!("the {result}{}", if ind_as { " (including Other Comprehensive Income)" } else { "" })];
    if ind_as {
        parts.push("the Statement of Changes in Equity".into());
    }
    if f.has_cash_flow() {
        parts.push(format!("the {}", f.g.pack.cfs.title.trim_start_matches("Consolidated ")));
    }
    if group.is_some() {
        parts.iter_mut().for_each(|p| *p = p.replacen("the ", "the Consolidated ", 1));
    }
    let parts = and(&parts);
    let policies = if ind_as { "material" } else { "significant" };
    let act = company.then_some("the Companies Act, 2013 (\"the Act\")");

    if company {
        // Not printed. The report may not be dated before it.
        let _ = f.need("board_approval_date");
    }
    doc.title("Independent Auditor's Report");
    doc.styled(format!("To the {to} of {name}"), Style::Centre);
    doc.heading(format!("Report on the Audit of the {title}"));

    // ---- the opinion
    doc.sub(format!("{}Opinion", o.head));
    if f.g.opinion.is_none() {
        doc.para(f.gap("The opinion: the reviewer confirms it. The words of a clean opinion stand below until then"));
    }
    let audited = if o.kind == "disclaimer" { "We were engaged to audit" } else { "We have audited" };
    doc.para(format!("{audited} the accompanying {fs} of {name} {}, which comprise {parts} for the year then ended, and notes to the {fs}, including a summary of {policies} accounting policies and other explanatory information.", group.map_or(format!("(\"the {noun}\")"), crate::group::defined)));
    let frame = if ind_as {
        "in conformity with the Indian Accounting Standards prescribed under section 133 of the Act read with the Companies (Indian Accounting Standards) Rules, 2015, as amended (\"Ind AS\"), and other accounting principles generally accepted in India"
    } else if company {
        "in conformity with the Accounting Standards prescribed under section 133 of the Act read with the Companies (Accounting Standards) Rules, 2021, and other accounting principles generally accepted in India"
    } else {
        "in conformity with the accounting principles generally accepted in India, including the Accounting Standards issued by the Institute of Chartered Accountants of India (\"ICAI\") to the extent they apply"
    };
    let gain = f.gain();
    // In a group the opinion speaks of the Group and of what is taken up by the equity method.
    let whole = group.map_or(noun.to_string(), crate::group::whole);
    let (its, cons) = if group.is_some() { ("their", "consolidated ") } else { ("its", "") };
    let mut shows = vec![format!("the {cons}state of affairs of the {whole} as at {close}")];
    if ind_as {
        let total = f.figure("oci.tci").and_then(|v| v[0]).unwrap_or(0);
        shows.push(format!("{its} {cons}{gain} and {cons}total comprehensive {}", if total < 0 { "loss" } else { "income" }));
        shows.push(format!("{its} {cons}changes in equity"));
    } else {
        shows.push(format!("{its} {cons}{gain}"));
    }
    if f.has_cash_flow() {
        shows.push(format!("{its} {cons}cash flows"));
    }
    let shows = format!("{} for the year ended on that date", and(&shows));
    let told = "to the best of our information and according to the explanations given to us";
    let relies = group.is_some_and(crate::group::relies);
    let told = if relies {
        format!("{told}, and based on the consideration of the reports of the other auditors on the entities named in the Other Matter section below")
    } else {
        told.to_string()
    };
    let (gives, gives_not) = match act {
        Some(act) => (
            format!("give the information required by {act} in the manner so required and give a true and fair view"),
            format!("do not give the information required by {act} in the manner so required and do not give a true and fair view"),
        ),
        None => ("give a true and fair view".into(), "do not give a true and fair view".into()),
    };
    let matter = format!("the matter described in the Basis for {}Opinion section of our report", o.head);
    doc.para(match o.kind {
        "disclaimer" => format!("We do not express an opinion on the accompanying {fs} of the {noun}. Because of the significance of {matter}, we have not been able to obtain sufficient appropriate audit evidence to provide a basis for an audit opinion on these {fs}."),
        "adverse" => format!("In our opinion and {told}, because of the significance of {matter}, the aforesaid {fs} {gives_not} {frame}, of {shows}."),
        "qualified" => format!("In our opinion and {told}, except for the effects of {matter}, the aforesaid {fs} {gives} {frame}, of {shows}."),
        _ => format!("In our opinion and {told}, the aforesaid {fs} {gives} {frame}, of {shows}."),
    });

    // ---- its basis
    doc.sub(format!("Basis for {}Opinion", o.head));
    if let Some(d) = f.g.opinion {
        paras(doc, &d.basis);
    }
    let rules = if company { " under the provisions of the Act and the Rules made under it" } else { "" };
    let icai = if company { "the Institute of Chartered Accountants of India (\"ICAI\")" } else { "the ICAI" };
    let independent = format!("We are independent of the {whole} in accordance with the Code of Ethics issued by {icai} together with the ethical requirements that are relevant to our audit of the {fs}{rules}, and we have fulfilled our other ethical responsibilities in accordance with these requirements and the Code of Ethics.");
    if o.kind == "disclaimer" {
        doc.para(independent);
    } else {
        let sas = if company { "specified under section 143(10) of the Act" } else { "issued by the ICAI" };
        doc.para(format!("We conducted our audit in accordance with the Standards on Auditing (\"SAs\") {sas}. Our responsibilities under those Standards are further described in the Auditor's Responsibilities for the Audit of the {title} section of our report. {independent} We believe that the audit evidence we have obtained is sufficient and appropriate to provide a basis for our {}opinion.", o.head.to_lowercase()));
    }
    if let Some(d) = f.g.opinion {
        for (head, text) in [("Material Uncertainty Related to Going Concern", &d.going_concern), ("Emphasis of Matter", &d.emphasis)] {
            if !text.is_empty() {
                doc.sub(head);
                paras(doc, text);
                if o.kind != "disclaimer" {
                    doc.para("Our opinion is not modified in respect of this matter.");
                }
            }
        }
    }

    // ---- key audit matters, SA 701
    let mut matters = Vec::new();
    if company && o.kind != "disclaimer" {
        let given =
            if f.listed() { Some(f.text("key_audit_matters")) } else { f.may_text("key_audit_matters").filter(|t| !["none", "nil"].contains(&t.trim().to_lowercase().as_str())) };
        if let Some(text) = given {
            matters = if ["none", "nil"].contains(&text.trim().to_lowercase().as_str()) || text.starts_with(crate::GAP) { vec![] } else { key_matters(f, &text) };
            doc.sub("Key Audit Matters");
            if text.starts_with(crate::GAP) {
                doc.para(text);
            } else if matters.is_empty() {
                doc.para("We have determined that there are no key audit matters to communicate in our report.");
            } else {
                let besides = if o.kind == "unmodified" { String::new() } else { format!(" In addition to {matter},") };
                doc.para(format!("Key audit matters are those matters that, in our professional judgment, were of most significance in our audit of the {fs} of the current period. These matters were addressed in the context of our audit of the {fs} as a whole, and in forming our opinion on them, and we do not provide a separate opinion on these matters.{besides} {} have determined the matters described below to be the key audit matters to be communicated in our report.", if besides.is_empty() { "We" } else { "we" }));
                doc.blocks.push(crate::doc::Block::Table {
                    head: vec!["No.".into(), "Key audit matter".into(), "How our audit addressed the matter".into()],
                    rows: matters.iter().enumerate().map(|(i, (m, h))| vec![(i + 1).to_string(), m.clone(), h.clone()]).collect(),
                    widths: vec![1, 6, 7],
                    figures: vec![],
                    bold: vec![],
                });
            }
        }
    }

    // ---- other information, SA 720
    if company && o.kind != "disclaimer" {
        doc.sub(format!("Information Other than the {title} and Auditor's Report Thereon"));
        let listed = if f.listed() { ", Management Discussion and Analysis, Corporate Governance Report and Business Responsibility and Sustainability Report" } else { "" };
        doc.para(format!("The Company's Board of Directors is responsible for the other information. The other information comprises the information included in the Board's Report including its annexures{listed}, but does not include the {fs} and our auditor's report on them."));
        doc.para(format!("Our opinion on the {fs} does not cover the other information and we do not express any form of assurance conclusion on it."));
        doc.para(format!("In connection with our audit of the {fs}, our responsibility is to read the other information and, in doing so, consider whether it is materially inconsistent with the {fs} or our knowledge obtained during the course of our audit or otherwise appears to be materially misstated."));
        let if_so = "If, based on the work we have performed, we conclude that there is a material misstatement of this other information, we are required to report that fact.";
        match f.status("other_information") {
            ("not_yet_received", _) => doc.para("The other information is expected to be made available to us after the date of this auditor's report. When we read it, if we conclude that there is a material misstatement in it, we are required to communicate the matter to those charged with governance and take the action that the law requires."),
            ("misstated", words) => {
                doc.para(format!("{if_so} We have to report the following in this regard:"));
                doc.words(&words, 0);
            }
            ("nothing_to_report", _) => doc.para(format!("{if_so} We have nothing to report in this regard.")),
            (_, gap) => doc.para(gap),
        }
    }

    responsibilities(f, doc, &o, title, fs, !matters.is_empty());

    let other = f.g.opinion.map(|d| d.other.as_str()).unwrap_or("");
    let first = f.first_year();
    let not_ours = group.is_some_and(|g| g.parts.iter().any(|p| p.relation != finstruct_engine::group::Relation::Parent && p.audited != "ours"));
    if first || !other.is_empty() || not_ours {
        doc.sub("Other Matter");
        if first {
            doc.para(f.first_year_words());
        }
        if let Some(g) = group.filter(|_| not_ours) {
            crate::group::other_auditors(f, g, doc);
        }
        paras(doc, other);
        if o.kind != "disclaimer" {
            doc.para("Our opinion is not modified in respect of this matter.");
        }
    }

    doc.heading("Report on Other Legal and Regulatory Requirements");
    if !company {
        let sought = if o.kind == "disclaimer" {
            "Because of the matter described in the Basis for Disclaimer of Opinion section, we were unable to obtain all the information and explanations which to the best of our knowledge and belief were necessary for the purposes of our audit."
        } else {
            "We have obtained all the information and explanations which to the best of our knowledge and belief were necessary for the purposes of our audit."
        };
        let rule = if f.g.entity == "LLP" {
            "As required by Rule 24 of the Limited Liability Partnership Rules, 2009 read with the Limited Liability Partnership Act, 2008, we report as follows. "
        } else {
            ""
        };
        doc.para(format!("{rule}{sought}"));
        if o.kind != "disclaimer" {
            let except = if o.kind == "unmodified" { String::new() } else { format!(", except for {matter}") };
            let dealt = if f.g.books.new_layout() && f.has_cash_flow() {
                format!("The Balance Sheet, the {result} and the {}", crate::statements::capitals(&f.g.pack.cfs.title))
            } else {
                format!("The Balance Sheet and the {result}")
            };
            doc.para(format!("In our opinion, proper books of account have been kept by the {noun} so far as appears from our examination of those books{except}. {dealt} dealt with by this report are in agreement with the books of account."));
        }
        return signature(f, doc);
    }

    // ---- section 143
    let caro = if f.g.entity == "SECTION8" { Some(false) } else { f.decided("caro") };
    let ifc = f.decided("ifc");
    doc.item("1.", match caro {
        Some(true) if group.is_some() => "As required by the Companies (Auditor's Report) Order, 2020 (\"the Order\"), issued by the Central Government of India in terms of sub-section (11) of section 143 of the Act, we give in **Annexure A** a statement on the matters specified in paragraph 3(xxi) of the Order.".to_string(),
        Some(true) => "As required by the Companies (Auditor's Report) Order, 2020 (\"the Order\"), issued by the Central Government of India in terms of sub-section (11) of section 143 of the Act, we give in **Annexure A** a statement on the matters specified in paragraphs 3 and 4 of the Order, to the extent applicable.".to_string(),
        Some(false) => "In our opinion and according to the information and explanations given to us, the Companies (Auditor's Report) Order, 2020 (\"the Order\"), issued by the Central Government of India in terms of sub-section (11) of section 143 of the Act, is not applicable to the Company.".into(),
        None => format!("{}whether CARO 2020 applies]", crate::GAP),
    }, 0);
    let heard =
        if relies { ", based on our audit and on the consideration of the reports of the other auditors on the entities named in the Other Matter section above" } else { "" };
    doc.item(
        "2.",
        if group.is_some() {
            format!("As required by section 143(3) of the Act{heard}, we report, to the extent applicable, that:")
        } else {
            "As required by section 143(3) of the Act, we report that:".into()
        },
        0,
    );
    let except = if o.kind == "qualified" { "except for the effects of the matter described in the Basis for Qualified Opinion section above, " } else { "" };
    let std = if ind_as { "Ind AS" } else { "Accounting Standards" };
    let mut l: Vec<String> = vec![
        if o.kind == "disclaimer" {
            "As described in the Basis for Disclaimer of Opinion section, we have sought but were unable to obtain all the information and explanations which to the best of our knowledge and belief were necessary for the purposes of our audit.".into()
        } else {
            "We have sought and obtained all the information and explanations which to the best of our knowledge and belief were necessary for the purposes of our audit.".into()
        },
        match o.kind {
            "disclaimer" => "Due to the possible effects of the matter described in the Basis for Disclaimer of Opinion section above, we are unable to state whether proper books of account as required by law have been kept by the Company.".into(),
            _ if group.is_some() => format!("In our opinion, {except}proper books of account as required by law relating to preparation of the aforesaid consolidated financial statements have been kept so far as it appears from our examination of those books{}.", if relies { " and the reports of the other auditors" } else { "" }),
            _ => format!("In our opinion, {except}proper books of account as required by law have been kept by the Company so far as it appears from our examination of those books."),
        },
        format!("{} dealt with by this Report are in agreement with the {}.", capital(&parts.replace(&format!(" as at {close}"), "")), if group.is_some() { "relevant books of account maintained for the purpose of preparation of the consolidated financial statements" } else { "books of account" }),
        match o.kind {
            "adverse" => format!("In our opinion, because of the significance of the matter described in the Basis for Adverse Opinion section above, the aforesaid {fs} do not comply with the {std} specified under section 133 of the Act."),
            "disclaimer" => format!("Due to the possible effects of the matter described in the Basis for Disclaimer of Opinion section above, we are unable to state whether the aforesaid {fs} comply with the {std} specified under section 133 of the Act."),
            _ => format!("In our opinion, {except}the aforesaid {fs} comply with the {std} specified under section 133 of the Act."),
        },
    ];
    let said = |k: &str| f.may_text(k).filter(|t| !["none", "nil"].contains(&t.trim().trim_end_matches('.').to_lowercase().as_str()));
    l.extend(said("s143_3_e_observations"));
    let taken = format!(
        "On the basis of the written representations received from the directors as on {close} taken on record by the Board of Directors{}, ",
        group.map_or(String::new(), crate::group::directors)
    );
    l.push(match f.need("directors_not_disqualified") {
        Ok(Value::Bool(false)) => format!(
            "{taken}the following directors are disqualified as on {close} from being appointed as a director in terms of section 164(2) of the Act: {}",
            f.text("directors_disqualified_details")
        ),
        Ok(_) => format!(
            "{taken}none of the directors {}is disqualified as on {close} from being appointed as a director in terms of section 164(2) of the Act.",
            group.map_or(String::new(), crate::group::whose_directors)
        ),
        Err(gap) => gap,
    });
    l.extend(said("s143_3_g_remark"));
    let letter = (b'a' + l.len() as u8) as char;
    l.push(match ifc {
        Some(true) => {
            let says = match f.text("ifc_opinion").as_str() {
                k @ ("unmodified" | "adverse") => format!("an {k} opinion"),
                "qualified" => "a qualified opinion".into(),
                "disclaimer" => "a disclaimer of opinion".into(),
                gap => gap.into(),
            };
            format!("With respect to the adequacy of the internal financial controls with reference to financial statements of the Company and the operating effectiveness of such controls, refer to our separate Report in **Annexure B**. Our report expresses {says} on the adequacy and operating effectiveness of those controls.")
        }
        Some(false) => "Reporting on the adequacy of the internal financial controls with reference to financial statements and the operating effectiveness of such controls under section 143(3)(i) of the Act is not applicable to the Company, by virtue of the exemption in notification G.S.R. 583(E) dated 13 June 2017.".into(),
        None => format!("{}whether reporting on internal financial controls applies]", crate::GAP),
    });
    // Section 197 limits what a public company pays. A private company is asked only when it is tied to a public one.
    let told = told.replace("section below", "section above");
    let private = !f.public() && f.yes("holding_or_subsidiary_of_public") != Some(true) && f.g.answers.contains_key("is_public");
    let pay = match if private { ("not_applicable", String::new()) } else { f.status("managerial_remuneration") } {
        ("none", _) => "The Company has not paid any remuneration to its directors during the year.".into(),
        ("compliant", _) => format!("In our opinion and {told}, the remuneration paid by the Company to its directors during the year is in accordance with the provisions of section 197 read with Schedule V of the Act."),
        ("excess", words) => format!("The remuneration paid by the Company to its directors during the year is in excess of the limits laid down under section 197 of the Act, as follows: {words}"),
        ("not_applicable", words) => format!("The Company is a private company and accordingly the requirements of section 197 of the Act are not applicable. {words}").trim().into(),
        (_, gap) => gap,
    };
    l.push(format!(
        "With respect to the other matters to be included in the Auditor's Report in accordance with the requirements of section 197(16) of the Act, as amended: {pay}"
    ));
    l.push(format!("With respect to the other matters to be included in the Auditor's Report in accordance with Rule 11 of the Companies (Audit and Auditors) Rules, 2014, as amended, in our opinion and {told}:"));
    for (i, x) in l.into_iter().enumerate() {
        doc.item(format!("({})", (b'a' + i as u8) as char), x, 1);
    }
    for (i, x) in rule_11(f, fs, &close).into_iter().enumerate() {
        let mut p = x.split('\n');
        doc.item(format!("{}.", ["i", "ii", "iii", "iv", "v", "vi"][i]), p.next().unwrap_or(""), 2);
        p.for_each(|extra| doc.inner(extra, 3));
    }
    signature(f, doc);
    if caro == Some(true) {
        match group {
            Some(g) => crate::group::caro(f, g, doc, &close),
            None => annexure_a(f, doc, title, &close),
        }
        signature(f, doc);
    }
    if ifc == Some(true) {
        annexure_b(f, doc, fs, &close, letter);
        if let Some(g) = group {
            crate::group::controls(g, doc);
        }
        signature(f, doc);
    }
    if let Some(g) = group {
        crate::group::rename(doc, g);
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn key_matters(f: &Facts, text: &str) -> Vec<(String, String)> {
    blocks(text)
        .into_iter()
        .map(|b| match b.split_once("||") {
            Some((m, h)) => {
                let m = lines(m);
                let rest = m.iter().skip(1).map(|l| format!("\n{l}")).collect::<String>();
                (format!("**{}**{rest}", m.first().cloned().unwrap_or_default()), lines(h).join("\n"))
            }
            None => (b, f.gap("How the audit dealt with a key audit matter: add a line with || and the answer")),
        })
        .collect()
}

fn responsibilities(f: &Facts, doc: &mut Doc, o: &Opinion, title: &str, fs: &str, matters: bool) {
    let (noun, company) = (f.noun(), f.is_company());
    let body = f.in_charge();
    let who = if company { "The Company's Board of Directors".to_string() } else { format!("The {body}") };
    let are = if company || matches!(body, "Proprietor" | "Managing Committee") { "is" } else { "are" };
    let whose = match body {
        _ if company => "Management's and Board of Directors'".to_string(),
        a if a.ends_with('s') => format!("{a}'"),
        a => format!("{a}'s"),
    };
    doc.sub(format!("{whose} Responsibilities for the {title}"));
    let law = if company { " with respect to the matters stated in section 134(5) of the Act and" } else { "" };
    let shows = if f.ind_as() {
        "financial position, financial performance, total comprehensive income, changes in equity and cash flows"
    } else if f.has_cash_flow() {
        "financial position, financial performance and cash flows"
    } else {
        "financial position and financial performance"
    };
    let std = match (f.ind_as(), company) {
        (true, _) => "the Indian Accounting Standards (Ind AS) specified under section 133 of the Act",
        (_, true) => "the Accounting Standards specified under section 133 of the Act",
        _ => "the Accounting Standards issued by the ICAI to the extent they apply",
    };
    let act = if company { " in accordance with the provisions of the Act" } else { "" };
    doc.para(format!("{who} {are} responsible{law} for the preparation of these {fs} that give a true and fair view of the {shows} of the {noun} in accordance with the accounting principles generally accepted in India, including {std}. This responsibility also includes maintenance of adequate accounting records{act} for safeguarding the assets of the {noun} and for preventing and detecting frauds and other irregularities; selection and application of appropriate accounting policies; making judgments and estimates that are reasonable and prudent; and design, implementation and maintenance of adequate internal {}controls relevant to the preparation and presentation of the {fs} that give a true and fair view and are free from material misstatement, whether due to fraud or error.", if company { "financial " } else { "" }));
    let (lead, does) = if company { ("management and the Board of Directors".to_string(), "are") } else { (who.replacen("The", "the", 1), are) };
    doc.para(format!("In preparing the {fs}, {lead} {does} responsible for assessing the {noun}'s ability to continue as a going concern, disclosing, as applicable, matters related to going concern and using the going concern basis of accounting unless there is an intention to liquidate the {noun} or to cease operations, or no realistic alternative but to do so."));
    if company {
        doc.para("The Board of Directors is also responsible for overseeing the Company's financial reporting process.");
    }
    doc.sub(format!("Auditor's Responsibilities for the Audit of the {title}"));
    if o.kind == "disclaimer" {
        doc.para(format!("Our responsibility is to conduct an audit of the {noun}'s {fs} in accordance with Standards on Auditing and to issue an auditor's report. However, because of the matter described in the Basis for Disclaimer of Opinion section of our report, we were not able to obtain sufficient appropriate audit evidence to provide a basis for an audit opinion on these {fs}."));
        return;
    }
    doc.para(format!("Our objectives are to obtain reasonable assurance about whether the {fs} as a whole are free from material misstatement, whether due to fraud or error, and to issue an auditor's report that includes our opinion. Reasonable assurance is a high level of assurance, but is not a guarantee that an audit conducted in accordance with SAs will always detect a material misstatement when it exists. Misstatements can arise from fraud or error and are considered material if, individually or in the aggregate, they could reasonably be expected to influence the economic decisions of users taken on the basis of these {fs}."));
    doc.para("As part of an audit in accordance with SAs, we exercise professional judgment and maintain professional skepticism throughout the audit. We also:");
    let controls = if !company {
        format!("in the circumstances, but not for the purpose of expressing an opinion on the effectiveness of the {noun}'s internal control.")
    } else if f.decisions.iter().any(|d| d.name == "ifc" && d.yes == Some(false)) {
        "in the circumstances. Reporting under section 143(3)(i) of the Act does not apply to the Company, and we do not express an opinion on the effectiveness of its internal control.".into()
    } else {
        "in the circumstances. Under section 143(3)(i) of the Act, we are also responsible for expressing our opinion on whether the Company has adequate internal financial controls with reference to financial statements in place and the operating effectiveness of such controls.".into()
    };
    for t in [
        format!("Identify and assess the risks of material misstatement of the {fs}, whether due to fraud or error, design and perform audit procedures responsive to those risks, and obtain audit evidence that is sufficient and appropriate to provide a basis for our opinion. The risk of not detecting a material misstatement resulting from fraud is higher than for one resulting from error, as fraud may involve collusion, forgery, intentional omissions, misrepresentations, or the override of internal control."),
        format!("Obtain an understanding of internal control relevant to the audit in order to design audit procedures that are appropriate {controls}"),
        "Evaluate the appropriateness of accounting policies used and the reasonableness of accounting estimates and related disclosures made by management.".into(),
        format!("Conclude on the appropriateness of management's use of the going concern basis of accounting and, based on the audit evidence obtained, whether a material uncertainty exists related to events or conditions that may cast significant doubt on the {noun}'s ability to continue as a going concern. If we conclude that a material uncertainty exists, we are required to draw attention in our auditor's report to the related disclosures in the {fs} or, if such disclosures are inadequate, to modify our opinion. Our conclusions are based on the audit evidence obtained up to the date of our auditor's report. However, future events or conditions may cause the {noun} to cease to continue as a going concern."),
        format!("Evaluate the overall presentation, structure and content of the {fs}, including the disclosures, and whether the {fs} represent the underlying transactions and events in a manner that achieves fair presentation."),
    ] {
        doc.item("•", t, 0);
    }
    if let Some(g) = &f.g.books.group {
        doc.item("•", format!("Obtain sufficient appropriate audit evidence regarding the financial information of the entities within the {} to express an opinion on the consolidated financial statements. We direct, supervise and perform the audit of those entities of which we are the auditors. For the others, their auditors remain responsible for the direction, supervision and performance of their audits. We remain solely responsible for our audit opinion.", crate::group::whole(g)), 0);
    }
    doc.para("We communicate with those charged with governance regarding, among other matters, the planned scope and timing of the audit and significant audit findings, including any significant deficiencies in internal control that we identify during our audit.");
    if company {
        doc.para("We also provide those charged with governance with a statement that we have complied with relevant ethical requirements regarding independence, and communicate with them all relationships and other matters that may reasonably be thought to bear on our independence, and where applicable, related safeguards.");
    }
    if matters {
        doc.para(format!("From the matters communicated with those charged with governance, we determine those matters that were of most significance in the audit of the {fs} of the current period and are therefore the key audit matters. We describe these matters in our auditor's report unless law or regulation precludes public disclosure about the matter or when, in extremely rare circumstances, we determine that a matter should not be communicated in our report because the adverse consequences of doing so would reasonably be expected to outweigh the public interest benefits of such communication."));
    }
}

fn rule_11(f: &Facts, fs: &str, close: &str) -> Vec<String> {
    let a = match f.text("pending_litigation").as_str() {
        "none" => "The Company does not have any pending litigations which would impact its financial position.".to_string(),
        "disclosed" => {
            let note = f.may_text("pending_litigation_note").map(|n| format!(" Refer Note {n} to the {fs}.")).unwrap_or_default();
            format!("The Company has disclosed the impact of pending litigations on its financial position in its {fs}.{note}")
        }
        "not_disclosed" => format!("The Company has not disclosed the impact of pending litigations on its financial position in its {fs}."),
        gap => gap.into(),
    };
    let b = match f.text("foreseeable_losses").as_str() {
        "none" => "The Company did not have any long-term contracts including derivative contracts for which there were any material foreseeable losses.".to_string(),
        "provided" => "The Company has made provision, as required under the applicable law or accounting standards, for material foreseeable losses, if any, on long-term contracts including derivative contracts.".into(),
        "not_provided" => "The Company has not made provision, as required under the applicable law or accounting standards, for material foreseeable losses on long-term contracts including derivative contracts.".into(),
        gap => gap.into(),
    };
    let c = match f.text("iepf_delay").as_str() {
        "none_due" => "There were no amounts which were required to be transferred to the Investor Education and Protection Fund by the Company.".to_string(),
        "no_delay" => "There has been no delay in transferring amounts, required to be transferred, to the Investor Education and Protection Fund by the Company.".into(),
        "delay" => format!(
            "There has been a delay in transferring amounts, required to be transferred, to the Investor Education and Protection Fund by the Company: {}",
            f.text("iepf_delay_details")
        ),
        gap => gap.into(),
    };
    let e = match f.text("funds_representation").as_str() {
        "ok" => "(a) The management has represented that, to the best of its knowledge and belief, no funds (which are material either individually or in the aggregate) have been advanced or loaned or invested (either from borrowed funds or share premium or any other sources or kind of funds) by the Company to or in any other person or entity, including foreign entities (\"Intermediaries\"), with the understanding, whether recorded in writing or otherwise, that the Intermediary shall, whether, directly or indirectly lend or invest in other persons or entities identified in any manner whatsoever by or on behalf of the Company (\"Ultimate Beneficiaries\") or provide any guarantee, security or the like on behalf of the Ultimate Beneficiaries.\n(b) The management has represented that, to the best of its knowledge and belief, no funds (which are material either individually or in the aggregate) have been received by the Company from any person or entity, including foreign entities (\"Funding Parties\"), with the understanding, whether recorded in writing or otherwise, that the Company shall, whether, directly or indirectly, lend or invest in other persons or entities identified in any manner whatsoever by or on behalf of the Funding Party (\"Ultimate Beneficiaries\") or provide any guarantee, security or the like on behalf of the Ultimate Beneficiaries.\n(c) Based on the audit procedures that have been considered reasonable and appropriate in the circumstances, nothing has come to our notice that has caused us to believe that the representations under sub-clauses (a) and (b) contain any material misstatement.".to_string(),
        "exception" => f.text("funds_exception_details"),
        gap => gap.into(),
    };
    let v = match f.text("dividend").as_str() {
        "none" => "The Company has not declared or paid any dividend during the year.".to_string(),
        "compliant" => format!(
            "The dividend declared or paid during the year by the Company is in compliance with section 123 of the Act. {}",
            f.may_text("dividend_details").unwrap_or_default()
        )
        .trim()
        .into(),
        "non_compliant" => format!("The dividend declared or paid during the year by the Company is not in compliance with section 123 of the Act: {}", f.text("dividend_details")),
        gap => gap.into(),
    };
    let t = match f.text("audit_trail").as_str() {
        "operated" => format!("Based on our examination, which included test checks, the Company has used accounting software for maintaining its books of account for the financial year ended {close} which has a feature of recording audit trail (edit log) facility and the same has operated throughout the year for all relevant transactions recorded in the software. Further, during the course of our audit we did not come across any instance of the audit trail feature being tampered with, and the audit trail has been preserved by the Company as per the statutory requirements for record retention."),
        "not_operated" => format!("Based on our examination, which included test checks, the audit trail (edit log) facility did not operate as required: {}", f.text("audit_trail_details")),
        "not_applicable" => f.text("audit_trail_details"),
        gap => gap.into(),
    };
    vec![a, b, c, e, v, t]
}

/// Clause 3(iii)(b) where clause 3(iii)(a) says that there was no loan, guarantee or security: only the investments are
/// left, and the books name them.
fn invested(f: &Facts, key: &str) -> Option<String> {
    let b = f.g.books;
    if key != "caro_iii_b" || !b.new_layout() || f.g.answers.get("caro_iii_a")?["status"] != "negative" {
        return None;
    }
    let master = finstruct_engine::Master::of(b.format);
    let made = |l: &&finstruct_engine::Ledger| {
        master
            .get(&l.code)
            .is_some_and(|m| m.statement == "BS" && m.is_debit() && m.heading.to_lowercase().contains("investment") && !m.heading.to_lowercase().contains("property"))
            && l.moves.dr.map_or(l.cy > l.py, |v| v > 0)
    };
    let names: Vec<&str> = b.ledgers.iter().filter(made).map(|l| l.name.as_str()).collect();
    (!names.is_empty()).then(|| {
        format!(
            "The Company made investments during the year ({}). In our opinion they are not prejudicial to the Company's interest. During the year the Company did not provide any guarantee or security, or grant any loan or advance in the nature of a loan.",
            names.join("; ")
        )
    })
}

fn annexure_a(f: &Facts, doc: &mut Doc, title: &str, close: &str) {
    doc.annexure("Annexure A to the Independent Auditor's Report");
    doc.styled(format!("(Referred to in paragraph 1 under 'Report on Other Legal and Regulatory Requirements' section of our report to the Members of {} of even date on the {title} for the year ended {close})", f.company()), Style::Under);
    doc.para("To the best of our information and according to the explanations provided to us by the Company and the books of account and records examined by us in the normal course of audit, we state that:");
    let (mut main_seen, mut sub_seen) = ("", "");
    for c in &wording().caro {
        let main = c.clause.split('(').next().unwrap_or("");
        let subs: Vec<&str> = c.clause.split('(').skip(1).map(|s| s.trim_end_matches(')')).collect();
        let (state, words) = f.status(&c.key);
        let (body, extra) = match state {
            "affirmative" => (invested(f, &c.key).unwrap_or_else(|| c.affirmative.clone()), words),
            "negative" => (c.negative.clone(), words),
            "not_applicable" => {
                let why = if words.is_empty() { c.reason.clone().unwrap_or_default() } else { words };
                let why = why.trim_end_matches('.');
                // A name or an abbreviation keeps its capitals.
                let second = why.chars().nth(1).is_some_and(char::is_uppercase);
                let why = if second { why.to_string() } else { why.chars().take(1).flat_map(char::to_lowercase).chain(why.chars().skip(1)).collect() };
                (format!("In our opinion and according to the information and explanations given to us, {why}. Accordingly, the reporting under clause {} of the Order is not applicable.", c.cited()), String::new())
            }
            // In the person's own words, or not yet answered.
            _ => {
                let mut l = lines(&words);
                let cut = l.iter().position(|x| x.contains(" | ")).unwrap_or(l.len()).max(1).min(l.len());
                let rest = l.split_off(cut);
                (l.join(" "), rest.join("\n"))
            }
        };
        if main != main_seen {
            (main_seen, sub_seen) = (main, "");
            if subs.is_empty() {
                doc.item(format!("({main})"), body, 0);
                doc.words(&extra, 1);
                continue;
            }
            doc.item(format!("({main})"), wording().caro_heads.get(main).cloned().unwrap_or_default(), 0);
        }
        let level = subs.len() as u8;
        if level == 2 && subs[0] != sub_seen {
            doc.item(format!("({})", subs[0]), "Records:", 1);
        }
        sub_seen = subs[0];
        doc.item(format!("({})", subs[subs.len() - 1]), body, level);
        doc.words(&extra, level + 1);
    }
}

fn annexure_b(f: &Facts, doc: &mut Doc, fs: &str, close: &str, letter: char) {
    let kind = f.text("ifc_opinion");
    let kind = if kind.starts_with(crate::GAP) { "unmodified" } else { &kind };
    let of = "internal financial controls with reference to financial statements";
    doc.annexure("Annexure B to the Independent Auditor's Report");
    doc.styled(
        format!(
            "(Referred to in paragraph 2({letter}) under 'Report on Other Legal and Regulatory Requirements' section of our report to the Members of {} of even date)",
            f.company()
        ),
        Style::Under,
    );
    doc.sub("Report on the Internal Financial Controls with reference to Financial Statements under clause (i) of sub-section (3) of section 143 of the Companies Act, 2013 (\"the Act\")");
    doc.para(format!(
        "We {} the {of} of {} (\"the Company\") as of {close} in conjunction with our audit of the {fs} of the Company for the year ended on that date.",
        if kind == "disclaimer" { "were engaged to audit" } else { "have audited" },
        f.company()
    ));
    doc.sub("Management's Responsibility for Internal Financial Controls");
    doc.para("The Company's management and Board of Directors are responsible for establishing and maintaining internal financial controls based on the internal control with reference to financial statements criteria established by the Company considering the essential components of internal control stated in the Guidance Note on Audit of Internal Financial Controls over Financial Reporting issued by the Institute of Chartered Accountants of India (\"the Guidance Note\"). These responsibilities include the design, implementation and maintenance of adequate internal financial controls that were operating effectively for ensuring the orderly and efficient conduct of its business, including adherence to the Company's policies, the safeguarding of its assets, the prevention and detection of frauds and errors, the accuracy and completeness of the accounting records, and the timely preparation of reliable financial information, as required under the Act.");
    doc.sub("Auditor's Responsibility");
    if kind == "disclaimer" {
        doc.para(format!("Our responsibility is to express an opinion on the Company's {of} based on our audit conducted in accordance with the Guidance Note and the Standards on Auditing prescribed under section 143(10) of the Act, to the extent applicable to an audit of internal financial controls. Because of the matter described in the Basis for Disclaimer of Opinion section below, we were not able to obtain sufficient appropriate audit evidence to provide a basis for an audit opinion on the {of}."));
    } else {
        doc.para(format!("Our responsibility is to express an opinion on the Company's {of} based on our audit. We conducted our audit in accordance with the Guidance Note and the Standards on Auditing prescribed under section 143(10) of the Act, to the extent applicable to an audit of internal financial controls. Those Standards and the Guidance Note require that we comply with ethical requirements and plan and perform the audit to obtain reasonable assurance about whether adequate {of} were established and maintained and whether such controls operated effectively in all material respects."));
        doc.para(format!("Our audit involves performing procedures to obtain audit evidence about the adequacy of the {of} and their operating effectiveness. It included obtaining an understanding of such controls, assessing the risk that a material weakness exists, and testing and evaluating the design and operating effectiveness of internal control based on the assessed risk. The procedures selected depend on the auditor's judgment, including the assessment of the risks of material misstatement of the financial statements, whether due to fraud or error."));
        doc.para(format!(
            "We believe that the audit evidence we have obtained is sufficient and appropriate to provide a basis for our {}audit opinion on the Company's {of}.",
            if kind == "unmodified" { String::new() } else { format!("{kind} ") }
        ));
    }
    doc.sub("Meaning of Internal Financial Controls with reference to Financial Statements");
    doc.para("A company's internal financial control with reference to financial statements is a process designed to provide reasonable assurance regarding the reliability of financial reporting and the preparation of financial statements for external purposes in accordance with generally accepted accounting principles. It includes those policies and procedures that (1) pertain to the maintenance of records that, in reasonable detail, accurately and fairly reflect the transactions and dispositions of the assets of the company; (2) provide reasonable assurance that transactions are recorded as necessary to permit preparation of financial statements in accordance with generally accepted accounting principles, and that receipts and expenditures of the company are being made only in accordance with authorisations of management and directors of the company; and (3) provide reasonable assurance regarding prevention or timely detection of unauthorised acquisition, use, or disposition of the company's assets that could have a material effect on the financial statements.");
    doc.sub("Inherent Limitations of Internal Financial Controls with reference to Financial Statements");
    doc.para(format!("Because of the inherent limitations of {of}, including the possibility of collusion or improper management override of controls, material misstatements due to error or fraud may occur and not be detected. Also, projections of any evaluation of these controls to future periods are subject to the risk that they may become inadequate because of changes in conditions, or that the degree of compliance with the policies or procedures may deteriorate."));
    if kind != "unmodified" {
        doc.sub(format!("Basis for {}Opinion", head(kind)));
        if kind != "disclaimer" {
            doc.para(format!(
                "According to the information and explanations given to us and based on our audit, the following has been identified as a material weakness as at {close}:"
            ));
        }
        doc.words(&f.text("ifc_basis"), 0);
        if kind != "disclaimer" {
            doc.para(format!("A material weakness is a deficiency, or a combination of deficiencies, in {of}, such that there is a reasonable possibility that a material misstatement of the Company's annual or interim financial statements will not be prevented or detected on a timely basis."));
        }
    }
    doc.sub(format!("{}Opinion", head(kind)));
    let crit = "based on the internal control with reference to financial statements criteria established by the Company considering the essential components of internal control stated in the Guidance Note";
    let told = "In our opinion, to the best of our information and according to the explanations given to us,";
    match kind {
        "qualified" => {
            doc.para(format!("{told} except for the effects of the material weakness described above on the achievement of the objectives of the control criteria, the Company has maintained, in all material respects, adequate {of} and such controls were operating effectively as at {close}, {crit}."));
            doc.para(format!("We have considered the material weakness identified and reported above in determining the nature, timing, and extent of audit tests applied in our audit of the {fs} of the Company for the year ended {close}.{}", if f.g.opinion.is_some_and(|o| o.opinion == "unmodified") { format!(" The material weakness does not affect our opinion on the {fs}.") } else { String::new() }));
        }
        "adverse" => doc.para(format!("{told} because of the effect of the material weakness described above on the achievement of the objectives of the control criteria, the Company has not maintained adequate {of} as at {close}, {crit}.")),
        "disclaimer" => doc.para(format!("Because of the significance of the matter described in the Basis for Disclaimer of Opinion section above, we were unable to obtain sufficient appropriate audit evidence to provide a basis for our opinion whether the Company had adequate {of} and whether such controls were operating effectively as at {close}, and accordingly we do not express an opinion.")),
        _ => doc.para(format!("{told} the Company has, in all material respects, an adequate internal financial controls system with reference to financial statements and such controls were operating effectively as at {close}, {crit}.")),
    }
}

/// The place to sign. ICAI wants the membership number and the UDIN after the signature. The UDIN is made on ICAI's
/// portal when the report is signed or within 60 days, so it may still be blank and is filled in later.
fn signature(f: &Facts, doc: &mut Doc) {
    let role = f.text("partner_role");
    let own = role == "Individual";
    let mut right = Vec::new();
    if !own {
        // The block prints "Chartered Accountants" once, even when the firm's name was entered with it.
        let firm = f.text("firm_name");
        let at = firm.to_lowercase().rfind("chartered accountant").filter(|at| *at > 0);
        let firm = at.map_or(firm.as_str(), |at| firm[..at].trim_end_matches([',', ' ', '('])).to_string();
        right.extend([format!("**For {firm}**"), "Chartered Accountants".into(), format!("Firm Registration No. {}", f.text("firm_frn"))]);
    }
    right.extend([String::new(), String::new(), format!("**{}**", f.text("partner_name")), if own { "Chartered Accountant".into() } else { role }]);
    right.push(format!("Membership No. {}", f.text("membership_no")));
    right.push(format!("{} {}", crate::UDIN, f.g.books.signer.udin).trim_end().into());
    doc.sign(vec![format!("Place: {}", f.text("place")), format!("Date: {}", f.date("report_date"))], right);
}
