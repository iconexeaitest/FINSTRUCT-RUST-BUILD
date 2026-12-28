use super::*;
use finstruct_reports::doc::{own_key, Block, Doc};
use finstruct_reports::format::{against, compare, extra_key, found_in, from_own, kept, rules, split, standards, Chosen, Fields, Spec};
use finstruct_reports::read_docx::{read, Piece};
use finstruct_reports::{build_with, standard};
use std::io::Write;

const OPINIONS: [&str; 5] = ["", "unmodified", "qualified", "adverse", "disclaimer"];

/// Every report of every entity, with and without answers, under every opinion.
fn all(mut f: impl FnMut(&str, &Given, &str)) {
    for (entity, format, file) in ENTITIES {
        let b = books(format, file);
        let p = pack_of(&b);
        for (name, a) in [("none", Answers::new()), ("full", full(&day)), ("listed", listed())] {
            for o in OPINIONS {
                let d = decision(o);
                let g = given(&b, &p, entity, &a, (!o.is_empty()).then_some(&d));
                for (kind, _) in KINDS {
                    f(&format!("{entity} {file} {name} {o} {kind}"), &g, kind);
                }
            }
        }
    }
}

fn print(t: &str) -> String {
    own_key("x", t).split_off(6)
}

/// Keys in order of the alphabet: the order serde_json keeps depends on what else is built with it.
fn sorted(v: serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(m) => {
            let m: BTreeMap<String, serde_json::Value> = m.into_iter().map(|(k, v)| (k, sorted(v))).collect();
            serde_json::Value::Object(m.into_iter().collect())
        }
        serde_json::Value::Array(a) => a.into_iter().map(sorted).collect(),
        v => v,
    }
}

