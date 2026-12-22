"""S7: applicability decisions follow rules.json on hand-checked cases; unknown facts leave a decision undetermined;
report drafts invent nothing; role gating; date chain and clear days."""
import pytest

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_TB, _gen, _setup

SMALL = dict(is_public=False, holding_or_subsidiary=False, holding_or_subsidiary_of_public=False, is_section8=False,
             special_act=False, is_opc=False, is_dormant=False, is_startup=False, is_bank_or_insurance=False,
             paid_up_capital=5000000, turnover_prev_year=80000000, reserves_surplus=2000000, max_borrowings_bank_fi=0,
             max_borrowings_any=0, total_revenue=90000000, turnover_latest_audited=80000000)


def _facts(harness, eng, d):
    for k, v in d.items():
        harness.call_as("applicability.set_fact", "t", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "Board minutes, synthetic"})


def _dec(harness, eng):
    return {x["name"]: x for x in harness.call_as("applicability.run", "t", "maker", {"eng_id": eng})["decisions"]}


def _eng(harness, role="AUDIT"):
    from backend import db
    eng, ids = _setup(harness, DIV1_TB, "DIV1")
    db.x("UPDATE engagement SET our_role=? WHERE id=?", (role, eng))
    return eng


def test_small_private_company_is_exempt_where_the_rules_say():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _facts(harness, eng, SMALL)
        d = _dec(harness, eng)
        assert d["small_company"]["result"] is True
        assert d["cash_flow_required"]["result"] is False
        assert d["caro_applies"]["result"] is False and d["ifc_reporting_applies"]["result"] is False
        assert d["board_report"]["result"] == "abridged" and d["agm_required"]["result"] is True
        assert d["audit_report_screens"]["result"] is True


def test_larger_private_company_and_the_ifc_borrowing_limit():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        big = dict(SMALL, paid_up_capital=150000000, turnover_latest_audited=400000000, max_borrowings_any=200000000, max_borrowings_bank_fi=200000000)
        _facts(harness, eng, big)
        d = _dec(harness, eng)
        assert d["small_company"]["result"] is False and d["cash_flow_required"]["result"] is True
        assert d["caro_applies"]["result"] is True and d["board_report"]["result"] == "full"
        assert d["ifc_reporting_applies"]["result"] is False           # turnover < 50 crore and borrowings <= 25 crore
        _facts(harness, eng, {"max_borrowings_any": 300000000})
        assert _dec(harness, eng)["ifc_reporting_applies"]["result"] is True
        _facts(harness, eng, {"turnover_latest_audited": 500000000, "max_borrowings_any": 1})
        assert _dec(harness, eng)["ifc_reporting_applies"]["result"] is True   # turnover must be LESS than 50 crore


def test_public_company_and_missing_facts():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        d = _dec(harness, eng)
        assert d["small_company"]["result"] is None and "paid_up_capital" in d["small_company"]["missing"]
        _facts(harness, eng, dict(SMALL, is_public=True))
        d = _dec(harness, eng)
        assert d["small_company"]["result"] is False and d["caro_applies"]["result"] is True
        assert d["ifc_reporting_applies"]["result"] is True


def test_set_fact_needs_evidence_valid_value_and_a_writer():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        with pytest.raises(ValueError):
            harness.call_as("applicability.set_fact", "t", "maker", {"eng_id": eng, "key": "is_public", "value": "yes", "evidence": ""})
        with pytest.raises(ValueError):
            harness.call_as("applicability.set_fact", "t", "maker", {"eng_id": eng, "key": "opinion_type", "value": "great", "evidence": "x y z"})
        with pytest.raises(ValueError):
            harness.call_as("applicability.set_fact", "t", "maker", {"eng_id": eng, "key": "agm_date", "value": "31/07/2026", "evidence": "x y z"})
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("applicability.set_fact", "t", "agent", {"eng_id": eng, "key": "is_public", "value": "yes", "evidence": "abc"})
        assert harness.call_as("applicability.facts", "t", "agent", {"eng_id": eng})["facts"]


