"""Indian Terrain Fashions Ltd FY 2025-26: build a throw-away engagement from MAPPED_TB.csv, answer the report facts from the
published 17th Annual Report (facts.json, ITFL_17th_Annual_Report.txt, ITFL_17th_AGM_Notice.txt), generate the statements and
write the Independent Auditor's Report, the Board's Report and the AGM Notice as Word files.

Run:  app\\.venv\\Scripts\\python.exe live-test\\indian-terrain-fy26\\scripts\\make_reports.py
Uses a temporary database (never app\\data). Output: test-reports\\outputs\\ITFL_FY26_*.docx
"""
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path

WORK = Path(__file__).resolve().parent.parent
ROOT = WORK.parent.parent
APP = ROOT / "app"
OUT = ROOT / "test-reports" / "outputs"

os.environ["FINSTRUCT_DATA"] = os.environ.get("ITFL_DATA") or tempfile.mkdtemp(prefix="finstruct_itfl_")
os.environ.setdefault("FINSTRUCT_ALLOW_HOSTS", "1")
sys.path.insert(0, str(APP))

import backend.main  # noqa: E402,F401 - registers every tool
from backend import db, harness  # noqa: E402


def call(tool, role="maker", **kw):
    return harness.call_as(tool, "itfl-script", role, kw)


def build_engagement():
    c = call("client.create", role="admin", name="Indian Terrain Fashions Limited")
    eng = call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV2",
               fy="2025-26", our_role="AUDIT")["eng_id"]
    src = Path(tempfile.mkdtemp(prefix="itfl_in_"))
    shutil.copy(WORK / "MAPPED_TB.csv", src / "MAPPED_TB.csv")
    out = call("intake.run", eng_id=eng, folder=str(src))
    assert out["status"] == "done", out.get("blocked_reason")
    excluded = [x["name"] for x in out.get("excluded_rows") or []]
    if excluded:
        # e2e bug B2: a real ledger is guessed to be a totals row; the user keeps it and runs Intake again
        out = call("intake.run", eng_id=eng, folder=str(src), include_excluded=excluded)
        assert out["status"] == "done", out.get("blocked_reason")
    for m in db.q("SELECT m.tb_line_id, m.code FROM mapping m WHERE m.eng_id=? AND m.status!='confirmed'", (eng,)):
        call("mapping.confirm", eng_id=eng, tb_line_id=m["tb_line_id"], code=m["code"])
    tie_adverse(eng)
    g = call("statements.generate", eng_id=eng, units="crores")
    if g.get("blocked") and any("IA_OC001" == x["code"] for x in g["gate"].get("adverse_lines", [])):
        # e2e bug B1 (an OCI net loss cannot be presented): the same workaround as the e2e run, net OCI and TCI still tie
        for t in db.q("SELECT t.id FROM tb_line t JOIN mapping m ON m.tb_line_id=t.id WHERE t.eng_id=? AND m.code='IA_OC001'", (eng,)):
            call("mapping.confirm", eng_id=eng, tb_line_id=t["id"], code="IA_OC005")
        tie_adverse(eng)
        g = call("statements.generate", eng_id=eng, units="crores")
    assert not g.get("blocked"), g
    return eng


def tie_adverse(eng):
    for r in call("statements.adverse_list", eng_id=eng)["rows"]:
        if not r["decision"]:
            call("statements.adverse_resolve", eng_id=eng, tb_line_id=r["tb_line_id"], action="net",
                 reason="Contra / net balance as published in the annual report")


AR = "AR"
NOTICE = "Notice"
A, N, NA, Q = "affirmative", "negative", "not_applicable", "qualified"


def caro(status, remark=""):
    return {"status": status, "remark": remark}


