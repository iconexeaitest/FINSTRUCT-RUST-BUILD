"""Applicability engine (S7): which statements and reports apply to a company engagement, and why.

Every decision names the facts it rests on and the rule it applies (key in rules.json). A fact the TB cannot supply is
asked from the user and kept with its evidence; a decision with a missing fact is "undetermined" and lists what is
missing; it never defaults. Thresholds come from rules.json only.

Facts are stored in the `fact` table (eng_id, key, value, evidence, actor, updated); the value is JSON.
"""
import datetime as _dt
import json

from . import db, rules_loader
from .harness import tool
from .intake import _eng_or_403

BOOL, INR, TEXT, DATE, CHOICE, INT, NUM = "bool", "inr", "text", "date", "choice", "int", "num"

DISC_ANSWERS = ("nothing_to_report", "disclosed")

DEFS = {
    # ---- entity profile (applicability)
    "is_public": (BOOL, "Public company"), "is_listed": (BOOL, "Listed company"), "is_opc": (BOOL, "One Person Company"),
    "is_section8": (BOOL, "Company licensed under section 8"), "is_dormant": (BOOL, "Dormant company"),
    "is_startup": (BOOL, "Private company that is a start-up"), "is_bank_or_insurance": (BOOL, "Banking or insurance company"),
    "special_act": (BOOL, "Company or body corporate governed by a special Act"),
    "is_nidhi": (BOOL, "Nidhi company"), "is_government_company": (BOOL, "Government company"),
    "holding_or_subsidiary": (BOOL, "Holding or subsidiary company (of any company)"),
    "holding_or_subsidiary_of_public": (BOOL, "Holding or subsidiary company of a public company"),
    "paid_up_capital": (INR, "Paid-up share capital at the balance sheet date"),
    "turnover_prev_year": (INR, "Turnover of the immediately preceding financial year (per P&L; excluding other income for the non-company size tests)"),
    "total_revenue": (INR, "Total revenue of the year (Schedule III)"),
    "reserves_surplus": (INR, "Reserves and surplus at the balance sheet date"),
    "max_borrowings_bank_fi": (INR, "Highest borrowing from banks / financial institutions at any point in the year"),
    "max_borrowings_any": (INR, "Highest aggregate borrowing from banks, financial institutions or any body corporate in the year"),
    "turnover_latest_audited": (INR, "Turnover per the latest audited financial statements"),
    "net_worth": (INR, "Net worth"),
    "partners_contribution": (INR, "Partners' contribution (LLP)"),
    "holding_or_subsidiary_of_larger": (BOOL, "Holding or subsidiary of a non-MSME entity (for an LLP: of a Level I entity)"),
    # ---- audit report
    "opinion_type": (CHOICE, "Opinion (signing auditor's choice)", ("unmodified", "qualified", "adverse", "disclaimer")),
    "opinion_basis": (TEXT, "Basis for modification (required unless unmodified)"),
    "emphasis_of_matter": (TEXT, "Emphasis of matter paragraphs (one per line)"),
    "key_audit_matters": (TEXT, "Key audit matters (required for listed companies): one block per matter, blocks separated by a line '---'; "
                                "in each block the matter, then a line '||', then how the audit addressed it. 'none' if there are none"),
    "pending_litigation": (CHOICE, "Pending litigations (Rule 11(a))", ("none", "disclosed", "not_disclosed")),
    "foreseeable_losses": (CHOICE, "Long-term / derivative contracts (Rule 11(b))", ("none", "provided", "not_provided")),
    "iepf_delay": (CHOICE, "Transfers to the Investor Education and Protection Fund (Rule 11(c))", ("none_due", "no_delay", "delay")),
    "funds_representation": (CHOICE, "Intermediary / funding-party representations (Rule 11(e))", ("ok", "exception")),
    "dividend": (CHOICE, "Dividend (Rule 11(f))", ("none", "compliant", "non_compliant")),
    "audit_trail": (CHOICE, "Accounting software audit trail (Rule 11(g))", ("operated", "not_operated", "not_applicable")),
    "directors_not_disqualified": (BOOL, "Written representations show no director disqualified under s.164(2)"),
    "directors_names": (TEXT, "Directors' names (one per line; used only to mask them before a remote model is used)"),
    "board_place": (TEXT, "Place of signature of the Board's report and the AGM notice"),
    "firm_name": (TEXT, "Auditor's firm name"), "firm_frn": (TEXT, "Firm registration number"),
    "profit_ratio": (TEXT, "Profit-sharing ratio of partners / members by their account ledger names as in the trial balance "
                           "(e.g. 'A current account:60, B current account:40'); shares the profit at rollover"),
    "partner_name": (TEXT, "Signing partner / proprietor"), "membership_no": (TEXT, "Membership number"),
    "udin": (TEXT, "UDIN"), "place": (TEXT, "Place of signature"), "cin": (TEXT, "CIN"), "registered_office": (TEXT, "Registered office"),
    # ---- dates
    "board_approval_date": (DATE, "Date the Board approved the financial statements"),
    "report_date": (DATE, "Date of the auditor's report"), "notice_date": (DATE, "Date of the AGM notice"),
    "agm_date": (DATE, "AGM date"), "agm_time": (TEXT, "AGM time"), "agm_venue": (TEXT, "AGM venue"),
    "first_agm": (BOOL, "First AGM of the company"), "previous_agm_date": (DATE, "Date of the previous AGM"),
    "short_notice_consent": (BOOL, "Consent for shorter notice obtained as the Act requires"),
    # ---- board report
    "board_meetings": (INT, "Number of Board meetings in the year"), "annual_return_url": (TEXT, "Web address of the annual return"),
    "state_of_affairs": (TEXT, "State of the company's affairs"), "frauds_reported": (TEXT, "Frauds reported by auditors under s.143(12)"),
    "dividend_recommended": (TEXT, "Dividend recommended"), "transfer_to_reserves": (TEXT, "Amount proposed to be carried to reserves"),
    "material_changes": (TEXT, "Material changes after year end"), "director_changes": (TEXT, "Directors appointed / resigned in the year"),
    "significant_orders": (TEXT, "Significant orders of regulators, courts or tribunals"),
    "auditor_remarks_reply": (TEXT, "Board's reply to auditor qualifications / remarks"),
    "related_party_aoc2": (TEXT, "Related party contracts (AOC-2 particulars)"),
    "ordinary_business_extra": (TEXT, "Further ordinary business: one block per item separated by a line '---' (title, then the resolution text); "
                                      "or one title per line"),
    "special_business": (TEXT, "Special business: one block per item separated by a line '---': title; 'Special resolution' or 'Ordinary resolution'; "
                               "then the resolution text"),
    # ---- Schedule III additional regulatory information (items named in rules.json schedule_iii.amendment_2021; see disclosure.py)
    "disc_title_deeds": (CHOICE, "Title deeds of immovable property not held in the company's name", DISC_ANSWERS),
    "disc_ageing_receivables": (CHOICE, "Trade receivables ageing schedule", DISC_ANSWERS),
    "disc_ageing_payables": (CHOICE, "Trade payables ageing schedule", DISC_ANSWERS),
    "disc_ageing_cwip": (CHOICE, "Capital work-in-progress ageing schedule", DISC_ANSWERS),
    "disc_ageing_intangibles": (CHOICE, "Intangible assets under development ageing schedule", DISC_ANSWERS),
    "disc_ratios": (CHOICE, "Financial ratios", DISC_ANSWERS),
    "disc_loans_related": (CHOICE, "Loans or advances to promoters, directors, KMPs and related parties", DISC_ANSWERS),
    "disc_promoter_shareholding": (CHOICE, "Shareholding of promoters", DISC_ANSWERS),
    "disc_undisclosed_income": (CHOICE, "Undisclosed income surrendered or disclosed in tax assessments", DISC_ANSWERS),
    "disc_csr": (CHOICE, "Corporate social responsibility (CSR) details", DISC_ANSWERS),
    "disc_benami": (CHOICE, "Proceedings for benami property", DISC_ANSWERS),
    "disc_crypto": (CHOICE, "Crypto currency or virtual currency dealings", DISC_ANSWERS),
    "disc_msme_45day": (CHOICE, "Dues to micro and small enterprises registered for the 45-day payment rule", DISC_ANSWERS),
    # ---- earnings per share (Ind AS 33 / AS 20); the _py keys are the comparative year
    "eps_weighted_shares_basic": (NUM, "EPS: weighted average number of equity shares outstanding in the year (basic)"),
    "eps_dilutive_potential_shares": (NUM, "EPS: weighted average dilutive potential equity shares (0 if none)"),
    "eps_face_value": (INR, "EPS: face value per equity share"),
    "eps_profit_attributable": (INR, "EPS: profit attributable to equity holders, if not the profit for the year (leave blank to use it)"),
    "eps_preference_dividend": (INR, "EPS: preference dividends (and attributable tax) deducted from profit"),
    "eps_dilutive_profit_adjustment": (INR, "EPS: after-tax effect on profit of dilutive potential shares (interest on convertibles...)"),
    "eps_weighted_shares_basic_py": (NUM, "EPS, prior year: weighted average equity shares (basic)"),
    "eps_dilutive_potential_shares_py": (NUM, "EPS, prior year: weighted average dilutive potential equity shares (0 if none)"),
    "eps_profit_attributable_py": (INR, "EPS, prior year: profit attributable to equity holders, if not the profit for the year"),
    "eps_preference_dividend_py": (INR, "EPS, prior year: preference dividends deducted from profit"),
    "eps_dilutive_profit_adjustment_py": (INR, "EPS, prior year: after-tax effect on profit of dilutive potential shares"),
}

