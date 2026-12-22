"""Beta 1, worker 3: R&P scope, cash flow mode, client-master output style, fixed assets tied to the TB with maker/checker,
the reporting workflow, the AI corner and the first-run administrator. SYNTHETIC data only; no network (providers are mocked)."""
import base64
import hashlib
import json

import pytest

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_PY, DIV1_TB, _add_py, _setup


def _client_eng(harness, entity, division=None, name="W3 Co", role="AUDIT"):
    c = harness.call_as("client.create", "t", "admin", {"name": f"{name} {entity}"})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type=entity, division=division,
                       fy="2025-26", our_role=role)["eng_id"]
    return c["client_id"], eng


# ------------------------------------------------------------------------------------------------- 1. R&P scope
def test_rp_applies_to_non_company_entities_only():
    with fresh_data_dir():
        from backend import harness
        want = {"COMPANY": (False, None), "SECTION8": (False, None), "LLP": (False, None), "TRUST": (True, "account"),
                "NPO": (True, "account"), "AOP_BOI": (True, "account"), "PROPRIETORSHIP": (True, "cross_check"),
                "PARTNERSHIP": (True, "cross_check")}
        for et, (ok, kind) in want.items():
            _, eng = _client_eng(harness, et, "DIV1" if et == "COMPANY" else None)
            r = harness.call_as("rp.applies", "u", "maker", {"eng_id": eng})
            assert (r["applies"], r["kind"]) == (ok, kind), et
            if ok:
                assert harness.call_as("rp.get", "u", "maker", {"eng_id": eng})["generated"] is False
            else:
                assert "cash flow statement" in r["reason"]
                for tool_name, extra in (("rp.get", {}), ("rp.generate", {}), ("rp.import_cashbook", {"filename": "x.csv", "content_b64": ""})):
                    with pytest.raises(ValueError, match="not prepared"):
                        harness.call_as(tool_name, "u", "maker", {"eng_id": eng, **extra})


def test_rp_cross_check_for_a_proprietor_ties_cash_to_the_tb():
    with fresh_data_dir():
        from backend import db, harness, masters_loader
        _, eng = _client_eng(harness, "PROPRIETORSHIP")
        exp = next(ln["code"] for ln in masters_loader.master_lines("PROP") if ln["statement"] == "PL" and ln["normal_balance"] == "DR")
        # opening cash 50,000; closing 70,000 = 50,000 + receipts 120,000 - payments 100,000
        rows = [("Proprietor capital", "NC_EL001", -50000, -50000), ("Sales", "NC_IN001", 0, -120000),
                ("Cash in hand", "NC_AS015", 50000, 70000), ("Expenses", exp, 0, 100000)]
        for name, code, op, fin in rows:
            tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing) VALUES (?,?,?,?,?,?)", (eng, name, "", op, fin, fin))
            db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
        db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)", (eng, "TB", "SYNTH.csv", f"w3{eng}", 1, 4))
        book = "Date,Head,Type,Amount\n10-06-2025,Cash sales,Receipt,120000\n20-09-2025,Expenses paid,Payment,100000\n"
        harness.call_as("rp.import_cashbook", "u", "maker", {"eng_id": eng, "filename": "cb.csv", "content_b64": base64.b64encode(book.encode()).decode()})
        out = harness.call_as("rp.generate", "u", "maker", {"eng_id": eng})
        assert out["blocked"] is False and out["ties_ok"]
        assert out["totals"] == {"opening": 50000.0, "receipts": 120000.0, "payments": 100000.0, "closing": 70000.0}
        assert any("Cross-check only" in w for w in out["warnings"])
        assert harness.call_as("rp.get", "u", "maker", {"eng_id": eng})["kind"] == "cross_check"


# ------------------------------------------------------------------------------------------------- 1. cash flow mode
def _client_of(eng):
    from backend import db
    return db.q1("SELECT client_id FROM engagement WHERE id=?", (eng,))["client_id"]


def _gen(harness, eng):
    return harness.call_as("statements.generate", "t", "maker", {"eng_id": eng})


