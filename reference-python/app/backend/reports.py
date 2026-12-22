"""Report drafts (S7): Auditor's Report with the CARO annexure, Board's Report (full or abridged) and the AGM Notice,
plus the date chain and clear-days checks.

A draft is assembled from verified rule text (rules.json), engagement facts the user supplied, and figures from the
generated statements (fs_line). Nothing is invented: where a fact is missing the draft shows [[what is needed]] and
the tool lists it. The signing auditor's opinion, basis, emphasis of matter, KAM, date, place and UDIN are facts the
user sets; the agent role has no write tool here.

Status of the wording: the auditor's-report section order follows the ICAI illustrative format (AASB, 16 Dec 2014, read
in full) and SA 700 (Revised); the current-edition ICAI format was not available, so rules.json marks it unverified and
every auditor's-report draft carries a banner. The Rule 11 matters and the s.134 / Rule 8A / s.96 / s.101 / s.102
content come from verified rule text.
"""
import datetime as _dt
import hashlib
import os

from . import applicability, db, rules_loader
from .harness import tool
from .intake import _eng_or_403

CARO_CLAUSES = [
    ("(i)", "Property, plant and equipment and intangible assets: records, physical verification, title deeds, revaluation, benami proceedings"),
    ("(ii)", "Inventory and working-capital borrowings: physical verification; returns or statements filed with lenders"),
    ("(iii)", "Investments, guarantees, security, loans and advances to companies, firms, LLPs or other parties"),
    ("(iv)", "Compliance with sections 185 and 186 of the Act"),
    ("(v)", "Deposits accepted or deemed deposits"),
    ("(vi)", "Maintenance of cost records under section 148(1)"),
    ("(vii)", "Statutory dues: regularity in depositing undisputed dues; disputed dues"),
    ("(viii)", "Transactions not recorded in the books and surrendered or disclosed as income in tax assessments"),
    ("(ix)", "Defaults in repayment of loans or other borrowings; application of term loans; diversion of funds"),
    ("(x)", "Moneys raised by public offer or debt instruments; preferential allotment or private placement"),
    ("(xi)", "Fraud noticed or reported; section 143(12) reports; whistle-blower complaints"),
    ("(xii)", "Nidhi companies only"),
    ("(xiii)", "Related party transactions: sections 177 and 188; disclosure"),
    ("(xiv)", "Internal audit system and the internal auditors' reports"),
    ("(xv)", "Non-cash transactions with directors or connected persons (section 192)"),
    ("(xvi)", "Registration under section 45-IA of the Reserve Bank of India Act, 1934"),
    ("(xvii)", "Cash losses in the year and the preceding year"),
    ("(xviii)", "Resignation of the statutory auditors during the year"),
    ("(xix)", "Material uncertainty on the company's ability to meet liabilities falling due within one year"),
    ("(xx)", "Corporate social responsibility: unspent amounts"),
    ("(xxi)", "Qualifications or adverse remarks in group companies' CARO reports (consolidated statements only)"),
]
BANNER_AUDIT = ("DRAFT FOR THE SIGNING AUDITOR. Section order follows the ICAI illustrative format of 16 Dec 2014 and SA 700 (Revised). "
                "The current ICAI illustrative format has not been checked in this app (rules.json audit_report.template_status: unverified): "
                "confirm headings and wording against it before signing. Opinion, basis, KAM, date, place and UDIN are for the signing auditor.")


def _ph(label):
    return f"[[{label}]]"


def _fval(facts, key, default=None):
    if not facts or key not in facts:
        return default
    v = facts[key]
    return v["value"] if isinstance(v, dict) and "value" in v else v


def _dval(decisions, name, default=None):
    if not decisions:
        return default
    if isinstance(decisions, list):
        for d in decisions:
            if isinstance(d, dict) and d.get("name") == name:
                return d.get("result", default)
        return default
    v = decisions.get(name)
    if isinstance(v, dict) and "result" in v:
        return v["result"]
    return default if v is None else v


def _parse_iso_date(v):
    if not v:
        return None
    if isinstance(v, _dt.date):
        return v
    try:
        return _dt.date.fromisoformat(str(v)[:10])
    except ValueError:
        return None


