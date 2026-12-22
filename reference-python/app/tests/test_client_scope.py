"""Confidentiality fix (S0-review.md finding): client.list / engagement.list, and the single-row get tools,
must filter by the signed-in user's `user_client` assignment server-side - never from a client_id the request
happens to supply. Before the fix, a maker restricted to one client still saw every client's name/PAN/
engagements through client.list / engagement.list, and client.get / engagement.get did not check the
assignment at all. These tests call through harness.call_as() with a real actor + role (never through the
request body), matching how backend/main.py dispatches every tool call.
"""
import pytest

from tests.conftest import fresh_data_dir


def _two_clients_with_engagements(harness):
    c1 = harness.call_as("client.create", "tester", "admin", {"name": "Client One"})
    c2 = harness.call_as("client.create", "tester", "admin", {"name": "Client Two"})
    e1 = harness.call("engagement.create", role="admin", client_id=c1["client_id"], entity_type="LLP",
                       fy="2025-26", our_role="AUDIT")
    e2 = harness.call("engagement.create", role="admin", client_id=c2["client_id"], entity_type="LLP",
                       fy="2025-26", our_role="AUDIT")
    return c1["client_id"], c2["client_id"], e1["eng_id"], e2["eng_id"]


def test_restricted_user_sees_only_assigned_client_and_its_engagements():
    with fresh_data_dir():
        from backend import harness, settings
        settings.create_user("restricted1", "Ledger#2026", "maker")
        c1, c2, e1, e2 = _two_clients_with_engagements(harness)
        harness.call_as("user.clients", "admin", "admin", {"username": "restricted1", "client_ids": [c1]})

        lst = harness.call_as("client.list", "restricted1", "maker", {})
        assert {c["id"] for c in lst["clients"]} == {c1}

        elst = harness.call_as("engagement.list", "restricted1", "maker", {})
        assert {e["id"] for e in elst["engagements"]} == {e1}


def test_unrestricted_non_admin_and_admin_see_every_client():
    with fresh_data_dir():
        from backend import harness, settings
        settings.create_user("unrestricted1", "Ledger#2026", "maker")
        settings.create_user("adminuser1", "Ledger#2026", "admin")
        c1, c2, e1, e2 = _two_clients_with_engagements(harness)

        lst_u = harness.call_as("client.list", "unrestricted1", "maker", {})
        assert {c["id"] for c in lst_u["clients"]} == {c1, c2}
        elst_u = harness.call_as("engagement.list", "unrestricted1", "maker", {})
        assert {e["id"] for e in elst_u["engagements"]} == {e1, e2}

        lst_a = harness.call_as("client.list", "adminuser1", "admin", {})
        assert {c["id"] for c in lst_a["clients"]} == {c1, c2}


def test_restricted_user_gets_403_for_an_unassigned_client():
    with fresh_data_dir():
        from backend import harness, settings
        settings.create_user("restricted2", "Ledger#2026", "maker")
        c1, c2, e1, e2 = _two_clients_with_engagements(harness)
        harness.call_as("user.clients", "admin", "admin", {"username": "restricted2", "client_ids": [c1]})

        ok = harness.call_as("client.get", "restricted2", "maker", {"client_id": c1})
        assert ok["id"] == c1

        with pytest.raises(harness.PermissionDenied):
            harness.call_as("client.get", "restricted2", "maker", {"client_id": c2})

        with pytest.raises(harness.PermissionDenied):
            harness.call_as("engagement.get", "restricted2", "maker", {"eng_id": e2})

        # the restricted user's own client/engagement still work
        got_e1 = harness.call_as("engagement.get", "restricted2", "maker", {"eng_id": e1})
        assert got_e1["id"] == e1


def test_restricted_user_via_http_api_cannot_list_or_fetch_unassigned_client():
    with fresh_data_dir():
        from fastapi.testclient import TestClient
        from backend import harness, main, settings
        settings.create_user("restricted3", "Ledger#2026", "maker")
        c1, c2, e1, e2 = _two_clients_with_engagements(harness)
        harness.call_as("user.clients", "admin", "admin", {"username": "restricted3", "client_ids": [c1]})

        c = TestClient(main.app)
        tok = c.post("/api/login", json={"username": "restricted3", "password": "Ledger#2026"}).json()["token"]
        h = {"X-FinStruct-Token": tok}

        lst = c.post("/api/tool/client.list", json={}, headers=h).json()
        assert {row["id"] for row in lst["clients"]} == {c1}

        elst = c.post("/api/tool/engagement.list", json={}, headers=h).json()
        assert {row["id"] for row in elst["engagements"]} == {e1}

        r = c.post("/api/tool/client.get", json={"client_id": c2}, headers=h)
        assert r.status_code == 403