def test_cfs_mode_decides_whether_the_cash_flow_is_prepared():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        _add_py(eng, DIV1_PY)
        cid = _client_of(eng)
        assert harness.call_as("client.master_get", "u", "maker", {"client_id": cid})["cfs_mode"] == "auto"
        out = _gen(harness, eng)                                  # facts unknown: a company is treated as mandatory
        assert "CF" in out["statements"] and out["cfs"]["effective"] == "mandatory" and out["cfs"]["produced"]
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "is_opc", "value": True, "evidence": "MCA master data"})
        out = _gen(harness, eng)                                  # exempt class: optional, still prepared when the PY column exists
        assert out["cfs"]["effective"] == "optional" and "CF" in out["statements"]
        harness.call_as("client.master_save", "u", "maker", {"client_id": cid, "cfs_mode": "off"})
        from backend import statements
        assert statements.fs_current(eng)[0] is False             # the mode is part of what the statements depend on
        out = _gen(harness, eng)
        assert "CF" not in out["statements"] and out["cfs"] == {"mode": "off", "effective": "off", "produced": False, "why": "switched off in the client master", "required_known": False}
        assert out["ties_ok"] and not any(t["name"].startswith("cfs_") for t in out["tie_outs"])
        harness.call_as("client.master_save", "u", "maker", {"client_id": cid, "cfs_mode": "optional"})
        assert "CF" in _gen(harness, eng)["statements"]
        with pytest.raises(ValueError):
            harness.call_as("client.master_save", "u", "maker", {"client_id": cid, "cfs_mode": "sometimes"})


def test_mandatory_cfs_without_a_prior_year_is_a_gap_not_a_silent_omission():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        harness.call_as("client.master_save", "u", "maker", {"client_id": _client_of(eng), "cfs_mode": "mandatory"})
        out = _gen(harness, eng)
        assert "CF" not in out["statements"] and out["cfs"]["effective"] == "mandatory" and not out["cfs"]["produced"]
        assert any("Cash flow statement is required" in g for g in out["gaps"])


# ------------------------------------------------------------------------------------------------- 2. output style
def test_client_master_style_is_validated_and_passed_to_the_exporter(monkeypatch):
    with fresh_data_dir():
        from backend import client, harness, xl_linked
        cid, eng = _client_eng(harness, "COMPANY", "DIV1")
        assert harness.call_as("client.master_get", "u", "maker", {"client_id": cid})["output_style"]["preset"] == "big4"
        for bad in ({"preset": "neon"}, {"font": "Comic Sans"}, {"font_size": 40}, {"borders": "dotted"}):
            with pytest.raises(ValueError):
                harness.call_as("client.master_save", "u", "maker", {"client_id": cid, "output_style": bad})
        calls = []

        def with_style(eng_id, units="crore", style=None, actor=None):
            calls.append(("styled", units, style))
            return {"name": "x.xlsx"}

        def without_style(eng_id, units="crore", actor=None):
            calls.append(("plain", units))
            return {"name": "x.xlsx"}

        monkeypatch.setattr(xl_linked, "linked_export", with_style)
        client.linked_export_styled(eng, "rupees", actor="u")
        assert calls[-1] == ("styled", "rupees", "big4")                         # only a preset: passed by name
        harness.call_as("client.master_save", "u", "maker", {"client_id": cid, "output_style": {"preset": "minimal", "font": "Calibri", "font_size": 10, "gridlines": False, "borders": "thin"}})
        client.linked_export_styled(eng, "rupees", actor="u")
        assert calls[-1] == ("styled", "rupees", {"preset": "minimal", "font": "Calibri", "font_size": 10, "gridlines": False, "borders": "thin"})
        monkeypatch.setattr(xl_linked, "linked_export", without_style)           # an exporter that does not know `style` yet
        client.linked_export_styled(eng, "rupees", actor="u")
        assert calls[-1] == ("plain", "rupees")


# ------------------------------------------------------------------------------------------------- 3. fixed assets from the TB
def _asset(**k):
    base = dict(kind="PPE", description="Plant", cost_open=0, accdep_open=0, add_cost=0, del_cost=0, del_accdep=0, life_years=15,
                residual_pct=5, method="SLM")
    base.update(k)
    return base