def resolve_report_profile(eng, facts=None, decisions=None):
    """Unified format resolver for reports.py and word_reports.py.

    Automatically selects the exact reporting profile for:
    - Company Div I (AS)
    - Company Div II (Ind AS)
    - Section 8 Company (AS / Ind AS)
    - LLP (ICAI LLP GN + Rule 24)
    - Partnership / Proprietorship / AOP (ICAI NCE GN Large vs MSME)
    - Trust / NPO (ICAI NPO Technical Guide)
    Also detects first-year financial statements from incorporation/formation date or first_agm/is_first_year.
    """
    e = dict(eng) if eng is not None else {}
    et = (e.get("entity_type") or "COMPANY").upper()
    div = (e.get("division") or "").upper()
    fy = str(e.get("fy") or "2025-26")
    y_start = int(fy[:4]) if len(fy) >= 4 and fy[:4].isdigit() else 2025
    fy_start = _dt.date(y_start, 4, 1)
    fy_end = _dt.date(y_start + 1, 3, 31)

    is_sec8 = et == "SECTION8" or (_fval(facts, "is_section8") is True)
    is_comp = et in ("COMPANY", "SECTION8")
    is_llp = et == "LLP"
    is_nce = et in ("PARTNERSHIP", "PROPRIETORSHIP", "AOP_BOI")
    is_npo = et in ("TRUST", "NPO")

    doi_raw = (
        e.get("date_of_incorporation")
        or e.get("incorporation_date")
        or e.get("formation_date")
        or _fval(facts, "date_of_incorporation")
        or _fval(facts, "incorporation_date")
        or _fval(facts, "formation_date")
    )
    doi = _parse_iso_date(doi_raw)
    is_first_year = bool(
        e.get("is_first_year")
        or _fval(facts, "is_first_year") is True
        or _fval(facts, "first_agm") is True
        or (doi is not None and fy_start <= doi <= fy_end)
    )

    if is_sec8:
        ind_as = div == "DIV2"
        profile_key = "SECTION8_INDAS" if ind_as else "SECTION8_AS"
        framework_label = f"Companies Act, 2013 - Section 8 Company ({'Schedule III Division II Ind AS' if ind_as else 'Schedule III Division I AS'})"
        accounting_framework = "IND_AS" if ind_as else "AS"
        pl_title = "Statement of Income and Expenditure"
        addressee, entity_noun, governing_law, inc_term = "Members", "Company", "Companies Act, 2013", "incorporation"
        size_class = "Small" if _dval(decisions, "small_company") is True else ("Non-Small" if _dval(decisions, "small_company") is False else None)
        has_caro = False
        has_ifc = _dval(decisions, "ifc_reporting_applies") is True
        has_rule11, has_s143_3, has_board_report = True, True, True
        board_report_kind = _dval(decisions, "board_report")
        has_agm_notice = _dval(decisions, "agm_required") is not False
        has_cash_flow = True if ind_as else (_dval(decisions, "cash_flow_required") is not False)
        has_soce = ind_as
    elif is_comp:
        ind_as = div == "DIV2"
        profile_key = "COMPANY_DIV2_INDAS" if ind_as else "COMPANY_DIV1_AS"
        framework_label = ("Companies Act, 2013 - Schedule III Division II (Ind AS)" if ind_as
                           else "Companies Act, 2013 - Schedule III Division I (Accounting Standards)")
        accounting_framework = "IND_AS" if ind_as else "AS"
        pl_title = "Statement of Profit and Loss"
        addressee, entity_noun, governing_law, inc_term = "Members", "Company", "Companies Act, 2013", "incorporation"
        size_class = "Small" if _dval(decisions, "small_company") is True else ("Non-Small" if _dval(decisions, "small_company") is False else None)
        has_caro = _dval(decisions, "caro_applies") is True
        has_ifc = _dval(decisions, "ifc_reporting_applies") is True
        has_rule11, has_s143_3, has_board_report = True, True, True
        board_report_kind = _dval(decisions, "board_report")
        has_agm_notice = _dval(decisions, "agm_required") is not False
        has_cash_flow = True if ind_as else (_dval(decisions, "cash_flow_required") is not False)
        has_soce = ind_as
    elif is_llp:
        size_class = _dval(decisions, "size_class")
        profile_key = "LLP"
        framework_label = f"LLP Act, 2008 & Rule 24 of LLP Rules, 2009 (ICAI LLP Guidance Note{f' - {size_class}' if size_class else ''})"
        accounting_framework = "AS"
        pl_title = "Statement of Income and Expenditure"
        addressee, entity_noun, governing_law, inc_term = "Partners", "Limited Liability Partnership", "Limited Liability Partnership Act, 2008", "incorporation"
        has_caro = has_ifc = has_rule11 = has_s143_3 = has_board_report = has_agm_notice = False
        board_report_kind = None
        has_cash_flow = _dval(decisions, "cash_flow_required") is True
        has_soce = False
    elif is_npo:
        size_class = _dval(decisions, "size_class") or "Technical Guide formats"
        profile_key = "NPO_TG"
        framework_label = "ICAI Technical Guide on Accounting for Not-for-Profit Organisations (NPOs)"
        accounting_framework = "AS"
        pl_title = "Income and Expenditure Account"
        addressee = "Trustees" if et == "TRUST" else "Trustees / Managing Committee"
        entity_noun = "Trust" if et == "TRUST" else "Not-for-Profit Organisation"
        governing_law, inc_term = "applicable Trust / Societies / NPO laws", "formation"
        has_caro = has_ifc = has_rule11 = has_s143_3 = has_board_report = has_agm_notice = False
        board_report_kind = None
        has_cash_flow = _dval(decisions, "cash_flow_required") is True
        has_soce = False
    else:
        # PARTNERSHIP, PROPRIETORSHIP, AOP_BOI
        size_class = _dval(decisions, "size_class") or "MSME"
        profile_key = "NCE_LARGE" if size_class == "Large" else "NCE_MSME"
        framework_label = f"ICAI Guidance Note on Financial Statements of Non-Corporate Entities ({size_class})"
        accounting_framework = "AS"
        pl_title = "Statement of Profit and Loss"
        addressee = {"PARTNERSHIP": "Partners", "PROPRIETORSHIP": "Proprietor", "AOP_BOI": "Members"}.get(et, "Management")
        entity_noun = {"PARTNERSHIP": "Partnership Firm", "PROPRIETORSHIP": "Proprietorship Concern", "AOP_BOI": "Association of Persons"}.get(et, "Entity")
        governing_law = "Indian Partnership Act, 1932" if et == "PARTNERSHIP" else "applicable laws and accounting standards"
        inc_term = "formation"
        has_caro = has_ifc = has_rule11 = has_s143_3 = has_board_report = has_agm_notice = False
        board_report_kind = None
        has_cash_flow = _dval(decisions, "cash_flow_required") is True
        has_soce = False

    return {
        "entity_type": et,
        "division": div,
        "profile_key": profile_key,
        "framework_label": framework_label,
        "accounting_framework": accounting_framework,
        "is_company": is_comp,
        "is_section8": is_sec8,
        "is_llp": is_llp,
        "is_nce": is_nce,
        "is_npo": is_npo,
        "size_class": size_class,
        "addressee": addressee,
        "entity_noun": entity_noun,
        "governing_law": governing_law,
        "incorporation_term": inc_term,
        "pl_title": pl_title,
        "has_caro": has_caro,
        "has_ifc": has_ifc,
        "has_rule11": has_rule11,
        "has_s143_3": has_s143_3,
        "has_board_report": has_board_report,
        "board_report_kind": board_report_kind,
        "has_agm_notice": has_agm_notice,
        "has_cash_flow": has_cash_flow,
        "has_soce": has_soce,
        "is_first_year": is_first_year,
        "date_of_incorporation": doi.isoformat() if doi else None,
        "fy_start": fy_start.isoformat(),
        "fy_end": fy_end.isoformat(),
    }


