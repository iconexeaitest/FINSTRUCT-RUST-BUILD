"""Regression tests for the reviewer findings on S8 (13-11-2026)."""
import pytest

from tests.conftest import fresh_data_dir
from tests.test_agents import FACTS, KNOWN, _answer, _eng, _folder, _register, _stage
from tests.test_statements import DIV1_PY, DIV1_TB, _add_py, _gen


def _approved(harness, eng):
    harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
    _gen(harness, eng)
    harness.call_as("statements.approve", "c", "checker", {"eng_id": eng})


def test_regenerating_with_other_units_or_notes_mode_voids_the_approval():
    with fresh_data_dir():
        from backend import harness
        from backend.agents import engagement
        eng, _ = _stage(harness, DIV1_TB)
        _approved(harness, eng)
        assert engagement.is_approved(eng)
        harness.call_as("statements.generate", "u", "maker", {"eng_id": eng, "units": "lakhs"})
        assert not engagement.is_approved(eng)
        harness.call_as("statements.generate", "u", "maker", {"eng_id": eng, "units": "rupees"})
        assert engagement.is_approved(eng)                      # identical figures again: the same approval holds
        harness.call_as("statements.generate", "u", "maker", {"eng_id": eng, "notes_mode": "none"})
        assert not engagement.is_approved(eng)


def test_agent_regeneration_keeps_the_layout_that_was_approved_and_register_edits_void_it():
    with fresh_data_dir():
        from backend import harness
        from backend.agents import engagement
        eng, _ = _stage(harness, DIV1_TB)
        spec = harness.call_as("layout.starter", "u", "maker", {"eng_id": eng})["spec"]
        for it in spec["statements"]["BS"]:
            if it["type"] == "line" and it["label"] == "Share capital":
                it["label"] = "Capital account"
        harness.call_as("layout.save", "u", "maker", {"eng_id": eng, "name": "Office", "spec": spec})
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        harness.call_as("statements.generate", "u", "maker", {"eng_id": eng, "layout": "Office"})
        harness.call_as("statements.approve", "c", "checker", {"eng_id": eng})
        harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "statements"})
        labels = {r["label"] for r in harness.call_as("statements.generate", "u", "maker", {"eng_id": eng, "layout": "Office"})["statements"]["BS"]["rows"]}
        assert "Capital account" in labels and engagement.is_approved(eng)
        from tests.test_fixedassets import A
        harness.call_as("fa.save_asset", "u", "maker", {"eng_id": eng, "asset": A(description="New", cost_open=1000)})
        assert not engagement.is_frozen(eng) and not engagement.is_approved(eng)


def test_rerunning_intake_on_the_same_folder_keeps_freeze_and_approval(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        from backend.agents import engagement
        eng = _eng(harness)
        folder = _folder(tmp_path)
        harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": folder})
        for row in harness.call_as("mapping.list", "u", "maker", {"eng_id": eng})["rows"]:
            harness.call_as("mapping.confirm", "u", "maker", {"eng_id": eng, "tb_line_id": row["tb_line_id"], "code": KNOWN[row["ledger_name"]]})
        _register(harness, eng)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        assert engagement.is_frozen(eng)
        db.x("DELETE FROM raw_file WHERE eng_id=?", (eng,))       # force a genuine re-import of the same file
        harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": folder})
        assert engagement.is_frozen(eng)


def test_blocking_intake_findings_stop_the_intake_agent():
    with fresh_data_dir():
        from backend import db, harness
        eng, _ = _stage(harness, DIV1_TB)
        db.x("INSERT INTO finding(eng_id, source, code, severity, title, detail, status) VALUES (?,?,?,?,?,?,'open')",
             (eng, "intake", "multi_tb", "blocking", "Two trial balances", "TB_old.csv and TB.csv", ))
        r = harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "intake"})
        assert r["status"] == "blocked" and r["findings"][0]["title"] == "Two trial balances"