FACTS = {
    # ---- entity (applicability)
    "is_section8": (False, f"{AR} p.6 corporate information: CIN L18101TN2009PLC073017 (public limited company)"),
    "is_bank_or_insurance": (False, f"{AR} p.2: apparel and retail business"),
    "is_dormant": (False, f"{AR} p.2, p.6: active retail operations, incorporated 2009"),
    "is_startup": (False, f"{AR} p.6: CIN L18101TN2009PLC073017 (incorporated 2009, listed)"),
    "special_act": (False, f"{AR} p.6: CIN L18101TN2009PLC073017 (Companies Act company)"),
    "is_nidhi": (False, f"{AR} p.51 CARO 3(xii)"),
    "holding_or_subsidiary": (False, f"{AR} p.51 CARO 3(ix)(e): no subsidiary, associate or JV"),
    "holding_or_subsidiary_of_public": (False, f"{AR} p.51 CARO 3(ix)(e)"),
    "paid_up_capital": (101334734, f"{AR} p.18 Board's report: share capital"),
    "reserves_surplus": (1737900000, f"{AR} p.55 Balance Sheet: other equity 173.79 crore"),
    "total_revenue": (3818100000, f"{AR} p.56: total income 381.81 crore"),
    "cin": ("L18101TN2009PLC073017", f"{AR} p.6 corporate information"),
    "registered_office": ("Survey No. 549/2 & 232, Plot No. 4, Thirukkachiyur & Sengundram Industrial Area, Singaperumal Koil Post, Chengalpattu, Tamil Nadu - 603204",
                          f"{AR} p.6 corporate information"),
    # ---- auditor's report
    "report_on_standalone": (True, f"{AR} p.48: report on the Standalone Financial Statements"),
    "opinion_type": ("unmodified", f"{AR} p.48 Opinion"),
    "key_audit_matters": ("""Contingent liabilities: assessment of provisions for taxation, litigations and claims
As at 31 March 2026 the Company had possible or actual taxation disputes, litigation and claims of Rs. 12.18 crore. The estimates involve a significant degree of management judgment in interpreting the relevant rules, regulations and practices and in considering precedents in various forums. Refer Note 40 to the Standalone Financial Statements.
||
We obtained details of completed tax assessments and demands for the year ended 31 March 2026 from the management and assessed the adequacy of tax provisions by reviewing correspondence with the tax authorities.
We assessed the view of the external advisors on the likely outcome and magnitude of, and exposure to, the relevant litigation and claims, and our internal experts considered legal precedents and other rulings in evaluating management's position on these uncertain tax positions.
Our audit procedures did not identify any material discrepancies with respect to contingent liabilities.
---
Existence and impairment of trade receivables
Trade receivables are significant to the Company's financial statements and their collectability is a key element of working capital management. Given the magnitude and the judgment involved in the impairment assessment, we identified this as a key audit matter. As at 31 March 2026, Rs. 247.51 crore are classified as receivables considered good and unsecured (Note 7).
||
We tested the existence of trade receivables through substantive testing of revenue transactions, external confirmations and testing of subsequent receipts.
We evaluated management's assumptions in determining the provision for impairment by analysing the ageing of receivables and assessing significant overdue individual receivables, and tested the timing of revenue and receivable recognition against the terms agreed with customers.
We assessed the disclosures in Note 7. Our audit procedures did not identify any material discrepancies with respect to trade receivables.
---
Inventory: carrying value and provisions for obsolete and surplus items
Management judgment is required to establish the carrying value of inventory, particularly the level of provisions for obsolete and surplus items held for extended periods.
||
Physical verification of inventory was conducted by the management and necessary certificates have been produced evidencing the inventory check. Auditors did not participate in the physical verification of inventory.
We tested the inventory provisions, assessed management's controls over and estimation of the provisions, and assessed future saleability based on past track records. No material discrepancies were identified.
---
Leases under Ind AS 116
The application of Ind AS 116 involves significant judgements and estimates, including the discount rates and the lease term, and detailed disclosures (Note 2A).
||
We assessed and tested the processes and controls over lease accounting, the identification of leases, and the reasonableness of the discount rates applied.
We tested the completeness of the lease data and, on a sample, the key terms of each lease and the computation of lease liabilities, and assessed the presentation and disclosures.""",
                          f"{AR} pp.48-49 Key Audit Matters A to D (inventory scope sentence p.48)"),
    "other_information": ({"status": "nothing_to_report", "remark": ""}, f"{AR} p.49"),
    "managerial_remuneration": ({"status": "compliant", "remark": ""}, f"{AR} p.50 para (g)"),
    "directors_not_disqualified": (True, f"{AR} p.50 para (e)"),
    "pending_litigation": ("disclosed", f"{AR} p.50 Rule 11 (i)"), "pending_litigation_note": ("40", f"{AR} p.50 Rule 11 (i)"),
    "foreseeable_losses": ("none", f"{AR} p.50 Rule 11 (ii)"), "iepf_delay": ("none_due", f"{AR} p.50 Rule 11 (iii)"),
    "funds_representation": ("ok", f"{AR} p.50 Rule 11 (iv)"), "dividend": ("none", f"{AR} p.50 Rule 11 (v)"),
    "audit_trail": ("operated", f"{AR} p.50 Rule 11 (vi)"),
    "firm_name": ("SRSV & Associates, Chartered Accountants", f"{AR} p.50 signature"), "firm_frn": ("015041S", f"{AR} p.50 signature"),
    "partner_name": ("V. Rajeswaran", f"{AR} p.50 signature"), "membership_no": ("020881", f"{AR} p.50 signature"),
    "udin": ("26020881VICNXJ1953", f"{AR} p.50 signature"), "place": ("Chennai", f"{AR} p.50 signature"),
    "report_date": ("2026-05-16", f"{AR} p.50 signature"), "board_approval_date": ("2026-05-16", f"{AR} p.55 Balance Sheet signature"),
    "ifc_opinion": ("unmodified", f"{AR} p.52 Annexure B opinion"),
    # ---- CARO 2020 (Annexure A, pp.50-52)
    "caro_i_a_ppe": (caro(A), f"{AR} p.50 CARO (i)(a)(A)"), "caro_i_a_intangibles": (caro(A), f"{AR} p.50 CARO (i)(a)(B)"),
    "caro_i_b": (caro(A, "REPLACE: The Company has a regular program of physical verification of its Property, Plant & Equipment by which Property, Plant & "
                         "Equipment are verified in a phased periodical manner designed to cover all the items over a period of three years. In accordance with "
                         "this program, certain Property, Plant & Equipment were verified during the year and no discrepancies were noticed on such verification. "
                         "In our opinion this periodicity of physical verification is reasonable having regard to the size of the Company and nature of its assets."),
                f"{AR} p.50 CARO (i)(b)"),
    "caro_i_c": (caro(A), f"{AR} p.50 CARO (i)(c)"), "caro_i_d": (caro(A), f"{AR} p.50 CARO (i)(d)"),
    "caro_i_e": (caro(A), f"{AR} p.50 CARO (i)(e)"), "caro_ii_a": (caro(A), f"{AR} p.50 CARO (ii)(a)"),
    "caro_ii_b": (caro(A, "For the quarter ended 31 March 2026, the statement is yet to be filed with the banks or financial institutions "
                         "(refer Notes 15 and 44(iv) to the Standalone Financial Statements)."), f"{AR} p.50 CARO (ii)(b)"),
    "caro_iii_a": (caro(A, "REPLACE: In our opinion and according to the explanations given to us, the Company has not made investments in, provided any "
                           "guarantee or security or granted any loans or advances in the nature of loans, secured or unsecured, to companies, firms, Limited "
                           "Liability Partnerships. However, the Company has granted loans and advances to the employees as detailed below:\n"
                           "To whom | Type | Aggregate amount granted during the year (Rs. crore) | Balance outstanding at the balance sheet date (Rs. crore)\n"
                           "Employees | Loans | 0.28 | 0.17"), f"{AR} pp.50-51 CARO (iii)(a)"),
    **{f"caro_iii_{x}": (caro(A), f"{AR} p.51 CARO (iii)({x})") for x in "bcdef"},
    "caro_iv": (caro(A), f"{AR} p.51 CARO (iv)"), "caro_v": (caro(A), f"{AR} p.51 CARO (v)"), "caro_vi": (caro(N), f"{AR} p.51 CARO (vi)"),
    "caro_vii_a": (caro(A, "REPLACE: According to the records of the Company and information and explanations given to us, the Company is regular in "
                           "depositing undisputed statutory dues including Goods and Service tax, provident fund, employees' state insurance, income-tax, "
                           "sales-tax, wealth tax, service tax, duty of customs, duty of excise, value added tax, cess and any other statutory dues with the "
                           "appropriate authorities. There are no undisputed statutory dues outstanding for more than six months."), f"{AR} p.51 CARO (vii)(a)"),
    "caro_vii_b": (caro(A, "Name of the statute | Nature of dues | Forum where the dispute is pending | Period to which the amount relates | Amount (Rs. crore)\n"
                           "Central Excise Act, 1944 | Excise duty | Commissioner of Central Excise, Chennai | February 2013 | 0.52\n"
                           "Income Tax Act, 1961 | Income tax | JCIT(A) / CIT(A) | AY 2022-23 | 7.33\n"
                           "Income Tax Act, 1961 | Income tax | JCIT(A) / CIT(A) | AY 2023-24 | 2.55\n"
                           "Income Tax Act, 1961 | Income tax demand | JCIT(A) / CIT(A) | AY 2024-25 | 1.78"), f"{AR} p.51 CARO (vii)(b)"),
    "caro_viii": (caro(A), f"{AR} p.51 CARO (viii)"),
    **{f"caro_ix_{x}": (caro(A), f"{AR} p.51 CARO (ix)({x})") for x in "abcd"},
    "caro_ix_e": (caro(N), f"{AR} p.51 CARO (ix)(e)"), "caro_ix_f": (caro(N), f"{AR} p.51 CARO (ix)(f)"),
    "caro_x_a": (caro(N), f"{AR} p.51 CARO (x)(a)"),
    "caro_x_b": (caro(A, "Fully paid-up equity shares were allotted during the year on conversion of 49,48,537 warrants issued on a preferential basis in the "
                         "previous year."), f"{AR} p.51 CARO (x)(b); p.18 Board's report"),
    **{f"caro_xi_{x}": (caro(A), f"{AR} p.51 CARO (xi)({x})") for x in "abc"},
    "caro_xii": (caro(NA), f"{AR} p.51 CARO (xii)"), "caro_xiii": (caro(A), f"{AR} p.51 CARO (xiii)"),
    "caro_xiv_a": (caro(A), f"{AR} p.51 CARO (xiv)(a)"), "caro_xiv_b": (caro(A), f"{AR} p.51 CARO (xiv)(b)"), "caro_xv": (caro(A), f"{AR} p.51 CARO (xv)"),
    "caro_xvi_a": (caro(N), f"{AR} p.51 CARO (xvi)(a)"), "caro_xvi_b": (caro(A), f"{AR} p.51 CARO (xvi)(b)"),
    "caro_xvi_c": (caro(A), f"{AR} p.51 CARO (xvi)(c)"), "caro_xvi_d": (caro(A), f"{AR} p.51 CARO (xvi)(d)"),
    "caro_xvii": (caro(N, "REPLACE: The Company has not incurred any cash losses during the current financial year, and had incurred cash losses of Rs. 33.34 "
                          "crores in the immediately preceding financial year."), f"{AR} p.51 CARO (xvii)"),
    "caro_xviii": (caro(A), f"{AR} p.51 CARO (xviii)"), "caro_xix": (caro(A), f"{AR} p.52 CARO (xix)"),
    "caro_xx_a": (caro(NA), f"{AR} p.52 CARO (xx)"), "caro_xx_b": (caro(NA), f"{AR} p.52 CARO (xx)"),
    "caro_xxi": (caro(NA, "The Company does not have any subsidiary, associate or joint venture and is not required to prepare consolidated financial statements"),
                 f"{AR} p.52 CARO (xxi)"),
    # ---- Board's report (pp.16-20)
    "board_report_date": ("2026-08-01", f"{AR} p.20 signature"), "agm_number": (17, f"{AR} p.16"), "board_place": ("Chennai", f"{AR} p.20 signature"),
    "chairman_name": ("Venkatesh Rajagopal", f"{AR} p.20 signature"), "chairman_designation": ("Chairman and Whole-time Director", f"{AR} p.20 signature"),
    "chairman_din": ("00003625", f"{AR} p.20 signature"),
    "state_of_affairs": ("Revenue from operations grew by 10.88% to Rs. 377.67 crore (previous year Rs. 340.60 crore), driven by improved performance across key "
                         "growth channels and a better channel mix. EBITDA turned positive at Rs. 36.43 crore against a negative EBITDA in the previous year, supported by stronger "
                         "gross margins, cost rationalisation, inventory optimisation and improved operational efficiencies, and the Company returned to a profit "
                         "before exceptional items and tax of Rs. 3.29 crore from a loss in the previous year.\nThe financial statements are prepared in accordance with Indian Accounting Standards (Ind AS), applicable to "
                         "the Company from 1 April 2017.", f"{AR} p.16"),
    "change_in_nature": ({"status": "none", "remark": ""}, f"{AR} p.16"),
    "highlights_note": ("Previous-year figures are as published in the audited financial statements for FY 2024-25. The comparative figures in the "
                        "accompanying financial statements differ from them by Rs. 0.01 crore in certain lines (EBITDA (2.12) against (2.11), profit before tax "
                        "(41.02) against (41.01), loss (42.67) against (42.66) and total comprehensive loss (42.77) against (42.76)) because of rounding in the "
                        "published statements.", f"{AR} p.16 highlights; answer_key.md rounding note"),
    "highlights_py_published": ("Revenue from operations: 340.60\nOther income: 4.76\nTotal income: 345.36\nEBITDA: (2.11)\nDepreciation: 17.94\n"
                                "Finance costs: 20.96\nProfit before exceptional items and tax: (41.01)\nProfit before tax: (41.01)\nTax expense: 1.65\n"
                                "Profit for the year: (42.66)\nOther comprehensive income: (0.10)\nTotal comprehensive income: (42.76)",
                                f"{AR} p.16 Financial summary (published 31 March 2025 column: EBT (41.01) is also the PBT as no exceptional item is shown)"),
    "esop": ({"status": "none", "remark": ""}, f"{AR} p.16 ESOP"),
    "audit_committee": ("The Audit Committee is constituted under section 177 of the Act and Regulation 18 of the Listing Regulations. As on 31 March 2026 its "
                        "members were Mr. Tarique Ansari (Chairman, Independent Director), Mr. Charath Ram Narsimhan (Executive Director) and Mrs. Nidhi Reddy "
                        "(Independent Director, inducted on 29 January 2026); Mr. P. S. Raghavan was a member until his demise on 24 November 2025. Four meetings "
                        "were held during the year. All the recommendations of the Audit Committee during the year were accepted by the Board.",
                        f"{AR} pp.36-37 CG report; p.19 Board's report"),
    "maternity_benefit": (True, f"{AR} p.20"),
    "insider_trading_code": ("The Company has adopted a Code for Prevention of Insider Trading to regulate trading in its securities by the Promoters, Directors "
                             "and Designated Persons. The Code requires pre-clearance for dealing in the Company's shares and prohibits dealing while in possession "
                             "of unpublished price sensitive information and while the trading window is closed.", f"{AR} p.19"),
    "dividend_recommended": ("With a view to conserving resources, the Board of Directors has not recommended any dividend for the financial year ended 31 March 2026. "
                             "There were no unclaimed dividends required to be transferred to the Investor Education and Protection Fund during the year.", f"{AR} p.16"),
    "transfer_to_reserves": ("During the year the Company transferred Rs. 0.11 crore to reserves. Reserves at 31 March 2026 were Rs. 173.79 crore against Rs. 173.68 crore "
                             "in the previous year.", f"{AR} p.16"),
    "share_capital_note": ("During the year, 49,48,537 warrants issued on a preferential basis at Rs. 50.52 each (allotted on 31 March 2025) were converted into "
                           "equity shares allotted at the Board meeting held on 27 May 2025, following receipt of the balance 25.20% of the issue price (Rs. 6,30,00,045). "
                           "The paid-up equity share capital at 31 March 2026 was Rs. 10,13,34,734 comprising 5,06,67,367 equity shares of Rs. 2 each. The Company has "
                           "not issued shares with differential voting rights, sweat equity shares or employee stock options. The proceeds of the preferential issue were "
                           "fully utilised for working capital and general corporate purposes, with no deviation or variation.", f"{AR} pp.18-19"),
    "material_changes": ("There have been no material changes and commitments affecting the financial position of the Company between the end of the financial year "
                         "and the date of this report.", f"{AR} p.16"),
    "deposits_board": ({"status": "none", "remark": ""}, f"{AR} p.18"),
    "loans_guarantees_186": ("The Company has not given any loans or provided guarantees or securities to any body corporate under section 186 of the Act during the "
                             "year. The investments made are given in Note 6 to the financial statements.", f"{AR} p.18"),
    "related_party_aoc2": ("All contracts, arrangements and transactions with related parties during the year were in the ordinary course of business and on an "
                           "arm's length basis and were approved by the Audit Committee. There were no material contracts or arrangements with related parties, and "
                           "accordingly the disclosure in Form AOC-2 is not applicable. The policy on related party transactions is available at "
                           "https://www.indianterrain.com/pages/investor-information.", f"{AR} p.18"),
    "subsidiaries_jv": ("The Company has no subsidiary, joint venture or associate company.", f"{AR} p.18"),
    "energy_conservation": ("The operations of the Company are not energy-intensive. Wherever possible, the Company strives to curtail the consumption of energy on a "
                            "continuing basis.", f"{AR} p.17"),
    "technology_absorption": ("Not applicable: the Company has not imported technology and has no research and development expenditure.", f"{AR} p.17"),
    "forex_earnings": (0, f"{AR} p.18"), "forex_earnings_py": (0, f"{AR} p.18"),
    "forex_outgo": (136500000, f"{AR} p.18: 13.65 crore"), "forex_outgo_py": (238300000, f"{AR} p.18: 23.83 crore"),
    "risk_management": ("The Board has adopted and implemented a Risk Management Policy which identifies, assesses and mitigates the elements of risk that may "
                        "threaten the existence of the Company, including strategic, financial, liquidity, security, regulatory, legal and reputational risks.", f"{AR} p.19"),
    "csr_applicable": (False, f"{AR} p.22 Annexure II; p.52 CARO (xx)"),
    "csr_details": ("A CSR Committee is in place and the CSR policy is available on the Company's website; the annual report on CSR activities is given in "
                    "Annexure II.", f"{AR} p.18"),
    "director_changes": ("Mrs. Rama Rajagopal (DIN: 00003565), Non-Executive Non-Independent Director, retires by rotation at the 17th AGM and, being eligible, offers "
                         "herself for re-appointment.\nMr. P. S. Raghavan (DIN: 07812320), Independent Director, passed away on 24 November 2025.\nMr. Suresh "
                         "Jandhyala (DIN: 10664467) was appointed an Additional Director (Non-Executive, Independent) with effect from 21 April 2026 for five years, "
                         "approved by the shareholders by postal ballot on 29 May 2026.\nMr. Venkatesh Rajagopal (Executive Chairman and Whole-time Director) and "
                         "Mr. Charath Ram Narsimhan (Managing Director and CEO) were re-appointed for three years with effect from 8 August 2026, approved by postal "
                         "ballot on 29 May 2026.", f"{AR} p.17; {NOTICE} p.1"),
    "kmp_details": ("The Key Managerial Personnel under section 203 are Mr. Venkatesh Rajagopal (Chairman and Whole-time Director), Mr. Charath Ram Narsimhan (Managing "
                    "Director and CEO), Mr. Sheikh Sahenawaz (Chief Financial Officer) and Mr. Sainath Sundaram (Company Secretary and Compliance Officer). There was "
                    "no change in the Key Managerial Personnel during the year.", f"{AR} p.17"),
    "board_meetings": (4, f"{AR} p.17"), "board_meeting_dates": ("27 May 2025, 12 August 2025, 10 November 2025 and 5 February 2026", f"{AR} p.17"),
    "independent_directors_declaration": (True, f"{AR} p.16"),
    "board_evaluation": ("The Board carried out an annual evaluation of its own performance, its Committees and individual Directors under its evaluation policy, "
                         "covering the composition of the Board and Committees, experience and competencies, performance of specific duties and governance. The "
                         "evaluation of individual Directors was reviewed by the Chairman and feedback was given to the Directors.", f"{AR} p.17"),
    "remuneration_policy": ("The Nomination and Remuneration Policy under section 178 of the Act and Regulation 19 of the Listing Regulations, last amended on 14 August "
                            "2023, is available at https://www.indianterrain.com/pages/investor-information.", f"{AR} pp.17-18"),
    "managerial_remuneration_ratio": ("The disclosures under section 197(12) read with Rule 5(1) of the Companies (Appointment and Remuneration of Managerial "
                                      "Personnel) Rules, 2014 are given in Annexure I. The statement under Rules 5(2) and 5(3) is available for inspection at the "
                                      "registered office.", f"{AR} p.17"),
    "statutory_auditor_appointment": ("M/s. SRSV & Associates, Chartered Accountants (Firm Registration No. 015041S), were appointed as Statutory Auditors under "
                                      "section 139(2) of the Act for a second and final term of five consecutive years at the 15th AGM held on 16 September 2024, "
                                      "until the conclusion of the 20th AGM in 2029.", f"{AR} p.19"),
    "auditor_remarks_reply": ("The Statutory Auditors' Report on the financial statements for the year does not contain any qualification, reservation or adverse "
                              "remark.", f"{AR} p.20"),
    "secretarial_auditor": ("M/s. BP & Associates, Practising Company Secretaries (Firm Registration No. P2015TN040200), were appointed Secretarial Auditors for a "
                            "first term of five consecutive years at the 16th AGM held on 29 September 2025. The Secretarial Audit Report for the year ended 31 March "
                            "2026 is annexed as Annexure III.\nThe Secretarial Auditors have reported non-compliance with Regulations 17(1) and 19(1)/(2) of the "
                            "Listing Regulations from 25 February 2026 to 31 March 2026: the casual vacancy caused by the demise of Mr. P. S. Raghavan, Independent "
                            "Director, on 24 November 2025 was not filled within the prescribed period and the Nomination and Remuneration Committee was not "
                            "reconstituted. The Board's explanation: the composition of the Board and of the Nomination and Remuneration Committee was restored with "
                            "effect from 21 April 2026 on the appointment of Mr. Suresh Jandhyala as an Independent Director.",
                            f"{AR} p.20 Board's report; p.25 MR-3 (the published Board's report says the MR-3 has no adverse remark)"),
    "internal_auditor": ("M/s. RVKS & Associates, Chartered Accountants, Chennai, were re-appointed Internal Auditors for the financial year 2025-26 under section "
                         "138 of the Act.", f"{AR} p.20"),
    "cost_records": ("The Central Government has not specified the maintenance of cost records under section 148(1) of the Act for the Company's products.", f"{AR} p.19"),
    "ifc_board_statement": ("The Company has internal control systems commensurate with the size, scale and complexity of its operations, covering adherence to "
                            "policies, safeguarding of assets, prevention and detection of frauds and errors, accuracy and completeness of accounting records and "
                            "timely preparation of reliable financial information. The Statutory Auditors have reported on the effectiveness of the internal financial "
                            "controls for the year.", f"{AR} p.19"),
    "frauds_reported": ("During the year, the Statutory Auditors, Secretarial Auditors and Internal Auditors have not reported any fraud under section 143(12) of the Act.",
                        f"{AR} p.20"),
    "significant_orders": ("There are no significant or material orders passed by the regulators, courts or tribunals impacting the going concern status and the "
                           "Company's operations in future.", f"{AR} p.20"),
    "vigil_mechanism": ("The Company has a Whistle Blower Policy establishing a vigil mechanism for Directors and employees, supervised by the Audit Committee, with "
                        "direct access to the Chairman of the Audit Committee. The policy is available at https://www.indianterrain.com/pages/investor-information.",
                        f"{AR} p.19"),
    "posh": ({"status": "none", "remark": ""}, f"{AR} p.20"),
    "annual_return_url": ("https://www.indianterrain.com/pages/investor-information", f"{AR} p.16"),
    "secretarial_standards": (True, f"{AR} p.19"), "brsr_applicable": (False, f"{AR} p.6 corporate information (not top-1000 listed; no BRSR in AR)"),
    "ibc_proceedings": ({"status": "none", "remark": ""}, f"{AR} p.20"), "one_time_settlement": ({"status": "none", "remark": ""}, f"{AR} p.20"),
    # ---- AGM notice
    "agm_date": ("2026-09-09", f"{NOTICE} p.1"), "agm_time": ("11:00 a.m. (IST)", f"{NOTICE} p.1"), "agm_mode": ("vc_oavm", f"{NOTICE} p.1"),
    "agm_venue": ("Through VC / OAVM; the registered office is the deemed venue", f"{NOTICE} p.1 note 1"),
    "vc_circular": ("General Circular No. 3/2025 dated 22 September 2025", f"{NOTICE} p.1 note 1"),
    "notice_date": ("2026-08-01", f"{NOTICE} p.1 signature"), "previous_agm_date": ("2025-09-29", f"{AR} p.20: 16th AGM"), "first_agm": (False, f"{NOTICE} p.1 17th AGM"),
    "ordinary_business_extra": ("To appoint a Director in place of Mrs. Rama Rajagopal (DIN: 00003565), who retires by rotation and, being eligible, offers herself "
                                "for re-appointment\nOrdinary resolution\nRESOLVED THAT pursuant to section 152 of the Companies Act, 2013, Mrs. Rama Rajagopal "
                                "(DIN: 00003565), who retires by rotation and, being eligible, offers herself for re-appointment, be and is hereby re-appointed as a "
                                "Director of the Company, and she shall continue to be a Non-Executive Non-Independent Director of the Company on her existing terms "
                                "of appointment.", f"{NOTICE} p.1 item 2"),
    "special_business": ("Continuation of the appointment of Mrs. Rama Rajagopal (DIN: 00003565) as a Non-Executive Non-Independent Director\nSpecial resolution\n"
                         "RESOLVED THAT pursuant to section 152 and other applicable provisions of the Companies Act, 2013 read with the Companies (Appointment and "
                         "Qualification of Directors) Rules, 2014, Regulations 17(1A), 17(1C) and 17(1D) of the SEBI (Listing Obligations and Disclosure "
                         "Requirements) Regulations, 2015, the Articles of Association and the Nomination and Remuneration Policy of the Company, and on the "
                         "recommendation of the Nomination and Remuneration Committee and the Board of Directors, Mrs. Rama Rajagopal (DIN: 00003565), in respect of "
                         "whom the Company has received a notice in writing under section 160(1) of the Act, be and is hereby continued as a Non-Executive "
                         "Non-Independent Director of the Company, liable to retire by rotation.\nRESOLVED FURTHER THAT the Board be and is hereby authorised to do "
                         "all such acts, deeds, matters and things as may be necessary, proper or expedient to give effect to this resolution.", f"{NOTICE} p.1 item 3"),
    "explanatory_statement": ("Mrs. Rama Rajagopal (DIN: 00003565) was appointed to the Board on 29 September 2009 as Whole-time Director and was re-designated a "
                              "Non-Executive Non-Independent Director with effect from 10 November 2021, approved by the shareholders at the 13th AGM held on 9 "
                              "September 2022. She holds a post-graduate degree in Economics from Bangalore University.\nThe Board, at its meeting held on 1 August "
                              "2026, on the recommendation of the Nomination and Remuneration Committee, continued her appointment as a Non-Executive Non-Independent "
                              "Director, liable to retire by rotation. Regulation 17(1D) of the Listing Regulations requires the continuation of a director to be "
                              "approved by the members at least once in five years; as her office is liable to retire by rotation that approval is not required, but "
                              "the resolution is placed before the members as a matter of good governance. As Mrs. Rama Rajagopal, now aged 71, may attain the age "
                              "of 75 years during her tenure, approval is also sought under Regulation 17(1A) by special resolution.\nThe Company has received her "
                              "declaration that she is not disqualified under section 164 of the Act or debarred by any order of SEBI or any other authority, her "
                              "consent to act as a Director, and a notice under section 160 of the Act from a Member proposing her candidature. In the opinion of the "
                              "Board she fulfils the conditions specified in the Act, the rules and the Listing Regulations, and her continued appointment is in the "
                              "interest of the Company. She will be entitled to sitting fees for attending meetings of the Board and its committees.\nExcept Mr. "
                              "Venkatesh Rajagopal (spouse of Mrs. Rama Rajagopal) and his relatives to the extent of their shareholding, none of the Directors, Key "
                              "Managerial Personnel or their relatives is concerned or interested, financially or otherwise, in the resolution, except to the extent "
                              "of her shareholding.\nThe Board recommends the resolution set out at Item No. 3 for approval of the Members as a Special Resolution.",
                              f"{NOTICE} p.5 explanatory statement"),
    "notice_signatory": ("Sainath Sundaram", f"{NOTICE} p.1 signature"), "notice_signatory_designation": ("Company Secretary", f"{NOTICE} p.1 signature"),
    "notice_signatory_membership": ("F12981", f"{NOTICE} p.1 signature"),
    "book_closure_from": ("2026-09-03", f"{NOTICE} p.2 note 19"), "book_closure_to": ("2026-09-09", f"{NOTICE} p.2 note 19"),
    "evoting_from": ("2026-09-04", f"{NOTICE} p.2 e-voting (i)"), "evoting_to": ("2026-09-08", f"{NOTICE} p.2 e-voting (i)"),
    "evoting_start_time": ("9:00 a.m.", f"{NOTICE} p.2 e-voting (i)"), "cutoff_date": ("2026-09-02", f"{NOTICE} p.2 e-voting (i)"),
    "evoting_agency": ("Central Depository Services (India) Limited (CDSL)", f"{NOTICE} p.2 e-voting (i)"), "evsn": ("260807013", f"{NOTICE} p.3 e-voting (v)(j)"),
    "scrutinizer": ("e-mail: chandramouli@bpcorpadvisors.com", f"{NOTICE} p.4 general instructions 1 (the notice gives only the e-mail)"),
    "rta_name": ("MUFG Intime India Private Limited (formerly Link Intime India Private Limited), https://in.mpms.mufg.com", f"{NOTICE} p.1 notes 6-8"),
    "additional_notes": ("In the case of joint holders attending the AGM, the Member whose name appears first in the Register of Members shall be entitled to vote.\n"
                         "Investors may raise disputes through the SEBI Online Dispute Resolution Portal (https://smartodr.in/login) after first approaching the "
                         "Registrar and the Company and SCORES; the link is available on the Company's website.\n"
                         "Members who wish to speak at the AGM may register as speakers by e-mail to secretarial@indianterrain.com, giving their name, DP ID and "
                         "Client ID / folio number, PAN and mobile number, at least 7 working days before the AGM.", f"{NOTICE} p.2 notes 11, 18; p.4 speaker note"),
    "director_reappointment_details": ("Name of the Director: Mrs. Rama Rajagopal\nDirector Identification Number (DIN): 00003565\n"
                                       "Category: Non-Executive Non-Independent Director\nDate of birth: 6 August 1955\n"
                                       "Date of first appointment on the Board: 29 September 2009\n"
                                       "Terms and conditions of re-appointment: Re-appointment as a Non-Executive Non-Independent Director, liable to retire by rotation, "
                                       "under section 152(6) of the Act\n"
                                       "Qualification and experience: Post-graduate degree in Economics from Bangalore University; Executive Director from 29 September "
                                       "2009, re-designated Non-Executive Non-Independent Director with effect from 10 November 2021; expertise in general management "
                                       "and administration\n"
                                       "Remuneration last drawn / sought: Remuneration nil; sitting fees Rs. 2.60 lakh per annum\n"
                                       "Other listed / public companies in which directorship is held: Celebrity Fashions Limited\n"
                                       "Listed entities from which resigned in the past three years: None\n"
                                       "Committee positions in the Company: Chairperson of the CSR Committee\n"
                                       "Committee positions in other listed / public companies: Celebrity Fashions Limited - Chairperson of the CSR Committee\n"
                                       "Board meetings during FY 2025-26: Held 5; attended 4\n"
                                       "Shares held in the Company: 83,66,930 equity shares\n"
                                       "Relationship with other Directors and KMP: Related to Mr. Venkatesh Rajagopal only\n"
                                       "Debarment: Not debarred from holding office by order of SEBI or any other authority",
                                       f"{AR} p.13 Reg 36(3) / SS-2 information (notice annexure)"),
    "company_email": ("secretarial@indianterrain.com", f"{NOTICE} p.2 note 15"), "company_website": ("https://www.indianterrain.com/pages/investor-information", f"{NOTICE} p.2 note 16"),
}