# ---- Word reports (word_reports.py). STATUS facts hold {"status": one of the choices, "remark": text}; the 4th tuple item lists the
# statuses whose remark is printed as the reporting text itself, so they cannot be saved without one.
STATUS = "status"
CARO_STATUSES = ("affirmative", "negative", "not_applicable", "qualified")
CARO_ITEMS = [   # (key, clause, label with what each status prints, statuses needing a remark besides 'qualified')
    ("caro_i_a_ppe", "i(a)(A)", "records of property, plant and equipment (affirmative: proper records kept; negative: the Company holds none)", ()),
    ("caro_i_a_intangibles", "i(a)(B)", "records of intangible assets (affirmative: proper records kept; negative: the Company holds none)", ()),
    ("caro_i_b", "i(b)", "physical verification of PPE (affirmative: verified under a programme, no material discrepancies; negative: discrepancies found, describe them)", ("negative",)),
    ("caro_i_c", "i(c)", "title deeds of immovable property (affirmative: held in the Company's name; negative: no immovable property other than leased)", ()),
    ("caro_i_d", "i(d)", "revaluation of PPE / intangibles (affirmative: none revalued; negative: revalued, give the details)", ("negative",)),
    ("caro_i_e", "i(e)", "benami property proceedings (affirmative: none initiated or pending; negative: pending, give the details)", ("negative",)),
    ("caro_ii_a", "ii(a)", "physical verification of inventory (affirmative: done, no 10% discrepancy; negative: the Company holds no inventory)", ()),
    ("caro_ii_b", "ii(b)", "working capital limits above Rs 5 crore on current assets (affirmative: sanctioned, returns agree with books, add any remark; negative: no such limits)", ()),
    ("caro_iii_a", "iii(a)", "loans, advances, guarantees or security provided in the year (affirmative: provided, give the details or table in the remark; negative: none)", ("affirmative",)),
    ("caro_iii_b", "iii(b)", "investments, guarantees, security and loan terms not prejudicial (affirmative: not prejudicial; negative: none made)", ()),
    ("caro_iii_c", "iii(c)", "repayment schedule of loans (affirmative: stipulated and regular; negative: no loans)", ()),
    ("caro_iii_d", "iii(d)", "loans overdue over 90 days (affirmative: none overdue; negative: no loans)", ()),
    ("caro_iii_e", "iii(e)", "loans renewed, extended or refinanced to settle overdues (affirmative: none; negative: no loans)", ()),
    ("caro_iii_f", "iii(f)", "loans repayable on demand or without terms (affirmative: none; negative: no loans)", ()),
    ("caro_iv", "iv", "sections 185 and 186 (affirmative: complied with; negative: no transactions covered by those sections)", ()),
    ("caro_v", "v", "deposits (affirmative: none accepted; negative: accepted, give the compliance details)", ("negative",)),
    ("caro_vi", "vi", "cost records under section 148(1) (affirmative: prescribed and maintained; negative: not prescribed)", ()),
    ("caro_vii_a", "vii(a)", "undisputed statutory dues (affirmative: regular, no arrears over six months; negative: arrears, give the details)", ("negative",)),
    ("caro_vii_b", "vii(b)", "disputed statutory dues (affirmative: give one row per line 'Statute | Nature of dues | Forum | Period | Amount'; negative: none)", ("affirmative",)),
    ("caro_viii", "viii", "unrecorded income surrendered in tax assessments (affirmative: none; negative: surrendered, give the details)", ("negative",)),
    ("caro_ix_a", "ix(a)", "default in repayment of borrowings (affirmative: no default; negative: no borrowings)", ()),
    ("caro_ix_b", "ix(b)", "wilful defaulter (affirmative: not declared; negative: no borrowings)", ()),
    ("caro_ix_c", "ix(c)", "term loans applied for their purpose (affirmative: applied for the purpose; negative: no term loans in the year)", ()),
    ("caro_ix_d", "ix(d)", "short-term funds used for long-term purposes (affirmative: none; negative: no borrowings)", ()),
    ("caro_ix_e", "ix(e)", "funds taken for obligations of subsidiaries, associates or JVs (affirmative: none taken; negative: no such entities)", ()),
    ("caro_ix_f", "ix(f)", "loans on pledge of securities in subsidiaries, associates or JVs (affirmative: none raised; negative: no such entities)", ()),
    ("caro_x_a", "x(a)", "money raised by public offer incl. debt instruments (affirmative: raised and applied for the purpose; negative: none raised)", ()),
    ("caro_x_b", "x(b)", "preferential allotment / private placement (affirmative: made, sections 42 and 62 complied, describe it; negative: none)", ("affirmative",)),
    ("caro_xi_a", "xi(a)", "fraud by or on the Company (affirmative: none noticed or reported; negative: noticed, give the details)", ("negative",)),
    ("caro_xi_b", "xi(b)", "report under section 143(12) in ADT-4 (affirmative: none filed; negative: filed, give the details)", ("negative",)),
    ("caro_xi_c", "xi(c)", "whistle-blower complaints (affirmative: none received; negative: received and considered, describe them)", ("negative",)),
    ("caro_xii", "xii", "Nidhi company (use not_applicable for a company that is not a Nidhi)", ()),
    ("caro_xiii", "xiii", "related party transactions (affirmative: comply with ss.177 and 188 and disclosed; negative: no such transactions)", ()),
    ("caro_xiv_a", "xiv(a)", "internal audit system (affirmative: commensurate with size and nature; negative: section 138 does not require one)", ()),
    ("caro_xiv_b", "xiv(b)", "internal auditors' reports (affirmative: considered; negative: no internal audit)", ()),
    ("caro_xv", "xv", "non-cash transactions with directors (affirmative: none; negative: entered, section 192 complied, describe them)", ("negative",)),
    ("caro_xvi_a", "xvi(a)", "registration under section 45-IA RBI Act (affirmative: registered; negative: not required)", ()),
    ("caro_xvi_b", "xvi(b)", "NBFC / housing finance activities (affirmative: none conducted; negative: conducted with a valid CoR)", ()),
    ("caro_xvi_c", "xvi(c)", "Core Investment Company (affirmative: not a CIC; negative: CIC, give the details)", ("negative",)),
    ("caro_xvi_d", "xvi(d)", "CICs in the group (affirmative: none; negative: give the number of CICs)", ("negative",)),
    ("caro_xvii", "xvii", "cash losses (affirmative: none in the year or the preceding year; negative: give the amounts)", ("negative",)),
    ("caro_xviii", "xviii", "resignation of the statutory auditors (affirmative: none; negative: resigned, issues considered, describe)", ("negative",)),
    ("caro_xix", "xix", "material uncertainty on meeting liabilities within a year (affirmative: none)", ()),
    ("caro_xx_a", "xx(a)", "unspent CSR other than ongoing projects (affirmative: transferred to a Schedule VII fund in time; negative: nothing unspent)", ()),
    ("caro_xx_b", "xx(b)", "unspent CSR on ongoing projects (affirmative: transferred to the special account; negative: nothing unspent)", ()),
    ("caro_xxi", "xxi", "CARO remarks in group companies (consolidated reports only; not_applicable for standalone)", ()),
]
YES_NO_DETAIL = ("none", "details")


