"""Harness: tool registry, permission policy, hash-chained audit.

Every business operation is a registered tool. The UI calls tools through the API; a future agent
calls the same tools (exposed via GET /api/tools, MCP-ready). Tool classes:
  read    - no state change
  propose - drafts only (mappings, adjustments) awaiting a human
  write   - runs, imports, computations, posting
  approve - approvals, locks, sign-off: human roles only
  admin   - user management: administrator only

Rule 2 of PLAN.md lives here: the agent role may call only read and propose tools.
"""
import datetime as _dt
import hashlib
import inspect
import json
import threading

from . import db

REGISTRY = {}
_AUDIT_LOCK = threading.Lock()

POLICY = {
    "maker": {"read", "propose", "write"},
    "checker": {"read", "propose", "write", "approve"},
    "admin": {"read", "propose", "write", "approve", "admin"},  # small office: admin also acts as Checker; only admin manages users
    "agent": {"read", "propose"},   # agents never write amounts or approve
}


SECRET_KEYS = {"content", "password", "reset_password", "secrets_", "api_token", "client_secret", "text"}


class PermissionDenied(Exception):
    pass


def tool(name, cls, desc=""):
    def deco(fn):
        sig = inspect.signature(fn)
        REGISTRY[name] = {"fn": fn, "cls": cls, "desc": desc or (fn.__doc__ or "").strip().split("\n")[0],
                          "params": [p for p in sig.parameters if p not in ("actor",)]}
        return fn
    return deco


def _digest(obj):
    try:
        s = json.dumps(obj, sort_keys=True, default=str)
    except Exception:
        s = str(obj)
    return hashlib.sha256(s.encode()).hexdigest()[:32]


def audit(actor, tool_name, eng_id, inp, outp):
    # one writer at a time: concurrent requests would otherwise read the same prev_hash and fork the chain
    with _AUDIT_LOCK:
        prev = db.q1("SELECT hash FROM audit ORDER BY id DESC LIMIT 1")
        prev_hash = prev["hash"] if prev else "GENESIS"
        ts = _dt.datetime.now().isoformat(timespec="seconds")
        i, o = _digest(inp), _digest(outp)
        h = hashlib.sha256(f"{prev_hash}|{ts}|{actor}|{tool_name}|{eng_id}|{i}|{o}".encode()).hexdigest()
        db.x("INSERT INTO audit(ts, actor, tool, eng_id, inp, outp, prev_hash, hash) VALUES (?,?,?,?,?,?,?,?)",
             (ts, actor, tool_name, eng_id, i, o, prev_hash, h))


def verify_chain():
    rows = db.q("SELECT * FROM audit ORDER BY id")
    prev = "GENESIS"
    for r in rows:
        h = hashlib.sha256(f"{prev}|{r['ts']}|{r['actor']}|{r['tool']}|{r['eng_id']}|{r['inp']}|{r['outp']}".encode()).hexdigest()
        if r["prev_hash"] != prev or r["hash"] != h:
            return {"ok": False, "broken_at": r["id"]}
        prev = r["hash"]
    return {"ok": True, "entries": len(rows)}


def call(name, actor="user", role="maker", **kwargs):
    return call_as(name, actor, role, kwargs)


def call_as(name, actor, role, kwargs):
    """Same as call(), with the tool arguments as a dict (tool parameters may themselves be named 'role')."""
    kwargs = dict(kwargs)
    t = REGISTRY.get(name)
    if not t:
        raise KeyError(f"Unknown tool {name}")
    if t["cls"] not in POLICY.get(role, set()):
        raise PermissionDenied(f"Role '{role}' may not call {t['cls']} tool '{name}'")
    if t["cls"] != "read" and kwargs.get("eng_id") and (not name.startswith("finish.") or name == "finish.edit_document"):
        r = db.q1("SELECT status FROM engagement WHERE id=?", (kwargs.get("eng_id"),))
        if r and r["status"] == "locked":
            raise PermissionDenied("This engagement is signed off and locked; an administrator must unlock it first")
    if "actor" in inspect.signature(t["fn"]).parameters:
        kwargs["actor"] = actor
    out = t["fn"](**kwargs)
    if t["cls"] != "read":
        audit(f"{role}:{actor}", name, kwargs.get("eng_id"), {k: v for k, v in kwargs.items() if k not in SECRET_KEYS}, out)
    return out


def listing():
    return [{"name": k, "class": v["cls"], "description": v["desc"], "params": v["params"]} for k, v in sorted(REGISTRY.items())]