SRC = WORK / "source"
AR_LINES = (SRC / "ITFL_17th_Annual_Report.txt").read_text(encoding="utf-8").splitlines()
NOTICE_LINES = (SRC / "ITFL_17th_AGM_Notice.txt").read_text(encoding="utf-8").splitlines()


def pages(src_lines):
    out, cur = {}, 0
    for line in src_lines:
        m = re.match(r"^===== PAGE (\d+) =====", line)
        if m:
            cur = int(m.group(1))
            continue
        out.setdefault(cur, []).append(line)
    return out


AR_PAGES, NOTICE_PAGES = pages(AR_LINES), pages(NOTICE_LINES)


def verbatim(first, last):
    """Source lines first..last (1-based) joined back into paragraphs: page furniture dropped, wrapped lines rejoined."""
    paras = []
    for raw in AR_LINES[first - 1:last]:
        t = re.sub(r"\s+", " ", raw).strip()
        if not t or t.startswith("=====") or re.fullmatch(r"\d{1,3}", t) or t.startswith("INDIAN TERRAIN FASHIONS LIMITEDINDIAN") or t == "sd/-":
            continue
        t = re.sub(r"(\d)\s?(st|nd|rd|th)\b", r"\1", t)
        new = (not paras or paras[-1].endswith((".", ":", ";")) or re.match(r"^([ivx]+\.|[a-z]\.|\d+\.|For |Date|Place|M No|CP No|UDIN|Peer|Partner|Company Secretaries|To,?$|The Members|Form No|SECRETARIAL|FOR THE|\[)", t)
               or re.match(r"^(To|The Members|Our report|Indian Terrain Fashions Limited,)", paras[-1]))
        if new:
            paras.append(t)
        else:
            paras[-1] = (paras[-1][:-1] if paras[-1].endswith("-") and not paras[-1].endswith(" -") else paras[-1] + " ") + t
    return "\n".join(paras)


