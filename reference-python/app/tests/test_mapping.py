"""S2 stage check: the Mapping screen's tools - confirming is a human-only write tool (the agent role is
refused per PLAN.md rule 2), bulk confirm respects the confidence floor, and an unconfirmed ledger keeps
`mapping.summary().blocks_next` true.
"""
import pytest

from tests.conftest import fresh_data_dir


def _client_and_eng(harness, entity_type="LLP", fy="2025-26"):
    c = harness.call_as("client.create", "tester", "admin", {"name": "Mapping Co"})
    e = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type=entity_type,
                      fy=fy, our_role="AUDIT")
    return c["client_id"], e["eng_id"]


def _add_tb_line(eng_id, ledger_name, final_closing=1000.0):
    from backend import db
    return db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, final_closing) VALUES (?,?,?,?)",
                (eng_id, ledger_name, "", final_closing))


def test_mapping_list_shows_proposals_after_propose_all():
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness)
        _add_tb_line(eng_id, "Freehold land")
        _add_tb_line(eng_id, "total gibberish not a master line")
        out = harness.call_as("mapping.propose_all", "tester", "agent", {"eng_id": eng_id})
        assert out["proposed"] == 2
        lst = harness.call_as("mapping.list", "tester", "maker", {"eng_id": eng_id})
        by_name = {r["ledger_name"]: r for r in lst["rows"]}
        assert by_name["Freehold land"]["code"] == "LL_AS001" and by_name["Freehold land"]["source"] == "exact"
        assert by_name["total gibberish not a master line"]["code"] is None


def test_agent_role_cannot_confirm():
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness)
        t = _add_tb_line(eng_id, "Freehold land")
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("mapping.confirm", "tester", "agent", {"eng_id": eng_id, "tb_line_id": t, "code": "LL_AS001"})
        # the agent role may still propose (read + propose only)
        out = harness.call_as("mapping.propose_all", "tester", "agent", {"eng_id": eng_id})
        assert out["proposed"] == 1


def test_agent_role_cannot_confirm_all_above():
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness)
        _add_tb_line(eng_id, "Freehold land")
        harness.call_as("mapping.propose_all", "tester", "agent", {"eng_id": eng_id})
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("mapping.confirm_all_above", "tester", "agent", {"eng_id": eng_id, "min_confidence": 0.9})


def test_confirm_rejects_a_code_outside_the_format():
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness)
        t = _add_tb_line(eng_id, "Freehold land")
        with pytest.raises(ValueError):
            harness.call_as("mapping.confirm", "tester", "maker", {"eng_id": eng_id, "tb_line_id": t, "code": "NOT_A_CODE"})
        ok = harness.call_as("mapping.confirm", "tester", "maker", {"eng_id": eng_id, "tb_line_id": t, "code": "LL_AS001"})
        assert ok["ok"]
        lst = harness.call_as("mapping.list", "tester", "maker", {"eng_id": eng_id})
        assert lst["rows"][0]["status"] == "confirmed" and lst["rows"][0]["source"] == "user"


def test_confirm_all_above_only_touches_proposals_at_or_above_the_floor():
    with fresh_data_dir():
        from backend import db, harness
        _, eng_id = _client_and_eng(harness)
        t1 = _add_tb_line(eng_id, "Freehold land")       # exact -> confidence 1.0
        t2 = _add_tb_line(eng_id, "nonsense ledger xyz")  # none -> confidence 0.0, code None
        harness.call_as("mapping.propose_all", "tester", "agent", {"eng_id": eng_id})
        out = harness.call_as("mapping.confirm_all_above", "tester", "maker", {"eng_id": eng_id, "min_confidence": 0.9})
        assert out["confirmed"] == 1
        rows = {r["tb_line_id"]: r["status"] for r in db.q("SELECT * FROM mapping WHERE eng_id=?", (eng_id,))}
        assert rows[t1] == "confirmed" and rows[t2] == "proposed"


def test_summary_blocks_next_until_everything_is_confirmed():
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness)
        t1 = _add_tb_line(eng_id, "Freehold land")
        t2 = _add_tb_line(eng_id, "nonsense ledger xyz", -1000.0)  # balanced TB: only confirmation blocks
        harness.call_as("mapping.propose_all", "tester", "agent", {"eng_id": eng_id})
        s1 = harness.call_as("mapping.summary", "tester", "maker", {"eng_id": eng_id})
        assert s1["blocks_next"] and s1["unconfirmed"] == 2
        harness.call_as("mapping.confirm", "tester", "maker", {"eng_id": eng_id, "tb_line_id": t1, "code": "LL_AS001"})
        s2 = harness.call_as("mapping.summary", "tester", "maker", {"eng_id": eng_id})
        assert s2["blocks_next"] and s2["unconfirmed"] == 1
        harness.call_as("mapping.confirm", "tester", "maker", {"eng_id": eng_id, "tb_line_id": t2, "code": "LL_AS002"})
        s3 = harness.call_as("mapping.summary", "tester", "maker", {"eng_id": eng_id})
        assert not s3["blocks_next"] and s3["confirmed"] == 2


def test_restricted_actor_outside_visible_clients_is_refused():
    with fresh_data_dir():
        from backend import harness, settings
        settings.create_user("restrictedmap", "Ledger#2026", "maker")
        _, eng_id = _client_and_eng(harness)
        other = harness.call_as("client.create", "tester", "admin", {"name": "Other Client"})["client_id"]
        harness.call_as("user.clients", "admin", "admin", {"username": "restrictedmap", "client_ids": [other]})
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("mapping.list", "restrictedmap", "maker", {"eng_id": eng_id})