/// Every wording that differs from version 3, with the finding of the score that asked for it: the finding, for a
/// section 8 company alone, now, before. A new one is added here by name; the prints are never taken again.
const REWORDED: [(&str, bool, &str, &str); 10] = [
    ("R7 name of the statement", true, "the Income and Expenditure Account", "the Statement of Profit and Loss"),
    ("R7 result", true, "its deficit", "its loss"),
    ("R7 result", true, "the deficit of the Company", "the loss of the Company"),
    ("R7 caption", true, "Surplus / (deficit) before finance costs, depreciation and tax", "Earnings before interest, tax, depreciation and amortisation (EBITDA)"),
    ("R7 caption", true, "Surplus / (deficit)", "Profit / (loss)"),
    (
        "R7 thanks",
        true,
        "support of the members, donors, beneficiaries, suppliers, bankers and regulatory",
        "support of the shareholders, customers, suppliers, bankers, business associates and regulatory",
    ),
    ("R7 notice", true, ", including the Statement of Profit and Loss,", ""),
    ("R1 proxy", true, "BUT ONLY ANOTHER MEMBER OF THE COMPANY CAN BE APPOINTED AS PROXY (Rule 19(1) of the Companies (Management and Administration) Rules, 2014).", "AND THE PROXY NEED NOT BE A MEMBER OF THE COMPANY."),
    (
        "R3 pay in a private company",
        false,
        "The Company is a private company and accordingly the requirements of section 197 of the Act are not applicable.",
        "In our opinion and to the best of our information and according to the explanations given to us, the remuneration paid by the Company to its directors during the year is in accordance with the provisions of section 197 read with Schedule V of the Act.",
    ),
    ("R10 cash flow", false, "the Cash Flow Statement", "the Statement of Cash Flows"),
];
/// Parts that version 3 did not have. Each is known by its first words.
const ADDED: [(&str, &str); 7] = [
    ("R8 secretarial standards", ". Compliance with secretarial standards"),
    ("R8 secretarial standards", "The Company has complied with the applicable Secretarial Standards"),
    ("R8 secretarial standards", "[Not yet answered: Complied with Secretarial Standards"),
    ("loan of a director", ". Money received from directors"),
    ("loan of a director", "Money received from a director of the Company, or from a relative"),
    ("loan of a director", "Received from, "),
    ("R1 proxy", "The Company is registered under section 8 of the Act, so each proxy"),
];
/// Questions that are new, or asked elsewhere: `None` where version 3 did not ask, else whether the answer could wait
/// and the question behind it.
type Asked = (&'static str, &'static str, Option<(bool, &'static str)>);
const QUESTIONS: [Asked; 6] = [
    ("R8 secretarial standards", "secretarial_standards", Some((true, "ibc_proceedings"))),
    ("R8 secretarial standards", "secretarial_standards_exceptions", None),
    ("loan of a director", "director_loans", None),
    ("R6 Form MR-3", "mr3_report", None),
    ("R3 pay in a private company", "managerial_remuneration", Some((false, "pending_litigation"))),
    ("R3 pay in a private company", "is_public", None),
];

/// The report as version 3 wrote it: each named difference is taken back, and counted.
fn as_before(r: &mut Report, entity: &str, kind: &str, used: &mut BTreeSet<&'static str>) {
    let mut old = |t: &mut String| {
        for (why, only, now, was) in REWORDED {
            if (!only || entity == "SECTION8") && t.contains(now) {
                *t = t.replace(now, was);
                used.insert(why);
            }
        }
    };
    for o in &mut r.doc.own {
        old(&mut o.standard);
    }
    for b in &mut r.doc.blocks {
        match b {
            Block::Para { text, .. } | Block::Item { text, .. } => old(text),
            Block::Table { rows, .. } => rows.iter_mut().flatten().for_each(&mut old),
            _ => {}
        }
    }
    // The page for Form MR-3 goes with everything on it.
    let blocks = &mut r.doc.blocks;
    if let Some(at) = blocks.iter().position(|b| matches!(b, Block::Title { text, .. } if text.contains("Form MR-3"))) {
        let end = blocks[at..].iter().position(|b| matches!(b, Block::Break)).map_or(blocks.len(), |n| at + n);
        blocks.drain(at - 1..end);
        used.insert("R6 Form MR-3");
    }
    // What the director answered stands right behind the table of the loans.
    if let Some(at) = blocks.iter().position(|b| matches!(b, Block::Table { head, .. } if head[0].starts_with("Received from, "))) {
        blocks.remove(at + 1);
    }
    blocks.retain(|b| {
        let first = match b {
            Block::Para { text, .. } | Block::Heading { text, .. } => text.trim_start_matches(|c: char| c.is_ascii_digit()),
            Block::Table { head, .. } => &head[0],
            _ => return true,
        };
        let new = ADDED.iter().find(|(_, t)| first.starts_with(t));
        used.extend(new.map(|x| x.0));
        new.is_none()
    });
    let mut no = 0;
    for b in blocks.iter_mut().filter(|_| kind == "board") {
        if let Block::Heading { level: 1, text } = b {
            if let Some((n, rest)) = text.split_once(". ").filter(|x| x.0.parse::<u32>().is_ok()) {
                no += 1;
                assert!(n.parse::<u32>().unwrap() >= no);
                *text = format!("{no}. {rest}");
            }
        }
    }
    let company = matches!(entity, "COMPANY" | "SECTION8");
    for (why, key, before) in QUESTIONS.into_iter().filter(|_| company) {
        // Where version 3 asked it too, it stands among the questions on the entity, at the top.
        if key == "is_public" && (kind != "auditor" || r.asked.iter().position(|a| a.0 == key).is_some_and(|i| i < 6)) {
            continue;
        }
        let n = r.asked.len();
        r.asked.retain(|a| a.0 != key);
        if n != r.asked.len() {
            used.insert(why);
        }
        if let Some((may, at)) = before.and_then(|(may, next)| Some((may, r.asked.iter().position(|a| a.0 == next)?))) {
            r.asked.insert(at, (key.into(), may));
        }
        if key != "managerial_remuneration" {
            r.gaps.retain(|g| g.key.as_deref() != Some(key));
        }
    }
}

/// The prints were taken from version 3, before formats were there. What the score of version 4 changed is named above;
/// every other letter is the same.
#[test]
fn without_a_format_every_report_is_that_of_version_3() {
    let (mut now, mut used) = (BTreeMap::new(), BTreeSet::new());
    all(|name, g, kind| {
        let mut own = g.answers.clone();
        let mut r = build(g, kind).unwrap();
        // One paragraph in own words, as version 3 keeps it.
        if let Some(t) = r.doc.blocks.iter().find_map(|b| if let Block::Para { text, .. } = b { Some(text) } else { None }) {
            own.insert(own_key(kind, t), json!("Own words."));
        }
        let mut o = build(&Given { answers: &own, ..*g }, kind).unwrap();
        as_before(&mut r, g.entity, kind, &mut used);
        as_before(&mut o, g.entity, kind, &mut used);
        let say = |r: &Report| format!("{}{}{}{:?}", sorted(json!(r.doc.blocks)), sorted(json!(r.doc.own)), sorted(json!(r.gaps)), r.asked);
        now.insert(name.to_string(), print(&(say(&r) + &say(&o))));
    });
    let file = format!("{}/../../tests/data/reports/v3_prints.json", env!("CARGO_MANIFEST_DIR"));
    let saved: BTreeMap<String, String> = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(saved.len(), 9 * 3 * 5 * 3);
    let other: Vec<_> = saved.iter().filter(|(k, v)| now[*k] != **v).map(|x| x.0).collect();
    assert!(other.is_empty(), "{} reports say something else than in version 3: {other:#?}", other.len());
    // A difference that no report shows any more is taken off the list.
    let named: BTreeSet<&str> = REWORDED.iter().map(|x| x.0).chain(ADDED.map(|x| x.0)).chain(QUESTIONS.map(|x| x.0)).collect();
    assert_eq!(used, named);
}

fn word(doc: &Doc) -> Vec<u8> {
    docx(doc, "Report", "Test & Co <Limited>", Some("DRAFT")).unwrap()
}
fn pieces(doc: &Doc) -> Vec<Piece> {
    read("report.docx", &word(doc)).unwrap().pieces
}
/// A Word file with this body, as another program would write it.
fn raw(body: &str, before: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    z.write_all(format!(r#"<?xml version="1.0"?>{before}<w:document xmlns:w="{w}"><w:body>{body}</w:body></w:document>"#).as_bytes()).unwrap();
    z.finish().unwrap().into_inner()
}
fn lines_of(text: &str) -> Vec<Piece> {
    text.lines().map(|l| Piece { head: l.starts_with('#'), text: l.trim_start_matches('#').into() }).collect()
}
fn chosen(spec: &Spec) -> Chosen {
    Chosen { code: "own1".into(), spec: spec.clone() }
}
/// Changes words in every paragraph that is the program's, the way an office would.
fn reworded(doc: &Doc) -> Doc {
    let mut d = doc.clone();
    for b in &mut d.blocks {
        if let Block::Para { text, .. } | Block::Item { text, .. } = b {
            for (a, b) in [
                ("We have ", "We, the auditors, have "),
                ("In our opinion", "In our considered opinion"),
                ("The Company has", "The Company, on our enquiry, has"),
                ("Your Directors", "The Directors of your Company"),
            ] {
                *text = text.replace(a, b);
            }
        }
    }
    d
}

#[test]
fn our_own_word_file_read_back_changes_nothing() {
    let mut seen = 0;
    all(|name, g, kind| {
        let doc = standard(g, kind).unwrap();
        if doc.blocks.is_empty() {
            return;
        }
        let f = Fields::of(g);
        let s = compare(kind, pieces(&doc), &doc, &f, &f);
        assert!(s.items.is_empty(), "{name}: {:#?}", s.items);
        assert!(s.extras.is_empty(), "{name}: {:#?}", s.extras);
        assert!(s.warnings.is_empty() && s.same.len() > 5, "{name}: {:?} {}", s.warnings, s.same.len());
        seen += 1;
    });
    assert!(seen > 200, "{seen}");
}

/// Every paragraph of the program passes its own checks, so a stop is always about the person's words.
#[test]
fn the_programs_own_words_have_nothing_against_them() {
    let mut keys = BTreeSet::new();
    all(|name, g, kind| {
        let (doc, f) = (standard(g, kind).unwrap(), Fields::of(g));
        for s in standards(kind, &doc, &f).iter().filter(|s| !s.answer) {
            let a = against(&s.split.pattern, Some(&s.split), &f);
            assert!(a.stops.is_empty() && a.asks.is_empty(), "{name}: {:?}\n{}", a, s.split.pattern);
            assert!(!s.split.pattern.contains("2026") && !s.split.pattern.contains("Test & Co"), "{name}: {}", s.split.pattern);
            keys.insert(s.key.clone());
        }
    });
    assert!(keys.len() > 250, "{}", keys.len());
}

#[test]
fn last_years_name_date_and_amount_never_come_in() {
    for (entity, format, file) in ENTITIES {
        let (now, mut old) = (books(format, file), books(format, file));
        old.company = "Purana Udyog Private Limited".into();
        old.year_end = 2025;
        let (pack, pack_old) = (pack_of(&now), pack_of(&old));
        let a = listed();
        let mut b: Answers = serde_json::from_str(&json!(a).to_string().replace("2026-", "2025-").replace("Words of", "Old facts of")).unwrap();
        b.insert("agm_number".into(), json!(16));
        b.insert("csr_spent".into(), json!(777_700_000));
        let d = decision("unmodified");
        let (g, h) = (given(&now, &pack, entity, &a, Some(&d)), given(&old, &pack_old, entity, &b, Some(&d)));
        for (kind, _) in KINDS {
            let doc = standard(&g, kind).unwrap();
            if doc.blocks.is_empty() {
                continue;
            }
            let file = pieces(&reworded(&standard(&h, kind).unwrap()));
            // The file says whose it is and for which year. Last year's answers are in the program or are not.
            for known in [false, true] {
                let (names, year) = found_in(&file);
                assert_eq!(year, Some(2025), "{entity} {kind}");
                assert!(kind == "board" || names.iter().any(|n| n == "Purana Udyog Private Limited"), "{entity} {kind}: {names:?}");
                let mut f = Fields::of(&g);
                f.company = [f.company, vec!["Purana Udyog Private Limited".into()]].concat();
                f.year_end = 2025;
                if known {
                    f.add_answers(&b);
                }
                let mut s = compare(kind, file.clone(), &doc, &f, &Fields::of(&g));
                // The notice has none of the sentences that the test words in another way.
                assert_eq!(kind != "notice", s.items.iter().any(|i| i.used), "{entity} {kind}: {:#?}", s.items);
                // Whatever may be used is used, extras too.
                for e in &mut s.extras {
                    e.used = against(&e.words, None, &Fields::of(&g)).stops.is_empty();
                }
                let mut a = a.clone();
                s.extras.iter().for_each(|e| drop(a.insert(extra_key("own1", &e.id), json!("true"))));
                let r = build_with(&Given { answers: &a, ..g }, kind, Some(&chosen(&s))).unwrap();
                let t = text(&r);
                assert!(kind == "notice" || !r.doc.formed.is_empty());
                for old in ["Purana", "2025-05-16", "16 May 2025", "9 September 2025", "77.77", "16th", "31 March 2024"] {
                    assert!(!t.contains(old), "{entity} {kind} {known}: {old} in {}", t.lines().find(|l| l.contains(old)).unwrap());
                }
                if known {
                    assert!(!t.contains("Old facts"), "{entity} {kind}: {}", t.lines().find(|l| l.contains("Old facts")).unwrap());
                }
            }
        }
    }
}

fn company() -> (Books, Pack) {
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    (b, p)
}

#[test]
fn a_not_is_never_matched_to_its_opposite() {
    let (b, p) = company();
    let (a, d) = (full(&day), decision("unmodified"));
    let g = given(&b, &p, "COMPANY", &a, Some(&d));
    let doc = standard(&g, "auditor").unwrap();
    let f = Fields::of(&g);
    let mut tried = 0;
    for (from, to) in [
        ("does not have any pending", "has pending"),
        ("proper books of account as required by law have been kept", "proper books of account as required by law have not been kept"),
        ("none of the directors is disqualified", "the directors are disqualified"),
        ("give a true and fair view in conformity", "give, except for the matter below, a true and fair view in conformity"),
        ("There has been no delay", "There has been a delay"),
        ("There were no amounts which were required", "There were amounts which were required"),
    ] {
        let mut file = doc.clone();
        let mut hit = false;
        for b in &mut file.blocks {
            if let Block::Para { text, .. } | Block::Item { text, .. } = b {
                hit |= text.contains(from);
                *text = text.replace(from, to);
            }
        }
        if !hit {
            continue;
        }
        tried += 1;
        let s = compare("auditor", pieces(&file), &doc, &f, &f);
        assert_eq!(s.items.len(), 1, "{to}: {:#?}", s.items);
        assert!(!s.items[0].used, "{to}");
        let r = build_with(&g, "auditor", Some(&chosen(&s))).unwrap();
        assert!(text(&r).contains(from) && r.doc.formed.is_empty());
    }
    assert!(tried >= 4, "{tried}");
}

#[test]
fn another_opinion_brings_the_programs_words_back() {
    let (b, p) = company();
    let a = full(&day);
    let (clean, bad) = (decision("unmodified"), decision("qualified"));
    let g = given(&b, &p, "COMPANY", &a, Some(&clean));
    let (doc, f) = (standard(&g, "auditor").unwrap(), Fields::of(&g));
    let s = compare("auditor", pieces(&reworded(&doc)), &doc, &f, &f);
    let own = text(&build_with(&g, "auditor", Some(&chosen(&s))).unwrap());
    assert!(own.contains("In our considered opinion and to the best"));
    let q = given(&b, &p, "COMPANY", &a, Some(&bad));
    let t = text(&build_with(&q, "auditor", Some(&chosen(&s))).unwrap());
    assert!(t.contains("In our opinion and to the best of our information and according to the explanations given to us, except for the effects"), "{t}");
    assert!(!t.contains("In our considered opinion and to the best of our information and according to the explanations given to us, the aforesaid"));
    // A person's words for this year alone come before the format.
    let r = build_with(&g, "auditor", Some(&chosen(&s))).unwrap();
    let o = &r.doc.formed[0];
    let mut a = a.clone();
    a.insert(own_key("auditor", &o.standard), json!("This year only."));
    let r2 = build_with(&Given { answers: &a, ..g }, "auditor", Some(&chosen(&s))).unwrap();
    assert_eq!((r2.doc.own.len(), r2.doc.formed.len()), (1, r.doc.formed.len() - 1));
    assert!(text(&r2).contains("This year only."));
}

#[test]
fn an_extra_paragraph_waits_for_its_answer_and_stands_in_its_place() {
    let (b, p) = company();
    let (a, d) = (full(&day), decision("unmodified"));
    let g = given(&b, &p, "COMPANY", &a, Some(&d));
    let (doc, f) = (standard(&g, "auditor").unwrap(), Fields::of(&g));
    let mut file = pieces(&doc);
    let at = file.iter().position(|p| p.text.starts_with("We conducted our audit")).unwrap();
    file.insert(at + 1, Piece { head: false, text: "Our team visited every factory of the Company during the audit.".into() });
    let mut s = compare("auditor", file, &doc, &f, &f);
    assert_eq!((s.items.len(), s.extras.len()), (0, 1), "{s:#?}");
    assert!(!s.extras[0].used, "an extra is taken only by a person");
    s.extras[0].used = true;
    let of = |v: Option<&str>| {
        let mut a = a.clone();
        v.map(|v| a.insert(extra_key("own1", &s.extras[0].id), json!(v)));
        let r = build_with(&Given { answers: &a, ..g }, "auditor", Some(&chosen(&s))).unwrap();
        (text(&r), r.gaps.len(), r.doc)
    };
    // The invented answer on key audit matters leaves one question open.
    let base = build(&g, "auditor").unwrap().gaps.len();
    let (t, gaps, _) = of(None);
    assert!(gaps == base + 1 && t.contains("[Not yet answered: Is this paragraph of your format true this year?"));
    let (t, gaps, d) = of(Some("true"));
    assert_eq!(gaps, base);
    let l: Vec<&str> = t.lines().collect();
    let i = l.iter().position(|l| l.starts_with("Our team visited")).unwrap();
    assert!(l[i - 1].starts_with("We conducted our audit"), "{}", l[i - 1]);
    assert!(matches!(&d.blocks[d.formed[0].block], Block::Para { text, .. } if text.starts_with("Our team")));
    let (t, gaps, _) = of(Some("out"));
    assert!(gaps == base && !t.contains("Our team visited") && t == doc.text());
}

/// A heading of the file is printed with its paragraph, so it brings in words only, as the paragraph does.
#[test]
fn a_heading_of_the_file_brings_in_no_name_or_date() {
    let (b, p) = company();
    let (a, d) = (full(&day), decision("unmodified"));
    let g = given(&b, &p, "COMPANY", &a, Some(&d));
    let (doc, f) = (standard(&g, "auditor").unwrap(), Fields::of(&g));
    let mut read = f.clone();
    read.company.push("Purana Udyog Private Limited".into());
    read.year_end = 2025;
    let at = pieces(&doc).iter().position(|p| p.text.starts_with("We conducted our audit")).unwrap();
    for (head, want) in [
        ("Visits to factories", Some("Visits to factories")),
        ("Visits to factories of Purana Udyog Private Limited", Some("Visits to factories of {company}")),
        ("Visits with Mr. Rao during 14 May 2024", None),
    ] {
        let mut file = pieces(&doc);
        file.insert(at + 1, Piece { head: false, text: "Our team visited every factory of the Company during the audit.".into() });
        file.insert(at + 1, Piece { head: true, text: head.into() });
        let mut s = compare("auditor", file, &doc, &read, &f);
        assert_eq!((s.extras.len(), s.extras[0].under.as_str()), (1, want.unwrap_or("")), "{head}");
        s.extras[0].used = true;
        let mut a = a.clone();
        a.insert(extra_key("own1", &s.extras[0].id), json!("true"));
        let t = text(&build_with(&Given { answers: &a, ..g }, "auditor", Some(&chosen(&s))).unwrap());
        assert!(t.contains("Our team visited") && !["Purana", "Rao", "{company}"].iter().any(|w| t.contains(w)), "{head}");
        assert_eq!(t.contains("Visits to factories"), want.is_some(), "{head}");
    }
}

#[test]
fn a_figure_a_name_or_an_old_phrase_stops_a_wording() {
    let (b, p) = company();
    let (a, d) = (full(&day), decision("unmodified"));
    let g = given(&b, &p, "COMPANY", &a, Some(&d));
    let (doc, f) = (standard(&g, "auditor").unwrap(), Fields::of(&g));
    let all = standards("auditor", &doc, &f);
    let std = all.iter().find(|s| s.text.contains("Our objectives are to obtain")).unwrap();
    let stops = |t: &str| !against(&format!("{} {t}", std.split.pattern), Some(&std.split), &f).stops.is_empty();
    for bad in [
        "The loss was 45 per cent.",
        "Turnover rose to ₹ 12.40 crore.",
        "This was so on 31 March 2024.",
        "Refer Note 12.",
        "Mr. B. Kumar was met.",
        "Sunrise Traders Ltd was visited.",
        "We counted 240 bags.",
        "As required by the Companies (Auditor's Report) Order, 2016.",
        "On ____ we met.",
        "Test & Co <Limited> agreed.",
        "See {date 3}.",
        "The members, 25 directors in all.",
        "FY 2023-24 was better.",
    ] {
        assert!(stops(bad), "{bad}");
    }
    for good in [
        "See section 143(10) and sections 177 and 188 of the Act.",
        "SA 700 (Revised) and SA 701 apply.",
        "See Rule 11(g) of the Companies (Audit and Auditors) Rules, 2014.",
        "The Order means the Companies (Auditor's Report) Order, 2020.",
        "It is limited to {company} at {year end}.",
        "Limited Liability Partnerships are not covered by paragraphs 3 and 4 of the Order.",
    ] {
        assert!(!stops(good), "{good}: {:?}", against(good, None, &f).stops);
    }
}

#[test]
fn an_older_layout_and_older_words_are_named() {
    let (b, p) = company();
    let (a, d) = (full(&day), decision("unmodified"));
    let g = given(&b, &p, "COMPANY", &a, Some(&d));
    let (doc, f) = (standard(&g, "auditor").unwrap(), Fields::of(&g));
    // Invented words in the order that was usual before SA 700 (Revised).
    let file = lines_of("#INDEPENDENT AUDITOR'S REPORT\nTo the Members of ABC PRIVATE LIMITED\n#Management's Responsibility for the Financial Statements\nThe Board of Directors of the Company answers for these financial statements and for the records behind them.\n#Auditor's Responsibility\nIt is for us to give an opinion on these financial statements after our audit of them.\n#Opinion\nIn our opinion and to the best of our information and according to the explanations given to us, the financial statements give the information required by the Act and give a true and fair view of the state of affairs of the Company as at 31st March, 2024 and of its profit for the year ended on that date.\n#Report on Other Legal and Regulatory Requirements\nAs required by the Companies (Auditor's Report) Order, 2016 (\"the Order\") issued by the Central Government of India in terms of section 143(11) of the Act, we give in the Annexure a statement on the matters specified in paragraphs 3 and 4 of the Order.\nFor XYZ & Co\nChartered Accountants\nPlace: Pune");
    let (names, year) = found_in(&file);
    assert_eq!((names, year), (vec!["ABC PRIVATE LIMITED".to_string()], Some(2024)));
    let read = Fields { company: vec![f.company[0].clone(), "ABC PRIVATE LIMITED".into()], year_end: 2024, ..f.clone() };
    let s = compare("auditor", file, &doc, &read, &f);
    assert!(s.warnings[0].contains("SA 700"), "{:?}", s.warnings);
    let old = s.items.iter().find(|i| i.words.contains("2016")).unwrap();
    assert!(!old.used && against(&old.words, Some(&kept(&old.standard, None)), &f).old);
    assert!(!s.items.iter().any(|i| i.words.contains("XYZ")) && !s.extras.iter().any(|e| e.words.contains("XYZ") || e.words.contains("Pune")));
}

#[test]
fn own_words_of_last_year_become_a_format() {
    let (b, p) = company();
    let (mut a, d) = (full(&day), decision("unmodified"));
    let mut old = books(Format::Div1, "formats/div1_two_years.csv");
    old.year_end = 2025;
    let first = given(&old, &p, "COMPANY", &a, Some(&d));
    let t = standard(&first, "auditor")
        .unwrap()
        .blocks
        .iter()
        .find_map(|b| if let Block::Para { text, .. } = b { text.starts_with("We have audited").then(|| text.clone()) } else { None })
        .unwrap();
    let a_now = a.clone();
    a.insert(own_key("auditor", &t), json!(t.replace("We have audited", "We examined and audited")));
    let first = given(&old, &p, "COMPANY", &a, Some(&d));
    let r = build(&first, "auditor").unwrap();
    let s = from_own("auditor", &r.doc, &Fields::of(&first));
    assert!(s.items.len() == 1 && s.items[0].used && s.items[0].words.contains("{year end}"), "{s:#?}");
    let g = given(&b, &p, "COMPANY", &a_now, Some(&d));
    let now = text(&build_with(&g, "auditor", Some(&chosen(&s))).unwrap());
    assert!(now.contains("We examined and audited") && now.contains("as at 31 March 2026") && !now.contains("31 March 2025"));
}

#[test]
fn a_broken_or_swollen_file_is_refused() {
    let p = |t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>");
    let ok = read("a.docx", &raw(&format!("{}<w:p><w:del><w:r><w:t>gone</w:t></w:r></w:del><w:ins><w:r><w:t>kept &amp; well</w:t></w:r></w:ins><w:r><w:instrText>PAGE</w:instrText></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t></w:r></w:p><w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>", p("One"), p("In a table")), "")).unwrap();
    assert_eq!(ok.pieces.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["One", "kept & well"]);
    assert_eq!(ok.tables, ["In a table"]);
    let body = p("x");
    for (name, bytes) in [
        ("a.doc", raw(&body, "")),
        ("a.docm", raw(&body, "")),
        ("a.docx", b"not a zip".to_vec()),
        ("a.docx", raw(&body, "")[..60].to_vec()),
        ("a.docx", raw(&body, r#"<!DOCTYPE w [<!ENTITY a "aaaa">]>"#)),
        ("a.docx", raw("<w:p><w:r><w:t>&a;</w:t></w:r></w:p>", "")),
        ("a.docx", raw("<w:p><w:r><w:t>open", "")),
        ("a.docx", raw("", "")),
        ("a.docx", raw(&p(&"x".repeat(21 * 1024 * 1024)), "")),
        ("a.docx", raw(&p("y").repeat(5001), "")),
        ("a.docx", raw(&"<w:sdt>".repeat(400), "")),
        ("a.docx", vec![0; 10 * 1024 * 1024 + 1]),
    ] {
        assert!(read(name, &bytes).is_err(), "{name} {}", bytes.len());
    }
}

#[test]
fn a_long_row_of_weekdays_is_read_to_its_end() {
    let f = Fields { company: vec!["A B Limited".into()], year_end: 2026, answers: vec![] };
    assert_eq!(split(&"Monday ".repeat(200_000), &f).pattern.len(), 1_400_000);
    assert_eq!(split("Met on Monday, 4 May 2026", &f).pattern, "Met on {date 1}");
}

#[test]
fn a_report_signed_in_version_3_still_opens() {
    let d: Doc = serde_json::from_value(json!({"blocks": [{"is": "para", "text": "Signed."}], "own": []})).unwrap();
    assert!(d.formed.is_empty());
}

#[test]
fn every_old_phrase_has_its_source() {
    let r = rules();
    assert!(r.order.url.starts_with("https://") && r.superseded.len() >= 6);
    for s in &r.superseded {
        assert!(s.url.starts_with("https://") && !s.source.is_empty() && s.phrases.iter().all(|p| *p == p.to_lowercase()), "{}", s.text);
    }
    let f = Fields { company: vec!["A B Limited".into()], year_end: 2026, answers: vec![] };
    assert_eq!(
        split("For A B LIMITED, 31st March, 2026 and March 31, 2025, FY 2025-26, note 12, ₹ 5.20 crore, four (4) times", &f).pattern,
        "For {company}, {year end} and {last year end}, FY {fy}, note {note 1}, {amount 1}, {count 1} times"
    );
}