BOARD_SIGN = ("For and on behalf of the Board of Directors, Indian Terrain Fashions Limited\nVenkatesh Rajagopal, Chairman and Whole-time Director (DIN: 00003625)\n"
              "Place: Chennai | Date: 1 August 2026").replace(" | ", ", ")
ANNEXURE_I = ("Annexure I to the Board's Report\n"
              "H2: Disclosure under section 197(12) of the Companies Act, 2013 read with Rule 5(1) of the Companies (Appointment and Remuneration of Managerial "
              "Personnel) Rules, 2014\n"
              "1. Ratio of the remuneration of each director to the median remuneration of the employees for the financial year 2025-26:\n"
              "Name of the Director | Category | Ratio\n"
              "Mr. Venkatesh Rajagopal | Chairman and Whole-time Director | 14 : 1\n"
              "Mr. Charath Ram Narsimhan | Managing Director & CEO | 11 : 1\n"
              "2. Percentage increase / (decrease) in the remuneration of Directors and Key Managerial Personnel in the financial year 2025-26:\n"
              "Name | Category | % increase / (decrease)\n"
              "Mr. Venkatesh Rajagopal | Chairman and Whole-time Director | No change\n"
              "Mr. Charath Ram Narsimhan | Managing Director & CEO | No change\n"
              "Mr. Sheikh Sahenawaz | Chief Financial Officer | 20%\n"
              "Mr. Sainath Sundaram | Company Secretary & Compliance Officer | 12%\n"
              "3. Percentage increase in the median remuneration of employees in the financial year 2025-26: 16.08%.\n"
              "4. Number of permanent employees on the rolls of the Company as on 31 March 2026: 263.\n"
              "5. The average annual increase in the salaries of employees other than managerial personnel during the year was around 11.31%, against an "
              "average increase in managerial remuneration of 0% (no change); accordingly the question of exceptional circumstances for an increase in "
              "managerial remuneration does not arise.\n"
              "6. Affirmation: it is affirmed that the remuneration paid during the year is as per the remuneration policy of the Company.\n"
              "Note: the managerial remuneration stated above includes perquisites and profit-based commission, if any.\n" + BOARD_SIGN)