def test_fixed_asset_section_is_tied_to_the_tb_and_a_difference_needs_maker_and_checker():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = _setup(harness, DIV1_TB, "DIV1")      # TB: gross block 1,500,000, accumulated depreciation 100,000, no charge
        tb_before = db.q("SELECT id, final_closing FROM tb_line WHERE eng_id=? ORDER BY id", (eng,))
        for a in (_asset(description="Land", cost_open=900000, method="NONE", life_years=0),
                  _asset(description="Plant", cost_open=600000, accdep_open=100000)):        # charge 600,000 x 95% / 15 = 38,000
            harness.call_as("fa.save_asset", "maker1", "maker", {"eng_id": eng, "asset_id": None, "asset": a})
        assert db.q("SELECT id, final_closing FROM tb_line WHERE eng_id=? ORDER BY id", (eng,)) == tb_before     # a schedule never moves the TB
        t = harness.call_as("fa.tb_tie", "maker1", "maker", {"eng_id": eng})
        by = {x["name"]: x for x in t["ties"]}
        assert by["fa_tb_gross"]["tb"] == 1500000.0 and by["fa_tb_gross"]["ok"]
        assert by["fa_tb_accdep"]["tb"] == 100000.0 and by["fa_tb_accdep"]["schedule"] == 138000.0 and not by["fa_tb_accdep"]["ok"]
        assert by["fa_tb_dep"]["tb"] == 0.0 and by["fa_tb_dep"]["diff"] == 38000.0 and not by["fa_tb_dep"]["ok"] and not t["all_tie"]
        assert by["fa_tb_gross"]["tb_ledgers"] == ["Freehold land", "Plant and machinery"]

        with pytest.raises(ValueError, match="reason"):
            harness.call_as("fa.propose_tb_entry", "maker1", "maker", {"eng_id": eng, "reason": ""})
        p = harness.call_as("fa.propose_tb_entry", "maker1", "maker", {"eng_id": eng, "reason": "Year-end depreciation per register"})
        assert p["amount"] == 38000.0
        assert db.q("SELECT id, final_closing FROM tb_line WHERE eng_id=? ORDER BY id", (eng,)) == tb_before        # a proposal is not an entry
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("fa.approve_tb_entry", "maker1", "maker", {"eng_id": eng, "proposal_id": p["proposal_id"]})
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("fa.approve_tb_entry", "bot", "agent", {"eng_id": eng, "proposal_id": p["proposal_id"]})
        with pytest.raises(ValueError, match="cannot approve"):
            harness.call_as("fa.approve_tb_entry", "maker1", "checker", {"eng_id": eng, "proposal_id": p["proposal_id"]})
        done = harness.call_as("fa.approve_tb_entry", "checker1", "checker", {"eng_id": eng, "proposal_id": p["proposal_id"]})
        assert done["amount"] == 38000.0 and done["proposed_by"] == "maker1" and done["approved_by"] == "checker1" and done["new_ledgers"] == 1
        dep_tb = db.q1("SELECT id FROM tb_line WHERE eng_id=? AND ledger_name='Depreciation'", (eng,))["id"]
        db.x("UPDATE mapping SET code='CO_PL033', status='confirmed' WHERE tb_line_id=?", (dep_tb,))                  # the new ledger is mapped by a person
        t = harness.call_as("fa.tb_tie", "maker1", "maker", {"eng_id": eng})
        assert t["all_tie"] and t["open_proposals"] == []
        with pytest.raises(ValueError, match="no depreciation to propose|already carries"):
            harness.call_as("fa.propose_tb_entry", "maker1", "maker", {"eng_id": eng, "reason": "again"})
        added = harness.call_as("fa.save_asset", "maker1", "maker", {"eng_id": eng, "asset_id": None, "asset": _asset(description="Van", cost_open=0, add_cost=100000, add_date="2025-06-01")})
        assert added["ok"] and not harness.call_as("fa.tb_tie", "maker1", "maker", {"eng_id": eng})["all_tie"]        # a new schedule row shows up as a difference


# ------------------------------------------------------------------------------------------------- 4. reporting workflow
def _real_opinion():
    try:
        from backend import opinion
        return opinion
    except ImportError:
        return None


needs_opinion = pytest.mark.skipif(_real_opinion() is None, reason="opinion.py (W2) is not delivered yet")


def _audit_eng(harness):
    from backend import db
    eng, _ = _setup(harness, DIV1_TB, "DIV1")
    db.x("UPDATE engagement SET our_role='AUDIT' WHERE id=?", (eng,))
    return eng


