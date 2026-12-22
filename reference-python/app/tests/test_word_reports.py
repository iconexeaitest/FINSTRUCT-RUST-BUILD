"""Word reports: a fully answered engagement prints no placeholders; the explanatory statement uses the notice's item numbers;
one date format; 'Chartered Accountants' once per signature block; missing answers block the file. SYNTHETIC data only."""
import datetime as dt
import json
import re

import pytest

from tests.conftest import fresh_data_dir
from tests.test_reports import _eng, _facts

SKIP = {"opinion_basis", "emphasis_of_matter", "going_concern_uncertainty", "other_matter", "s143_3_e_observations", "s143_3_g_remark",
        "directors_disqualified_details", "iepf_delay_details", "funds_exception_details", "dividend_details", "audit_trail_details", "ifc_basis",
        "directors_names", "profit_ratio", "director_reappointment_details", "pending_litigation_note"}
DATES = {"report_date": "2026-05-16", "board_approval_date": "2026-05-16", "board_report_date": "2026-08-01", "notice_date": "2026-08-01",
         "agm_date": "2026-09-09", "previous_agm_date": "2025-09-29", "book_closure_from": "2026-09-03", "book_closure_to": "2026-09-09",
         "evoting_from": "2026-09-04", "evoting_to": "2026-09-08", "cutoff_date": "2026-09-02"}
SPECIAL = ("Approval of a material related party transaction\nSpecial resolution\nRESOLVED THAT approval is given.\n---\n"
           "Increase in borrowing powers\nSpecial resolution\nRESOLVED THAT the Board may borrow.")


def _all_facts():
    from backend import applicability as A
    out = {}
    for k, d in A.DEFS.items():
        if k in SKIP or k.startswith("eps_"):
            continue
        kind = d[0]
        if kind == A.STATUS:
            out[k] = json.dumps({"status": d[2][0], "remark": "Synthetic remark for the clause."})
        elif kind == A.CHOICE:
            out[k] = d[2][0]
        elif kind == A.BOOL:
            out[k] = False
        elif kind == A.DATE:
            out[k] = DATES.get(k, "2026-05-16")
        elif kind == A.INT:
            out[k] = 4
        elif kind in (A.INR, A.NUM):
            out[k] = 1000000
        else:
            out[k] = f"Synthetic answer for {k}."
    out.update(is_public=True, is_listed=True, directors_not_disqualified=True, independent_directors_declaration=True, evoting_offered=True,
               report_on_standalone=True, agm_number=17, agm_mode="vc_oavm", firm_name="ABC & Co, Chartered Accountants", agm_time="11:00 a.m. (IST)",
               key_audit_matters="Revenue recognition\nTiming of revenue at year end.\n||\nWe tested cut-off on a sample.",
               ordinary_business_extra="To re-appoint Mr. A as a director retiring by rotation\n---\nTo appoint the statutory auditors",
               special_business=SPECIAL, explanatory_statement="Facts about the related party transaction.\n---\nFacts about the borrowing powers.",
               evoting_start_time="9:00 a.m.", ifc_opinion="unmodified", opinion_type="unmodified", maternity_benefit=True)
    return out


def _ready(harness):
    from tests.test_statements import _gen
    eng = _eng(harness)
    assert not _gen(harness, eng, units="lakhs").get("blocked")
    _facts(harness, eng, _all_facts())
    return eng


def _text(path):
    from docx import Document
    d = Document(path)
    paras = [p.text for p in d.paragraphs]
    for t in d.tables:
        for row in t.rows:
            for c in row.cells:
                paras += [p.text for p in c.paragraphs]
    return paras


def _export(harness, eng, **kw):
    return harness.call_as("reports.word_export", "t", "maker", {"eng_id": eng, **kw})["documents"]


def test_fully_answered_engagement_prints_no_placeholders_and_one_date_format():
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        docs = _export(harness, eng)
        for name, d in docs.items():
            assert d["written"] and not d["draft"] and d["missing"] == [], (name, d["missing"])
            body = "\n".join(_text(d["path"]))
            assert "[[" not in body and "Not yet answered" not in body and "placeholder" not in body.lower()
            assert not re.search(r"\b20\d\d-\d\d-\d\d\b", body), name                 # no ISO dates anywhere
        aud = "\n".join(_text(docs["auditor"]["path"]))
        assert "Date: 16 May 2026" in aud and "ANNEXURE A TO THE INDEPENDENT AUDITOR'S REPORT" in aud and "ANNEXURE B" in aud
        assert "Key Audit Matter" in aud and "Revenue recognition" in aud
        assert "Date: 1 August 2026" in "\n".join(_text(docs["board"]["path"]))
        assert "Wednesday, 9 September 2026" in "\n".join(_text(docs["notice"]["path"]))


def test_chartered_accountants_printed_once_per_signature_block():
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        paras = _text(_export(harness, eng, docs=["auditor"])["auditor"]["path"])
        blocks = [i for i, p in enumerate(paras) if p.startswith("For ABC & Co")]
        assert len(blocks) == 3                                                     # main report, Annexure A, Annexure B
        assert all(paras[i] == "For ABC & Co" and paras[i + 1] == "Chartered Accountants" for i in blocks)
        assert sum(1 for p in paras if p.strip() == "Chartered Accountants") == 3
        assert not any("Chartered Accountants" in p and p.startswith("For ") for p in paras)