def test_suggestions_come_from_the_statements():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        s = {x["key"]: x["value"] for x in harness.call_as("applicability.suggest", "t", "maker", {"eng_id": eng})["suggestions"]}
        assert s["paid_up_capital"] == 500000.0 and s["total_revenue"] == 2000000.0


def test_auditor_report_is_gated_by_role_and_invents_nothing():
    with fresh_data_dir():
        from backend import harness
        comp = _eng(harness, "COMPILATION")
        with pytest.raises(ValueError):
            harness.call_as("reports.auditor_draft", "t", "maker", {"eng_id": comp})
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness, "AUDIT_WITH_DRAFTING")
        _gen(harness, eng)
        _facts(harness, eng, dict(SMALL, paid_up_capital=150000000, pending_litigation="none", foreseeable_losses="none",
                                  iepf_delay="none_due", funds_representation="ok", dividend="compliant", audit_trail="operated"))
        r = harness.call_as("reports.auditor_draft", "t", "maker", {"eng_id": eng})
        t = r["text"]
        assert "DRAFT FOR THE SIGNING AUDITOR" in t and r["template_status"] == "unverified"
        assert "Opinion type selected by the signing auditor: [[Opinion (signing auditor's choice)]]" in t   # never auto-selected
        assert "Annexure A" in t and "3(xxi)" in t and "3(viii)" in t
        assert "no pending litigations" in t and "section 123" in t and "Section 144 note" in t
        assert "UDIN: [[UDIN]]" in r["missing"] or "UDIN" in r["missing"]
        assert "Balance Sheet" in t and "Statement of Profit and Loss" in t
        assert harness.call_as("reports.auditor_draft", "t", "maker", {"eng_id": eng})["path"].endswith("auditor_report.md")
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("reports.auditor_draft", "t", "agent", {"eng_id": eng})


def test_board_report_abridged_vs_full_and_highlights_from_statements():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _gen(harness, eng)
        _facts(harness, eng, SMALL)
        r = harness.call_as("reports.board_draft", "t", "maker", {"eng_id": eng})
        assert r["kind"] == "abridged" and "Rule 8A" in r["text"] and "2,000,000.00" in r["text"] and "680,000.00" in r["text"]
        assert "Conservation of energy" not in r["text"] and "Directors appointed or who resigned" in r["text"]
        _facts(harness, eng, dict(paid_up_capital=150000000))
        r = harness.call_as("reports.board_draft", "t", "maker", {"eng_id": eng})
        assert r["kind"] == "full" and "Conservation of energy" in r["text"] and "section 186" in r["text"]


def test_agm_notice_opc_refused_and_clear_days_and_date_chain():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _facts(harness, eng, dict(SMALL, is_opc=True))
        with pytest.raises(ValueError):
            harness.call_as("reports.agm_draft", "t", "maker", {"eng_id": eng})
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _facts(harness, eng, dict(SMALL, board_approval_date="2026-07-10", report_date="2026-07-05", notice_date="2026-08-01", agm_date="2026-08-20"))
        codes = {x["code"]: x for x in harness.call_as("reports.check_dates", "t", "maker", {"eng_id": eng})["findings"]}
        assert codes["report_before_board"]["severity"] == "error"
        assert codes["short_notice"]["severity"] == "error" and "18 clear days" in codes["short_notice"]["message"]
        _facts(harness, eng, dict(report_date="2026-07-12", agm_date="2026-08-23"))
        ok = harness.call_as("reports.check_dates", "t", "agent", {"eng_id": eng})
        assert ok["ok"] and not ok["findings"]                    # 21 clear days exactly, inside 6 months
        _facts(harness, eng, dict(agm_date="2026-10-15"))
        late = {x["code"] for x in harness.call_as("reports.check_dates", "t", "maker", {"eng_id": eng})["findings"]}
        assert "agm_late" in late
        _facts(harness, eng, dict(agm_date="2026-08-20", short_notice_consent=True))
        sev = {x["code"]: x["severity"] for x in harness.call_as("reports.check_dates", "t", "maker", {"eng_id": eng})["findings"]}
        assert sev["short_notice"] == "warn"
        n = harness.call_as("reports.agm_draft", "t", "maker", {"eng_id": eng})
        assert "Annual General Meeting" in n["text"] and "ordinary business" in n["text"].lower()