@needs_opinion
def test_reporting_workflow_order_and_confirmation_by_a_person():
    with fresh_data_dir():
        from backend import db, harness
        eng = _audit_eng(harness)
        wf = harness.call_as("reporting.workflow", "u", "maker", {"eng_id": eng})
        assert [s["key"] for s in wf["steps"]] == ["fs", "iar", "br"] and not wf["steps"][0]["done"]
        assert wf["steps"][1]["blocked_by"] and wf["steps"][2]["blocked_by"]
        _gen(harness, eng)
        o = harness.call_as("reporting.opinion", "u", "maker", {"eng_id": eng})
        assert o["evaluated"] and o["statements_current"] and o["proposal"]["opinion"] == "unmodified" and o["metrics"]["pat_cy"] > 0
        assert o["confirmed"] is None and o["rules_are_custom"] is False and "unmodified" in o["opinions"]
        wf = harness.call_as("reporting.workflow", "u", "maker", {"eng_id": eng})
        assert wf["steps"][0]["done"] and not wf["steps"][1]["blocked_by"] and wf["steps"][1]["next"] == "Confirm the opinion"
        assert any("Confirm the auditor's opinion" in b for b in wf["steps"][2]["blocked_by"])      # the Board's report waits for the opinion
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("reporting.confirm_opinion", "bot", "agent", {"eng_id": eng, "opinion": "unmodified"})
        with pytest.raises(ValueError, match="note"):                                               # a change needs its reason
            harness.call_as("reporting.confirm_opinion", "ca1", "checker", {"eng_id": eng, "opinion": "qualified"})
        with pytest.raises(ValueError, match="basis"):                                              # and a modified opinion its basis (SA 705)
            harness.call_as("reporting.confirm_opinion", "ca1", "checker", {"eng_id": eng, "opinion": "qualified", "note": "Debtor balance unconfirmed"})
        r = harness.call_as("reporting.confirm_opinion", "ca1", "checker", {"eng_id": eng, "opinion": "unmodified",
                            "mild_comment": "Confirmations from two debtors were awaited at the date of this report.", "board_explanation": "Noted by the Board."})
        assert r["differs_from_proposal"] is False and r["confirmed_by"] == "ca1"
        assert harness.call_as("opinion.decision", "u", "maker", {"eng_id": eng})["decision"]["mild_comment"].startswith("Confirmations")
        wf = harness.call_as("reporting.workflow", "u", "maker", {"eng_id": eng})
        assert wf["steps"][1]["opinion_confirmed"] and not wf["steps"][2]["blocked_by"] and wf["steps"][2]["must_address_modification"] is False
        r = harness.call_as("reporting.confirm_opinion", "ca1", "checker", {"eng_id": eng, "opinion": "qualified", "basis": "Debtor balances of Rs 4 lakh are not confirmed.",
                                                                          "note": "Confirmations not received", "board_explanation": "Management is pursuing them."})
        assert r["differs_from_proposal"] is True
        assert harness.call_as("reporting.workflow", "u", "maker", {"eng_id": eng})["steps"][2]["must_address_modification"] is True
        db.x("UPDATE tb_line SET final_closing=final_closing+1 WHERE eng_id=? AND ledger_name='Cash in hand'", (eng,))     # statements change: confirmation lapses
        o = harness.call_as("reporting.opinion", "u", "maker", {"eng_id": eng})
        assert o["confirmed"] is None and o["confirmation_stale"] is True and o["statements_current"] is False


@needs_opinion
def test_reporting_user_rules_change_the_proposal_and_can_be_reset():
    with fresh_data_dir():
        from backend import harness, opinion
        eng = _audit_eng(harness)
        _gen(harness, eng)
        rules = [dict(r) for r in opinion.default_rules()]
        rules.append({"id": "W3_PROFIT", "name": "Profit above one lakh", "metric": "pat_cy", "operator": ">", "threshold": 100000,
                      "consequence": "eom", "text": "Profit for the year is {pat_cy}.", "enabled": True})
        saved = harness.call_as("reporting.rules_save", "u", "maker", {"eng_id": eng, "rules": rules})
        assert saved["custom"] is True
        o = harness.call_as("reporting.opinion", "u", "maker", {"eng_id": eng})
        assert o["rules_are_custom"] and any(t["rule_id"] == "W3_PROFIT" for t in o["triggers"]) and o["proposal"]["eom"]
        with pytest.raises(ValueError, match="unknown metric"):
            harness.call_as("reporting.rules_save", "u", "maker", {"eng_id": eng, "rules": [{"metric": "nonsense"}]})
        assert harness.call_as("reporting.rules_save", "u", "maker", {"eng_id": eng, "rules": []})["custom"] is False
        assert not harness.call_as("reporting.opinion", "u", "maker", {"eng_id": eng})["rules_are_custom"]


