"""S8: agents 0-9 from a synthetic folder to a full draft pack; each planted error raises its finding; a precedent is
offered on the second occurrence; the agent role writes and approves nothing. All data is SYNTHETIC."""
import csv

import pytest

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_PY, DIV1_TB, _gen, _setup

FACTS = dict(is_public=False, is_listed=False, is_opc=False, is_section8=False, is_dormant=False, is_startup=False,
             is_bank_or_insurance=False, special_act=False, holding_or_subsidiary=False, holding_or_subsidiary_of_public=False,
             paid_up_capital=150000000, turnover_prev_year=900000000, reserves_surplus=20000000, max_borrowings_bank_fi=5000000,
             max_borrowings_any=5000000, total_revenue=2000000, turnover_latest_audited=900000000, net_worth=0,
             pending_litigation="none", foreseeable_losses="none", iepf_delay="none_due", funds_representation="ok",
             dividend="none", audit_trail="operated", opinion_type="unmodified", directors_not_disqualified=True,
             firm_name="XYZ and Co", firm_frn="000000S", partner_name="A Partner", membership_no="000000", udin="SYNTHETIC-UDIN",
             place="Chennai", board_place="Chennai", report_date="2026-07-12", board_approval_date="2026-07-10", cin="U00000TN2000PTC000000",
             registered_office="1 Synthetic Road, Chennai", agm_date="2026-08-20", notice_date="2026-07-25", agm_time="11:00 am",
             agm_venue="Registered office", board_meetings=5, state_of_affairs="Synthetic: trading as usual",
             frauds_reported="None", auditor_remarks_reply="None", material_changes="None", director_changes="None",
             significant_orders="None", related_party_aoc2="None", annual_return_url="https://example.invalid/ar",
             transfer_to_reserves="Nil", dividend_recommended="Nil", nil_notes_ack=True, intake_confirmed=True, open_items_accepted=True)


KNOWN = {n: c for n, c, _, _ in DIV1_TB}


def _code_name(code):
    from backend import masters_loader
    return next(ln["sub_heading"] for ln in masters_loader.master_lines("DIV1") if ln["code"] == code)


def _folder(tmp_path, with_py=True):
    d = tmp_path / "incoming"
    d.mkdir()
    with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(["Ledger", "Final Closing CY"] + (["Prev Year Figure"] if with_py else []))
        for name, code, fin, _ in DIV1_TB:
            w.writerow([name, fin] + ([DIV1_PY[name]] if with_py else []))
    return str(d)


def _eng(harness, role="AUDIT", name="Agent Co"):
    c = harness.call_as("client.create", "t", "admin", {"name": name})
    e = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1",
                      fy="2025-26", our_role=role)
    return e["eng_id"]


def _answer(harness, eng, key):
    v = FACTS.get(key, "None")
    harness.call_as("agent.answer", "u", "maker", {"eng_id": eng, "key": key, "value": v, "evidence": "Synthetic test pack"})