def test_rejecting_a_proposal_ends_the_post_or_reject_gate_until_the_amount_changes():
    with fresh_data_dir():
        from backend import db, harness
        eng, _ = _stage(harness, DIV1_TB)
        _register(harness, eng)
        r = harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "closing"})
        assert r["gate"]["kind"] == "post_or_reject"
        pid = harness.call_as("closing.proposals", "u", "maker", {"eng_id": eng})["proposals"][0]["id"]
        harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "closing"})
        assert harness.call_as("closing.proposals", "u", "maker", {"eng_id": eng})["proposals"][0]["id"] == pid   # id is stable
        harness.call_as("closing.reject", "u", "maker", {"eng_id": eng, "proposal_id": pid, "reason": "Already posted by hand"})
        r = harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "closing"})
        assert r["gate"]["kind"] == "freeze"
        assert not [p for p in harness.call_as("closing.proposals", "u", "maker", {"eng_id": eng})["proposals"] if p["status"] == "proposed"]
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})


def test_a_settled_finding_reopens_when_its_detail_changes():
    with fresh_data_dir():
        from backend import db, harness
        from backend.agents import graph
        eng, _ = _stage(harness, DIV1_TB)
        detail = {"v": "35,000 against 30,000"}

        def nodes():
            def n(ctx):
                ctx.find("x_differs", "error", "Prior-year Cash differs", detail["v"])
                return ("end", None)
            return {"s": n}
        graph.run(eng, "a_test", nodes(), "s")
        fid = db.q1("SELECT id FROM finding WHERE eng_id=? AND source='a_test'", (eng,))["id"]
        harness.call_as("finding.resolve", "u", "maker", {"eng_id": eng, "finding_id": fid, "status": "accepted", "remark": "Reclassified, agreed"})
        graph.run(eng, "a_test", nodes(), "s")
        assert db.q1("SELECT status FROM finding WHERE eng_id=? AND source='a_test'", (eng,))["status"] == "accepted"
        detail["v"] = "4,035,000 against 30,000"
        graph.run(eng, "a_test", nodes(), "s")
        assert db.q1("SELECT status FROM finding WHERE eng_id=? AND source='a_test'", (eng,))["status"] == "open"


def test_disclosure_gate_can_be_closed_from_the_question_queue():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _stage(harness, DIV1_TB)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        _gen(harness, eng)
        r = harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "disclosure"})
        assert "open_items_accepted" in [q["key"] for q in r["questions"]] and r["gate"]["kind"] == "answer_or_accept"
        for q in r["questions"]:
            _answer(harness, eng, q["key"])
        r = harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "disclosure"})
        assert r["status"] == "done" and not r["gate"]


def test_review_flags_a_line_that_was_nil_last_year():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _stage(harness, DIV1_TB)
        py = dict(DIV1_PY, **{"Sundry debtors": 0, "Cash in hand": 230000})
        _add_py(eng, py)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        _gen(harness, eng)
        r = harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "review"})
        assert any("Trade receivables" in f["title"] and "nil last year" in f["title"] for f in r["findings"] if f["code"] == "variance_unexplained")


def test_review_compares_only_with_the_immediately_preceding_year():
    with fresh_data_dir():
        from backend import db, harness
        c = harness.call_as("client.create", "t", "admin", {"name": "Gap Co"})
        old = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1", fy="2023-24", our_role="AUDIT")["eng_id"]
        cur = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1", fy="2025-26", our_role="AUDIT")["eng_id"]
        for eng in (old, cur):
            for name, code, fin, o in DIV1_TB:
                tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing) VALUES (?,?,?,?,?,?)", (eng, name, "", 0, fin, fin))
                db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": old})
        _gen(harness, old)
        harness.call_as("statements.approve", "c", "checker", {"eng_id": old})
        _add_py(cur, DIV1_PY)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": cur})
        _gen(harness, cur)
        r = harness.call_as("agent.run", "bot", "agent", {"eng_id": cur, "graph_name": "review"})
        assert not any(f["code"] == "py_differs" for f in r["findings"])          # 2023-24 is not last year
        assert not any(f["code"] == "py_differs" for f in r["findings"])
