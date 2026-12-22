"""Client and engagement creation (PLAN.md S0 stage check): create, list, switch, and the division rule
('DIV1'|'DIV2' only for a company; NULL otherwise) through both the harness directly and the HTTP API."""
import pytest

from tests.conftest import fresh_data_dir


def _make_client(harness, name, pan=None):
    # client.create's own "name" parameter collides with call()'s own first positional parameter (also "name"),
    # so it is reached through call_as() (tool arguments as a plain dict) rather than call(**kwargs).
    return harness.call_as("client.create", "tester", "maker", {"name": name, "pan": pan} if pan else {"name": name})


def test_create_client_and_engagement_then_list():
    with fresh_data_dir():
        from backend import harness
        c = _make_client(harness, "Acme Textiles Pvt Ltd", "AAACA1234A")
        assert c["ok"] and c["client_id"]
        e = harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="COMPANY",
                         division="DIV1", fy="2025-26", our_role="AUDIT")
        assert e["ok"] and e["eng_id"]
        got = harness.call("engagement.get", role="maker", eng_id=e["eng_id"])
        assert got["client_name"] == "Acme Textiles Pvt Ltd" and got["entity_type"] == "COMPANY" and got["division"] == "DIV1"
        lst = harness.call("client.list", role="maker")
        assert lst["clients"][0]["engagements"][0]["id"] == e["eng_id"]


@pytest.mark.parametrize("entity_type", ["LLP", "PARTNERSHIP", "PROPRIETORSHIP", "AOP_BOI", "TRUST", "NPO", "SECTION8"])
def test_non_company_entity_types_reject_a_division(entity_type):
    with fresh_data_dir():
        from backend import harness
        c = _make_client(harness, f"Client {entity_type}")
        with pytest.raises(ValueError):
            harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type=entity_type,
                         division="DIV1", fy="2025-26", our_role="COMPILATION")
        ok = harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type=entity_type,
                          division=None, fy="2025-26", our_role="COMPILATION")
        assert ok["ok"]


def test_company_requires_a_valid_division():
    with fresh_data_dir():
        from backend import harness
        c = _make_client(harness, "No Division Co")
        with pytest.raises(ValueError):
            harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="COMPANY",
                         division=None, fy="2025-26", our_role="AUDIT")
        with pytest.raises(ValueError):
            harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="COMPANY",
                         division="DIV3", fy="2025-26", our_role="AUDIT")
        ok = harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="COMPANY",
                          division="DIV2", fy="2025-26", our_role="AUDIT_WITH_DRAFTING")
        assert ok["ok"]


def test_unknown_entity_type_and_role_rejected():
    with fresh_data_dir():
        from backend import harness
        c = _make_client(harness, "Bad Enum Co")
        with pytest.raises(ValueError):
            harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="NOT_A_TYPE",
                         fy="2025-26", our_role="AUDIT")
        with pytest.raises(ValueError):
            harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="LLP",
                         fy="2025-26", our_role="NOT_A_ROLE")


def test_duplicate_fy_for_same_client_rejected():
    with fresh_data_dir():
        from backend import harness
        c = _make_client(harness, "Rollover Co")
        harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="LLP", fy="2025-26", our_role="AUDIT")
        with pytest.raises(ValueError):
            harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="LLP", fy="2025-26", our_role="AUDIT")
        ok = harness.call("engagement.create", role="maker", client_id=c["client_id"], entity_type="LLP", fy="2026-27", our_role="AUDIT")
        assert ok["ok"]


def test_switch_between_engagements_via_api_end_to_end():
    with fresh_data_dir():
        from fastapi.testclient import TestClient
        from backend import main, settings
        settings.create_user("switchtest", "Ledger#2026", "maker")
        c = TestClient(main.app)
        tok = c.post("/api/login", json={"username": "switchtest", "password": "Ledger#2026"}).json()["token"]
        h = {"X-FinStruct-Token": tok}
        c1 = c.post("/api/tool/client.create", json={"name": "Switch Co A"}, headers=h).json()
        c2 = c.post("/api/tool/client.create", json={"name": "Switch Co B"}, headers=h).json()
        e1 = c.post("/api/tool/engagement.create", json={"client_id": c1["client_id"], "entity_type": "PARTNERSHIP",
                    "fy": "2025-26", "our_role": "COMPILATION"}, headers=h).json()
        e2 = c.post("/api/tool/engagement.create", json={"client_id": c2["client_id"], "entity_type": "TRUST",
                    "fy": "2025-26", "our_role": "AUDIT"}, headers=h).json()
        g1 = c.post("/api/tool/engagement.get", json={"eng_id": e1["eng_id"]}, headers=h).json()
        g2 = c.post("/api/tool/engagement.get", json={"eng_id": e2["eng_id"]}, headers=h).json()
        assert g1["client_name"] == "Switch Co A" and g2["client_name"] == "Switch Co B"
        lst = c.post("/api/tool/engagement.list", json={}, headers=h).json()
        assert {e["id"] for e in lst["engagements"]} >= {e1["eng_id"], e2["eng_id"]}
        assert c.get("/api/tools").status_code == 401
        tools = c.get("/api/tools", headers=h).json()["tools"]
        assert any(t["name"] == "engagement.create" and t["class"] == "write" for t in tools)