def caro_ref(ref):
    """'vii(b)' -> '3(vii)(b)', the way the Order's clauses are cited."""
    main, _, rest = ref.partition("(")
    return f"3({main})" + (f"({rest}" if rest else "")



DEFS.update({
    **{k: (STATUS, f"CARO {caro_ref(ref)}: {lab}", CARO_STATUSES, ("qualified",) + need) for k, ref, lab, need in CARO_ITEMS},
    # ---- auditor's report
    "report_on_standalone": (BOOL, "Call them 'standalone financial statements' (consolidated statements are also prepared, or by convention)"),
    "other_information": (STATUS, "Other information, SA 720 (nothing_to_report / not_yet_received / misstated: describe)",
                          ("nothing_to_report", "not_yet_received", "misstated"), ("misstated",)),
    "going_concern_uncertainty": (TEXT, "Material uncertainty related to going concern, SA 570 (leave blank if none)"),
    "other_matter": (TEXT, "Other matter paragraph, SA 706 (leave blank if none)"),
    "managerial_remuneration": (STATUS, "Section 197(16) managerial remuneration (compliant / excess: describe / not_applicable: private company)",
                                ("compliant", "excess", "not_applicable"), ("excess",)),
    "directors_disqualified_details": (TEXT, "Directors disqualified under s.164(2): names and details (only if any)"),
    "s143_3_e_observations": (TEXT, "Observations with an adverse effect on the functioning of the company, s.143(3)(e) (blank if none)"),
    "s143_3_g_remark": (TEXT, "Qualification on the maintenance of accounts, s.143(3)(g) (blank if none)"),
    "pending_litigation_note": (TEXT, "Note number disclosing pending litigations (e.g. 40)"),
    "iepf_delay_details": (TEXT, "IEPF transfer delays: amounts and periods (only if delayed)"),
    "funds_exception_details": (TEXT, "Rule 11(e) exception: what the auditor found (only if an exception)"),
    "dividend_details": (TEXT, "Dividend detail for Rule 11(f) (required if not compliant; optional otherwise)"),
    "audit_trail_details": (TEXT, "Audit trail detail for Rule 11(g) (required unless it operated throughout)"),
    "ifc_opinion": (CHOICE, "Opinion on internal financial controls, Annexure B", ("unmodified", "qualified", "adverse", "disclaimer")),
    "ifc_basis": (TEXT, "Material weaknesses / basis for the modified IFC opinion (required unless unmodified)"),
    # ---- Board's report
    "board_report_date": (DATE, "Date of the Board's report"),
    "agm_number": (INT, "Number of this AGM / annual report (e.g. 17)"),
    "chairman_name": (TEXT, "Name of the director signing the Board's report"),
    "chairman_designation": (TEXT, "Designation of the signing director (e.g. Chairman and Whole-time Director)"),
    "chairman_din": (TEXT, "DIN of the signing director"),
    "change_in_nature": (STATUS, "Change in the nature of business (none / details)", YES_NO_DETAIL, ("details",)),
    "share_capital_note": (TEXT, "Share capital: changes in the year (issues, allotments, buy-back)"),
    "deposits_board": (STATUS, "Deposits under Chapter V (none / details of accepted, unpaid, defaults)", YES_NO_DETAIL, ("details",)),
    "loans_guarantees_186": (TEXT, "Loans, guarantees and investments under section 186"),
    "subsidiaries_jv": (TEXT, "Subsidiaries, joint ventures and associates (or that there are none)"),
    "energy_conservation": (TEXT, "Conservation of energy: steps taken, alternate sources, capital investment"),
    "technology_absorption": (TEXT, "Technology absorption, imports and R&D expenditure"),
    "forex_earnings": (INR, "Foreign exchange earnings in the year (rupees)"), "forex_outgo": (INR, "Foreign exchange outgo in the year (rupees)"),
    "forex_earnings_py": (INR, "Foreign exchange earnings, previous year (rupees)"), "forex_outgo_py": (INR, "Foreign exchange outgo, previous year (rupees)"),
    "risk_management": (TEXT, "Risk management policy: development and implementation"),
    "csr_applicable": (BOOL, "Section 135 (CSR) applies for the year"),
    "csr_obligation": (INR, "CSR: 2% obligation for the year (rupees)"), "csr_spent": (INR, "CSR: amount spent in the year (rupees)"),
    "csr_details": (TEXT, "CSR: committee, policy web link and the annexure reference"),
    "kmp_details": (TEXT, "Key managerial personnel and changes in the year"),
    "board_meeting_dates": (TEXT, "Dates of the Board meetings held in the year"),
    "independent_directors_declaration": (BOOL, "Declarations of independence under s.149(7) received from every independent director"),
    "board_evaluation": (TEXT, "Manner of the formal annual evaluation of the Board, committees and directors"),
    "remuneration_policy": (TEXT, "Nomination and remuneration policy under s.178(3): salient features and web link"),
    "managerial_remuneration_ratio": (TEXT, "Rule 5(1) remuneration disclosure (listed companies): summary or annexure reference"),
    "statutory_auditor_appointment": (TEXT, "Statutory auditors: firm, FRN and term of appointment"),
    "secretarial_auditor": (TEXT, "Secretarial auditor and the remarks in the secretarial audit report"),
    "internal_auditor": (TEXT, "Internal auditor"),
    "cost_records": (TEXT, "Cost records and cost audit under section 148"),
    "ifc_board_statement": (TEXT, "Board's statement on the adequacy of internal financial controls (Rule 8(5)(viii))"),
    "vigil_mechanism": (TEXT, "Vigil mechanism / whistle-blower policy and its web link"),
    "posh": (STATUS, "Sexual harassment (POSH Act): none (ICC constituted, no complaints) / details", YES_NO_DETAIL, ("details",)),
    "ibc_proceedings": (STATUS, "Applications or proceedings under the Insolvency and Bankruptcy Code", YES_NO_DETAIL, ("details",)),
    "one_time_settlement": (STATUS, "One-time settlement with banks and the valuation difference", YES_NO_DETAIL, ("details",)),
    "brsr_applicable": (BOOL, "Business Responsibility and Sustainability Report applies (top 1,000 listed)"),
    "secretarial_standards": (BOOL, "Complied with Secretarial Standards SS-1 and SS-2"),
    # ---- AGM notice
    "agm_mode": (CHOICE, "AGM held", ("physical", "vc_oavm")),
    "vc_circular": (TEXT, "MCA circular permitting the VC/OAVM meeting (e.g. General Circular No. 3/2025 dated 22 September 2025)"),
    "explanatory_statement": (TEXT, "Explanatory statement: one block per special business item, in the same order, blocks separated by a line '---'"),
    "notice_signatory": (TEXT, "Notice signed by (name)"), "notice_signatory_designation": (TEXT, "Designation of the notice signatory (e.g. Company Secretary)"),
    "notice_signatory_membership": (TEXT, "Membership number of the notice signatory"),
    "book_closure_from": (DATE, "Book closure from"), "book_closure_to": (DATE, "Book closure to (both days inclusive)"),
    "evoting_offered": (BOOL, "Remote e-voting offered (always for a listed company; Rule 20 for 1,000 or more members)"),
    "evoting_from": (DATE, "Remote e-voting opens on"), "evoting_to": (DATE, "Remote e-voting closes on (5:00 p.m., day before the AGM)"),
    "evoting_start_time": (TEXT, "Remote e-voting opening time (e.g. 9:00 a.m.)"),
    "cutoff_date": (DATE, "Cut-off date for e-voting"), "evoting_agency": (TEXT, "E-voting agency (e.g. CDSL)"), "evsn": (TEXT, "EVSN / e-voting event number"),
    "scrutinizer": (TEXT, "Scrutinizer appointed for the e-voting"),
    "company_email": (TEXT, "Company e-mail for members"), "company_website": (TEXT, "Company website"),
    "director_reappointment_details": (TEXT, "SS-2 / Reg 36(3) details of directors seeking (re)appointment: one 'Particular: detail' per line"),
})


