"""Read-only access to schemas/rules.json (statutory figures, each with source and checked-on date). No threshold or
statutory figure may live in code; callers ask here. A rule whose status is not 'verified' is returned with that
status so callers can warn."""
import json
import os
import threading

_PATH = os.path.join(os.path.dirname(__file__), "schemas", "rules.json")
_lock = threading.Lock()
_cache = {}


def _all():
    with _lock:
        if not _cache:
            with open(_PATH, encoding="utf-8") as f:
                _cache.update({r["key"]: r for r in json.load(f)})
    return _cache


def rule(key):
    r = _all().get(key)
    if r is None:
        raise KeyError(f"No rule {key!r} in rules.json")
    return json.loads(json.dumps(r))


def value(key):
    return rule(key)["value"]


def verified(key):
    return rule(key)["status"] == "verified"
