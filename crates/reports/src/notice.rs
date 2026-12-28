//! The notice of the annual general meeting under sections 101 and 102 of the Companies Act, 2013, Rule 20 on remote
//! e-voting and Secretarial Standard 2.
use crate::doc::{Block, Doc, Style};
use crate::{and, blocks, items, lines, ordinal, resolution_kind, Facts, GAP};
use serde_json::Value;

struct Business {
    title: String,
    kind: Option<&'static str>,
    text: Vec<String>,
}

fn business(text: &str) -> Vec<Business> {
    items(text)
        .iter()
        .map(|b| {
            let mut l = lines(b).into_iter();
            let title = l.next().unwrap_or_default().trim_end_matches(':').to_string();
            let mut rest: Vec<String> = l.collect();
            let kind = rest.first().and_then(|x| resolution_kind(x));
            if kind.is_some() {
                rest.remove(0);
            }
            Business { title, kind, text: rest }
        })
        .collect()
}

fn resolution(doc: &mut Doc, kind: &str, text: &[String]) {
    let a = if kind == "Ordinary" { "an" } else { "a" };
    doc.inner(format!("To consider and, if thought fit, to pass the following resolution as {a} **{kind} Resolution**:"), 1);
    for (i, t) in text.iter().enumerate() {
        let t = t.trim().trim_matches(['"', '“', '”']);
        doc.inner(format!("{}{t}{}", if i == 0 { "“" } else { "" }, if i + 1 == text.len() { "”" } else { "" }), 1);
    }
}

