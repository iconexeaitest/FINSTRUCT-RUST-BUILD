"""Users and office settings (configuration tools). Tolerances, connections and the AI corner are not part of
FinStruct S0; they were GST reconciliation and model-layer concerns (ARW `settings.py`) that do not apply here."""
import datetime as _dt
import hashlib
import hmac
import json
import re
import secrets
import time

from . import db
from .harness import tool

SESSIONS = {}
IDLE_S = 30 * 60
ABSOLUTE_S = 12 * 3600
MAX_FAILS = 5
LOCK_MIN = 15
ROLES = ("admin", "checker", "maker")
ROLE_LABEL = {"admin": "Administrator", "checker": "Checker", "maker": "User (maker)"}


def _hash(pw, salt):
    return hashlib.pbkdf2_hmac("sha256", pw.encode(), bytes.fromhex(salt), 310_000).hex()


def _now():
    return _dt.datetime.now()


def password_policy(pw, username=""):
    if len(pw or "") < 10:
        return "Password must be at least 10 characters"
    if not re.search(r"[A-Za-z]", pw) or not re.search(r"\d", pw):
        return "Password needs letters and digits"
    if username and username.lower() in pw.lower():
        return "Password must not contain the user name"
    return None


def users_exist():
    return db.q1("SELECT COUNT(*) n FROM app_user")["n"] > 0


DEFAULT_ADMIN = "admin"
DEFAULT_ADMIN_PASSWORD = "FinStruct@2026"


def ensure_default_admin():
    """First run: with no users at all, create the administrator `admin` with the documented initial password and a forced
    change at first sign-in. Returns True when it created the account. FINSTRUCT_NO_DEFAULT_ADMIN keeps the setup screen instead."""
    import os
    if os.environ.get("FINSTRUCT_NO_DEFAULT_ADMIN") or users_exist():
        return False
    create_user(DEFAULT_ADMIN, DEFAULT_ADMIN_PASSWORD, "admin", must_change=True)
    from .harness import audit
    audit("system", "auth.default_admin_created", None, {}, {"user": DEFAULT_ADMIN})
    return True


def default_admin_pending():
    """True while the initial administrator has never signed in (the login screen then points at the README)."""
    u = db.q1("SELECT must_change, last_login FROM app_user WHERE username=?", (DEFAULT_ADMIN,))
    return bool(u and u["must_change"] and not u["last_login"])


def create_user(username, password, role, must_change=False):
    if role not in ROLES:
        raise ValueError("role must be admin, checker or maker")
    if not re.match(r"^[A-Za-z0-9_.-]{3,32}$", username or ""):
        raise ValueError("User name: 3-32 letters, digits, . _ -")
    err = password_policy(password, username)
    if err:
        raise ValueError(err)
    salt = secrets.token_hex(16)
    db.x("INSERT OR REPLACE INTO app_user(username, role, salt, pwhash, active, must_change, failed, locked_until, created) "
         "VALUES (?,?,?,?,1,?,0,NULL,?)", (username, role, salt, "v1$" + _hash(password, salt), int(bool(must_change)),
                                        _now().isoformat(timespec="seconds")))


def _check(u, password):
    h = u["pwhash"] or ""
    if h.startswith("v1$"):
        return hmac.compare_digest(h[3:], _hash(password, u["salt"]))
    return False


def login(username, password):
    u = db.q1("SELECT * FROM app_user WHERE username=?", (username,))
    now = _now()
    if not u:
        _hash(password or "x", "00" * 16)  # same work for unknown users (timing)
        return None
    if not u.get("active", 1):
        return {"error": "This user is disabled; ask the administrator"}
    if u.get("locked_until") and u["locked_until"] > now.isoformat(timespec="seconds"):
        return {"error": f"Too many failed attempts; try again after {u['locked_until'][11:16]}"}
    if not _check(u, password):
        f = (u.get("failed") or 0) + 1
        lock = (now + _dt.timedelta(minutes=LOCK_MIN)).isoformat(timespec="seconds") if f >= MAX_FAILS else None
        db.x("UPDATE app_user SET failed=?, locked_until=? WHERE username=?", (0 if lock else f, lock, username))
        from .harness import audit
        audit(f"user:{username}", "auth.failed", None, {}, {"locked": bool(lock)})
        return None
    db.x("UPDATE app_user SET failed=0, locked_until=NULL, last_login=? WHERE username=?", (now.isoformat(timespec="seconds"), username))
    tok = secrets.token_urlsafe(32)
    SESSIONS[hashlib.sha256(tok.encode()).hexdigest()] = {"user": username, "role": u["role"], "created": time.time(), "last": time.time()}
    from .harness import audit
    audit(f"{u['role']}:{username}", "auth.login", None, {}, {})
    return {"token": tok, "user": username, "role": u["role"], "must_change": bool(u.get("must_change"))}


def session(tok):
    if not tok:
        return None
    k = hashlib.sha256(tok.encode()).hexdigest()
    s = SESSIONS.get(k)
    now = time.time()
    if not s:
        return None
    if now - s["last"] > IDLE_S or now - s["created"] > ABSOLUTE_S:
        SESSIONS.pop(k, None)
        return None
    u = db.q1("SELECT role, active, must_change FROM app_user WHERE username=?", (s["user"],))
    if not u or not u["active"]:
        SESSIONS.pop(k, None)
        return None
    s["last"], s["role"], s["must_change"] = now, u["role"], bool(u["must_change"])
    return s