def _first_year_sentence(profile):
    if not profile.get("is_first_year"):
        return ""
    doi = profile.get("date_of_incorporation")
    when = f" on {doi}" if doi else ""
    return (f"This being the first financial year of the {profile['entity_noun']} since its "
            f"{profile['incorporation_term']}{when}, there are no previous year comparative figures.")


class Ctx:
    def __init__(self, eng_id, actor, company_only=True):
        self.e = _eng_or_403(eng_id, actor)
        if company_only and self.e["entity_type"] not in ("COMPANY", "SECTION8"):
            raise ValueError("The Board's report and the AGM notice are for companies; this entity has no such report")
        self.f = applicability.get_facts(eng_id)
        cl = db.q1("SELECT * FROM client WHERE id=?", (self.e["client_id"],))
        self.client = cl["name"]
        eng_with_cl = dict(self.e)
        if cl and "date_of_incorporation" in cl.keys() and cl["date_of_incorporation"] and not eng_with_cl.get("date_of_incorporation"):
            eng_with_cl["date_of_incorporation"] = cl["date_of_incorporation"]
        self.dec = {d["name"]: d for d in applicability.decide(self.e, self.f)}
        self.profile = resolve_report_profile(eng_with_cl, self.f, self.dec)
        self.missing = []
        self.eng_id = eng_id

    def fact(self, key):
        if key in self.f:
            return self.f[key]["value"]
        self.missing.append(applicability.DEFS[key][1])
        return _ph(applicability.DEFS[key][1])

    def has(self, key):
        return key in self.f

    def decided(self, name, label=None):
        r = self.dec[name]["result"]
        if r is None:
            self.missing.append(f"Decision needed: {label or name} (missing facts: {', '.join(self.dec[name]['missing'])})")
        return r

    def fs_rows(self):
        return db.q("SELECT statement, head, label, amount, py_amount FROM fs_line WHERE eng_id=? ORDER BY sort_order", (self.eng_id,))

    def fs_value(self, label):
        for r in self.fs_rows():
            if r["label"] == label:
                return r["amount"], r["py_amount"]
        return None, None


def _save(c, doc_type, title, text):
    d = os.path.join(db.DATA_DIR, "engagements", str(c.eng_id), "reports")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, f"{doc_type.lower()}.md")
    prev = db.q1("SELECT edited FROM document WHERE eng_id=? AND doc_type=?", (c.eng_id, doc_type))
    if prev and prev["edited"] and os.path.isfile(path):      # a person's edits are kept in history, never lost
        hist = os.path.join(d, "history")
        os.makedirs(hist, exist_ok=True)
        with open(path, encoding="utf-8") as old, open(os.path.join(hist, f"{doc_type.lower()}-edited-{_dt.datetime.now():%Y%m%d-%H%M%S}.md"), "w", encoding="utf-8") as keep:
            keep.write(old.read())
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)
    sha = hashlib.sha256(text.encode("utf-8")).hexdigest()
    with db.tx():
        db.x("DELETE FROM document WHERE eng_id=? AND doc_type=?", (c.eng_id, doc_type))
        from . import statements
        from .agents import engagement
        stamp = f"{statements.stamp(c.eng_id)}|{engagement.facts_hash(c.eng_id)}"
        db.x("INSERT INTO document(eng_id, doc_type, title, path, sha256, stamp) VALUES (?,?,?,?,?,?)", (c.eng_id, doc_type, title, path, sha, stamp))
    return path


