"""Hash-chained audit: verify_chain() holds after a run of real tool calls, and catches tampering."""
from tests.conftest import fresh_data_dir


def _make_client(harness, name, role="maker"):
    # client.create's own "name" parameter collides with call()'s own first positional parameter (also "name"),
    # so it is reached through call_as() (tool arguments as a plain dict) rather than call(**kwargs).
    return harness.call_as("client.create", "tester", role, {"name": name})


def test_verify_chain_ok_after_several_tool_calls():
    with fresh_data_dir():
        from backend import harness
        c = _make_client(harness, "Chain Test Client")
        e = harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="LLP", fy="2025-26", our_role="AUDIT")
        _make_client(harness, "Second Chain Client", role="checker")
        assert e["ok"]
        assert harness.verify_chain() == {"ok": True, "entries": 3}


def test_verify_chain_detects_tampering():
    with fresh_data_dir():
        from backend import harness, db
        _make_client(harness, "Tamper Test Client")
        _make_client(harness, "Tamper Test Client 2")
        assert harness.verify_chain()["ok"]
        row = db.q1("SELECT id FROM audit ORDER BY id LIMIT 1")
        db.x("UPDATE audit SET outp=? WHERE id=?", ("tampered", row["id"]))
        r = harness.verify_chain()
        assert r["ok"] is False and r["broken_at"] == row["id"]


def test_read_tools_leave_no_audit_trail():
    with fresh_data_dir():
        from backend import harness
        _make_client(harness, "Read Trail Client")
        n_before = harness.verify_chain()["entries"]
        harness.call("client.list", role="maker")
        harness.call("engagement.list", role="maker")
        assert harness.verify_chain()["entries"] == n_before