NEGATIVE_OK = {"reserves_surplus", "net_worth", "eps_profit_attributable", "eps_profit_attributable_py",
               "eps_dilutive_profit_adjustment", "eps_dilutive_profit_adjustment_py"}   # a deficit is a real answer


def _coerce_bool(v):
    if isinstance(v, bool):
        return v
    if str(v).strip().lower() in ("true", "yes", "y", "1"):
        return True
    if str(v).strip().lower() in ("false", "no", "n", "0"):
        return False
    raise ValueError("Answer yes or no")


def _coerce(key, v):
    kind = DEFS[key][0]
    if kind == BOOL:
        return _coerce_bool(v)
    if kind in (INR, INT, NUM):
        try:
            x = float(str(v).replace(",", ""))
        except ValueError:
            raise ValueError("Enter a number") from None
        if x != x or x in (float("inf"), float("-inf")):
            raise ValueError("Enter a number")
        if x < 0 and key not in NEGATIVE_OK:
            raise ValueError("Cannot be negative")
        return int(x) if kind == INT else round(x, 4) if kind == NUM else round(x, 2)
    if kind == DATE:
        try:
            return _dt.date.fromisoformat(str(v)).isoformat()
        except ValueError:
            raise ValueError("Enter a date like 2026-07-15") from None
    if kind == STATUS:
        return _coerce_status(key, v)
    if kind == CHOICE:
        if v not in DEFS[key][2]:
            raise ValueError(f"Choose one of: {', '.join(DEFS[key][2])}")
        return v
    from . import textsafe
    s = textsafe.clean(v or "")
    if not s:
        raise ValueError("Enter a value")
    return s