pub(crate) fn write(f: &Facts, doc: &mut Doc) {
    let _ = f.decided("agm");
    // Not printed: the dates of the notice and of the meeting are checked against them.
    let _ = (f.may("previous_agm_date"), f.may("short_notice_consent"));
    let company = f.company().to_string();
    let close = f.year_end();
    let nth = f.need("agm_number").map_or_else(|e| e, |v| ordinal(v.as_u64().unwrap_or(0)));
    let mode = f.text("agm_mode");
    let video = mode == "vc_oavm";
    let listed = f.listed();
    let standalone = f.may("report_on_standalone") == Some(&Value::Bool(true));
    doc.title(format!("Notice of the {nth} Annual General Meeting"));
    doc.para(format!("To\nThe Members of {company}"));
    doc.para(format!("CIN: {}\nRegistered office: {}", f.text("cin"), f.text("registered_office")));
    let place = if video {
        "through Video Conferencing (\"VC\") or Other Audio-Visual Means (\"OAVM\")".to_string()
    } else if mode.starts_with(GAP) {
        mode.clone()
    } else {
        format!("at {}", f.text("agm_venue"))
    };
    doc.para(format!("NOTICE is hereby given that the {nth} Annual General Meeting (\"AGM\") of the Members of {company} (\"the Company\") will be held on {} at {} {place} to transact the following business:", f.week_date("agm_date"), f.text("agm_time")));

    doc.heading("Ordinary business");
    let fs = if standalone { "audited standalone financial statements" } else { "audited financial statements" };
    let fs = if f.section8() { format!("{fs}, including the {},", f.result_title()) } else { fs.to_string() };
    let with = "together with the reports of the Board of Directors and the Auditors on them";
    doc.bold_item("1.", format!("To receive, consider and adopt the {fs} of the Company for the financial year ended {close}, {with}."));
    resolution(
        doc,
        "Ordinary",
        &[format!(
            "RESOLVED THAT the {fs} of the Company for the financial year ended {close}, {with}, as circulated to the Members, be and are hereby received, considered and adopted."
        )],
    );
    let mut no = 1;
    let extra = business(&f.may_text("ordinary_business_extra").unwrap_or_default());
    for b in &extra {
        no += 1;
        doc.bold_item(format!("{no}."), b.title.clone());
        if !b.text.is_empty() {
            resolution(doc, b.kind.unwrap_or("Ordinary"), &b.text);
        }
    }
    let special = business(&f.may_text("special_business").unwrap_or_default());
    let start = no + 1;
    if !special.is_empty() {
        doc.heading("Special business");
        for (i, b) in special.iter().enumerate() {
            let no = start + i;
            doc.bold_item(format!("{no}."), b.title.clone());
            let kind = b.kind.unwrap_or_else(|| {
                doc.para(f.gap(format!("Item {no}: write 'Special resolution' or 'Ordinary resolution' under its title")));
                "Special"
            });
            if b.text.is_empty() {
                doc.inner(f.gap(format!("Item {no}: the text of the resolution")), 1);
            } else {
                resolution(doc, kind, &b.text);
            }
        }
    }
    let office = f.g.answers.get("notice_signatory_designation").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    let number = if office.contains("secretary") {
        "Membership No."
    } else if office.contains("director") {
        "DIN"
    } else {
        "Membership No. / DIN"
    };
    doc.sign(
        vec![format!("Place: {}", f.text("board_place")), format!("Date: {}", f.date("notice_date"))],
        vec![
            "**By order of the Board of Directors**".into(),
            format!("**For {company}**"),
            String::new(),
            String::new(),
            format!("**{}**", f.text("notice_signatory")),
            f.text("notice_signatory_designation"),
            format!("{}: {}", number, f.text("notice_signatory_membership")),
        ],
    );

    // Secretarial Standard 2 asks for these details whenever a director is to be appointed.
    let appoints = [&extra, &special].into_iter().flatten().any(|b| {
        let t = b.title.to_lowercase();
        t.contains("director") && t.contains("appoint")
    });
    let directors = if appoints { Some(f.text("director_reappointment_details")) } else { f.may_text("director_reappointment_details") };
    let resolutions: Vec<(String, &str)> = [(format!("Adoption of the {fs} for the financial year ended {close}"), "Ordinary")]
        .into_iter()
        .chain(extra.iter().chain(&special).map(|b| (b.title.clone(), b.kind.unwrap_or("Ordinary"))))
        .collect();

    doc.heading("Notes");
    let numbers: Vec<String> = (0..special.len()).map(|i| (start + i).to_string()).collect();
    for (i, n) in notes(f, video, listed, &numbers, directors.is_some()).into_iter().enumerate() {
        doc.item(format!("{}.", i + 1), n, 0);
    }

    if !special.is_empty() {
        doc.annexure("Explanatory Statement under section 102 of the Companies Act, 2013");
        doc.para(format!(
            "The following Explanatory Statement sets out all material facts relating to the special business mentioned in the accompanying Notice dated {}.",
            f.date("notice_date")
        ));
        let text = f.text("explanatory_statement");
        let given = if text.starts_with(GAP) { vec![] } else { blocks(&text) };
        if !text.starts_with(GAP) && given.len() != special.len() {
            f.gap(format!("The explanatory statement has {} parts for {} items of special business", given.len(), special.len()));
        }
        for (i, b) in special.iter().enumerate() {
            doc.sub(format!("Item No. {}: {}", start + i, b.title));
            match given.get(i) {
                Some(t) => doc.words(t, 0),
                None => doc.para(format!("{GAP}explanatory statement for this item]")),
            }
        }
    }
    if let Some(d) = directors {
        doc.annexure("Annexure to the Notice");
        let reg = if listed { "Regulation 36(3) of the SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015 and " } else { "" };
        doc.styled(
            format!("Information about the Directors seeking appointment or re-appointment at the AGM, under {reg}Secretarial Standard 2 on General Meetings"),
            Style::Under,
        );
        if d.starts_with(GAP) {
            doc.para(d);
        } else {
            let rows = lines(&d).iter().map(|l| l.split_once(':').map_or(vec![l.clone(), String::new()], |(a, b)| vec![a.trim().into(), b.trim().into()])).collect();
            doc.blocks.push(Block::Table { head: vec!["Particulars".into(), "Details".into()], rows, widths: vec![3, 5], figures: vec![], bold: vec![] });
        }
    }
    if !video {
        papers(f, doc, &nth, &resolutions);
    }
}