def _lines(text):
    return [x.strip() for x in str(text).splitlines() if x.strip()]


def _caro_status(c, no):
    """Clause (xii) is for Nidhi companies only; clause (xxi) is for consolidated statements only."""
    if no == "(xii)":
        if c.has("is_nidhi"):
            return "[[auditor's report on this clause]]" if c.fact("is_nidhi") else "Not applicable: the Company is not a Nidhi company [[auditor to confirm]]"
        return "[[Nidhi company? answer the fact; otherwise not applicable]]"
    if no == "(xxi)":
        return "Not applicable to standalone financial statements [[auditor to confirm]]"
    return "[[auditor's report on this clause]]"


# ------------------------------------------------------------------------------------------------- Auditor's report
@tool("reports.auditor_draft", "write", "Draft the auditor's report and the CARO annexure (audit engagements only)")
def auditor_draft(eng_id: int, actor=None):
    c = Ctx(eng_id, actor, company_only=False)
    if c.e["entity_type"] not in ("COMPANY", "SECTION8"):
        return _auditor_draft_nce(c)
    if c.e["our_role"] not in ("AUDIT", "AUDIT_WITH_DRAFTING"):
        raise ValueError("The audit report opens only when our role on the engagement includes audit")
    fy_end = f"31 March {int(c.e['fy'][:4]) + 1}"
    from . import statements
    cur_ok, cur_why = statements.fs_current(eng_id)
    if not cur_ok:
        c.missing.append(f"Current statements: {cur_why}")
    stmts = sorted({r["statement"] for r in c.fs_rows()}) if cur_ok else []
    names = {"BS": "Balance Sheet", "PL": c.profile["pl_title"], "OCI": "Statement of Other Comprehensive Income",
             "SOCE": "Statement of Changes in Equity", "CF": "Cash Flow Statement"}
    listed = ", ".join(names[s] for s in ("BS", "PL", "OCI", "CF", "SOCE") if s in stmts) or _ph("generate the statements first")
    if not stmts:
        c.missing.append("Generated statements (run Statements first)")
    op = c.fact("opinion_type")
    caro, ifc = c.decided("caro_applies", "CARO 2020"), c.decided("ifc_reporting_applies", "internal financial controls reporting")
    if c.profile["is_section8"]:
        caro = False
    L = [f"> {BANNER_AUDIT}", "", "<!--IAR-->", "# INDEPENDENT AUDITOR'S REPORT", f"To the {c.profile['addressee']} of {c.client}", "",
         "## Report on the Audit of the Financial Statements", "", "### Opinion",
         f"We have audited the accompanying financial statements of {c.client} (\"the {c.profile['entity_noun']}\"), which comprise the {listed} as at and for the year "
         f"ended {fy_end}, and a summary of the significant accounting policies and other explanatory information.", "",
         f"Opinion type selected by the signing auditor: {op}. The opinion paragraph is to be completed by the signing auditor in the form that matches it.", "", "### Basis for Opinion"]
    if c.has("opinion_type") and c.fact("opinion_type") != "unmodified":
        L.append(c.fact("opinion_basis"))
    else:
        L.append("We conducted our audit in accordance with the Standards on Auditing specified under section 143(10) of the Act. "
                 "[[Auditor to complete the Basis for Opinion paragraph in the current ICAI wording]]")
    if c.profile["is_first_year"]:
        L += ["", "### Other Matter", _first_year_sentence(c.profile)]
    if c.has("emphasis_of_matter"):
        L += ["", "### Emphasis of Matter"] + [f"- {x}" for x in _lines(c.fact("emphasis_of_matter"))] + ["Our opinion is not modified in respect of these matters."]
    if c.has("key_audit_matters"):
        L += ["", "### Key Audit Matters"] + [f"- {x}" for x in _lines(c.fact("key_audit_matters"))]
    L += ["", "### Information other than the financial statements and auditor's report thereon", "[[Auditor to complete]]", "",
          "### Responsibilities of Management and those charged with governance for the financial statements",
          "The Company's Board of Directors is responsible for the matters stated in section 134(5) of the Act with respect to the preparation of these financial statements. [[Auditor to complete in the current ICAI wording]]", "",
          "### Auditor's Responsibilities for the Audit of the financial statements", "[[Auditor to complete in the current ICAI wording]]", "",
          "<!--/IAR-->", "<!--LEGAL-->", "## Report on Other Legal and Regulatory Requirements", ""]
    if caro is True:
        L.append("1. As required by the Companies (Auditor's Report) Order, 2020 (\"the Order\") issued under section 143(11) of the Act, we give in **Annexure A** a statement on the matters specified in paragraphs 3 and 4 of the Order, to the extent applicable.")
    elif caro is False:
        L.append(f"1. The Companies (Auditor's Report) Order, 2020 does not apply: {c.dec['caro_applies']['why']}. [[Auditor to word the statement]]")
    else:
        L.append("1. [[CARO 2020 applicability is undetermined: see the missing facts]]")
    L.append("2. As required by section 143(3) of the Act, we report matters (information and explanations; proper books of account; agreement of the statements with the books; "
             "compliance with the accounting standards; observations affecting the functioning of the company; director disqualification; qualifications on the maintenance of accounts; "
             "internal financial controls; and the other matters in Rule 11). [[Auditor to set out each matter in the current ICAI wording and lettering]]")
    dq = c.fact("directors_not_disqualified")
    L.append(f"   - Director disqualification (section 164(2)): written representations received from directors show none disqualified: {dq}.")
    if ifc is True:
        L.append("   - Internal financial controls over financial reporting: refer to our separate report in **Annexure B**.")
    elif ifc is False:
        L.append(f"   - Internal financial controls reporting under section 143(3)(i) does not apply: {c.dec['ifc_reporting_applies']['why']}. [[Auditor to word the statement]]")
    L += ["3. With respect to the other matters to be included in the auditor's report in accordance with Rule 11 of the Companies (Audit and Auditors) Rules, 2014, in our opinion and to the best of our information and according to the explanations given to us:"]
    pl = c.fact("pending_litigation")
    L.append("   (a) Pending litigations: " + {"none": "the Company has no pending litigations that would impact its financial position.",
             "disclosed": "the Company has disclosed the impact of pending litigations on its financial position in its financial statements [[cite note]].",
             "not_disclosed": "the impact of pending litigations on the financial position has NOT been disclosed: the auditor must consider a modification."}.get(pl, pl))
    fl = c.fact("foreseeable_losses")
    L.append("   (b) Long-term contracts including derivative contracts: " + {"none": "the Company had none with material foreseeable losses.",
             "provided": "the Company has made provision, as required under applicable law or accounting standards, for material foreseeable losses [[cite note]].",
             "not_provided": "provision has NOT been made for material foreseeable losses: the auditor must consider a modification."}.get(fl, fl))
    ie = c.fact("iepf_delay")
    L.append("   (c) Investor Education and Protection Fund: " + {"none_due": "there were no amounts required to be transferred.", "no_delay": "there has been no delay in transferring amounts required to be transferred.",
             "delay": "there has been a delay in transferring amounts: [[list the instances]]."}.get(ie, ie))
    fr = c.fact("funds_representation")
    L.append("   (e) Funds advanced, loaned or invested through intermediaries and funds received from funding parties: " + {
        "ok": "management has represented that no such funds were advanced, loaned, invested or received as described in Rule 11(e)(i) and (ii), and nothing has come to our notice that the representations contain any material misstatement.",
        "exception": "an exception exists: [[auditor to describe]]."}.get(fr, fr))
    dv = c.fact("dividend")
    L.append("   (f) Dividend: " + {"none": "no dividend was declared or paid during the year.", "compliant": "the dividend declared or paid during the year is in compliance with section 123 of the Act.",
             "non_compliant": "the dividend is NOT in compliance with section 123: [[auditor to describe]]."}.get(dv, dv))
    at = c.fact("audit_trail")
    L.append("   (g) Accounting software and audit trail: " + {"operated": "the Company used accounting software with a feature of recording the audit trail (edit log), which operated throughout the year for all transactions recorded, was not tampered with, and was preserved as statutorily required [[auditor to confirm and word]].",
             "not_operated": "the audit trail did not operate as required: [[auditor to describe]].", "not_applicable": "not applicable: [[state why, e.g. financial year commencing before 1 April 2022]]."}.get(at, at))
    L += ["<!--/LEGAL-->", "<!--SIGN-->", "", f"For {c.fact('firm_name')}", f"Chartered Accountants (Firm Registration No. {c.fact('firm_frn')})", f"{c.fact('partner_name')}", f"Membership No. {c.fact('membership_no')}",
          f"UDIN: {c.fact('udin')}", f"Place: {c.fact('place')}", f"Date: {c.fact('report_date')}", "<!--/SIGN-->"]
    if caro is True:
        L += ["<!--CARO-->", "", "---", "## Annexure A to the Independent Auditor's Report: statement on the matters specified in paragraphs 3 and 4 of the Order", "",
              "Headings below are short descriptors of the clauses of paragraph 3; the Order's text governs. Report each clause, or state that it is not applicable with the reason.", ""]
        for no, text in CARO_CLAUSES:
            L.append(f"- **3{no}** {text}: " + _caro_status(c, no))
        L.append("<!--/CARO-->")
    if ifc is True:
        L += ["<!--ICOFR-->", "", "---", "## Annexure B: report on internal financial controls over financial reporting (section 143(3)(i))", "[[Auditor to complete in the current ICAI wording]]", "<!--/ICOFR-->"]
    if c.e["our_role"] == "AUDIT_WITH_DRAFTING":
        L += ["", "---", "> Section 144 note: the office has drafted this company's financial statements and is also its auditor. "
              "Accounting and book keeping services are among the services section 144 bars an auditor from providing to the company "
              "(rules.json s144.prohibited_services, verified). Management's responsibility paragraph is kept; confirm independence before signing."]
    from . import report_templates
    text = report_templates.compose("\n".join(L), c)
    path = _save(c, "AUDITOR_REPORT", "Independent Auditor's Report (draft)", text)
    return {"path": path, "text": text, "missing": sorted(set(c.missing)), "banner": BANNER_AUDIT, "template_status": rules_loader.rule("audit_report.template_status")["status"]}