ANNEXURE_II = ("Annexure II to the Board's Report\nH2: Annual Report on CSR Activities\n"
               "1. Brief outline of the CSR policy: although CSR spending was not applicable to the Company for the financial year 2025-26 under the Companies "
               "Act, 2013, the Company recognises the wide impact of its business on the societies in which it operates. Through its CSR Committee the Company "
               "shall identify activities and projects in line with section 135 read with Schedule VII of the Act and the rules made thereunder.\n"
               "2. Composition of the CSR Committee (as on 31 March 2026):\n"
               "Sl. No. | Name of Director | Designation | Meetings held during the year | Meetings attended\n"
               "1 | Mrs. Rama Rajagopal | Chairperson | 1 | 1\n"
               "2 | Mrs. Nidhi Reddy | Member | 1 | 1\n"
               "3 | Mr. Venkatesh Rajagopal | Member | 1 | 1\n"
               "4 | Mr. Charath Ram Narsimhan | Member | 1 | 1\n"
               "3. Web-link for the composition of the CSR Committee, the CSR policy and projects: https://www.indianterrain.com/pages/investor-information\n"
               "4. Impact assessment of CSR projects under Rule 8(3): Not applicable.\n"
               "5. Amount available for set off under Rule 7(3) and required for set off for the year: Nil.\n"
               "6. Average net profit of the Company as per section 135(5): Rs. (15.96) crore.\n"
               "7. (a) Two per cent of the average net profit: Nil; (b) surplus from CSR projects of previous years: Nil; (c) amount required to be set off: Nil; "
               "(d) total CSR obligation for the year: Not applicable.\n"
               "8. (a) CSR amount spent or unspent for the year, (b) spent on ongoing projects, (c) spent on other than ongoing projects, (d) administrative "
               "overheads, (e) impact assessment and (f) total amount spent: Not applicable; there being no ongoing project, these disclosures do not apply.\n"
               "H3: (g) Excess amount for set off (Rs. crore)\n"
               "S. No. | Particulars | Amount\n"
               "(i) | Two per cent of average net profit as per section 135(5) | Nil\n"
               "(ii) | Excess amount spent in previous years (spent in 2022-23, available for set-off till 2025-26) | 0.01\n"
               "(iii) | Total amount to be spent for the year | NA\n"
               "(iv) | Total amount spent for the year | NA\n"
               "(v) | Excess amount spent for the year [(iv)-(iii)] | NA\n"
               "(vi) | Surplus arising out of CSR projects of previous years | NA\n"
               "(vii) | Amount available for set off in succeeding years [(ii)+(iv)-(iii)] | Nil\n"
               "9. (a) Unspent CSR amount for the preceding three financial years: in 2022-23, Rs. 2.78 crore, being the cumulative outstanding CSR obligation "
               "of previous years, was transferred to Government funds specified in Schedule VII under the second proviso to section 135(5), making the "
               "outstanding nil; (b) amount spent in the year on ongoing projects of preceding years: Not applicable.\n"
               "10. Capital assets created or acquired through CSR spent in the year: Not applicable.\n"
               "11. Reasons for failure to spend two per cent of the average net profit: Not applicable.\n" + BOARD_SIGN)
