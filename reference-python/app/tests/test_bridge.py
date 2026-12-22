"""Desktop bridge: the in-process ASGI call reaches the same FastAPI app as browser mode, with no socket involved."""
import json

from tests.conftest import fresh_data_dir


def test_bridge_call_reaches_status_endpoint():
    with fresh_data_dir():
        from backend import desktop_bridge
        status, headers, body = desktop_bridge.call("GET", "/api/status")
        assert status == 200
        j = json.loads(body)
        assert "version" in j and "users_exist" in j


def test_bridge_call_posts_json_and_requires_a_token():
    with fresh_data_dir():
        from backend import desktop_bridge, settings
        settings.create_user("bridgetest", "Ledger#2026", "maker")
        st, hd, bd = desktop_bridge.call("POST", "/api/login", {"Content-Type": "application/json"},
                                         json.dumps({"username": "bridgetest", "password": "Ledger#2026"}).encode())
        assert st == 200
        tok = json.loads(bd)["token"]
        st2, _, _ = desktop_bridge.call("GET", "/api/tools")
        assert st2 == 401  # no token
        st3, _, bd3 = desktop_bridge.call("GET", "/api/tools", {"X-FinStruct-Token": tok})
        assert st3 == 200
        assert any(t["name"] == "client.create" for t in json.loads(bd3)["tools"])


def test_bridge_class_prefs_round_trip(tmp_path):
    with fresh_data_dir():
        from backend import desktop_bridge
        b = desktop_bridge.Bridge()
        b.prefs({"theme": "dark"})
        assert desktop_bridge.load_prefs() == {"theme": "dark"}