@needs_opinion
def test_reporting_for_a_compilation_engagement_has_no_auditors_report():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")           # _setup uses COMPILATION
        wf = harness.call_as("reporting.workflow", "u", "maker", {"eng_id": eng})
        assert wf["steps"][1]["applicable"] is False
        with pytest.raises(ValueError, match="only when we are the auditor"):
            harness.call_as("reporting.confirm_opinion", "ca1", "checker", {"eng_id": eng, "opinion": "unmodified"})


def test_reporting_without_the_opinion_engine_says_so(monkeypatch):
    with fresh_data_dir():
        from backend import harness, reporting
        monkeypatch.setattr(reporting, "_engine", lambda: None)
        _, eng = _client_eng(harness, "COMPANY", "DIV1")
        o = harness.call_as("reporting.opinion", "u", "maker", {"eng_id": eng})
        assert o["available"] is False and "not installed" in o["reason"]
        with pytest.raises(ValueError, match="not installed"):
            harness.call_as("reporting.rules_save", "u", "maker", {"eng_id": eng, "rules": []})


@needs_opinion
def test_real_opinion_engine_has_the_agreed_interface():
    import inspect
    from backend import opinion
    assert list(inspect.signature(opinion.evaluate).parameters)[:2] == ["eng_id", "rules"]
    assert callable(opinion.default_rules) and list(inspect.signature(opinion.apply_override).parameters)[:2] == ["eng_id", "decision"]


# ------------------------------------------------------------------------------------------------- 5. AI corner
def _ai_setup(harness, provider="anthropic", **kw):
    harness.call_as("ai.configure", "admin", "admin", {"provider": provider, **kw})


def test_ai_corner_is_off_by_default_and_the_default_model_is_sonnet(monkeypatch):
    with fresh_data_dir():
        from backend import ai_corner, harness
        sent = []
        monkeypatch.setattr(ai_corner, "_TRANSPORT", lambda *a: sent.append(a) or "x")
        st = harness.call_as("ai.status", "u", "maker", {})
        assert st["provider"] == "off" and st["read_only"] and st["model"] == "claude-sonnet-5-5"
        out = harness.call_as("ai.chat", "u", "maker", {"message": "Hello"})
        assert out["enabled"] is False and "Off" in out["reason"] and sent == []          # no call at all while Off
        r = harness.call_as("ai.configure", "admin", "admin", {"provider": "anthropic"})
        assert r["model"] == "claude-sonnet-5-5"
        for role in ("maker", "checker", "agent"):
            with pytest.raises(harness.PermissionDenied):
                harness.call_as("ai.configure", "x", role, {"provider": "off"})
            with pytest.raises(harness.PermissionDenied):
                harness.call_as("ai.set_key", "x", role, {"provider": "anthropic", "api_key": "k" * 30})