def _drive(harness, eng, folder, log=None):
    """A person working through every gate the autopilot reaches."""
    r = harness.call_as("agent.autopilot", "u", "maker", {"eng_id": eng, "folder": folder})
    for _ in range(60):
        if r["complete"]:
            return r
        kind = r["gate"]["kind"]
        log is not None and log.append((r["stopped_at"], kind))
        if kind in ("answer_facts", "answer_or_accept", "signing_auditor", "confirm_entity"):
            for q in r["questions"]:
                _answer(harness, eng, q["key"])
        elif kind == "confirm_mappings":
            lst = harness.call_as("mapping.list", "u", "maker", {"eng_id": eng})
            from backend import masters_loader
            dep = next(ln["code"] for ln in masters_loader.master_lines("DIV1") if ln["heading"] == "Depreciation and amortisation expense")
            for row in lst["rows"]:
                if row["status"] != "confirmed":
                    code = dep if row["ledger_name"] == "Depreciation" else KNOWN[row["ledger_name"]]
                    harness.call_as("mapping.confirm", "u", "maker", {"eng_id": eng, "tb_line_id": row["tb_line_id"], "code": code})
        elif kind == "post_or_reject":
            for p in harness.call_as("closing.proposals", "u", "maker", {"eng_id": eng})["proposals"]:
                if p["status"] == "proposed":
                    harness.call_as("closing.post", "u", "maker", {"eng_id": eng, "proposal_id": p["id"]})
        elif kind == "freeze":
            harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        elif kind == "approve_statements":
            harness.call_as("statements.approve", "c", "checker", {"eng_id": eng})
        elif kind == "resolve_findings":
            for f in harness.call_as("finding.list", "u", "maker", {"eng_id": eng, "status": "open"})["findings"]:
                harness.call_as("finding.resolve", "u", "maker", {"eng_id": eng, "finding_id": f["id"], "status": "accepted", "remark": "Reviewed, synthetic test"})
        else:
            raise AssertionError(f"unhandled gate {r['gate']} at {r['stopped_at']}")
        r = harness.call_as("agent.autopilot", "u", "maker", {"eng_id": eng})
    raise AssertionError("autopilot did not finish")


def _register(harness, eng):
    from tests.test_fixedassets import A
    for kw in (dict(description="Freehold land", cost_open=900000, method="NONE", life_years=0),
               dict(description="Plant", cost_open=600000, accdep_open=100000)):
        harness.call_as("fa.save_asset", "u", "maker", {"eng_id": eng, "asset": A(**kw)})


def test_synthetic_folder_to_full_draft_pack(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _eng(harness)
        folder = _folder(tmp_path)
        _register(harness, eng)
        # the facts a person would answer are supplied when asked; the first stop is the intake confirmation
        first = harness.call_as("agent.autopilot", "u", "maker", {"eng_id": eng, "folder": folder})
        assert first["stopped_at"] == "intake" and first["gate"]["kind"] == "confirm_entity"
        log = []
        r = _drive(harness, eng, None, log)
        assert r["complete"], r
        stops = [k for _, k in log]
        assert "confirm_mappings" in stops and "answer_facts" in stops and "post_or_reject" in stops and "freeze" in stops
        assert stops.index("freeze") < stops.index("approve_statements")           # statements start only after the freeze
        docs = {d["doc_type"] for d in db.q("SELECT doc_type FROM document WHERE eng_id=?", (eng,))}
        assert docs == {"AUDITOR_REPORT", "BOARD_REPORT", "AGM_NOTICE"}
        assert db.q1("SELECT COUNT(*) n FROM finding WHERE eng_id=? AND status='open'", (eng,))["n"] == 0
        assert [x["status"] for x in harness.call_as("agent.runs", "u", "maker", {"eng_id": eng})["runs"]].count("done") >= 8
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        assert out["ties_ok"] and "CF" in out["statements"]
        # the review accepted the Board's items the company still has to write (they stay visible as placeholders)
        text = open(next(d["path"] for d in db.q("SELECT doc_type, path FROM document WHERE eng_id=?", (eng,)) if d["doc_type"] == "BOARD_REPORT"), encoding="utf-8").read()
        assert "Agent Co" in text and "[[Board to complete" in text
        assert any(f["code"] == "review_placeholders" and f["status"] == "accepted" for f in db.q("SELECT code, status FROM finding WHERE eng_id=?", (eng,)))


def test_agent_role_writes_and_approves_nothing():
    with fresh_data_dir():
        from backend import db, harness
        eng = _eng(harness)
        for name in ("agent.autopilot", "agent.answer", "closing.post", "closing.reject", "closing.freeze", "statements.approve", "finding.resolve"):
            with pytest.raises(harness.PermissionDenied):
                harness.call_as(name, "bot", "agent", {"eng_id": eng})
        for g in ("intake", "mapping", "applicability", "closing", "statements", "disclosure", "audit_report", "secretarial", "review"):
            harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": g})
        rows = db.q("SELECT tool FROM audit WHERE actor LIKE 'agent:%'")
        assert rows and {r["tool"] for r in rows} == {"agent.run"}
        assert db.q1("SELECT COUNT(*) n FROM mapping WHERE eng_id=? AND status='confirmed'", (eng,))["n"] == 0


def _stage(harness, eng_rows, **kw):
    eng, ids = _setup(harness, eng_rows, "DIV1")
    from backend import db
    db.x("UPDATE engagement SET our_role='AUDIT' WHERE id=?", (eng,))
    db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)", (eng, "TB", "SYNTHETIC_TB.csv", "x" * 8 + str(eng), 1, len(eng_rows)))
    return eng, ids