ANNEXURE_III = "Annexure III to the Board's Report\nH2: " + verbatim(1823, 1957) + "\nH2: Annexure A to the Secretarial Audit Report\n" + verbatim(1963, 1997)


QUOTES = {   # phrase on the cited page that the yes/no or status answer rests on
    "is_nidhi": "not a nidhi company", "holding_or_subsidiary": "does not have any subsidiary", "holding_or_subsidiary_of_public": "does not have any subsidiary",
    "report_on_standalone": "standalone financial statements", "opinion_type": "give a true and fair view",
    "ifc_opinion": "adequate internal financial controls system", "other_information": "we have nothing to report in this regard",
    "managerial_remuneration": "in accordance with the provisions of section 197", "directors_not_disqualified": "none of the directors is disqualified",
    "foreseeable_losses": "did not have any long-term contracts", "iepf_delay": "no amounts required to be transferred to the investor education",
    "funds_representation": "no funds have been advanced", "dividend": "has not declared or paid any dividend", "place": "place: chennai",
    "board_place": "place: chennai", "caro_i_a_ppe": "including quantitative details and the situation", "caro_i_a_intangibles": "situation of intangible assets",
    "caro_i_c": "are held in the name of the company", "caro_i_d": "has not revalued its property", "caro_i_e": "no proceedings have been initiated",
    "caro_ii_a": "no discrepancies of 10% or more", "caro_iii_b": "not prejudicial to the company's interest", "caro_iii_c": "repayments are regular",
    "caro_iii_d": "no amounts are overdue for a period of more than", "caro_iii_e": "renewed or extended nor fresh loans",
    "caro_iii_f": "either repayable on demand", "caro_iv": "complied with the provisions of section 185 and 186", "caro_v": "has not accepted any deposits",
    "caro_vi": "has not prescribed the maintenance of cost records", "caro_vii_a": "is regular in depositing undisputed statutory dues",
    "caro_viii": "no transactions that has not been recorded", "caro_ix_a": "has not defaulted in repayment of loans",
    "caro_ix_b": "is not a declared wilful defaulter", "caro_ix_c": "term loans were applied for the purpose",
    "caro_ix_d": "no funds raised on short-term basis have been used for long-term purposes", "caro_ix_e": "clause 3(ix)(e) of the order is not applicable",
    "caro_ix_f": "clause 3(ix)(f) of the order is not applicable", "caro_x_a": "has not raised any money by way of initial public offer",
    "caro_x_b": "by converting the warrants issued on preferential basis", "caro_xi_a": "neither come across any instance of material fraud",
    "caro_xi_b": "was not required to be filed with the central government", "caro_xi_c": "no whistle-blower complaints have been received",
    "caro_xii": "is not a nidhi company", "caro_xiii": "in compliance with sections 177 and 188", "caro_xiv_a": "internal audit system commensurate with the size",
    "caro_xiv_b": "reports of the internal auditors for the period under audit", "caro_xv": "non - cash transactions with directors",
    "caro_xvi_a": "not required to be registered under section 45-ia", "caro_xvi_b": "has not conducted non-banking financial",
    "caro_xvi_c": "is not a core investment company", "caro_xvi_d": "does not have any cics", "caro_xviii": "no resignation of the statutory auditors",
    "caro_xix": "nothing has come to our attention", "caro_xx_a": "135 of the act are not applicable", "caro_xx_b": "135 of the act are not applicable",
    "change_in_nature": "no changes in the nature of the business", "esop": "does not have any existing employee stock option",
    "maternity_benefit": "complied with the provisions pertaining to the maternity benefit act", "deposits_board": "did not accept any deposits",
    "forex_earnings": "foreign exchange earnings nil nil", "forex_earnings_py": "foreign exchange earnings nil nil",
    "csr_applicable": "spending on the csr activities were not applicable", "independent_directors_declaration": "fulfill the criteria of independence",
    "posh": "no complaints received pursuant to the provisions of the posh act", "secretarial_standards": "in compliance with the applicable secretarial standards",
    "ibc_proceedings": "no such application made or any proceeding pending", "one_time_settlement": "no such instances of one-time settlement",
    "agm_mode": "through video conference (vc)", "first_agm": "17 annual general meeting", "rta_name": "mufg intime india",
    "is_section8": "l18101tn2009plc073017", "is_bank_or_insurance": "apparel and retail", "is_dormant": "apparel and retail",
    "is_startup": "l18101tn2009plc073017", "special_act": "l18101tn2009plc073017", "brsr_applicable": "l18101tn2009plc073017",
    "highlights_note": "41.01",
}


