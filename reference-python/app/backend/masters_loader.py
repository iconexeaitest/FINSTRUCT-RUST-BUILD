"""Single loader for the mapping masters in backend/masters/*.json. Other agents own that folder (S1); this
module only reads it. Nothing here hard-codes a master code or label - callers look a line up by meaning
(heading / sub_heading / cf_class), so the code survives a master revision.
"""
import json
import os
import threading

MASTERS_DIR = os.path.join(os.path.dirname(__file__), "masters")
FORMATS = ("DIV1", "DIV2", "LLP", "PROP", "PART", "AOP", "NPO")

# Which master format an engagement's TB is mapped against. Company and Section 8 use the division the user
# picked at engagement creation; Trust has no master of its own (S1 found the NPO master follows the same ICAI
# Technical Guide and the office's legacy tool used one NPO master for both), so it uses NPO's.
_ENTITY_FORMAT = {
    "LLP": "LLP", "PARTNERSHIP": "PART", "PROPRIETORSHIP": "PROP", "AOP_BOI": "AOP",
    "TRUST": "NPO", "NPO": "NPO",
}

_lock = threading.Lock()
_cache = {}


def format_for_engagement(entity_type, division=None):
    if entity_type == "COMPANY":
        if division not in ("DIV1", "DIV2"):
            raise ValueError("A company engagement needs a division (DIV1 or DIV2) to pick a master")
        return division
    if entity_type == "SECTION8":
        # client.py (S0) only lets a company record a division; a Section 8 engagement always stores
        # division=NULL, so it defaults to Division I (Schedule III) format here until that changes.
        return division if division in ("DIV1", "DIV2") else "DIV1"
    fmt = _ENTITY_FORMAT.get(entity_type)
    if not fmt:
        raise ValueError(f"No mapping master is known for entity type {entity_type!r}")
    return fmt


def load_master(fmt):
    """The parsed master for `fmt` (DIV1/DIV2/LLP/PROP/PART/AOP/NPO), cached for the process lifetime.

    Returns a fresh dict copy (including `lines`) so a caller mutating its result never corrupts the cache.
    """
    if fmt not in FORMATS:
        raise ValueError(f"Unknown master format {fmt!r}; choose one of {', '.join(FORMATS)}")
    with _lock:
        m = _cache.get(fmt)
        if m is None:
            with open(os.path.join(MASTERS_DIR, f"{fmt}.json"), encoding="utf-8") as f:
                m = json.load(f)
            _cache[fmt] = m
    out = json.loads(json.dumps(m))
    for ln in out["lines"]:           # AOP / NPO "IE" (Income and Expenditure) is handled as the profit and loss statement
        if ln.get("statement") == "IE":
            ln["statement"] = "PL"
        if ln.get("statement") == "PL" and ln.get("heading") == "Tax expense":      # AOP files it under expenditure: tax is always its own group
            ln["group"] = "Tax expense"
    out["statements"] = ["PL" if x == "IE" else x for x in out.get("statements", [])]
    return out


def master_lines(fmt):
    """Flat list of this format's lines, each carrying its own `code` - never read a code elsewhere."""
    return load_master(fmt)["lines"]


def line_by_code(fmt, code):
    for ln in master_lines(fmt):
        if ln["code"] == code:
            return ln
    return None