def _coerce_status(key, v):
    if isinstance(v, str):
        try:
            v = json.loads(v)
        except ValueError:
            v = {"status": v.strip()}
    if not isinstance(v, dict):
        raise ValueError("Choose a status")
    d = DEFS[key]
    if v.get("status") not in d[2]:
        raise ValueError(f"Choose one of: {', '.join(d[2])}")
    from . import textsafe
    remark = textsafe.clean(v.get("remark") or "")
    if v["status"] in d[3] and not remark:
        raise ValueError(f"'{v['status']}' prints your remark as the reporting text: enter it")
    return {"status": v["status"], "remark": remark}


def fact_group(key):
    if key.startswith("caro_"):
        return "CARO 2020 (Annexure A)"
    if key.startswith("ifc_") and key != "ifc_board_statement":
        return "Internal financial controls (Annexure B)"
    if key in _GROUP:
        return _GROUP[key]
    return "Entity and applicability"


_GROUP = {**{k: "Auditor's report" for k in ("opinion_type", "opinion_basis", "emphasis_of_matter", "key_audit_matters", "pending_litigation",
                                              "foreseeable_losses", "iepf_delay", "funds_representation", "dividend", "audit_trail",
                                              "directors_not_disqualified", "firm_name", "firm_frn", "partner_name", "membership_no", "udin", "place",
                                              "report_date", "report_on_standalone", "other_information", "going_concern_uncertainty", "other_matter",
                                              "managerial_remuneration", "directors_disqualified_details", "s143_3_e_observations", "s143_3_g_remark",
                                              "pending_litigation_note", "iepf_delay_details", "funds_exception_details", "dividend_details",
                                              "audit_trail_details")},
          **{k: "AGM notice" for k in ("notice_date", "agm_date", "agm_time", "agm_venue", "first_agm", "previous_agm_date", "short_notice_consent",
                                        "ordinary_business_extra", "special_business", "agm_mode", "vc_circular", "explanatory_statement",
                                        "notice_signatory", "notice_signatory_designation", "notice_signatory_membership", "book_closure_from",
                                        "book_closure_to", "evoting_offered", "evoting_from", "evoting_to", "evoting_start_time", "cutoff_date",
                                        "evoting_agency", "evsn", "scrutinizer", "company_email", "company_website", "director_reappointment_details")},
          **{k: "Board's report" for k in ("board_place", "board_approval_date", "board_meetings", "annual_return_url", "state_of_affairs",
                                            "frauds_reported", "dividend_recommended", "transfer_to_reserves", "material_changes", "director_changes",
                                            "significant_orders", "auditor_remarks_reply", "related_party_aoc2", "board_report_date", "agm_number",
                                            "chairman_name", "chairman_designation", "chairman_din", "change_in_nature", "share_capital_note",
                                            "deposits_board", "loans_guarantees_186", "subsidiaries_jv", "energy_conservation", "technology_absorption",
                                            "forex_earnings", "forex_outgo", "forex_earnings_py", "forex_outgo_py", "risk_management", "csr_applicable",
                                            "csr_obligation", "csr_spent", "csr_details", "kmp_details", "board_meeting_dates",
                                            "independent_directors_declaration", "board_evaluation", "remuneration_policy", "managerial_remuneration_ratio",
                                            "statutory_auditor_appointment", "secretarial_auditor", "internal_auditor", "cost_records",
                                            "ifc_board_statement", "vigil_mechanism", "posh", "ibc_proceedings", "one_time_settlement",
                                            "brsr_applicable", "secretarial_standards")}}


def get_facts(eng_id):
    out = {}
    for r in db.q("SELECT * FROM fact WHERE eng_id=?", (eng_id,)):
        if r["key"] in DEFS:
            out[r["key"]] = {"value": json.loads(r["value"]), "evidence": r["evidence"], "actor": r["actor"], "updated": r["updated"]}
    return out


@tool("applicability.facts", "read", "Facts needed for applicability and the reports, with their saved answers")
def facts(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    saved = get_facts(eng_id)
    return {"facts": [{"key": k, "type": d[0], "label": d[1], "choices": d[2] if len(d) > 2 else None, "group": fact_group(k),
                       "remark_required": list(d[3]) if d[0] == STATUS else None, **(saved.get(k) or {})}
                      for k, d in DEFS.items()]}


@tool("applicability.set_fact", "write", "Record a fact with the evidence for it")
def set_fact(eng_id: int, key: str, value, evidence: str, actor=None):
    _eng_or_403(eng_id, actor)
    if key not in DEFS:
        raise ValueError("Unknown fact")
    if len((evidence or "").strip()) < 3:
        raise ValueError("Say where the answer comes from (document, minute, register...)")
    v = _coerce(key, value)
    db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
         (eng_id, key, json.dumps(v), evidence.strip(), actor, _dt.datetime.now().isoformat(timespec="seconds")))
    return {"ok": True}