def _auditor_draft_nce(c):
    """LLP / partnership / proprietorship / AOP / trust: the structure of the ICAI illustrative report without the Companies Act paragraphs
    (section 143(3), CARO, Rule 11), which do not apply. The statutory paragraph is left for the signing auditor: it is not in the verified rule set."""
    if c.e["our_role"] not in ("AUDIT", "AUDIT_WITH_DRAFTING"):
        raise ValueError("The audit report opens only when our role on the engagement includes audit")
    from . import statements
    fy_end = f"31 March {int(c.e['fy'][:4]) + 1}"
    cur_ok, cur_why = statements.fs_current(c.eng_id)
    if not cur_ok:
        c.missing.append(f"Current statements: {cur_why}")
    stmts = sorted({r["statement"] for r in c.fs_rows()}) if cur_ok else []
    names = {"BS": "Balance Sheet", "PL": c.profile["pl_title"], "CF": "Cash Flow Statement"}
    listed = ", ".join(names[s] for s in ("BS", "PL", "CF") if s in stmts) or _ph("generate the statements first")
    who = c.profile["addressee"]
    op = c.fact("opinion_type")
    L = [f"> {BANNER_AUDIT}", "", "<!--IAR-->", "# INDEPENDENT AUDITOR'S REPORT", f"To the {who} of {c.client}", "", "## Report on the Audit of the Financial Statements", "",
         "### Opinion", f"We have audited the accompanying financial statements of {c.client}, which comprise the {listed} as at and for the year ended {fy_end}, and a summary of the "
         f"significant accounting policies and other explanatory information ({c.profile['framework_label']}).", "",
         f"Opinion type selected by the signing auditor: {op}. The opinion paragraph is to be completed by the signing auditor in the form that matches it.", "", "### Basis for Opinion"]
    L.append(c.fact("opinion_basis") if (c.has("opinion_type") and c.fact("opinion_type") != "unmodified")
             else "We conducted our audit in accordance with the Standards on Auditing. [[Auditor to complete the Basis for Opinion paragraph in the current ICAI wording]]")
    if c.profile["is_first_year"]:
        L += ["", "### Other Matter", _first_year_sentence(c.profile)]
    if c.has("emphasis_of_matter"):
        L += ["", "### Emphasis of Matter"] + [f"- {x}" for x in _lines(c.fact("emphasis_of_matter"))] + ["Our opinion is not modified in respect of these matters."]
    L += ["", "### Responsibilities of Management and those charged with governance", f"[[The {who} are responsible for the preparation of the financial statements: auditor to complete in the current ICAI wording]]", "",
          "### Auditor's Responsibilities for the Audit of the financial statements", "[[Auditor to complete in the current ICAI wording]]", "<!--/IAR-->", "<!--LEGAL-->",
          "## Report on Other Legal and Regulatory Requirements", ""]
    aud = c.dec.get("audit_required")
    if aud and aud["result"] is not None:
        L.append(f"Audit requirement: {aud['why']}.")
    L += ["[[Auditor to report the matters required by the law and rules that apply to this entity (for an LLP, the LLP Act 2008 and Rules; for a firm or association, the statute under which the audit is conducted)]]",
          "<!--/LEGAL-->", "<!--SIGN-->", "", f"For {c.fact('firm_name')}", f"Chartered Accountants (Firm Registration No. {c.fact('firm_frn')})", f"{c.fact('partner_name')}",
          f"Membership No. {c.fact('membership_no')}", f"UDIN: {c.fact('udin')}", f"Place: {c.fact('place')}", f"Date: {c.fact('report_date')}", "<!--/SIGN-->"]
    from . import report_templates
    text = report_templates.compose("\n".join(L), c)
    path = _save(c, "AUDITOR_REPORT", "Independent Auditor's Report (draft)", text)
    return {"path": path, "text": text, "missing": sorted(set(c.missing)), "banner": BANNER_AUDIT, "template_status": rules_loader.rule("audit_report.template_status")["status"]}