def _codes(harness, eng, agent):
    r = harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": agent})
    return r, {f["code"] for f in r["findings"]}


def test_planted_error_unbalanced_tb_blocks_intake():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = _stage(harness, DIV1_TB)
        db.x("UPDATE tb_line SET final_closing=final_closing+777 WHERE id=?", (ids["Cash in hand"],))
        r, codes = _codes(harness, eng, "intake")
        assert r["status"] == "blocked" and "intake_blocked" in codes and "777.00" in r["findings"][0]["detail"]


def test_planted_error_unconfirmed_mapping_stops_the_closing_agent():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = _stage(harness, DIV1_TB)
        db.x("UPDATE mapping SET status='proposed' WHERE tb_line_id=?", (ids["Sales"],))
        r, _ = _codes(harness, eng, "mapping")
        assert r["gate"]["kind"] == "confirm_mappings"
        assert harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "closing"})["status"] == "not_started"


def test_planted_error_adverse_balance_blocks_statements_agent():
    with fresh_data_dir():
        from backend import harness
        rows = DIV1_TB + [("Creditor with advance paid", "CO_EL026", 50000, 0)]
        rows = [(n, c, (f - 50000 if n == "Equity share capital" else f), o) for n, c, f, o in rows]
        eng, ids = _stage(harness, rows)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        r, codes = _codes(harness, eng, "statements")
        assert r["status"] == "blocked" and "stmt_blocked" in codes


def test_planted_error_dates_report_before_board_and_short_notice():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _stage(harness, DIV1_TB)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        _gen(harness, eng)
        harness.call_as("statements.approve", "c", "checker", {"eng_id": eng})
        for k, v in FACTS.items():
            _answer(harness, eng, k)
        harness.call_as("agent.answer", "u", "maker", {"eng_id": eng, "key": "report_date", "value": "2026-07-05", "evidence": "synthetic"})
        harness.call_as("agent.answer", "u", "maker", {"eng_id": eng, "key": "notice_date", "value": "2026-08-01", "evidence": "synthetic"})
        _, codes = _codes(harness, eng, "audit_report")
        assert "report_before_board" in codes
        r, codes = _codes(harness, eng, "secretarial")
        assert "date_short_notice" in codes and r["status"] == "blocked"


