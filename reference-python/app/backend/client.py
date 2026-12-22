"""Clients and engagements: the one screen S0 must make work for real (PLAN.md stage S0).

An engagement is one client's one financial year under one entity profile. `division` (Schedule III Division I
or Division II) is asked only when the entity is a company; every other entity type stores division = NULL.
"""
import datetime as _dt
import json

from . import db, settings
from .harness import PermissionDenied, tool


def _validate_entity(entity_type, division):
    if entity_type not in db.ENTITY_TYPES:
        raise ValueError(f"Unknown entity type; choose one of {', '.join(db.ENTITY_TYPES)}")
    if entity_type == "COMPANY":
        if division not in db.DIVISIONS:
            raise ValueError("A company needs a division: DIV1 (Schedule III Division I, AS) or DIV2 (Division II, Ind AS)")
    elif division is not None:
        raise ValueError("Division applies only to a company")


def _validate_role(our_role):
    if our_role not in db.OUR_ROLES:
        raise ValueError(f"Unknown role; choose one of {', '.join(db.OUR_ROLES)}")


def _client_row(c):
    c = dict(c)
    c["engagements"] = db.q("SELECT * FROM engagement WHERE client_id=? ORDER BY fy DESC", (c["id"],))
    return c


@tool("client.create", "write", "Create a client")
def client_create(name: str, pan: str = ""):
    name = (name or "").strip()
    if not name:
        raise ValueError("Client name is required")
    cid = db.x("INSERT INTO client(name, pan, settings, created) VALUES (?,?,?,?)",
               (name, (pan or "").strip().upper() or None, "{}", _dt.datetime.now().isoformat(timespec="seconds")))
    return {"ok": True, "client_id": cid}


@tool("client.list", "read", "List clients with their engagements")
def client_list(actor=None):
    ids = settings.visible_client_ids(actor)
    if ids is None:
        rows = db.q("SELECT * FROM client ORDER BY name")
    else:
        rows = db.q(f"SELECT * FROM client WHERE id IN ({','.join('?' * len(ids))}) ORDER BY name", tuple(ids))
    return {"clients": [_client_row(c) for c in rows]}


@tool("client.get", "read", "One client with its engagements")
def client_get(client_id: int, actor=None):
    c = db.q1("SELECT * FROM client WHERE id=?", (client_id,))
    if not c:
        raise ValueError("No such client")
    ids = settings.visible_client_ids(actor)
    if ids is not None and client_id not in ids:
        raise PermissionDenied("This client is not assigned to you")
    return _client_row(c)


@tool("engagement.create", "write", "Create an engagement: entity type, division (companies only), FY, our role")
def engagement_create(client_id: int, entity_type: str, fy: str, our_role: str, division: str = None):
    if not db.q1("SELECT 1 x FROM client WHERE id=?", (client_id,)):
        raise ValueError("No such client")
    entity_type = (entity_type or "").strip().upper()
    division = (division or "").strip().upper() or None
    our_role = (our_role or "").strip().upper()
    _validate_entity(entity_type, division)
    _validate_role(our_role)
    import re
    if not re.fullmatch(r"20\d\d-\d\d", fy or ""):
        raise ValueError("Financial year must look like 2025-26")
    if db.q1("SELECT 1 x FROM engagement WHERE client_id=? AND fy=?", (client_id, fy)):
        raise ValueError("This client already has an engagement for that financial year")
    eid = db.x("INSERT INTO engagement(client_id, entity_type, division, fy, our_role, status, settings, created) "
               "VALUES (?,?,?,?,?,'open','{}',?)",
               (client_id, entity_type, division, fy, our_role, _dt.datetime.now().isoformat(timespec="seconds")))
    return {"ok": True, "eng_id": eid}


@tool("engagement.list", "read", "List engagements, optionally for one client")
def engagement_list(client_id: int = None, actor=None):
    ids = settings.visible_client_ids(actor)
    if client_id:
        if ids is not None and client_id not in ids:
            raise PermissionDenied("This client is not assigned to you")
        rows = db.q("SELECT e.*, c.name AS client_name FROM engagement e JOIN client c ON c.id=e.client_id "
                    "WHERE e.client_id=? ORDER BY e.fy DESC", (client_id,))
    elif ids is None:
        rows = db.q("SELECT e.*, c.name AS client_name FROM engagement e JOIN client c ON c.id=e.client_id ORDER BY c.name, e.fy DESC")
    else:
        rows = db.q("SELECT e.*, c.name AS client_name FROM engagement e JOIN client c ON c.id=e.client_id "
                    f"WHERE e.client_id IN ({','.join('?' * len(ids))}) ORDER BY c.name, e.fy DESC", tuple(ids))
    return {"engagements": rows}


@tool("engagement.get", "read", "One engagement (used by the top-bar client / FY switcher)")
def engagement_get(eng_id: int, actor=None):
    e = db.q1("SELECT e.*, c.name AS client_name, c.pan AS client_pan FROM engagement e JOIN client c ON c.id=e.client_id WHERE e.id=?",
              (eng_id,))
    if not e:
        raise ValueError("No such engagement")
    ids = settings.visible_client_ids(actor)
    if ids is not None and e["client_id"] not in ids:
        raise PermissionDenied("This client is not assigned to you")
    e["settings"] = json.loads(e["settings"] or "{}")
    return e