def test_explanatory_statement_uses_the_notice_item_numbers():
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        paras = _text(_export(harness, eng, docs=["notice"])["notice"]["path"])
        body = "\n".join(paras)
        assert any(p.startswith("4.\tApproval of a material related party") for p in paras)
        assert any(p.startswith("5.\tIncrease in borrowing powers") for p in paras)
        assert "Item No. 4: Approval of a material related party transaction" in body
        assert "Item No. 5: Increase in borrowing powers" in body
        assert "Item No. 1:" not in body and "Item 1:" not in body
        assert "Item Nos. 4 and 5" in body


def test_unanswered_caro_clause_blocks_the_file_and_a_draft_marks_it():
    with fresh_data_dir():
        from backend import db, harness
        eng = _ready(harness)
        db.x("DELETE FROM fact WHERE eng_id=? AND key='caro_vii_b'", (eng,))
        d = _export(harness, eng, docs=["auditor"])["auditor"]
        assert not d["written"] and d["path"] is None
        assert any("CARO 3(vii)(b)" in m for m in d["missing"])
        dr = _export(harness, eng, docs=["auditor"], allow_draft=True)["auditor"]
        assert dr["written"] and dr["draft"] and dr["path"].endswith("_DRAFT.docx")
        assert "Not yet answered: CARO 3(vii)(b)" in "\n".join(_text(dr["path"]))


def test_modified_opinions_change_the_headings_and_drop_kam_for_a_disclaimer():
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        _facts(harness, eng, {"opinion_type": "qualified", "opinion_basis": "Inventory of Rs 10 lakh was not counted."})
        body = "\n".join(_text(_export(harness, eng, docs=["auditor"])["auditor"]["path"]))
        assert "Qualified Opinion" in body and "Basis for Qualified Opinion" in body and "Inventory of Rs 10 lakh was not counted." in body
        assert "except for the effects of the matter" in body
        _facts(harness, eng, {"opinion_type": "disclaimer"})
        body = "\n".join(_text(_export(harness, eng, docs=["auditor"])["auditor"]["path"]))
        assert "Disclaimer of Opinion" in body and "We do not express an opinion" in body
        assert "Key Audit Matters" not in body and "Information Other than" not in body


def test_status_facts_validate_and_need_a_remark_where_it_is_the_text():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        call = lambda v: harness.call_as("applicability.set_fact", "t", "maker", {"eng_id": eng, "key": "caro_vii_b", "value": v, "evidence": "file"})  # noqa: E731
        with pytest.raises(ValueError):
            call(json.dumps({"status": "qualified", "remark": ""}))
        with pytest.raises(ValueError):
            call(json.dumps({"status": "affirmative", "remark": " "}))               # affirmative prints the table: remark required
        with pytest.raises(ValueError):
            call({"status": "maybe"})
        call({"status": "negative", "remark": ""})


def test_formatters_and_notice_date_checks():
    from backend import word_reports as W
    assert W.fmt_date("2026-05-16") == "16 May 2026" and W.fmt_date(dt.date(2026, 9, 9), weekday=True) == "Wednesday, 9 September 2026"
    assert W.fmt_amount(101334734, 0) == "10,13,34,734" and W.fmt_amount(-4.91) == "(4.91)" and W.fmt_amount(1234567.891) == "12,34,567.89"
    assert W.fmt_amount(0) == "-" and W.fmt_money(10.13, "crores") == "₹ 10.13 crore"
    assert W.firm_display("SRSV & Associates, Chartered Accountants") == "SRSV & Associates"
    assert [W.ordinal(n) for n in (1, 2, 3, 11, 17, 22)] == ["1st", "2nd", "3rd", "11th", "17th", "22nd"]
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        _facts(harness, eng, {"cutoff_date": "2026-08-20", "evoting_to": "2026-09-07"})
        checks = _export(harness, eng, docs=["notice"])["notice"]["date_checks"]
        assert any("cut-off" in c for c in checks) and any("day before the AGM" in c for c in checks)


def test_board_report_sections_annexures_and_notice_notes_follow_the_facts():
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        _facts(harness, eng, {"highlights_note": "Previous-year figures differ from the published ones by 0.01 owing to rounding.",
                              "maternity_benefit": True, "board_annexures": "Annexure I to the Board's Report\nRatio | Value\nChairman | 14 : 1\n"
                              "---\nAnnexure II to the Board's Report\nNot applicable.", "scrutinizer": "e-mail: scrutiny@example.com",
                              "director_reappointment_details": "Name of the Director: Mr. A\nDIN: 01234567", "rta_name": "Example RTA Ltd"})
        docs = _export(harness, eng)
        board = "\n".join(_text(docs["board"]["path"]))
        for want in ("owing to rounding", "COMPLIANCE WITH THE MATERNITY BENEFIT ACT, 1961", "AUDIT COMMITTEE", "PREVENTION OF INSIDER TRADING",
                     "EMPLOYEE STOCK OPTIONS AND SWEAT EQUITY", "ANNEXURE I TO THE BOARD'S REPORT", "ANNEXURE II TO THE BOARD'S REPORT", "14 : 1"):
            assert want in board, want
        aud = "\n".join(_text(docs["auditor"]["path"]))
        assert "is regular in depositing undisputed statutory dues" in aud and "generally been regular" not in aud
        notice = "\n".join(_text(docs["notice"]["path"]))
        assert "scrutinised by the Scrutinizer (e-mail: scrutiny@example.com)" in notice and "appointed by the Board" not in notice
        assert "Example RTA Ltd" in notice and "Form SH-13" in notice
        assert "Regulation 36(3) of the Listing Regulations" in notice and "01234567" in notice