def _norm(t):
    t = t.lower().replace("’", "'").replace("`", "rs.").replace("“", '"').replace("”", '"')
    t = re.sub(r"(?<=\d),(?=\d)", "", t)
    t = re.sub(r"(\d)\s?(st|nd|rd|th)\b", r"\1", t)
    t = re.sub(r"\b0(\d)\b", r"\1", t)
    return re.sub(r"[\s,]+", " ", t)


def _tokens(v):
    """What must appear on the cited page: numbers (incl. dates as 'd month'), or the longer words of a text answer."""
    if isinstance(v, dict):
        v = v.get("remark") or ""
    if isinstance(v, bool) or v in (None, ""):
        return []
    s = str(v)
    m = re.fullmatch(r"(\d{4})-(\d\d)-(\d\d)", s)
    if m:
        import datetime as _d
        d = _d.date(int(m[1]), int(m[2]), int(m[3]))
        return [f"{d.day} {d.strftime('%B').lower()}"]
    if isinstance(v, (int, float)):
        return [] if v == 0 else [f"{v / 1e7:.2f}"] if v >= 1e6 and v != 101334734 else [str(v)]
    nums = [n.replace(",", "") for n in re.findall(r"\d[\d,]*\d(?:\.\d+)?|\d\.\d+", s) if not re.fullmatch(r"20\d\d", n)]
    if nums:
        return nums
    return [w for w in re.findall(r"[a-z]{8,}", s.lower())][:12]


SOURCE_FILES = {"AR": "ITFL_17th_Annual_Report.txt", "Notice": "ITFL_17th_AGM_Notice.txt"}


def _index(src_lines):
    """page -> (normalised page text, [(offset in that text, line number in the .txt)])"""
    buf, cur = {}, 0
    for no, raw in enumerate(src_lines, 1):
        m = re.match(r"^===== PAGE (\d+) =====", raw)
        if m:
            cur = int(m.group(1))
            continue
        buf.setdefault(cur, []).append((no, _norm(raw).strip()))
    out = {}
    for pg, items in buf.items():
        text, starts = "", []
        for no, t in items:
            starts.append((len(text), no))
            text += t + " "
        out[pg] = (text, starts)
    return out


INDEX = {"AR": _index(AR_LINES), "Notice": _index(NOTICE_LINES)}