CATEGORIES = {   # the company categories of the office's earlier prototype -> the facts they settle
    "Private company": {"is_public": False, "is_listed": False, "is_opc": False},
    "Unlisted Public Company": {"is_public": True, "is_listed": False, "is_opc": False},
    "Listed Company": {"is_public": True, "is_listed": True, "is_opc": False},
    "One-Person company": {"is_public": False, "is_listed": False, "is_opc": True},
    "Section-8 Company": {"is_section8": True},
    "Nidhi Company": {"is_nidhi": True},
    "Government Company": {"is_government_company": True},
    "Dormant Company": {"is_dormant": True},
}


@tool("applicability.set_category", "write", "Pick the company category: it answers the facts that category settles")
def set_category(eng_id: int, category: str, evidence: str, actor=None):
    _eng_or_403(eng_id, actor)
    if category not in CATEGORIES:
        raise ValueError("Choose one of: " + ", ".join(CATEGORIES))
    if len((evidence or "").strip()) < 3:
        raise ValueError("Say where the answer comes from (certificate of incorporation, MCA master data...)")
    for k, v in CATEGORIES[category].items():
        db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
             (eng_id, k, json.dumps(v), f"Category: {category}. {evidence.strip()}", actor, _dt.datetime.now().isoformat(timespec="seconds")))
    return {"ok": True, "set": CATEGORIES[category]}


@tool("applicability.suggest", "read", "Facts the generated trial balance can suggest (you still confirm each)")
def suggest(eng_id: int, actor=None):
    from . import statements
    e = _eng_or_403(eng_id, actor)
    if e["entity_type"] not in ("COMPANY", "SECTION8"):
        return {"suggestions": [], "note": "The suggestions here are company facts; for this entity, answer the size facts from the previous year's statements"}
    ctx = statements._load(eng_id, e)
    g = statements._gate(eng_id, ctx)
    if not g["ok"]:
        return {"suggestions": [], "note": "Statements are blocked; resolve the gate first", "reasons": g["reasons"]}
    pk = statements._build(ctx, "rupees")["pack"]
    heads = pk["heads"]

    def hv(*names):
        return sum((h["amount"] for k, h in heads.items() if k[2] in names), statements.ZERO)

    cap = hv("Share capital", "Equity share capital")
    res = hv("Reserves and surplus", "Other equity")
    rev = sum((pk["val"].get(c, statements.ZERO) * statements._gs(ln) for c, ln in ctx["lines"].items()
               if ln["statement"] == "PL" and ln["heading"] == "Revenue from operations"), statements.ZERO)
    inc = sum((pk["val"].get(c, statements.ZERO) * statements._gs(ln) for c, ln in ctx["lines"].items()
               if ln["statement"] == "PL" and ln["group"] == "Income"), statements.ZERO)
    bor = hv("Long-term borrowings", "Short-term borrowings", "Borrowings")
    S = lambda k, v, why: {"key": k, "value": float(v), "basis": why}  # noqa: E731
    return {"suggestions": [
        S("paid_up_capital", cap, "Share capital heading at the balance sheet date"),
        S("reserves_surplus", res, "Reserves and surplus / other equity (includes this year's profit)"),
        S("total_revenue", inc, "Total income per the Statement of Profit and Loss"),
        S("turnover_latest_audited", rev, "Revenue from operations of this year; the rule needs the LATEST AUDITED year, confirm"),
        {"key": "borrowings_closing", "value": float(bor), "basis": "Closing borrowings; the rules need the HIGHEST balance in the year, which the TB cannot show"}],
        "note": "Turnover of the immediately preceding year (small company test) comes from last year's statements."}


# ------------------------------------------------------------------------------------------------- decisions
def _v(f, k):
    return f[k]["value"] if k in f else None


def _all(f, *ks):
    """True/False when decidable, None when a needed fact is missing."""
    vals = [_v(f, k) for k in ks]
    if any(x is False for x in vals):
        return False
    if any(x is None for x in vals):
        return None
    return True


def _dec(name, result, why, rule, facts_used, missing):
    return {"name": name, "result": result, "why": why, "rule": rule, "facts": facts_used, "missing": sorted(set(missing))}


