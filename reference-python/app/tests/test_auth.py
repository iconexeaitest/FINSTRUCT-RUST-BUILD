"""Sign-in: first-run user creation, password policy, login, lockout, logout, session expiry."""
import time

import pytest

from tests.conftest import fresh_data_dir


def test_first_run_setup_and_login():
    with fresh_data_dir():
        from backend import settings
        assert not settings.users_exist()
        from fastapi.testclient import TestClient
        from backend import main
        c = TestClient(main.app)
        assert c.get("/api/status").json()["users_exist"] is False
        r = c.post("/api/setup", json={"admin_user": "admin", "admin_password": "Ledger#2026", "user": "user1", "user_password": "Ledger#2027"})
        assert r.status_code == 200 and r.json()["token"]
        assert settings.users_exist()
        # already set up: refuses a second first-run
        r2 = c.post("/api/setup", json={"admin_user": "someone", "admin_password": "Ledger#2028"})
        assert r2.status_code == 400
        # the normal user must change their temporary password
        r3 = c.post("/api/login", json={"username": "user1", "password": "Ledger#2027"})
        assert r3.status_code == 200 and r3.json()["must_change"] is True


def test_password_policy_rejects_weak_passwords():
    with fresh_data_dir():
        from backend import settings
        with pytest.raises(ValueError):
            settings.create_user("tester", "short1", "maker")
        with pytest.raises(ValueError):
            settings.create_user("tester", "allletters", "maker")
        with pytest.raises(ValueError):
            settings.create_user("tester", "tester12345", "maker")  # contains the username
        settings.create_user("tester", "Ledger#2026", "maker")


def test_wrong_password_locks_after_max_fails_then_unlocks_on_timeout():
    with fresh_data_dir():
        from backend import settings
        settings.create_user("locktest", "Ledger#2026", "maker")
        for _ in range(settings.MAX_FAILS - 1):
            assert settings.login("locktest", "wrong-pw") is None
        r = settings.login("locktest", "wrong-pw")  # the Nth failure locks the account
        assert r is None
        locked = settings.login("locktest", "Ledger#2026")  # correct password, still locked
        assert locked and "error" in locked
        # unlocking is an administrator action (user.update), not a timer in the test
        from backend import harness
        harness.call("user.update", role="admin", username="locktest", unlock=True)
        ok = settings.login("locktest", "Ledger#2026")
        assert ok and ok["token"]


def test_logout_and_session_idle_expiry():
    with fresh_data_dir():
        from backend import settings
        settings.create_user("sessiontest", "Ledger#2026", "maker")
        r = settings.login("sessiontest", "Ledger#2026")
        tok = r["token"]
        assert settings.session(tok) is not None
        settings.logout(tok)
        assert settings.session(tok) is None
        r2 = settings.login("sessiontest", "Ledger#2026")
        tok2 = r2["token"]
        import hashlib
        k = hashlib.sha256(tok2.encode()).hexdigest()
        settings.SESSIONS[k]["last"] = time.time() - settings.IDLE_S - 1
        assert settings.session(tok2) is None


def test_disabled_user_cannot_sign_in():
    with fresh_data_dir():
        from backend import settings, harness
        settings.create_user("disabledtest", "Ledger#2026", "maker")
        harness.call("user.update", role="admin", username="disabledtest", active=False)
        r = settings.login("disabledtest", "Ledger#2026")
        assert r and r.get("error")