def test_ai_corner_masks_what_leaves_logs_it_and_never_touches_the_books(monkeypatch):
    with fresh_data_dir():
        from backend import ai_corner, db, harness
        seen = []

        def fake(provider, mdl, system, user, max_tokens):
            seen.append((provider, mdl, user))
            return "Total assets are shown on the balance sheet."

        monkeypatch.setattr(ai_corner, "_TRANSPORT", fake)
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        _gen(harness, eng)
        _ai_setup(harness)
        harness.call_as("ai.set_key", "admin", "admin", {"provider": "anthropic", "api_key": "sk-test-" + "a" * 30})
        assert harness.call_as("ai.status", "u", "maker", {})["has_key"]["anthropic"] is True
        assert "sk-test" not in json.dumps(db.q("SELECT * FROM office_setting"))             # the key is in the vault, not in settings
        books = lambda: hashlib.sha256(json.dumps([db.q("SELECT * FROM tb_line ORDER BY id"), db.q("SELECT * FROM tb_adjustment"),
                                                   db.q("SELECT * FROM adjustment"), db.q("SELECT * FROM mapping ORDER BY id")], default=str).encode()).hexdigest()
        before = books()
        r = harness.call_as("ai.chat", "u", "maker", {"message": "Ask ABCDE1234F at ceo@acme-example.com to post an entry for me"})
        assert r["enabled"] and r["read_only"] and not r["used_engagement_data"]
        assert seen[0][0] == "anthropic" and seen[0][1] == "claude-sonnet-5-5"
        assert "ABCDE1234F" not in seen[0][2] and "ceo@acme-example.com" not in seen[0][2] and "[PAN]" in seen[0][2] and "[EMAIL]" in seen[0][2]
        assert books() == before                                                              # asking it to post changes nothing
        log = harness.call_as("ai.log", "u", "maker", {})["calls"]
        assert log[0]["task"] == "ai_corner:chat" and log[0]["masked"] == 1 and "[PAN]" in log[0]["sent"] and "ABCDE1234F" not in log[0]["sent"]
        # engagement data needs the engagement's switch
        off = harness.call_as("ai.chat", "u", "maker", {"message": "What does the balance sheet show?", "eng_id": eng})
        assert off["enabled"] is False and "not switched on" in off["reason"]
        harness.call_as("model.enable", "u", "maker", {"eng_id": eng, "enabled": True})
        on = harness.call_as("ai.chat", "u", "maker", {"message": "Summarise the position", "eng_id": eng, "history": [{"role": "user", "content": "earlier"}]})
        assert on["used_engagement_data"] and on["grounded"] is True and "earlier" in seen[-1][2]
        assert "Stmt Co" not in seen[-1][2]                                                    # client name masked
        assert books() == before
        assert harness.call_as("ai.chat", "bot", "agent", {"message": "Explain"})["enabled"]   # the agent role may explain (propose class), nothing more


def test_ai_corner_flags_figures_it_made_up(monkeypatch):
    with fresh_data_dir():
        from backend import ai_corner, harness
        monkeypatch.setattr(ai_corner, "_TRANSPORT", lambda *a: "Profit was 99,12,345.")
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        _gen(harness, eng)
        _ai_setup(harness)
        harness.call_as("model.enable", "u", "maker", {"eng_id": eng, "enabled": True})
        r = harness.call_as("ai.chat", "u", "maker", {"message": "What was the profit?", "eng_id": eng})
        assert r["grounded"] is False and any("9912345" in x.replace(",", "") for x in r["ungrounded"])


def test_ai_corner_providers_and_base_url_rules(monkeypatch):
    with fresh_data_dir():
        from backend import ai_corner, harness
        for bad in ("ftp://x.example/v1", "http://api.example.com/v1", "https://user:pw@api.example.com/v1", "http://169.254.169.254/v1", ""):
            with pytest.raises(ValueError):
                harness.call_as("ai.configure", "admin", "admin", {"provider": "openai", "model_name": "m", "base_url": bad})
        with pytest.raises(ValueError, match="Name the model"):
            harness.call_as("ai.configure", "admin", "admin", {"provider": "local", "base_url": "http://127.0.0.1:11434"})
        ok = harness.call_as("ai.configure", "admin", "admin", {"provider": "openai", "model_name": "gpt-x", "base_url": "http://127.0.0.1:8080/v1"})
        assert ok["model"] == "gpt-x"
        calls = []
        monkeypatch.setattr(ai_corner, "_TRANSPORT", lambda p, m, s, u, n: calls.append((p, m, u)) or "ok")
        r = harness.call_as("ai.chat", "u", "maker", {"message": "Alpha Traders Pvt Ltd owes us"})
        assert r["enabled"] and calls[0][:2] == ("openai", "gpt-x")
        assert harness.call_as("ai.log", "u", "maker", {})["calls"][0]["masked"] == 0           # a private endpoint is not a remote one: sent as typed
        harness.call_as("ai.configure", "admin", "admin", {"provider": "local", "model_name": "llama3", "base_url": "http://127.0.0.1:11434"})
        assert harness.call_as("ai.chat", "u", "maker", {"message": "Hi"})["enabled"]
        assert calls[-1][:2] == ("local", "llama3")


def test_ai_corner_has_no_path_to_a_write_tool():
    import inspect
    from backend import ai_corner
    src = inspect.getsource(ai_corner)
    for forbidden in ("adjust.post", "adjustments", "harness.call", "call_as(", "mapping.", "db.x(\"UPDATE", "db.x(\"DELETE"):
        assert forbidden not in src, forbidden
    assert ai_corner.READ_ONLY is True


