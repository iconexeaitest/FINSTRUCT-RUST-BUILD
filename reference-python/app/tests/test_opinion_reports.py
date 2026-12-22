"""Opinion engine (opinion.py) and the Word report structure and wording fixes of beta 1. SYNTHETIC data only."""
import re

import pytest

from tests.conftest import fresh_data_dir
from tests.test_word_reports import _export, _facts, _ready, _text


def _call(harness, name, role="maker", **kw):
    return harness.call_as(name, "t", role, kw)


def _set_fs(db, eng, label, amount, py=None, statement=None):
    sql = "UPDATE fs_line SET amount=?, py_amount=? WHERE eng_id=? AND label=?" + (" AND statement=?" if statement else "")
    db.x(sql, (amount, py, eng, label) + ((statement,) if statement else ()))


def _distressed(db, eng):
    """Net worth negative and falling, loss, current liabilities above current assets (lakhs, synthetic)."""
    _set_fs(db, eng, "Total shareholders' funds", -12.0, -4.0)
    _set_fs(db, eng, "Profit for the year", -8.0, -3.0)
    _set_fs(db, eng, "Total current assets", 2.0, 3.0)
    _set_fs(db, eng, "Total current liabilities", 9.0, 7.0)


def _generated(harness):
    from tests.test_reports import _eng
    from tests.test_statements import _gen
    eng = _eng(harness)
    assert not _gen(harness, eng, units="lakhs").get("blocked")
    return eng


# ------------------------------------------------------------------------------------------------- opinion engine
def test_clean_company_gets_an_unmodified_proposal():
    with fresh_data_dir():
        from backend import harness, opinion
        eng = _generated(harness)
        r = opinion.evaluate(eng)
        assert r["proposal"]["opinion"] == "unmodified"
        assert r["proposal"]["eom"] == [] and r["proposal"]["om"] == [] and r["proposal"]["gc_para"] == ""
        assert not [t for t in r["triggers"] if t["consequence"] in ("gc", "eom", "qualified", "adverse", "disclaimer")]
        assert r["metrics"]["net_worth_cy"] == 13.0 and r["metrics"]["net_worth_negative"] is False
        assert r["rules_applied"] and all("metric" in x and "operator" in x for x in r["rules_applied"])


def test_negative_and_falling_net_worth_proposes_going_concern_and_emphasis_with_the_figures():
    with fresh_data_dir():
        from backend import db, harness, opinion
        eng = _generated(harness)
        _distressed(db, eng)
        r = opinion.evaluate(eng)
        m = r["metrics"]
        assert m["net_worth_negative"] is True and m["net_worth_trend"] == "declining" and m["net_worth_negative_increasing"] is True
        assert m["current_ratio_cy"] == 0.22 and m["loss_cy"] is True and m["cash_loss_cy"] is True
        ids = {t["rule_id"]: t for t in r["triggers"]}
        assert {"NW_NEG", "NW_NEG_INC", "LOSS_CY", "CURRENT_RATIO", "GC_COUNT"} <= set(ids)
        assert ids["NW_NEG"]["value"] is True and "net_worth_negative" in ids["NW_NEG"]["evidence"]
        p = r["proposal"]
        assert p["opinion"] == "unmodified"
        assert "material uncertainty" in p["gc_para"] and "(12.00)" in p["gc_para"] + " ".join(p["eom"])
        assert len(p["eom"]) == 1 and "negative" in p["eom"][0]
        assert p["proposal_only"] is True
        assert opinion.get_decision(eng) is None


def test_user_defined_rules_and_the_mild_comment():
    with fresh_data_dir():
        from backend import db, harness, opinion
        eng = _generated(harness)
        _distressed(db, eng)
        rules = [{"id": "U1", "name": "Weak liquidity", "metric": "current_ratio_cy", "operator": "<", "threshold": 0.5, "consequence": "qualified",
                  "text": "Liquidity is {current_ratio_cy}"},
                 {"id": "U2", "name": "Mild", "metric": "net_worth_negative_increasing", "operator": "==", "threshold": True, "consequence": "mild",
                  "text": "shareholders' funds being negative in an increasing trend"}]
        r = opinion.evaluate(eng, rules)
        assert [x["id"] for x in r["rules_applied"]] == ["U1", "U2"]
        assert r["proposal"]["opinion"] == "qualified"
        assert r["proposal"]["mild"] == "shareholders' funds being negative in an increasing trend"
        assert any("subject to" in c for c in r["proposal"]["cautions"])
        assert next(t for t in r["triggers"] if t["rule_id"] == "U1")["text"] == "Liquidity is 0.22"
        with pytest.raises(ValueError):
            opinion.evaluate(eng, [{"metric": "nope", "operator": "<", "threshold": 1, "consequence": "eom"}])
        with pytest.raises(ValueError):
            opinion.evaluate(eng, [{"metric": "loss_cy", "operator": "~", "threshold": 1, "consequence": "eom"}])
        saved = _call(harness, "opinion.save_rules", eng_id=eng, rules=rules)
        assert saved["default"] is False and opinion.evaluate(eng)["proposal"]["opinion"] == "qualified"
        assert _call(harness, "opinion.save_rules", eng_id=eng, rules=[])["default"] is True
        assert opinion.evaluate(eng)["proposal"]["opinion"] == "unmodified"
        assert len(opinion.default_rules()) >= 10 and {"metric", "operator", "threshold", "consequence", "text"} <= set(opinion.default_rules()[0])


