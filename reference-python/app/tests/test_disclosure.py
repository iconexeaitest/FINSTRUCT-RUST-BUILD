"""Disclosure checklist (every note the master expects, with a status) and the template download endpoint. SYNTHETIC data."""
import pytest

from tests.conftest import fresh_data_dir
from tests.test_noncorporate import _setup as _setup_nc
from tests.test_statements import DIV1_TB, _setup as _setup_co


def _by(rows, **kw):
    return [r for r in rows if all(r[k] == v for k, v in kw.items())]


def _item(res, key):
    return next(r for r in res["rows"] if r["kind"] == "schedule_iii" and r["ref"] == key)


def test_notes_are_listed_in_master_order_with_present_and_blank():
    with fresh_data_dir():
        from backend import harness, masters_loader
        from backend.disclosure import BLANK, PRESENT
        eng, _ = _setup_co(harness, DIV1_TB, "DIV1")
        res = harness.call_as("disclosure.checklist", "u", "maker", {"eng_id": eng})
        notes = _by(res["rows"], kind="note")
        assert [r["order"] for r in res["rows"]] == list(range(1, len(res["rows"]) + 1))
        want = sorted({(ln["statement"], ln["note"]) for ln in masters_loader.master_lines("DIV1") if ln.get("note") is not None})
        assert len(notes) == len(want)
        by_note = {(r["ref"]): r for r in notes if r["title"]}
        share = next(r for r in notes if r["title"].startswith("Share capital"))
        assert share["status"] == PRESENT
        assert any(r["status"] == BLANK for r in notes)
        assert res["counts"]["total"] == len(res["rows"]) == sum(res["counts"][s] for s in ("present", BLANK, "not applicable", "needs input"))
        assert by_note


def test_derived_profit_makes_the_reserves_note_present_without_a_reserve_ledger():
    with fresh_data_dir():
        from backend import harness
        from backend.disclosure import PRESENT
        rows = [r for r in DIV1_TB if r[1] not in ("CO_EL006",)]
        rows = [(n, c, f + (120000 if c == "CO_EL001" else 0), o) for n, c, f, o in rows]
        eng, _ = _setup_co(harness, rows, "DIV1")
        res = harness.call_as("disclosure.checklist", "u", "maker", {"eng_id": eng})
        assert next(r for r in res["rows"] if r["kind"] == "note" and r["title"].startswith("Reserves and surplus"))["status"] == PRESENT


def test_cash_flow_follows_the_applicability_decision():
    with fresh_data_dir():
        from backend import harness
        from backend.disclosure import NEEDS_INPUT, NOT_APPLICABLE
        eng, _ = _setup_co(harness, DIV1_TB, "DIV1")
        cf = lambda: next(r for r in harness.call_as("disclosure.checklist", "u", "maker", {"eng_id": eng})["rows"] if r["ref"] == "CF")  # noqa: E731
        assert cf()["status"] == NEEDS_INPUT                                   # facts missing: the decision is undetermined
        for k, v in (("is_opc", True), ("is_dormant", False), ("is_startup", False)):
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "Synthetic"})
        assert cf()["status"] == NOT_APPLICABLE and cf()["rule"] == "cash_flow.exempt_entities"


def test_schedule_iii_items_come_from_facts_and_the_rule_date():
    with fresh_data_dir():
        from backend import db, harness, rules_loader
        from backend.disclosure import NEEDS_INPUT, NOT_APPLICABLE, PRESENT, SCHEDULE_III_ITEMS
        eng, _ = _setup_co(harness, DIV1_TB, "DIV1")
        res = harness.call_as("disclosure.checklist", "u", "maker", {"eng_id": eng})
        items = _by(res["rows"], kind="schedule_iii")
        assert {r["ref"] for r in items} == set(SCHEDULE_III_ITEMS) and all(r["status"] == NEEDS_INPUT for r in items)
        assert all(r["rule"] == "schedule_iii.amendment_2021" for r in items)
        assert {x["item"] for x in res["left_out"]} == {"Relationship with struck-off companies", "Wilful defaulter declaration"}
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "disc_csr", "value": "nothing_to_report", "evidence": "Below the s.135 limits"})
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "disc_ratios", "value": "disclosed", "evidence": "Ratio table prepared"})
        res = harness.call_as("disclosure.checklist", "u", "maker", {"eng_id": eng})
        assert _item(res, "disc_csr")["status"] == NOT_APPLICABLE and _item(res, "disc_ratios")["status"] == PRESENT
        assert _item(res, "disc_benami")["status"] == NEEDS_INPUT
        with pytest.raises(ValueError):
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "disc_csr", "value": "maybe", "evidence": "x"})
        # a year starting before the rule's effective date: the rule says these do not apply
        eff = rules_loader.rule("schedule_iii.amendment_2021")["effective_from"]
        db.x("UPDATE engagement SET fy='2020-21' WHERE id=?", (eng,))
        assert eff > "2020-04-01"
        res = harness.call_as("disclosure.checklist", "u", "maker", {"eng_id": eng})
        assert all(r["status"] == NOT_APPLICABLE for r in _by(res["rows"], kind="schedule_iii"))


def test_non_company_has_notes_but_no_schedule_iii_items():
    with fresh_data_dir():
        from backend import harness
        eng, _, _ = _setup_nc(harness, "LLP")
        res = harness.call_as("disclosure.checklist", "u", "maker", {"eng_id": eng})
        assert res["format"] == "LLP" and not _by(res["rows"], kind="schedule_iii") and res["left_out"] == []
        assert _by(res["rows"], kind="note")


def test_checklist_is_read_only_and_open_to_the_agent_role():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup_co(harness, DIV1_TB, "DIV1")
        assert harness.REGISTRY["disclosure.checklist"]["cls"] == "read"
        assert harness.call_as("disclosure.checklist", "bot", "agent", {"eng_id": eng})["counts"]["total"] > 0


def test_template_endpoint_needs_a_session_and_serves_only_listed_files():
    with fresh_data_dir():
        from fastapi.testclient import TestClient
        from backend import main, settings
        settings.create_user("admin1", "Synthetic-Pass-2026", "admin")
        tok = settings.login("admin1", "Synthetic-Pass-2026")["token"]
        c = TestClient(main.app)
        h = {"X-FinStruct-Token": tok}
        assert c.get("/api/template/Mapped-TB-template-LLP.xlsx").status_code == 401
        r = c.get("/api/template/Mapped-TB-template-LLP.xlsx", headers=h)
        assert r.status_code == 200 and r.content[:2] == b"PK"
        r = c.get("/api/template/Master-codes-DIV2.csv", headers=h)
        assert r.status_code == 200 and b"IA_EL006" in r.content
        for bad in ("READ-ME.txt", "..%2Ffinstruct.db", "..%5Cbackend%5Cmain.py", "Mapped-TB-template-XYZ.xlsx", "Master-codes-LLP.xlsx", "%2e%2e/templates/Master-codes-LLP.csv"):
            assert c.get(f"/api/template/{bad}", headers=h).status_code in (400, 404), bad