# ------------------------------------------------------------------------------------------------- Board's report
S134 = [("(a)", "Web address of the annual return under section 92(3)", "annual_return_url"),
        ("(b)", "Number of meetings of the Board", "board_meetings"), ("(c)", "Directors' Responsibility Statement (section 134(5))", None),
        ("(ca)", "Frauds reported by auditors under section 143(12) other than those reportable to the Central Government", "frauds_reported"),
        ("(d)", "Statement on declaration by independent directors under section 149(6)", None),
        ("(e)", "Policy on directors' appointment and remuneration (companies covered by section 178(1))", None),
        ("(f)", "Explanations or comments on every qualification, reservation, adverse remark or disclaimer by the auditor and the secretarial auditor", "auditor_remarks_reply"),
        ("(g)", "Particulars of loans, guarantees or investments under section 186", None),
        ("(h)", "Particulars of related party contracts or arrangements under section 188(1) (Form AOC-2)", "related_party_aoc2"),
        ("(i)", "State of the company's affairs", "state_of_affairs"), ("(j)", "Amounts proposed to be carried to reserves", "transfer_to_reserves"),
        ("(k)", "Dividend recommended", "dividend_recommended"), ("(l)", "Material changes and commitments after the year end", "material_changes"),
        ("(m)", "Conservation of energy, technology absorption, foreign exchange earnings and outgo", None),
        ("(n)", "Risk management policy", None), ("(o)", "Corporate social responsibility policy and initiatives", None),
        ("(p)", "Manner of formal annual evaluation of the Board, committees and directors (listed companies and prescribed public companies)", None),
        ("(q)", "Other matters as prescribed", None)]