def test_caro_answers_feed_the_triggers():
    with fresh_data_dir():
        from backend import harness, opinion
        eng = _generated(harness)
        _facts(harness, eng, {"caro_xix": '{"status": "negative", "remark": "A material uncertainty exists."}',
                              "caro_xvii": '{"status": "negative", "remark": "Cash losses of 5 in the year."}'})
        r = opinion.evaluate(eng)
        assert r["metrics"]["material_uncertainty_reported"] is True and r["metrics"]["cash_loss_reported"] is True
        assert "CARO_MU" in {t["rule_id"] for t in r["triggers"]} and r["proposal"]["gc_para"]


def test_only_a_person_confirms_the_opinion():
    with fresh_data_dir():
        from backend import db, harness, opinion
        from backend.harness import PermissionDenied
        eng = _generated(harness)
        _distressed(db, eng)
        decision = {"opinion": "unmodified", "eom": ["Attention is drawn to the negative net worth."], "mild_comment": "shareholders' funds being negative"}
        with pytest.raises(PermissionDenied):
            _call(harness, "opinion.confirm", role="agent", eng_id=eng, decision=decision)
        with pytest.raises(PermissionDenied):
            opinion.apply_override(eng, decision, actor="bot", role="agent")
        assert opinion.get_decision(eng) is None
        with pytest.raises(ValueError):
            _call(harness, "opinion.confirm", eng_id=eng, decision={"opinion": "qualified"})
        with pytest.raises(ValueError):
            _call(harness, "opinion.confirm", eng_id=eng, decision={"opinion": "maybe"})
        out = _call(harness, "opinion.confirm", eng_id=eng, decision=decision)["decision"]
        assert out["confirmed_by"] == "t" and out["opinion"] == "unmodified" and out["differs_from_proposal"] is True
        assert opinion.get_decision(eng)["eom"] == ["Attention is drawn to the negative net worth."]
        assert _call(harness, "opinion.decision", role="agent", eng_id=eng)["decision"]["opinion"] == "unmodified"


# ------------------------------------------------------------------------------------------------- reports use the decision
def test_auditor_and_board_reports_use_the_confirmed_decision():
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        decision = {"opinion": "qualified", "basis": "We were unable to obtain confirmation of the balance of one debtor of 4 lakh.",
                    "eom": ["We draw attention to Note 9 on the negative net worth."], "om": ["The comparative figures were audited by another auditor."],
                    "gc_para": "We draw attention to Note 9, which indicates a material uncertainty about going concern.",
                    "mild_comment": "shareholders' funds being negative in an increasing trend"}
        _call(harness, "opinion.confirm", eng_id=eng, decision=decision)
        docs = _export(harness, eng, docs=["auditor", "board"], allow_draft=True)
        aud = "\n".join(_text(docs["auditor"]["path"]))
        assert "Qualified Opinion" in aud and "except for the effects of the matter described in the Basis for Qualified Opinion" in aud
        assert "We were unable to obtain confirmation of the balance of one debtor" in aud
        assert "We draw attention to Note 9 on the negative net worth." in aud and "audited by another auditor" in aud
        assert "material uncertainty about going concern" in aud
        assert ", subject to shareholders' funds being negative in an increasing trend, of the state of affairs" in aud
        brd = "\n".join(_text(docs["board"]["path"]))
        assert "section 134(3)(f)" in brd and "contains a qualified opinion" in brd
        assert any("134(3)(f)" in x for x in docs["board"]["missing"])
        _call(harness, "opinion.confirm", eng_id=eng, decision={**decision, "board_explanation": "The Board has obtained the confirmation after the year end."})
        docs = _export(harness, eng, docs=["board"], allow_draft=True)
        assert not any("134(3)(f)" in x for x in docs["board"]["missing"])
        assert "The Board has obtained the confirmation after the year end." in "\n".join(_text(docs["board"]["path"]))