def decide_nce(eng, f):
    """Non-company entities: size scheme (ICAI Guidance Notes), cash flow and, for an LLP, the audit threshold. Thresholds from rules.json."""
    et = eng["entity_type"]
    role = eng["our_role"]
    out = []
    tv, bw = _v(f, "turnover_prev_year"), _v(f, "max_borrowings_any")

    def need(*ks):
        return [k for k in ks if k not in f]

    if et == "LLP":
        L = rules_loader.value("icai_llp_gn.level_limits")
        ks = ["is_listed", "is_bank_or_insurance", "holding_or_subsidiary_of_larger", "turnover_prev_year", "max_borrowings_any"]
        m = need(*ks)
        if m:
            lvl, why = None, "Needs the listing, bank / insurer, holding / subsidiary, preceding-year turnover and highest borrowings facts"
        elif _v(f, "is_listed") or _v(f, "is_bank_or_insurance") or _v(f, "holding_or_subsidiary_of_larger") or tv > L["l1_turnover_over"] or bw > L["l1_borrowings_over"]:
            lvl, why = "Level I", "Listed, bank / insurer, holding or subsidiary, or turnover / borrowings above the Level I limits"
        elif tv > L["l2_turnover_over"] or bw > L["l2_borrowings_over"]:
            lvl, why = "Level II", f"Turnover {tv:,.0f} / borrowings {bw:,.0f} above the Level II limits"
        elif tv > L["l3_turnover_over"] or bw > L["l3_borrowings_over"]:
            lvl, why = "Level III", f"Turnover {tv:,.0f} / borrowings {bw:,.0f} above the Level III limits"
        else:
            lvl, why = "Level IV", "Below the Level III limits"
        out.append(_dec("size_class", lvl, why, "icai_llp_gn.classification / icai_llp_gn.level_limits", ks, m))
        out.append(_dec("cash_flow_required", None if lvl is None else lvl == "Level I",
                        "AS 3 is not applicable to Level II, III or IV LLPs; only Level I prepares a cash flow statement" if lvl else "Needs the size level",
                        "icai_llp_gn.classification", ["size_class"], m))
        A = rules_loader.value("llp_audit.limits")
        m2 = need("turnover_prev_year", "partners_contribution")
        if m2:
            req, why = None, "Needs turnover and the partners' contribution"
        else:
            req = tv > A["turnover_max"] and _v(f, "partners_contribution") > A["contribution_max"]
            why = ("Turnover and contribution both exceed the Rule 24 limits: audit is required" if req
                   else "Turnover or contribution is within the Rule 24 limit: audit is exempt unless the partners elect it")
        out.append(_dec("audit_required", req, why, "llp_audit.threshold / llp_audit.limits", ["turnover_prev_year", "partners_contribution"], m2))
    elif et == "TRUST" or et == "NPO":
        out.append(_dec("size_class", "Technical Guide formats", "Not-for-profit organisations follow ICAI's Technical Guide on Accounting for NPOs (Third Edition, June 2023), which has no size scheme in the verified rules",
                        "npo_technical_guide.edition", [], []))
        out.append(_dec("cash_flow_required", None, "The verified rules do not state when an NPO prepares a cash flow statement: decide on the Technical Guide and your engagement",
                        "npo_technical_guide.edition", [], []))
    else:           # proprietorship, partnership, AOP / BOI
        M = rules_loader.value("icai_nce.msme_limits")
        ks = ["is_listed", "is_bank_or_insurance", "holding_or_subsidiary_of_larger", "turnover_prev_year", "max_borrowings_any"]
        m = need(*ks)
        if m:
            sc, why = None, "Needs the listing, bank / insurer, holding / subsidiary, preceding-year turnover and highest borrowings facts"
        elif _v(f, "is_listed") or _v(f, "is_bank_or_insurance") or _v(f, "holding_or_subsidiary_of_larger") or tv > M["turnover_max"] or bw > M["borrowings_max"]:
            sc, why = "Large", "Not an MSME: listed, bank / insurer, holding or subsidiary of a non-MSME, or above the turnover / borrowings limits"
        else:
            sc, why = "MSME", f"Turnover {tv:,.0f} and borrowings {bw:,.0f} are within the MSME limits"
        out.append(_dec("size_class", sc, why, "icai_nce.classification / icai_nce.msme_limits", ks, m))
        out.append(_dec("cash_flow_required", None if sc is None else sc == "Large",
                        "Only a Large non-company entity must prepare a cash flow statement" if sc else "Needs the size class", "icai_nce.cash_flow_exemption", ["size_class"], m))
    out.append(_dec("audit_report_screens", role in ("AUDIT", "AUDIT_WITH_DRAFTING"), f"Our role on this engagement is {role}", "PLAN.md 'our role' gating", ["our_role"], []))
    return out