R8A = [("(a)", "Web address of the annual return under section 92(3)", "annual_return_url"), ("(b)", "Number of Board meetings", "board_meetings"),
       ("(c)", "Directors' Responsibility Statement under section 134(5)", None), ("(d)", "Frauds reported by auditors under section 143(12) other than those reportable to the Central Government", "frauds_reported"),
       ("(e)", "Explanations or comments on every auditor qualification, reservation, adverse remark or disclaimer", "auditor_remarks_reply"),
       ("(f)", "State of the company's affairs", "state_of_affairs"), ("(g)", "Financial summary or highlights", "@FS"),
       ("(h)", "Material changes since the year end in the nature of business and their effect on financial position", "material_changes"),
       ("(i)", "Directors appointed or who resigned during the year", "director_changes"),
       ("(j)", "Significant and material orders of regulators, courts or tribunals impacting going concern and future operations", "significant_orders"),
       ("(k)", "Related party contracts in Form AOC-2 (Rule 8A(2))", "related_party_aoc2")]


def _highlights(c):
    rows = [("Total income", "Total income"), ("Profit before tax", "Profit before tax"), ("Profit for the year", "Profit for the year")]
    out = []
    from . import statements
    ok, why = statements.fs_current(c.eng_id)
    if not ok:
        c.missing.append(f"Current statements for the financial highlights: {why}")
        return _ph(why)
    first_yr = c.profile["is_first_year"]
    for lab, key in rows:
        a, p = c.fs_value(lab)
        if first_yr:
            out.append(f"| {lab} | {a:,.2f} |" if a is not None else f"| {lab} | {_ph('not on the statements')} |")
        else:
            out.append(f"| {lab} | {a:,.2f} | {'' if p is None else format(p, ',.2f')} |" if a is not None else f"| {lab} | {_ph('not on the statements')} | |")
    if first_yr:
        return ("| Particulars | Current year |\n|---|---|\n" + "\n".join(out)
                + "\n(figures from the generated statements, in the units chosen when they were generated; first financial year, no previous year figures)")
    return "| Particulars | Current year | Previous year |\n|---|---|---|\n" + "\n".join(out) + "\n(figures from the generated statements, in the units chosen when they were generated)"


@tool("reports.board_draft", "write", "Draft the Board's Report (full under s.134(3) or abridged under Rule 8A)")
def board_draft(eng_id: int, actor=None):
    c = Ctx(eng_id, actor)
    kind = c.decided("board_report", "Board's report type")
    items = R8A if kind == "abridged" else S134
    title = "Board's Report (abridged, Rule 8A)" if kind == "abridged" else "Board's Report (section 134(3))"
    if kind is None:
        raise ValueError("Board's report type is undetermined; answer the one-person-company and small-company facts first")
    L = [f"# {title.upper()}", f"To the Members of {c.client}", f"For the year ended 31 March {int(c.e['fy'][:4]) + 1}", ""]
    if c.profile["is_first_year"]:
        L += [_first_year_sentence(c.profile), ""]
    for no, label, key in items:
        L.append(f"## {no} {label}")
        if key == "@FS":
            L.append(_highlights(c))
        elif key:
            L.append(str(c.fact(key)))
        else:
            L.append(_ph(f"Board to complete: {label}"))
        L.append("")
    if kind != "abridged":
        L.append("Disclosures already made in the financial statements may be referred to instead of repeated (proviso to section 134(3)); where a policy is on the website, its salient features, any change and the web address suffice.")
    L += ["", f"Place: {c.fact('board_place')}", f"Date: {c.fact('board_approval_date')}"]
    text = "\n".join(L)
    path = _save(c, "BOARD_REPORT", title, text)
    return {"path": path, "text": text, "kind": kind, "missing": sorted(set(c.missing))}