def logout(tok):
    if tok:
        SESSIONS.pop(hashlib.sha256(tok.encode()).hexdigest(), None)


def drop_sessions(username):
    for k in [k for k, v in list(SESSIONS.items()) if v["user"] == username]:
        SESSIONS.pop(k, None)


def can_access(user, role, client_id=None, eng_id=None):
    """Non-admin users with assigned clients see only those clients; users without assignments see all (small office)."""
    if role == "admin":
        return True
    rows = db.q("SELECT client_id FROM user_client WHERE username=?", (user,))
    if not rows:
        return True
    if eng_id is not None and client_id is None:
        e = db.q1("SELECT client_id FROM engagement WHERE id=?", (eng_id,))
        client_id = e["client_id"] if e else None
    return client_id is None or client_id in {r["client_id"] for r in rows}


def visible_client_ids(user):
    """The client ids `user` (the signed-in actor, never a request-supplied value) may see.

    Returns None when the user sees every client - an administrator, or a non-admin with no `user_client`
    rows (small-office default, same rule as `can_access`). Otherwise returns the restricted set of ids.
    List/get read tools use this to filter server-side instead of trusting a client_id from the caller.
    """
    u = db.q1("SELECT role FROM app_user WHERE username=?", (user,)) if user else None
    if not u or u["role"] == "admin":
        return None
    rows = db.q("SELECT client_id FROM user_client WHERE username=?", (user,))
    if not rows:
        return None
    return {r["client_id"] for r in rows}


@tool("user.list", "admin", "List app users (administrator)")
def user_list():
    us = db.q("SELECT username, role, active, must_change, failed, locked_until, created, last_login FROM app_user ORDER BY username")
    for u in us:
        u["clients"] = [r["client_id"] for r in db.q("SELECT client_id FROM user_client WHERE username=?", (u["username"],))]
    return {"users": us, "roles": ROLE_LABEL, "clients": db.q("SELECT id, name FROM client ORDER BY name")}


@tool("user.create", "admin", "Create a user (administrator); the user changes the password at first sign-in")
def user_create(username: str, password: str, role: str):
    if db.q1("SELECT 1 x FROM app_user WHERE username=?", (username,)):
        raise ValueError("User exists; use reset")
    create_user(username, password, role, must_change=True)
    return {"ok": True}


@tool("user.update", "admin", "Change a user's role, enable / disable, unlock or reset the password (administrator)")
def user_update(username: str, role: str = None, active: bool = None, reset_password: str = None, unlock: bool = False,
                actor="admin"):
    u = db.q1("SELECT * FROM app_user WHERE username=?", (username,))
    if not u:
        raise ValueError("No such user")
    admins = db.q1("SELECT COUNT(*) n FROM app_user WHERE role='admin' AND active=1")["n"]
    if u["role"] == "admin" and admins <= 1 and ((role and role != "admin") or active is False):
        raise ValueError("Keep at least one active administrator")
    if username == actor and active is False:
        raise ValueError("You cannot disable yourself")
    if role:
        if role not in ROLES:
            raise ValueError("Unknown role")
        db.x("UPDATE app_user SET role=? WHERE username=?", (role, username))
    if active is not None:
        db.x("UPDATE app_user SET active=? WHERE username=?", (int(bool(active)), username))
    if unlock:
        db.x("UPDATE app_user SET failed=0, locked_until=NULL WHERE username=?", (username,))
    if reset_password:
        err = password_policy(reset_password, username)
        if err:
            raise ValueError(err)
        salt = secrets.token_hex(16)
        db.x("UPDATE app_user SET salt=?, pwhash=?, must_change=1, failed=0, locked_until=NULL WHERE username=?",
             (salt, "v1$" + _hash(reset_password, salt), username))
    if role or active is False or reset_password:
        drop_sessions(username)
    return {"ok": True}


@tool("user.clients", "admin", "Restrict a user to some clients (empty list = all clients)")
def user_clients(username: str, client_ids: list):
    db.x("DELETE FROM user_client WHERE username=?", (username,))
    for c in client_ids or []:
        db.x("INSERT INTO user_client(username, client_id) VALUES (?,?)", (username, int(c)))
    return {"ok": True}


def change_password(username, old, new):
    u = db.q1("SELECT * FROM app_user WHERE username=?", (username,))
    if not u or not _check(u, old):
        raise ValueError("Current password is wrong")
    if old == new:
        raise ValueError("Choose a new password")
    err = password_policy(new, username)
    if err:
        raise ValueError(err)
    salt = secrets.token_hex(16)
    db.x("UPDATE app_user SET salt=?, pwhash=?, must_change=0 WHERE username=?", (salt, "v1$" + _hash(new, salt), username))
    from .harness import audit
    audit(f"user:{username}", "auth.password_changed", None, {}, {})
    return {"ok": True}


def office_get(key, default=None):
    r = db.q1("SELECT value FROM office_setting WHERE key=?", (key,))
    return json.loads(r["value"]) if r else default


def office_set(key, value):
    db.x("INSERT OR REPLACE INTO office_setting(key, value) VALUES (?,?)", (key, json.dumps(value)))