def decide(eng, f):
    if eng["entity_type"] not in ("COMPANY", "SECTION8"):
        return decide_nce(eng, f)
    sm_cap = rules_loader.value("small_company.paid_up_capital_max")
    sm_turn = rules_loader.value("small_company.turnover_max")
    caro = rules_loader.value("caro_2020.private_exemption.limits")
    ifc = rules_loader.value("ifc_reporting.private_exemption.limits")
    out = []

    def miss(*ks):
        return [k for k in ks if k not in f]

    # --- small company (s.2(85))
    ks = ["is_public", "holding_or_subsidiary", "is_section8", "special_act", "paid_up_capital", "turnover_prev_year"]
    eff = rules_loader.rule("small_company.paid_up_capital_max")["effective_from"]
    bs_date = _dt.date(int(eng["fy"][:4]) + 1, 3, 31).isoformat()
    pre_limits = bool(eff) and bs_date < eff
    excl = [_v(f, "is_public"), _v(f, "holding_or_subsidiary"), _v(f, "is_section8"), _v(f, "special_act")]
    if pre_limits:
        small, why = None, (f"The Rs 10 crore / Rs 100 crore limits in rules.json apply from {eff}; this balance sheet date ({bs_date}) is earlier "
                            f"and the earlier limits are not loaded, so the decision is left to you")
    elif any(x is True for x in excl):
        small, why = False, "Excluded: a public company, a holding or subsidiary, a section 8 company or a company under a special Act cannot be a small company"
    elif any(x is None for x in excl) or "paid_up_capital" not in f or "turnover_prev_year" not in f:
        small, why = None, "Needs the exclusion facts, paid-up capital and the preceding year's turnover"
    else:
        small = _v(f, "paid_up_capital") <= sm_cap and _v(f, "turnover_prev_year") <= sm_turn
        why = f"Paid-up capital {_v(f, 'paid_up_capital'):,.0f} (limit {sm_cap:,.0f}) and preceding-year turnover {_v(f, 'turnover_prev_year'):,.0f} (limit {sm_turn:,.0f})"
    out.append(_dec("small_company", small, why, "small_company.exclusions / small_company.paid_up_capital_max / turnover_max", ks, miss(*ks)))
    sc = small

    # --- cash flow statement
    exempt = [_v(f, "is_opc"), sc, _v(f, "is_dormant"), _v(f, "is_startup")]
    if any(x is True for x in exempt):
        cf, why = False, "One person company, small company, dormant company or private start-up: a cash flow statement may be omitted"
    elif any(x is None for x in exempt):
        cf, why = None, "Needs the one-person, dormant, start-up answers and the small-company decision"
    else:
        cf, why = True, "No exemption applies"
    out.append(_dec("cash_flow_required", cf, why, "cash_flow.exempt_entities", ["is_opc", "is_dormant", "is_startup", "small_company"], miss("is_opc", "is_dormant", "is_startup")))

    # --- CARO 2020
    hard = [_v(f, "is_bank_or_insurance"), _v(f, "is_section8"), _v(f, "is_opc"), sc]
    pk = ["is_public", "holding_or_subsidiary_of_public", "paid_up_capital", "reserves_surplus", "max_borrowings_bank_fi", "total_revenue"]
    if any(x is True for x in hard):
        c, why = False, "Excluded: banking/insurance company, section 8 company, one person company or small company"
    elif _v(f, "is_public") is True or _v(f, "holding_or_subsidiary_of_public") is True:
        c, why = True, "A public company, or a holding / subsidiary of a public company, is outside the private-company exemption"
    elif any(x is None for x in hard) or any(k not in f for k in pk):
        c, why = None, "Needs the exclusion answers and the three size tests"
    else:
        small_priv = (_v(f, "paid_up_capital") + _v(f, "reserves_surplus") <= caro["paid_up_plus_reserves_max"]
                      and _v(f, "max_borrowings_bank_fi") <= caro["borrowings_max"] and _v(f, "total_revenue") <= caro["total_revenue_max"])
        c = not small_priv
        why = ("Private company meeting all three limits (capital plus reserves, bank/FI borrowings, total revenue): the Order does not apply"
               if small_priv else "Private company exceeding at least one of the three limits: the Order applies")
    out.append(_dec("caro_applies", c, why, "caro_2020.small_company_exempt / caro_2020.private_company_exemption", pk + ["is_bank_or_insurance", "is_section8", "is_opc"], miss(*pk)))

    # --- internal financial controls reporting
    if _v(f, "is_public") is True:
        i, why = True, "A public company is outside the private-company exemption"
    elif _v(f, "is_opc") is True or sc is True:
        i, why = False, "Private one person company or small company: exempt"
    elif _v(f, "is_public") is None or sc is None or "turnover_latest_audited" not in f or "max_borrowings_any" not in f or "is_opc" not in f:
        i, why = None, "Needs public/private, one person, small-company, latest audited turnover and highest borrowings"
    else:
        ex = _v(f, "turnover_latest_audited") < ifc["turnover_max"] and _v(f, "max_borrowings_any") <= ifc["borrowings_max"]
        i, why = (not ex), ("Turnover and borrowings both within the limits: exempt" if ex else "A limit is exceeded: reporting applies")
    out.append(_dec("ifc_reporting_applies", i, why, "ifc_reporting.private_company_exemption", ["is_public", "is_opc", "turnover_latest_audited", "max_borrowings_any"], miss("is_public", "is_opc", "turnover_latest_audited", "max_borrowings_any")))

    # --- Board's report
    if _v(f, "is_opc") is True or sc is True:
        b, why = "abridged", "One person company or small company: abridged report on the standalone statements"
    elif _v(f, "is_opc") is None or sc is None:
        b, why = None, "Needs the one person and small-company answers"
    else:
        b, why = "full", "Full report under section 134(3)"
    out.append(_dec("board_report", b, why, "board_report.rule8a_abridged / board_report.s134_3_contents", ["is_opc", "small_company"], miss("is_opc")))

    # --- AGM
    if _v(f, "is_opc") is None:
        a, why = None, "Needs the one person company answer"
    else:
        a = not _v(f, "is_opc")
        why = "A one person company need not hold an AGM" if _v(f, "is_opc") else "Every company other than a one person company holds an AGM"
    out.append(_dec("agm_required", a, why, "agm.s96_requirements", ["is_opc"], miss("is_opc")))

    # --- audit report screens and the s.144 note
    role = eng["our_role"]
    out.append(_dec("audit_report_screens", role in ("AUDIT", "AUDIT_WITH_DRAFTING"), f"Our role on this engagement is {role}", "PLAN.md 'our role' gating", ["our_role"], []))
    if role == "AUDIT_WITH_DRAFTING":
        out.append(_dec("section_144_note", True, "We draft and audit this company's statements: show the section 144 note; keep management's responsibility paragraph; the Board approval date must precede the report date (warns, does not block)", "s144.prohibited_services", ["our_role"], []))

    # --- Ind AS (advisory, net worth only)
    nw_thr = rules_loader.value("ind_as.net_worth_threshold")
    if "net_worth" in f:
        meets = _v(f, "net_worth") >= nw_thr
        out.append(_dec("ind_as_net_worth_test", meets, f"Net worth {_v(f, 'net_worth'):,.0f} against the threshold {nw_thr:,.0f}; the other conditions in the Ind AS roadmap are not assessed here and Division II may also be chosen voluntarily or required for a listed company", "ind_as.net_worth_threshold", ["net_worth"], []))
    else:
        out.append(_dec("ind_as_net_worth_test", None, "Needs net worth (advisory)", "ind_as.net_worth_threshold", ["net_worth"], ["net_worth"]))
    return out


@tool("applicability.run", "read", "Applicability decisions for this company, with reasons and missing facts")
def run(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    f = get_facts(eng_id)
    d = decide(e, f)
    keys = (("small_company.paid_up_capital_max", "caro_2020.private_exemption.limits", "ifc_reporting.private_exemption.limits")
            if e["entity_type"] in ("COMPANY", "SECTION8") else ("icai_nce.msme_limits", "icai_llp_gn.level_limits", "llp_audit.limits"))
    stale = [r["key"] for r in (rules_loader.rule(k) for k in keys) if r["status"] != "verified"]
    return {"decisions": d, "undetermined": [x["name"] for x in d if x["result"] is None], "unverified_rules": stale}


@tool("law.list", "read", "Every statutory rule the app uses, with its source, status and when it was checked")
def law_list(actor=None):
    return {"rules": [{k: r.get(k) for k in ("key", "text", "authority", "effective_from", "source_url", "checked_on", "status", "note", "value")}
                      for r in sorted(rules_loader._all().values(), key=lambda r: r["key"])]}


DEFS.update({   # second round (verifier findings): appended so the earlier keys keep their order
    "highlights_note": (TEXT, "Note printed under the financial highlights table (e.g. rounding differences from the published figures)"),
    "audit_committee": (TEXT, "Audit committee composition (s.177(8)) and whether the Board accepted all its recommendations"),
    "maternity_benefit": (BOOL, "The Company has complied with the Maternity Benefit Act, 1961 (Rule 8(5) statement)"),
    "esop": (STATUS, "Employee stock options, sweat equity, shares with differential rights (none / details)", YES_NO_DETAIL, ("details",)),
    "insider_trading_code": (TEXT, "Code for prevention of insider trading (listed companies)"),
    "board_annexures": (TEXT, "Annexures to the Board's report: one block per annexure separated by a line '---'; the first line is the title; "
                              "lines with ' | ' print as a table"),
    "rta_name": (TEXT, "Registrar and share transfer agent (name, and website or e-mail)"),
    "additional_notes": (TEXT, "Further notes to the AGM notice, one per line"),
})
_GROUP.update({"highlights_note": "Board's report", "audit_committee": "Board's report", "maternity_benefit": "Board's report", "esop": "Board's report",
               "insider_trading_code": "Board's report", "board_annexures": "Board's report", "rta_name": "AGM notice", "additional_notes": "AGM notice"})
