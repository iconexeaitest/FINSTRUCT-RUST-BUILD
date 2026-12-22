"""Harness: role policy (PLAN.md rule 2 - the agent role may call only read and propose tools), tool registry.

Note: harness.call()'s own first positional parameter is itself called "name" (the tool's registry key), and its
second is "role" (the caller's role). A tool whose own parameters happen to be called "name" (client.create) or
"role" (user.create, user.update) cannot be reached through call(**kwargs) for that parameter - call_as(name, actor,
role, kwargs) takes the tool's arguments as a plain dict instead, so this never collides.
"""
import pytest

from tests.conftest import fresh_data_dir


def test_agent_role_refused_on_write_and_approve_tools():
    with fresh_data_dir():
        from backend import harness
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("client.create", "tester", "agent", {"name": "Agent-made client"})
        with pytest.raises(harness.PermissionDenied):
            harness.call("engagement.create", role="agent", client_id=1, entity_type="LLP", fy="2025-26", our_role="AUDIT")
        with pytest.raises(harness.PermissionDenied):
            harness.call("user.update", role="agent", username="admin", unlock=True)


def test_agent_role_allowed_on_read_tools():
    with fresh_data_dir():
        from backend import harness
        out = harness.call("client.list", role="agent")
        assert out == {"clients": []}


def test_maker_refused_admin_tools_checker_allowed_approve_class():
    with fresh_data_dir():
        from backend import harness
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("user.create", "tester", "maker", {"username": "x", "password": "Ledger#2026", "role": "maker"})
        # maker and checker may both write
        r = harness.call_as("client.create", "tester", "maker", {"name": "Maker client"})
        assert r["ok"]
        r2 = harness.call_as("client.create", "tester", "checker", {"name": "Checker client"})
        assert r2["ok"]


def test_unknown_tool_raises_keyerror():
    with fresh_data_dir():
        from backend import harness
        with pytest.raises(KeyError):
            harness.call("no.such.tool", role="admin")


def test_tool_listing_shapes_and_classes():
    with fresh_data_dir():
        from backend import harness
        tools = {t["name"]: t for t in harness.listing()}
        assert tools["client.create"]["class"] == "write"
        assert tools["client.list"]["class"] == "read"
        assert tools["engagement.create"]["class"] == "write"
        assert tools["user.create"]["class"] == "admin"
        assert tools["backup.now"]["class"] == "admin"


def test_read_tool_calls_are_not_audited_but_write_calls_are():
    with fresh_data_dir():
        from backend import harness, db
        before = db.q1("SELECT COUNT(*) n FROM audit")["n"]
        harness.call("client.list", role="maker")
        after_read = db.q1("SELECT COUNT(*) n FROM audit")["n"]
        assert after_read == before
        harness.call_as("client.create", "tester", "maker", {"name": "Audited client"})
        after_write = db.q1("SELECT COUNT(*) n FROM audit")["n"]
        assert after_write == before + 1