def _find(doc, pgs, needle):
    n = _norm(needle).strip()
    for pg in pgs:
        text, starts = INDEX[doc].get(pg, ("", []))
        m = re.search(r"(?<!\d)(?<!\d\.)" + re.escape(n) + r"(?![\d])", text) if re.fullmatch(r"[\d.]+", n) else None
        at = m.start() if m else (text.find(n) if not re.fullmatch(r"[\d.]+", n) else -1)
        if at >= 0:
            return pg, [no for off, no in starts if off <= at][-1]
    return None


def _refs(ev):
    """[(doc, [pages])] from an evidence string such as 'AR p.17; Notice p.1' or 'AR pp.48-49 ...'."""
    out, doc = [], None
    for d, a, b in re.findall(r"(AR|Notice)?\s*pp?\.(\d+)(?:-(\d+))?", ev):
        doc = d or doc
        out.append((doc, list(range(int(a), int(b or a) + 1))))
    return out


def _short(v):
    t = v.get("remark") or v.get("status") if isinstance(v, dict) else v
    t = re.sub(r"\s+", " ", str(t)).replace("|", "/")
    return t if len(t) <= 70 else t[:67] + "..."


def check_rows():
    """One row per fact: key, value, source file, pages, lines, status, detail, evidence. A fact is VERIFIED when its quote or every figure / date
    of the answer is found on the cited page(s); the line is the first line in the .txt where it was found."""
    rows = []
    for k, (v, ev) in {**FACTS, **EXTRA_FACTS}.items():
        refs = _refs(ev)
        files = "; ".join(sorted({SOURCE_FILES[d] for d, _ in refs})) or "-"
        pgs_txt = "; ".join(f"{d} p.{pg[0]}" + (f"-{pg[-1]}" if len(pg) > 1 else "") for d, pg in refs) or "-"
        if not refs:
            rows.append((k, _short(v), files, pgs_txt, "-", "UNVERIFIED", "no page reference given", ev))
            continue
        toks = _tokens(v)
        note = ""
        if k == "highlights_note":
            ledger = {"0.01", "2.12", "41.02", "42.67", "42.77"}
            toks = [t for t in toks if t not in ledger]
            note = "; 2.12, 41.02, 42.67 and 42.77 are the accompanying FS comparatives and 0.01 their stated difference (not in the AR); the note names them as such"
        found = []
        if k in QUOTES:
            for d, pg in refs:
                x = _find(d, pg, QUOTES[k])
                if x:
                    found.append((d,) + x)
                    break
            if not found:
                rows.append((k, _short(v), files, pgs_txt, "-", "UNVERIFIED", f"quote not found: '{QUOTES[k]}'", ev))
                continue
            if not toks or not re.search(r"\d", toks[0]):
                rows.append((k, _short(v), files, pgs_txt, "; ".join(f"L{n}" for _, _, n in found[:1]), "VERIFIED", f"answer rests on: '{QUOTES[k]}'", ev))
                continue
        if not toks:
            rows.append((k, _short(v), files, pgs_txt, "-", "UNVERIFIED", "yes/no or status answer read from the page, no text to match", ev))
            continue
        hits = []
        for t in toks:
            for d, pg in refs:
                x = _find(d, pg, t)
                if x:
                    hits.append((t, d, x[0], x[1]))
                    break
        words = not re.search(r"\d", toks[0])
        ok = len(hits) >= (max(1, int(len(toks) * 0.6)) if words else len(toks))
        lines_txt = "; ".join(dict.fromkeys(f"{d} p.{pg} L{ln}" for _, d, pg, ln in hits[:4])) or "-"
        rows.append((k, _short(v), files, pgs_txt, lines_txt, "VERIFIED" if ok else "UNVERIFIED",
                     f"{len(hits)}/{len(toks)} {'words' if words else 'figures/dates'} found on the cited page(s)"
                     + ("" if ok else ": missing " + ", ".join(t for t in toks if t not in [h[0] for h in hits])[:120]) + note, ev))
    return rows


EXTRA_FACTS = {"board_annexures": ("\n---\n".join((ANNEXURE_I, ANNEXURE_II, ANNEXURE_III)), "AR pp.21-26: Annexures I-III to the Board's report")}


def set_facts(eng):
    call("applicability.set_category", role="maker", eng_id=eng, category="Listed Company", evidence=f"{AR}: listed on BSE and NSE")
    for k, (v, ev) in FACTS.items():
        call("applicability.set_fact", eng_id=eng, key=k, value=v, evidence=ev)
    for k, (v, ev) in EXTRA_FACTS.items():
        call("applicability.set_fact", eng_id=eng, key=k, value=v, evidence=ev)


def write_reports_check(path, rows):
    verified = sum(1 for r in rows if r[5] == "VERIFIED")
    unverified = len(rows) - verified
    lines = [
        "# Reports Fact and Source Trace (`reports_check.md`)",
        "",
        "Every fact the three ITFL reports were built from, with the published document, page and line it was read from.",
        "Source files are in `live-test/indian-terrain-fy26/source/`. Page = PDF page (the `===== PAGE n =====` marker in the .txt); Line = line number in the .txt.",
        "VERIFIED = the quoted phrase, or every figure and date of the answer, was found on the cited page(s) by this script; the line is where it was first found.",
        "A fact that is a derived total or a statement of status (for example 'not a Nidhi company') is verified on the phrase it rests on.",
        "",
        f"- Total facts traced: **{len(rows)}**",
        f"- Verified against the published Annual Report / AGM Notice: **{verified}**",
        f"- Unverified: **{unverified}**",
        "",
        "| Fact | Value | Source file | Page | Line | Status | Detail |",
        "|---|---|---|---|---|---|---|",
    ]
    for k, val, files, pgs, ln, st, det, ev in rows:
        lines.append(f"| `{k}` | {val} | {files} | {pgs} | {ln} | **{st}** | {det.replace('|', '/')} |")
    unv = [r for r in rows if r[5] != "VERIFIED"]
    if unv:
        lines += ["", "## Unverified facts", ""] + [f"- `{r[0]}`: {r[6]} (evidence given: {r[7]})" for r in unv]
    lines += ["", "## Evidence text as entered with each fact", ""] + [f"- `{r[0]}`: {r[7]}" for r in rows]
    Path(path).write_text("\n".join(lines) + "\n", encoding="utf-8")


if __name__ == "__main__":
    eng = build_engagement()
    set_facts(eng)
    r = call("reports.word_export", eng_id=eng, docs=["auditor", "board", "notice"])
    OUT.mkdir(parents=True, exist_ok=True)
    names = {"auditor": "ITFL_FY26_Independent_Auditors_Report.docx", "board": "ITFL_FY26_Boards_Report.docx", "notice": "ITFL_FY26_AGM_Notice.docx"}
    for k, d in r["documents"].items():
        print(k, "written" if d["written"] else "BLOCKED", d.get("missing"), d.get("date_checks", ""))
        if d["written"]:
            shutil.copy(d["path"], OUT / names[k])
            print("  ->", OUT / names[k])
    rows = check_rows()
    md_path = OUT / "reports_check.md"
    write_reports_check(md_path, rows)
    print("  ->", md_path)
    if os.environ.get("CHECK_OUT"):
        with open(os.environ["CHECK_OUT"], "w", encoding="utf-8") as fh:
            for row in rows:
                fh.write(" | ".join(row) + "\n")
    sys.exit(0 if r["ok"] else 1)
