"""Host-header and Origin guards in backend/main.py's `guard()` middleware, exercised with the guard actually
enabled. tests/conftest.py sets FINSTRUCT_ALLOW_HOSTS=1 for the whole suite so every other test can use
TestClient without fighting the Host check; these two tests remove that env var for their own duration
(pytest's monkeypatch restores it afterwards) so the Host guard is live, matching how the app runs for real.
"""
from tests.conftest import fresh_data_dir


def test_host_guard_blocks_unrecognized_host(monkeypatch):
    monkeypatch.delenv("FINSTRUCT_ALLOW_HOSTS", raising=False)
    with fresh_data_dir():
        from fastapi.testclient import TestClient
        from backend import main
        c = TestClient(main.app)
        r = c.get("/api/status", headers={"host": "evil.example.com"})
        assert r.status_code == 421
        # a recognized host still works with the guard enabled
        r2 = c.get("/api/status", headers={"host": "testserver"})
        assert r2.status_code == 200


def test_origin_guard_blocks_cross_site_post(monkeypatch):
    monkeypatch.delenv("FINSTRUCT_ALLOW_HOSTS", raising=False)
    with fresh_data_dir():
        from fastapi.testclient import TestClient
        from backend import main
        c = TestClient(main.app)
        r = c.post("/api/login", json={"username": "nobody", "password": "wrong"},
                   headers={"origin": "http://evil.example.com"})
        assert r.status_code == 403
        # a same-origin POST still reaches the handler (wrong credentials, not blocked by the guard)
        r2 = c.post("/api/login", json={"username": "nobody", "password": "wrong"},
                    headers={"origin": "http://testserver"})
        assert r2.status_code == 401