/// The papers that go with a meeting held at a place: the proxy form, the attendance slip and the route.
fn papers(f: &Facts, doc: &mut Doc, nth: &str, resolutions: &[(String, &str)]) {
    let company = f.company();
    let who = |doc: &mut Doc, rows: &[&str]| {
        let rows = rows.iter().map(|r| vec![r.to_string(), String::new()]).collect();
        doc.blocks.push(Block::Table { head: vec!["Member".into(), "To be filled in".into()], rows, widths: vec![3, 5], figures: vec![], bold: vec![] });
    };
    let meeting = format!("the {nth} Annual General Meeting of the Company, to be held on {} at {} at {}", f.week_date("agm_date"), f.text("agm_time"), f.phrase("agm_venue"));
    let line = "______________________________";

    doc.annexure("Form No. MGT-11: Proxy form");
    doc.styled("Section 105(6) of the Companies Act, 2013 and Rule 19(3) of the Companies (Management and Administration) Rules, 2014", Style::Under);
    doc.para(format!("CIN: {}\nName of the company: {company}\nRegistered office: {}", f.text("cin"), f.text("registered_office")));
    who(doc, &["Name of the member(s)", "Registered address", "E-mail Id", "Folio No. / Client Id", "DP Id"]);
    doc.para("I/We, being the member(s) of ____________ shares of the above named company, hereby appoint:");
    let rows = ["Name", "Address", "E-mail Id", "Signature"].iter().map(|r| vec![r.to_string(), String::new(), String::new(), String::new()]).collect();
    let head = ["", "1.", "2. or failing him/her", "3. or failing him/her"].map(String::from).to_vec();
    doc.blocks.push(Block::Table { head, rows, widths: vec![2, 3, 3, 3], figures: vec![], bold: vec![] });
    doc.para(format!("as my/our proxy to attend and vote (on a poll) for me/us and on my/our behalf at {meeting}, and at any adjournment thereof, in respect of such resolutions as are indicated below:"));
    let rows = resolutions.iter().enumerate().map(|(i, (t, k))| vec![(i + 1).to_string(), t.clone(), k.to_string()]).collect();
    doc.blocks.push(Block::Table { head: vec!["Resolution No.".into(), "Resolution".into(), "Kind".into()], rows, widths: vec![2, 7, 2], figures: vec![], bold: vec![] });
    doc.para(format!(
        "Signed this ______ day of ______________ {}\nSignature of the member: ____________________ (affix revenue stamp)\nSignature of the proxy holder(s): ____________________",
        f.g.books.year_end
    ));
    doc.para("Note: This form of proxy, in order to be effective, should be duly completed and deposited at the registered office of the Company, not less than 48 hours before the commencement of the meeting.");
    if f.section8() {
        doc.para("The Company is registered under section 8 of the Act, so each proxy named above must be a member of the Company (Rule 19(1)).");
    }

    doc.annexure("Attendance slip");
    doc.para(format!("{company}\nRegistered office: {}", f.text("registered_office")));
    who(doc, &["Name of the member or proxy", "Folio No. / DP Id and Client Id", "Number of shares held"]);
    doc.para(format!("I record my presence at {meeting}."));
    doc.para(format!("Signature of the member or proxy: {line}"));
    doc.para("Please complete this slip and hand it over at the entrance of the meeting hall.");

    doc.annexure("Route to the venue");
    doc.para(format!("Venue: {}", f.text("agm_venue")));
    doc.words(&f.text("venue_route"), 0);
}