def test_planted_error_unexplained_variance_and_prior_year_not_equal_to_last_years_approval():
    with fresh_data_dir():
        from backend import db, harness
        c = harness.call_as("client.create", "t", "admin", {"name": "Two Years Co"})
        prev = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1", fy="2024-25", our_role="AUDIT")["eng_id"]
        cur = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1", fy="2025-26", our_role="AUDIT")["eng_id"]
        from tests.test_statements import _add_py
        for eng, rows in ((prev, DIV1_PY), (cur, None)):
            for name, code, fin, o in DIV1_TB:
                v = DIV1_PY[name] if eng == prev else fin
                tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing) VALUES (?,?,?,?,?,?)", (eng, name, "", 0, v, v))
                db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
            db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)", (eng, "TB", "x.csv", f"s{eng}", 1, 1))
        # last year: approved
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": prev})
        _gen(harness, prev)
        harness.call_as("statements.approve", "c", "checker", {"eng_id": prev})
        # this year's prior-year column deliberately differs on cash (35,000 against last year's approved 30,000)
        _add_py(cur, dict(DIV1_PY, **{"Cash in hand": 35000, "Sundry creditors": -335000}))
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": cur})
        _gen(harness, cur)
        r, codes = _codes(harness, cur, "review")
        assert "py_differs" in codes and "variance_unexplained" in codes
        titles = {f["title"] for f in r["findings"] if f["code"] == "py_differs"}
        assert any("Cash and bank balances" in t for t in titles)
        harness.call_as("agent.answer", "u", "maker", {"eng_id": cur, "key": "regroup:Cash and bank balances", "value": "Reclassified from other current assets", "evidence": "Ledger note"})
        r, codes = _codes(harness, cur, "review")
        assert not any("Cash and bank balances" in f["title"] for f in r["findings"] if f["code"] == "py_differs")


def test_stale_and_unfilled_documents_are_found_by_review():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _stage(harness, DIV1_TB)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        _gen(harness, eng)
        for k in ("is_opc", "is_public", "is_section8", "special_act", "holding_or_subsidiary", "paid_up_capital", "turnover_prev_year", "firm_name"):
            _answer(harness, eng, k)
        harness.call_as("reports.board_draft", "u", "maker", {"eng_id": eng})
        r, codes = _codes(harness, eng, "review")
        assert "review_placeholders" in codes
        _answer(harness, eng, "place")                      # a fact changes after the draft
        r, codes = _codes(harness, eng, "review")
        assert "review_doc_stale" in codes


def test_precedent_is_offered_on_the_second_occurrence(tmp_path):
    with fresh_data_dir():
        from backend import harness
        a, _ = _stage(harness, DIV1_TB)
        b, _ = _stage(harness, DIV1_TB)
        for eng in (a, b):
            _register(harness, eng)
        r, _ = _codes(harness, a, "closing")
        assert r["status"] != "not_started", r["reason"]
        f = harness.call_as("finding.list", "u", "maker", {"eng_id": a, "source": "a_closing"})["findings"]
        tax = next(x for x in f if x["code"] == "closing_tax_not_computed")
        assert not tax["proposal"]
        harness.call_as("finding.resolve", "u", "maker", {"eng_id": a, "finding_id": tax["id"], "status": "accepted", "remark": "Tax is posted by the tax team in March"})
        _codes(harness, b, "closing")
        tb = next(x for x in harness.call_as("finding.list", "u", "maker", {"eng_id": b, "source": "a_closing"})["findings"] if x["code"] == "closing_tax_not_computed")
        assert tb["proposal"]["precedents"][0]["remark"] == "Tax is posted by the tax team in March"
        # a resolved finding stays resolved when the agent runs again
        _codes(harness, a, "closing")
        assert next(x for x in harness.call_as("finding.list", "u", "maker", {"eng_id": a, "source": "a_closing"})["findings"] if x["code"] == "closing_tax_not_computed")["status"] == "accepted"


def test_freeze_and_approval_void_when_the_tb_changes_and_need_a_checker():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = _stage(harness, DIV1_TB)
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("closing.freeze", "m", "maker", {"eng_id": eng})
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        _gen(harness, eng)
        harness.call_as("statements.approve", "c", "checker", {"eng_id": eng})
        from backend.agents import engagement
        assert engagement.is_frozen(eng) and engagement.is_approved(eng)
        harness.call_as("adjust.post", "u", "maker", {"eng_id": eng, "narration": "Late correction", "lines": [
            {"tb_line_id": ids["Salaries"], "debit": 1000}, {"tb_line_id": ids["Cash in hand"], "credit": 1000}]})
        assert not engagement.is_frozen(eng) and not engagement.is_approved(eng)
        r, _ = _codes(harness, eng, "statements")
        assert r["status"] == "not_started"