def test_a_placeholder_left_in_the_decision_keeps_the_report_a_draft():
    with fresh_data_dir():
        from backend import db, harness, opinion
        eng = _ready(harness)
        _distressed(db, eng)
        p = opinion.evaluate(eng)["proposal"]
        _call(harness, "opinion.confirm", eng_id=eng, decision={"opinion": "unmodified", "eom": p["eom"], "gc_para": p["gc_para"],
                                                              "board_explanation": "Explained."})
        r = _export(harness, eng, docs=["auditor"])["auditor"]
        assert r["written"] is False and any("going-concern" in x for x in r["missing"])


# ------------------------------------------------------------------------------------------------- document structure and wording
def test_board_report_has_heading_styles_a_toc_field_and_page_numbers():
    import zipfile
    from docx import Document
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        _facts(harness, eng, {"board_annexures": "Annexure I to the Board's Report\nH2: Part A\nsome text\nH3: Sub part\nmore text"})
        docs = _export(harness, eng, docs=["board", "auditor", "notice"])
        path = docs["board"]["path"]
        d = Document(path)
        styles = {p.style.name for p in d.paragraphs}
        assert {"Title", "Heading 1", "Heading 2", "Heading 3"} <= styles
        assert [p.text for p in d.paragraphs if p.style.name == "Heading 2" and p.text == "Part A"]
        assert any(p.style.name == "toc 1" for p in d.paragraphs)
        with zipfile.ZipFile(path) as z:
            body = z.read("word/document.xml").decode("utf8")
            settings = z.read("word/settings.xml").decode("utf8")
            footer = "".join(z.read(n).decode("utf8") for n in z.namelist() if n.startswith("word/footer"))
        assert 'TOC \\o "1-3" \\h \\z \\u' in body and body.count('w:fldCharType="begin"') >= 1 and body.count('w:fldCharType="end"') >= 1
        assert '<w:updateFields w:val="true"' in settings
        assert " PAGE " in footer and " NUMPAGES " in footer
        assert {t.style.name for t in d.tables} <= {"Table Grid", "Normal Table"} and "Table Grid" in {t.style.name for t in d.tables}
        aud = Document(docs["auditor"]["path"])
        assert [p.text for p in aud.paragraphs if p.style.name == "Heading 2" and p.text == "Opinion"]
        assert any(p.style.name == "Heading 1" and "Annexure A".upper() in p.text for p in aud.paragraphs)


def test_caro_remark_can_replace_the_standard_text_and_published_comparatives_are_used():
    with fresh_data_dir():
        from backend import harness
        eng = _ready(harness)
        _facts(harness, eng, {
            "caro_iii_a": '{"status": "affirmative", "remark": "REPLACE: The Company has not made investments in companies. However, it has granted loans to employees as below:\\nTo whom | Amount\\nEmployees | 0.28"}',
            "caro_xvii": '{"status": "negative", "remark": "REPLACE: The Company has not incurred any cash losses during the current year."}',
            "highlights_py_published": "Revenue from operations: 99.5\nnot a line\nEBITDA: abc",
            "scrutinizer": "e-mail: scrutinizer@example.test"})
        docs = _export(harness, eng, docs=["auditor", "board", "notice"])
        aud = "\n".join(_text(docs["auditor"]["path"]))
        assert "However, it has granted loans to employees as below:" in aud
        assert "stood guarantee or provided security as under" not in aud and "In respect of cash losses we report as under" not in aud
        assert "The Company has not incurred any cash losses during the current year." in aud
        brd = _text(docs["board"]["path"])
        assert "99.50" in brd
        ntc = "\n".join(_text(docs["notice"]["path"]))
        assert "the Scrutinizer (e-mail: scrutinizer@example.test)" in ntc and "appointed by the Board" not in ntc


def test_published_comparatives_parser():
    from backend import word_reports as W

    class F:
        @staticmethod
        def v(k):
            return "EBITDA: (2.11)\nProfit before tax: (41.01)\nProfit before exceptional items and tax: (41.01)\nTax expense: 1.65\nbad: 3\nTotal income: x"

        has = staticmethod(lambda k: True)
    got = W._published_py(F)
    assert got == {"ebitda": -2.11, "pbt": -41.01, "pbe": -41.01, "tax": 1.65}