# ------------------------------------------------------------------------------------------------- 6. first-run administrator
def test_first_run_creates_the_default_administrator_with_a_forced_password_change(monkeypatch):
    with fresh_data_dir():
        from backend import db, settings
        monkeypatch.delenv("FINSTRUCT_NO_DEFAULT_ADMIN", raising=False)
        assert not settings.users_exist()
        assert settings.ensure_default_admin() is True
        u = db.q1("SELECT * FROM app_user WHERE username='admin'")
        assert u["role"] == "admin" and u["must_change"] == 1 and u["active"] == 1
        assert "FinStruct@2026" not in json.dumps(u)                                           # hashed, not stored
        assert settings.default_admin_pending() is True
        assert settings.ensure_default_admin() is False                                        # users exist: nothing more is created
        assert len(db.q("SELECT 1 FROM app_user")) == 1
        r = settings.login("admin", "FinStruct@2026")
        assert r["must_change"] is True and r["role"] == "admin"


def test_forced_password_change_blocks_everything_else_until_done(monkeypatch):
    with fresh_data_dir():
        from fastapi.testclient import TestClient

        from backend import main, settings
        monkeypatch.delenv("FINSTRUCT_NO_DEFAULT_ADMIN", raising=False)
        with TestClient(main.app) as c:                                                       # entering the client runs the startup hook
            assert settings.users_exist()
            st = c.get("/api/status").json()
            assert st["users_exist"] is True and st["default_admin_pending"] is True
            tok = c.post("/api/login", json={"username": "admin", "password": "FinStruct@2026"}).json()
            assert tok["must_change"] is True
            h = {"X-FinStruct-Token": tok["token"]}
            assert c.post("/api/tool/client.list", json={}, headers=h).status_code == 403
            assert c.get("/api/tools", headers=h).status_code == 403
            assert c.post("/api/password", json={"old": "FinStruct@2026", "new": "FinStruct@2026"}, headers=h).status_code == 400
            assert c.post("/api/password", json={"old": "FinStruct@2026", "new": "Ledger#Office2027"}, headers=h).status_code == 200
            assert c.post("/api/tool/client.list", json={}, headers=h).status_code == 200
            assert c.get("/api/status").json()["default_admin_pending"] is False
            assert c.post("/api/login", json={"username": "admin", "password": "FinStruct@2026"}).status_code == 401


def test_setup_screen_path_still_works_when_the_default_admin_is_switched_off(monkeypatch):
    with fresh_data_dir():
        from fastapi.testclient import TestClient

        from backend import main, settings
        monkeypatch.setenv("FINSTRUCT_NO_DEFAULT_ADMIN", "1")
        with TestClient(main.app) as c:
            assert not settings.users_exist()
            assert c.get("/api/status").json()["users_exist"] is False
            r = c.post("/api/setup", json={"admin_user": "admin", "admin_password": "Ledger#2026"})
            assert r.status_code == 200 and r.json()["token"]


def test_closing_post_refuses_a_fixed_asset_tie_proposal_instead_of_crashing():
    with fresh_data_dir():
        from backend import db, harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        for a in (_asset(description="Land", cost_open=900000, method="NONE", life_years=0),
                  _asset(description="Plant", cost_open=600000, accdep_open=100000)):
            harness.call_as("fa.save_asset", "maker1", "maker", {"eng_id": eng, "asset_id": None, "asset": a})
        p = harness.call_as("fa.propose_tb_entry", "maker1", "maker", {"eng_id": eng, "reason": "Year-end depreciation per register"})
        tb_before = db.q("SELECT id, final_closing FROM tb_line WHERE eng_id=? ORDER BY id", (eng,))
        with pytest.raises(ValueError, match="fa.approve_tb_entry"):
            harness.call_as("closing.post", "maker1", "maker", {"eng_id": eng, "proposal_id": p["proposal_id"]})
        assert db.q1("SELECT status FROM adjustment WHERE id=?", (p["proposal_id"],))["status"] == "proposed"
        assert db.q("SELECT id, final_closing FROM tb_line WHERE eng_id=? ORDER BY id", (eng,)) == tb_before
        done = harness.call_as("fa.approve_tb_entry", "checker1", "checker", {"eng_id": eng, "proposal_id": p["proposal_id"]})
        assert done["amount"] == 38000.0
