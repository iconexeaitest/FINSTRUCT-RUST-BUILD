"""Write facts.json: only what the Annual Report states, each with PDF page / printed folio / text line."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common as c  # noqa: E402


MISSING = []


def F(value, pattern, start=1, note=None):
    try:
        l = c.loc(pattern, start)
    except LookupError as e:
        MISSING.append(str(e))
        l = {"pdf_page": None, "printed_folio": None, "line": None}
    d = {"value": value, "pdf_page": l["pdf_page"], "printed_folio": l["printed_folio"], "text_line": l["line"]}
    if note:
        d["note"] = note
    return d


BS = {r["line"]: r for r in c.parse_face(3851, 3899)}
PL = {r["line"]: r for r in c.parse_face(3922, 3960)}
NOTES = 4685   # notes to financial statements start (PDF page 65 onward)

facts = {
    "_meta": {
        "source": "Indian Terrain Fashions Ltd, 17th Annual Report FY 2025-26 (standalone), ITFL_17th_Annual_Report.pdf/.txt",
        "page_convention": "pdf_page = PDF page ('===== PAGE n =====' marker); printed_folio = page number printed on the page; text_line = line in the .txt",
        "amount_unit": "INR crore as published unless stated",
    },
    "company": {
        "name": F("INDIAN TERRAIN FASHIONS LIMITED (Indian Terrain Fashions Limited)", r"^of Indian Terrain Fashions Limited"),
        "cin": F("L18101TN2009PLC073017", r"CIN : L18101TN2009PLC073017"),
        "registered_office": F("Survey No 549/2 & 232, Plot No.4, Thirukkachiyur & Sengundram Industrial Area, Singaperumal Koil Post, "
                               "Chengalpattu, Tamil Nadu - 603204", r"^\s*Registered Office"),
        "telephone": F("044-42279100", r"Tel : 044-42279100"),
        "website": F("www.indianterrain.com", r"www\.indianterrain\.com"),
        "financial_year_end": F("31-03-2026", r"BOARD’S REPORT", 1, "17th Annual Report; financial year ended 31st March 2026"),
        "listed": F(True, r"listed on BSE Ltd", 1, "listed on BSE Ltd and National Stock Exchange of India Ltd"),
        "business": F("Retailing branded apparel through retail stores in India; single reportable segment", r"engaged in the business of retailing",),
        "accounting_framework": F("Ind AS (Schedule III Division II); standalone; no subsidiary, associate or JV", r"does not have any subsidiary, associate or joint venture"),
        "presentation_unit": F("INR crore, rounded to nearest crore decimals as printed (2 decimals)", r"all values are rounded to the nearest"),
    },
    "capital_and_size": {
        "paid_up_equity_capital_inr": F("10,13,34,734 (5,06,67,367 equity shares of INR 2 each)", r"10,13,34,734"),
        "equity_share_capital_bs_crore": {"cy": "10.13", "py": "9.14", "pdf_page": BS[3876]["pdf_page"], "printed_folio": BS[3876]["printed_folio"], "text_line": 3876},
        "authorised_capital_crore": F("12.00 (6,00,00,000 equity shares of INR 2)", r"Authorised equity share capital", NOTES),
        "face_value_per_share_inr": F("2.00", r"Face value per equity share", NOTES),
        "shares_outstanding": F({"cy": 50667367, "py": 45718830}, r"Balance as at 31st March, 2026\s+50,667,367", NOTES),
        "turnover_revenue_from_operations_crore": {"cy": "377.67", "py": "340.60", "pdf_page": PL[3929]["pdf_page"], "printed_folio": PL[3929]["printed_folio"], "text_line": 3929},
        "borrowings_crore": {"non_current": {"cy": "0.00", "py": "1.13", "text_line": 3882, "pdf_page": 55}, "current_incl_current_maturities": {"cy": "83.60", "py": "85.04", "text_line": 3889, "pdf_page": 55},
                             "pdf_page": BS[3889]["pdf_page"], "printed_folio": BS[3889]["printed_folio"],
                             "detail": F("Cash credit SBI 59.35 + Yes Bank 23.11 + current maturities 1.14 = 83.60", r"Cash Credit from State Bank of India", NOTES)},
        "net_worth_crore": {"cy": "183.92", "py": "182.82", "pdf_page": BS[3878]["pdf_page"], "printed_folio": BS[3878]["printed_folio"], "text_line": 3878,
                            "note": "Report does not state 'net worth' as a figure; this is Total equity on the Balance Sheet (equity share capital + other equity). No separate Companies Act s.2(57) computation is given."},
        "employees_permanent": F({"31-03-2026": 263, "31-03-2025": 256}, r"strength of 263 employees"),
        "credit_rating": F("CRISIL BBB- (long term), CRISIL A3 (short term) on INR 105 crore bank facilities, re-affirmed 16-03-2026", r"CRISIL BBB"),
    },
    "auditor_and_audit_report": {
        "statutory_auditor_firm": F("SRSV & Associates, Chartered Accountants", r"For SRSV & Associates", c.find(r"^INDEPENDENT AUDITOR’S REPORT")),
        "firm_registration_no": F("015041S", r"F\.R\. No\. 015041S"),
        "signing_partner": F("V. Rajeswaran, Membership No. 020881", r"^V\. Rajeswaran"),
        "audit_report_date_and_place": F("16-05-2026, Chennai", r"Date: 16th May 2026"),
        "udin": F("26020881VICNXJ1953", r"UDIN No\.: 26020881VICNXJ1953"),
        "appointment": F("Second and final 5-year term from 15th AGM (16-09-2024) to conclusion of 20th AGM (2029)", r"were appointed as the\s*$|second and final term"),
        "opinion_type": F("Unmodified (true and fair view; no qualification, reservation or adverse remark)", r"give a true and fair view in conformity",
                          c.find(r"^INDEPENDENT AUDITOR’S REPORT"), "Board's Report (printed folio 15, PDF page 20) also states the report has no qualification, reservation or adverse remark (text line 1522)"),
        "emphasis_of_matter_or_going_concern_para": F("None in the report; CARO 3(xix): no material uncertainty on meeting liabilities within one year", r"material uncertainty exists as on the date"),
        "key_audit_matters": [
            F("A) Contingent liability - assessment of provisions for taxation, litigations and claims (INR 12.18 crore; Note 40)", r"^A\) Contingent Liability"),
            F("B) Existence and impairment of trade receivables (INR 247.51 crore good and unsecured; Note 7)", r"^B\) Existence and impairment"),
            F("C) Inventory (carrying value, provisions for obsolete and surplus items)", r"^C\) Inventory"),
            F("D) Adoption of Ind AS 116 - Leases (Note 2A)", r"^D\) Adoption of IND AS 116"),
        ],
        "caro_2020_remarks": [
            F("(i) PPE and intangibles: proper records; phased verification over three years, no discrepancies; title deeds in company name; no revaluation", r"^i\.  In respect of the Company’s Property"),
            F("(ii)(a) Inventory verified by management, no discrepancy of 10% or more", r"^ii\. \(a\) Physical verification"),
            F("(ii)(b) Working capital limits above INR 5 crore on current assets: quarterly returns agree with unaudited books; statement for quarter ended 31-03-2026 yet to be filed with banks (Notes 15, 44(iv))", r"quarterly returns or statements filed"),
            F("(iii)(a) Only loans to employees: INR 0.28 crore granted during year, INR 0.17 crore outstanding; no investments, guarantees or loans to companies/firms/LLPs", r"Employees Loans 0\.28 0\.17"),
            F("(iv) Sections 185 and 186 complied", r"^iv\. In our opinion and according"),
            F("(v) No deposits accepted", r"^v\. In our opinion and according to the information"),
            F("(vii)(a) Statutory dues regular; none undisputed outstanding over six months", r"^a\) According to the records of the Company and information"),
            F("(vii)(b) Disputed dues: excise INR 0.52 cr (Feb 2013); income tax AY 22-23 INR 7.33 cr, AY 23-24 INR 2.55 cr, AY 24-25 INR 1.78 cr, all before CIT(A)/JCIT(A) or Commissioner", r"^Central\s*$", 3500),
            F("(ix) No default in repayment of loans or interest; not wilful defaulter; no short-term funds used for long-term purposes", r"^defaulted in repayment of loans", 3500),
            F("(x)(b) Preferential allotment: equity shares allotted on conversion of warrants issued in previous year; ss.42 and 62 complied; funds applied for stated purpose", r"allotted fully paid up equity shares"),
            F("(xi) No fraud noticed or reported; no ADT-4 filing; no whistle-blower complaints", r"material fraud by the Company"),
            F("(xiii) Related party transactions comply with ss.177 and 188 and are disclosed", r"^xiii\."),
            F("(xiv) Internal audit system commensurate with size and nature", r"^xiv\."),
            F("(xvii) No cash losses in current year; cash losses of INR 33.34 crore in the preceding year", r"not incurred any cash losses"),
            F("(xx) Section 135 (CSR) not applicable; clause 3(xx) not applicable", r"provisions of Sec\. 135"),
            F("(xxi) No subsidiary/associate/JV; no consolidated financial statements", r"not required to prepare consolidated financial statements"),
        ],
        "internal_financial_controls_opinion": F("Unmodified: adequate internal financial controls system over financial reporting, operating effectively as at 31-03-2026 (Annexure B; report dated 16-05-2026)", r"adequate internal financial controls system over"),
        "other_reporting_143_3_and_rule_11": F("Directors' remuneration complies with s.197 / Schedule V; audit trail (edit log) operated throughout the year; no IEPF transfers; no dividend declared or paid", r"audit trail feature"),
        "secretarial_auditor": F("BP & Associates, Practising Company Secretaries (Firm Reg. No. P2015TN040200); secretarial audit report has no adverse remark; first 5-year term from 16th AGM (29-09-2025)", r"were appointed as a Secretarial Auditors"),
        "internal_auditor": F("RVKS & Associates, Chartered Accountants, Chennai", r"RVKS & Associates, Chartered Accountants, Chennai was re-appointed"),
    },
    "board_report_and_meeting": {
        "board_report_date_and_place": F("01-08-2026, Chennai (signed by Venkatesh Rajagopal, Chairman & WTD, DIN 00003625)", r"^Date: 01st August, 2026\s+Venkatesh"),
        "financial_statements_approved_and_signed": F("16-05-2026, Chennai (balance sheet signed by Board, CFO, CS and auditor)", r"^Chennai, 16th May, 2026", 3900),
        "agm_notice_date": F("01-08-2026 (signed by Sainath Sundaram, Company Secretary, M.No. F12981)", r"^Date: 01st August, 2026\s+Sainath"),
        "agm_number": F("17th Annual General Meeting", r"NOTICE OF 17th ANNUAL GENERAL MEETING"),
        "agm_date_time_mode": F("Wednesday 09-09-2026, 11:00 AM IST, through Video Conference / Other Audio-Visual Means (VC/OAVM)", r"will be held on Wednesday 09 th"),
        "agm_venue": F("No physical venue; registered office is deemed venue", r"office of the Company shall be deemed to be the venue"),
        "book_closure": F("03-09-2026 to 09-09-2026 (both days inclusive)", r"will remain\s*$|closed from 03rd September 2026"),
        "e_voting": F("Remote e-voting 04-09-2026 09:00 IST to 08-09-2026 17:00 IST; cut-off date 02-09-2026; CDSL; EVSN 260807013", r"remote e-voting period begins"),
        "ordinary_business": [
            F("Item 1: adopt audited standalone financial statements for FY ended 31-03-2026 with Board's and Auditors' reports", r"^1\. To receive, consider and adopt"),
            F("Item 2: re-appointment of Mrs. Rama Rajagopal (DIN 00003565) as director retiring by rotation", r"^2\. To appoint a Director in the place of"),
        ],
        "special_business": [
            F("Item 3 (Special Resolution): continuation of Mrs. Rama Rajagopal (DIN 00003565) as Non-Executive Non-Independent Director, incl. Reg 17(1A) SEBI LODR (age 75+ during tenure; continuation w.e.f. 10-11-2026 per explanatory statement)", r"^3\. Continuation of appointment of Mrs"),
        ],
        "board_meetings_held": F("4 meetings: 27-05-2025, 12-08-2025, 10-11-2025, 05-02-2026", r"four \(4\) meetings of the Board"),
    },
    "directors_and_kmp": {
        "board_as_listed": F([
            "Mr. Venkatesh Rajagopal - Chairman & Whole Time Director (DIN 00003625 per signature block)",
            "Mrs. Rama Rajagopal - Non-Executive & Non-Independent Director (DIN 00003565)",
            "Mr. Charath Ram Narsimhan - Managing Director & CEO (DIN 06497859)",
            "Mr. Tarique Ansari - Independent Director",
            "Mrs. Nidhi Reddy - Independent Director",
            "Mr. Suresh Jandhyala - Independent Director, appointed w.e.f. 21-04-2026 (DIN 10664467)"], r"Board of Directors\s*$"),
        "changes_during_year": F("Demise of Mr. P S Raghavan (Independent Director, DIN 07812320) on 24-11-2025", r"Demise of Mr\. P S Raghavan"),
        "reappointments_approved_by_postal_ballot": F("Venkatesh Rajagopal (Executive Chairman & WTD) and Charath Ram Narsimhan (MD & CEO), each 3 years w.e.f. 08-08-2026; results 29-05-2026", r"re-appointment of Mr\. Venkatesh"),
        "kmp": F(["Venkatesh Rajagopal - Chairman & WTD", "Charath Ram Narsimhan - MD & CEO", "Sheikh Sahenawaz - CFO", "Sainath Sundaram - Company Secretary & Compliance Officer"],
                 r"are the Key\s*$|Key Managerial Personnel \(KMP\)"),
        "managerial_remuneration_ratio": F("Venkatesh Rajagopal 14:1; Charath Ram Narsimhan 11:1 to median employee remuneration; median remuneration up 16.08%", r"Mr\. Venkatesh Rajagopal Chairman and"),
    },
    "csr": {
        "applicability": F("Not applicable for FY 2025-26 (company does not meet s.135 thresholds); required spend nil; spent nil", r"provisions of Section 135 of the Companies Act, 2013 relating to Corporate Social", NOTES),
        "amount": F({"required": 0, "spent": 0, "shortfall": 0}, r"Amount required to be spent during the year", NOTES),
        "committee_note": F("A CSR Committee exists (Chairperson Mrs. Rama Rajagopal; members Nidhi Reddy, Venkatesh Rajagopal, Charath Ram Narsimhan) although note 29 says no committee is required; Annexure II says CSR spend not applicable", r"CSR\) Committee is already in place"),
    },
    "dividend": {
        "declared_or_recommended": F("No dividend recommended or paid for FY 2025-26; no unclaimed dividend transferred to IEPF", r"has not recommended"),
    },
    "related_parties_note_38": {
        "related_parties": F("KMP/directors, Celebrity Fashions Ltd (enterprise under control or significant influence of KMP relatives), ITFL Employees Gratuity Fund", r"^38\. Related party transactions", NOTES),
        "transactions_crore": F({"managerial_remuneration_short_term": {"cy": "2.44", "py": "2.32"}, "sitting_fees": {"cy": "0.18", "py": "0.21"},
                                  "purchases_and_washing_charges_from_celebrity_fashions": {"cy": "3.74", "py": "14.54"}}, r"Short term Employee Benefits", NOTES),
        "balances_crore": F({"payable_managerial_remuneration": {"cy": "0.25", "py": "0.29"}, "trade_payable_celebrity_fashions": {"cy": "2.54", "py": "4.48"}}, r"Payable as Managerial Remuneration", NOTES),
        "board_report_statement": F("All RPTs in ordinary course and at arm's length, approved by Audit Committee; none material; AOC-2 not applicable", r"Hence, the disclosure of related party transactions in"),
    },
    "contingent_liabilities_note_40": {
        "items_crore": F({
            "Excise duty / service tax credit demand (Commissionerate of Central Excise)": {"cy": "0.52", "py": "0.52"},
            "Income tax demand AY 2022-23 (appeal before CIT(A))": {"cy": "7.33", "py": "7.33"},
            "Income tax demand AY 2023-24 (appeal before CIT(A))": {"cy": "2.55", "py": "2.55"},
            "Income tax demand AY 2024-25 (order 17-03-2026)": {"cy": "1.78", "py": "0.00"}}, r"^40\. Contingent liabilities", NOTES),
        "total_crore": {"cy": "12.18", "py": "10.40", "note": "Arithmetic sum of the four items; KAM A also quotes INR 12.18 crore. No provision made (Note 40)."},
    },
    "financial_statement_facts": {
        "eps_basic_diluted_inr": {"cy": "(0.98) / (0.98)", "py": "(9.48) / (9.48)", "pdf_page": PL[3959]["pdf_page"], "text_line": 3959},
        "exceptional_item": F("INR 0.58 crore one-time additional gratuity liability on new labour codes (Note 42)", r"^42\. Exceptional Items", NOTES),
        "going_concern_and_current_ratio": F("Current ratio 1.77 (PY 1.72); debt-equity 0.45 (PY 0.47)", r"^Current ratio \(in times\)", NOTES),
        "warrants": F("49,48,537 warrants at INR 50.52 (INR 25.00 crore) converted to equity shares 2025-26; INR 18.70 crore received in 2024-25, INR 6.30 crore balance in 2025-26", r"Conversion of Warrants into Shares", NOTES),
    },
    "source_inconsistencies_flagged": [
        F("Board's Report names Mr. Venkatesh Rajagopal with DIN 10664467 (same DIN given for Mr. Suresh Jandhyala); his DIN is 00003625 on the signature blocks", r"Rajagopal \(DIN: 10664467\) as Executive Chairman"),
        F("KAM A calls the INR 12.18 crore a 'provision', while Note 40 says no provision has been made (contingent liabilities)", r"had a provision in respect of possible or actual taxation"),
        F("CARO 3(ii)(b) says the March 2026 quarter return is yet to be filed with banks; Note 44(iv) says quarterly returns have been filed", r"For the Quarter Ended 31 st March"),
        F("CSR: Note 29 and CARO say s.135 not applicable and no committee needed; Board's Report shows a CSR Committee in place", r"CSR\) Committee is already in place"),
        F("Note 4: DTA movement 18.60 -> 10.98 = 7.62 equals face deferred tax, while face also shows OCI tax credit 0.10; Note 4 shows 7.52 to P&L and 0.10 to OCI", r"- to profit or loss", NOTES),
        F("Statutory auditors' report on page 48-52 is by SRSV & Associates (UDIN ...1953); the earlier page-47 certificate is the secretarial auditor's corporate governance certificate (K. J. Chandra Mouli)", r"UDIN: F011720H00099781"),
    ],
}

(Path(__file__).resolve().parent.parent / "facts.json").write_text(json.dumps(facts, indent=2, ensure_ascii=False), encoding="utf-8")
print("facts.json written")
for m in MISSING:
    print("MISSING", m)