# ------------------------------------------------------------------------------------------------- client master
CFS_MODES = ("auto", "mandatory", "optional", "off")
STYLE_PRESETS = {
    "big4": "No fills, thin rules, Arial 9, hairline above totals (the default).",
    "classic_gas": "The classic template look from the office's Apps Script tool.",
    "minimal": "Plain figures with the fewest rules.",
}
STYLE_FONTS = ("Arial", "Calibri", "Cambria", "Times New Roman", "Verdana", "Tahoma", "Georgia", "Garamond")
STYLE_BORDERS = ("none", "hairline", "thin", "box")
DEFAULT_STYLE = {"preset": "big4", "font": None, "font_size": None, "gridlines": None, "borders": None}


def _client_settings(client_id):
    c = db.q1("SELECT settings FROM client WHERE id=?", (client_id,))
    return json.loads((c or {}).get("settings") or "{}")


def clean_style(style):
    """Validate the output-style fields; None means 'the preset decides'."""
    style = dict(style or {})
    out = dict(DEFAULT_STYLE)
    preset = style.get("preset") or "big4"
    if preset not in STYLE_PRESETS:
        raise ValueError(f"Style preset must be one of {', '.join(STYLE_PRESETS)}")
    out["preset"] = preset
    font = style.get("font") or None
    if font is not None and font not in STYLE_FONTS:
        raise ValueError(f"Font must be one of {', '.join(STYLE_FONTS)}")
    out["font"] = font
    size = style.get("font_size")
    if size not in (None, ""):
        try:
            size = float(size)
        except (TypeError, ValueError):
            raise ValueError("Font size must be a number") from None
        if not 7 <= size <= 14:
            raise ValueError("Font size must be between 7 and 14")
        out["font_size"] = int(size) if size == int(size) else size
    grid = style.get("gridlines")
    if grid not in (None, ""):
        if isinstance(grid, str):
            grid = grid.strip().lower() in ("1", "true", "yes", "on")
        out["gridlines"] = bool(grid)
    b = style.get("borders") or None
    if b is not None and b not in STYLE_BORDERS:
        raise ValueError(f"Borders must be one of {', '.join(STYLE_BORDERS)}")
    out["borders"] = b
    return out


def master_settings(client_id):
    s = _client_settings(client_id)
    mode = s.get("cfs_mode") or "auto"
    return {"cfs_mode": mode if mode in CFS_MODES else "auto", "output_style": clean_style(s.get("output_style"))}


def _style_for_export(style):
    """The value handed to xl_linked: the preset name when nothing else is customised, otherwise a dict without the unset keys."""
    extras = {k: v for k, v in style.items() if k != "preset" and v is not None}
    return style["preset"] if not extras else {"preset": style["preset"], **extras}


@tool("client.master_get", "read", "A client's master settings: cash flow statement mode and Excel output style")
def client_master_get(client_id: int, actor=None):
    c = db.q1("SELECT id, name FROM client WHERE id=?", (client_id,))
    if not c:
        raise ValueError("No such client")
    ids = settings.visible_client_ids(actor)
    if ids is not None and client_id not in ids:
        raise PermissionDenied("This client is not assigned to you")
    m = master_settings(client_id)
    return {"client_id": client_id, "name": c["name"], **m, "cfs_modes": list(CFS_MODES), "presets": STYLE_PRESETS,
            "fonts": list(STYLE_FONTS), "borders": list(STYLE_BORDERS),
            "cfs_help": {"auto": "Derived from the exemption: optional for a small company, one person company, dormant company or start-up; mandatory otherwise.",
                         "mandatory": "Always prepared; a missing prior-year column is flagged.",
                         "optional": "Prepared when the prior-year column exists; never flagged.",
                         "off": "Not prepared."}}


@tool("client.master_save", "write", "Save a client's master settings: cash flow statement mode and Excel output style")
def client_master_save(client_id: int, cfs_mode: str = None, output_style: dict = None, actor=None):
    if not db.q1("SELECT 1 x FROM client WHERE id=?", (client_id,)):
        raise ValueError("No such client")
    ids = settings.visible_client_ids(actor)
    if ids is not None and client_id not in ids:
        raise PermissionDenied("This client is not assigned to you")
    s = _client_settings(client_id)
    if cfs_mode is not None:
        if cfs_mode not in CFS_MODES:
            raise ValueError(f"Cash flow mode must be one of {', '.join(CFS_MODES)}")
        s["cfs_mode"] = cfs_mode
    if output_style is not None:
        s["output_style"] = clean_style(output_style)
    db.x("UPDATE client SET settings=? WHERE id=?", (json.dumps(s), client_id))
    db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
         (None, "client", client_id, "master", None, json.dumps({k: s.get(k) for k in ("cfs_mode", "output_style")}), actor, None,
          "client master saved", _dt.datetime.now().isoformat(timespec="seconds")))
    return {"ok": True, **master_settings(client_id)}


def linked_export_styled(eng_id, units, actor=None):
    """xl_linked.linked_export with the client's output style; an xl_linked without a `style` parameter is called without it."""
    import inspect

    from . import xl_linked
    e = db.q1("SELECT client_id FROM engagement WHERE id=?", (eng_id,))
    kw = {"units": units, "actor": actor}
    if e and "style" in inspect.signature(xl_linked.linked_export).parameters:
        kw["style"] = _style_for_export(master_settings(e["client_id"])["output_style"])
    return xl_linked.linked_export(eng_id, **kw)