# ------------------------------------------------------------------------------------------------- AGM notice
@tool("reports.agm_draft", "write", "Draft the AGM notice with the explanatory statement for special business")
def agm_draft(eng_id: int, actor=None):
    c = Ctx(eng_id, actor)
    if c.decided("agm_required", "AGM") is False:
        raise ValueError("A one person company need not hold an AGM; no notice is drafted")
    ds = check_dates_for(c)
    L = [f"# NOTICE OF THE ANNUAL GENERAL MEETING", f"{c.client}", f"CIN: {c.fact('cin')}  Registered office: {c.fact('registered_office')}", "",
         f"NOTICE is hereby given that the Annual General Meeting of the members of {c.client} will be held on {c.fact('agm_date')} at {c.fact('agm_time')} at {c.fact('agm_venue')} to transact the following business:", "",
         "## Ordinary business",
         f"1. To receive, consider and adopt the audited financial statements for the financial year ended 31 March {int(c.e['fy'][:4]) + 1} and the reports of the Board of Directors and the Auditors thereon."]
    n = 2
    for x in _lines(c.f["ordinary_business_extra"]["value"]) if c.has("ordinary_business_extra") else []:
        L.append(f"{n}. {x}")
        n += 1
    if not c.has("ordinary_business_extra"):
        L.append("[[Further ordinary business, e.g. director retiring by rotation, appointment of auditors: add in the facts]]")
    sb = _lines(c.f["special_business"]["value"]) if c.has("special_business") else []
    if sb:
        L += ["", "## Special business"]
        for i, x in enumerate(sb, n):
            L.append(f"{i}. {x}")
            n = i + 1
        L += ["", "## Explanatory statement under section 102"]
        for i, x in enumerate(sb, 1):
            L += [f"**Item {i}: {x}**", "[[All material facts concerning the item, including the nature and extent of the interest, financial or otherwise, of every director, the manager (if any), every other key managerial personnel and their relatives, and any information that lets members understand the scope and implications of the item and decide]]", ""]
    L += ["", f"By order of the Board of Directors", f"Place: {c.fact('board_place')}", f"Date of notice: {c.fact('notice_date')}", "",
          "> Notes to members (proxy, record date, e-voting, attendance, and the like) are not generated: they are not in the verified rule set. The company secretary adds them."]
    text = "\n".join(L)
    path = _save(c, "AGM_NOTICE", "Notice of AGM (draft)", text)
    return {"path": path, "text": text, "missing": sorted(set(c.missing)), "date_findings": ds}


# ------------------------------------------------------------------------------------------------- date chain
def _d(s):
    return _dt.date.fromisoformat(s) if s else None


def _add_months(d, m):
    y, mo = divmod(d.month - 1 + m, 12)
    year, month = d.year + y, mo + 1
    import calendar
    return _dt.date(year, month, min(d.day, calendar.monthrange(year, month)[1]))


def check_dates_for(c):
    fy_end = _dt.date(int(c.e["fy"][:4]) + 1, 3, 31)
    g = lambda k: _d(c.f[k]["value"]) if k in c.f else None  # noqa: E731
    bd, rd, nd, ad, prev = g("board_approval_date"), g("report_date"), g("notice_date"), g("agm_date"), g("previous_agm_date")
    out = []

    def f(code, sev, msg):
        out.append({"code": code, "severity": sev, "message": msg})

    if bd and bd <= fy_end:
        f("board_before_year_end", "error", "Board approval of the statements cannot be on or before the year end")
    if bd and rd and rd < bd:
        f("report_before_board", "error" if c.e["our_role"] != "COMPILATION" else "warn",
          f"The auditor's report date {rd} is before the Board approval date {bd}; the report is dated on or after the Board's approval")
    if not (bd and rd) and c.e["our_role"] != "COMPILATION":
        f("dates_missing", "info", "Set the Board approval date and the report date to check the chain")
    if rd and ad and ad < rd:
        f("agm_before_report", "error", "The AGM is before the auditor's report date")
    if ad:
        first = c.f.get("first_agm", {}).get("value")
        if first:
            limit = _add_months(fy_end, 9)
            lab = "9 months from the end of the first financial year"
        else:
            limit, lab = _add_months(fy_end, 6), "6 months from the end of the financial year"
        if ad > limit:
            f("agm_late", "error", f"The AGM {ad} is later than {limit} ({lab}, section 96); an extension needs the Registrar's approval, which is not assessed here")
        if prev and ad > _add_months(prev, 15):
            f("agm_gap", "error", f"More than 15 months between the previous AGM {prev} and {ad} (section 96)")
    if nd and ad:
        need = int(rules_loader.value("agm.s101_notice"))
        clear = (ad - nd).days - 1          # excluding the day of the notice and the day of the meeting
        if clear < need:
            ok = c.f.get("short_notice_consent", {}).get("value")
            f("short_notice", "warn" if ok else "error", f"{clear} clear days between notice and meeting; section 101 needs {need}" +
              ("; shorter notice is allowed only with the members' consent recorded (you recorded it)" if ok else "; shorter notice needs the consent the Act requires, and none is recorded"))
        if bd and nd < bd:
            f("notice_before_board", "warn", "The notice is dated before the Board approved the statements")
    return out


@tool("reports.check_dates", "propose", "Date chain and clear-days checks for the Board, audit report and AGM")
def check_dates(eng_id: int, actor=None):
    c = Ctx(eng_id, actor)
    out = check_dates_for(c)
    now = _dt.datetime.now().isoformat(timespec="seconds")
    with db.tx():
        # only open findings are refreshed; anything a person resolved or remarked on stays
        db.x("DELETE FROM finding WHERE eng_id=? AND source='dates' AND status='open' AND remark IS NULL", (eng_id,))
        for x in out:
            if db.q1("SELECT 1 y FROM finding WHERE eng_id=? AND source='dates' AND code=? AND detail=?", (eng_id, x["code"], x["message"])):
                continue
            db.x("INSERT INTO finding(eng_id, source, code, severity, title, detail, status, updated) VALUES (?,?,?,?,?,?,'open',?)",
                 (eng_id, "dates", x["code"], x["severity"], x["message"][:80], x["message"], now))
    return {"findings": out, "ok": not any(x["severity"] == "error" for x in out)}