fn notes(f: &Facts, video: bool, listed: bool, special: &[String], directors: bool) -> Vec<String> {
    let mut n: Vec<String> = Vec::new();
    let lodr = " and Regulation 44 of the SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015";
    if video {
        n.push(format!("The Ministry of Corporate Affairs, by its {} read with the earlier circulars on the subject, has permitted the holding of the AGM through VC or OAVM without the physical presence of the Members at a common venue. In compliance with those circulars and the Companies Act, 2013 (\"the Act\"), the AGM is being held through VC or OAVM. The registered office of the Company shall be deemed to be the venue of the AGM.", f.text("vc_circular")));
        n.push("As the AGM is held through VC or OAVM, the facility for the appointment of proxies is not available, and the proxy form, the attendance slip and the route map are not annexed to this Notice. Corporate Members may, under section 113 of the Act, authorise their representatives to attend the AGM and to vote through e-voting.".into());
        n.push("Members attending the AGM through VC or OAVM shall be counted for the purpose of reckoning the quorum under section 103 of the Companies Act, 2013.".into());
    } else {
        n.push(format!("A MEMBER ENTITLED TO ATTEND AND VOTE AT THE MEETING IS ENTITLED TO APPOINT A PROXY TO ATTEND AND VOTE INSTEAD OF THE MEMBER, {} The instrument appointing the proxy, in order to be effective, must be deposited at the registered office of the Company, duly completed and signed, not less than forty-eight hours before the commencement of the meeting. A person can act as proxy on behalf of Members not exceeding fifty and holding in the aggregate not more than ten per cent of the total share capital of the Company carrying voting rights.", if f.section8() { "BUT ONLY ANOTHER MEMBER OF THE COMPANY CAN BE APPOINTED AS PROXY (Rule 19(1) of the Companies (Management and Administration) Rules, 2014)." } else { "AND THE PROXY NEED NOT BE A MEMBER OF THE COMPANY." }));
        n.push("Corporate Members intending to send their authorised representatives to attend the meeting are requested to send a certified copy of the Board resolution authorising them to attend and vote on their behalf, under section 113 of the Companies Act, 2013 (\"the Act\").".into());
        n.push("Members, proxies and authorised representatives are requested to bring the attendance slip, duly completed and signed, to the meeting. The proxy form, the attendance slip and the route to the venue are annexed to this Notice.".into());
    }
    if !special.is_empty() {
        n.push(format!(
            "The Explanatory Statement under section 102 of the Act setting out the material facts concerning the special business under Item No{} {} of this Notice is annexed.",
            if special.len() > 1 { "s." } else { "." },
            and(special)
        ));
    }
    if directors {
        n.push("The details of the Directors seeking appointment or re-appointment at this AGM are annexed to this Notice.".into());
    }
    if listed || f.may("book_closure_from").is_some() {
        n.push(format!(
            "The Register of Members and the Share Transfer Books of the Company will remain closed from {} to {} (both days inclusive) for the purpose of the AGM.",
            f.week_date("book_closure_from"),
            f.week_date("book_closure_to")
        ));
    }
    let see = if video { "electronically" } else { "at the registered office of the Company during business hours" };
    let mail = f.may_text("company_email").map(|m| format!(" Members may write to {m}.")).unwrap_or_default();
    n.push(format!("The Register of Directors and Key Managerial Personnel and their shareholding maintained under section 170 of the Act, the Register of Contracts or Arrangements in which Directors are interested maintained under section 189 of the Act, and the documents referred to in this Notice will be available for inspection by the Members {see} up to the date of the AGM. The two registers will also be open during the AGM.{mail}"));
    let site = f.may_text("company_website");
    let evote = if listed { Ok(true) } else { f.need("evoting_offered").map(|v| *v == Value::Bool(true)) };
    match evote {
        Ok(false) => {}
        Err(gap) => n.push(gap),
        Ok(true) => {
            let agency = f.text("evoting_agency");
            n.push(format!("In compliance with section 108 of the Act read with Rule 20 of the Companies (Management and Administration) Rules, 2014{}, the Company is providing the facility of remote e-voting to its Members through {agency}. The remote e-voting period begins on {} at {} (IST) and ends on {} at 5:00 p.m. (IST), after which the remote e-voting module shall be disabled. A person whose name is recorded in the Register of Members or in the register of beneficial owners maintained by the depositories as on the cut-off date, {}, alone shall be entitled to vote, and voting rights shall be in proportion to the shares held on that date. The e-voting event number is {}.", if listed { lodr } else { "" }, f.week_date("evoting_from"), f.text("evoting_start_time"), f.week_date("evoting_to"), f.week_date("cutoff_date"), f.phrase("evsn")));
            n.push(format!("How to vote electronically: {}", lines(&f.text("evoting_process")).join(" ")));
            n.push(format!("Members who have cast their vote by remote e-voting may attend the AGM but shall not be entitled to vote again. Members attending the AGM who have not cast their vote by remote e-voting shall be able to vote {}.", if video { "through the e-voting system during the AGM" } else { "at the AGM" }));
            let on_site = site.as_ref().map(|s| format!(" ({s})")).unwrap_or_default();
            n.push(format!("{} has been appointed by the Board as the Scrutinizer. Not later than three days from the conclusion of the AGM the Scrutinizer shall make a consolidated report of the total votes cast in favour or against, to the Chairman or a person authorised by the Chairman in writing, who shall forthwith declare the results. The results, along with the Scrutinizer's report, shall be placed on the Company's website{on_site} and on the website of {agency}{}.", f.text("scrutinizer"), if listed { " and communicated to the stock exchanges where the shares of the Company are listed" } else { "" }));
        }
    }
    if video {
        let on_site = site.map(|s| format!(" and are available on the Company's website ({s})")).unwrap_or_default();
        n.push(format!("The Notice and the Annual Report are being sent only by electronic mode to Members whose e-mail addresses are registered with the Company or the depositories{on_site}."));
    }
    if listed {
        n.push(format!("Members holding shares in physical form are advised to dematerialise them. Requests for transfer, transmission and transposition of securities are processed only in dematerialised form under Regulation 40 of the SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015. Members may contact the Company or its Registrar and Share Transfer Agent, {}, for assistance.", f.text("rta_name")));
        n.push("Members holding shares in physical form are requested to furnish their PAN, KYC details, bank details and nomination to the Registrar and Share Transfer Agent in the forms prescribed by SEBI. Members holding shares in electronic form should update these details with their Depository Participants.".into());
        n.push("Members who have not registered their e-mail addresses are requested to register them with their Depository Participants (electronic holdings) or the Registrar and Share Transfer Agent (physical holdings) to receive communications electronically.".into());
    }
    n.extend(lines(&f.may_text("additional_notes").unwrap_or_default()));
    n.extend(crate::decide::explained(f, "notice"));
    n.push(format!("Subject to receipt of the requisite number of votes, the resolutions shall be deemed to be passed on the date of the AGM, {}.", f.week_date("agm_date")));
    n
}
