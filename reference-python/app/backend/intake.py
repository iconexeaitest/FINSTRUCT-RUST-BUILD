"""Folder / file intake: classify, hash, store, and load the trial balance. Registers the Intake agent as a
graph on backend/agents/graph.py (PLAN.md agent #1): classify -> load_tb -> propose_mappings -> end. Ends
"blocked" (a blocking finding naming the file and the reason) unless every file is stored and classed and the
TB balances; otherwise it ends with every ledger already carrying a mapping proposal.

Safety rules enforced here: every file read must resolve (realpath) inside the folder the user chose; files
over `intake_max_file_mb` (default 100) or sheets over `intake_max_rows` are refused with a clear error; several
TB files in one folder are never picked silently (the user names one with `tb_file`); a re-import keeps confirmed
mappings only for ledgers whose identity (normalised name + group) is unchanged and says how many.
"""
import hashlib
import sqlite3
import json
import os
import re
from decimal import Decimal

from . import db, importer, mapping_engine, masters_loader, settings
from .agents import graph
from .harness import PermissionDenied, tool

KINDS = ("TB", "PRIOR_YEAR_FS", "FIXED_ASSET_REGISTER", "AGEING", "OTHER")
# "\b" treats "_" as a word character, so it misses a real-world name like "BIG LLP_SAMPLE_TB.xlsx" (no boundary
# between "_" and "T"); these lookaround patterns instead require a non-letter (space, underscore, punctuation,
# start/end of string) on each side, so only a letter immediately touching "tb"/"far" rules it out.
_FAR_RE = re.compile(r"fixed\s*asset|asset\s*register|(?<![a-z])far(?![a-z])|(?<![a-z])ppe(?![a-z])", re.I)
_AGE_RE = re.compile(r"ageing|aging", re.I)
_PYFS_RE = re.compile(r"prior\s*year|previous\s*year|financial\s*statement|balance\s*sheet|annual\s*report", re.I)
_TB_RE = re.compile(r"trial\s*balance|(?<![a-z])tb(?![a-z])", re.I)
TALLY_QUESTION = "Tally exports debit balances as negative: treat negative as debit?"


def _eng_or_403(eng_id, actor):
    e = db.q1("SELECT * FROM engagement WHERE id=?", (eng_id,))
    if not e:
        raise ValueError("No such engagement")
    ids = settings.visible_client_ids(actor)
    if ids is not None and e["client_id"] not in ids:
        raise PermissionDenied("This client is not assigned to you")
    return e


def incoming_dir(eng_id):
    d = os.path.join(db.DATA_DIR, "engagements", str(eng_id), "incoming")
    os.makedirs(d, exist_ok=True)
    return d


def _sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


# ---------------------------------------------------------------------------------------------- settings
def max_file_bytes():
    return int(float(settings.office_get("intake_max_file_mb", 100)) * 2 ** 20)


def max_rows():
    return int(settings.office_get("intake_max_rows", importer.DEFAULT_MAX_ROWS))


def tolerance():
    try:
        t = Decimal(str(settings.office_get("tb_balance_tolerance", 1.0)))
    except Exception:  # noqa: BLE001 - a malformed setting falls back to the default
        return importer.BALANCE_TOLERANCE
    return t if t >= 0 else importer.BALANCE_TOLERANCE


def _check_size(path, name):
    size = os.path.getsize(path)
    cap = max_file_bytes()
    if size > cap:
        raise importer.TBTooLarge(f"{name} is {size / 2 ** 20:,.1f} MB, over the {cap / 2 ** 20:,.0f} MB limit "
                                   f"(office setting intake_max_file_mb)")
    return size


def _inside(base_real, path):
    try:
        r = os.path.realpath(path)
        b = os.path.normcase(base_real)
        return os.path.commonpath([b, os.path.normcase(r)]) == b
    except ValueError:
        return False


def classify_kind(filename, confident_tb=False):
    name = filename.lower()
    if name.endswith(".xml"):
        return "TB"
    if _FAR_RE.search(name):
        return "FIXED_ASSET_REGISTER"
    if _AGE_RE.search(name):
        return "AGEING"
    if _PYFS_RE.search(name):
        return "PRIOR_YEAR_FS"
    if _TB_RE.search(name):
        return "TB"
    return "TB" if confident_tb else "OTHER"


# optional column in a (mapped) TB: each ledger's balance at the start of the prior year, for the prior-year cash
# flow and changes in equity
PY_OPENING_HEADERS = {"opening py", "py opening", "opening prev year", "prev year opening", "opening previous year",
                      "previous year opening", "py opening balance", "opening balance py"}


def _sniff_if_tabular(path, filename, sheet=None):
    if filename.lower().endswith((".xlsx", ".xls", ".csv", ".txt")):
        try:
            return importer.sniff(path, filename, sheet=sheet, max_rows=max_rows(),
                                   max_uncompressed=max_file_bytes() * 10)
        except importer.TBTooLarge:
            raise
        except Exception:  # noqa: BLE001 - an unreadable file is "other", not a crash
            return None
    return None


def _column_map_signature(headers):
    return "|".join(importer.normalise_header(h) for h in headers)


def _client_settings(client_id):
    c = db.q1("SELECT settings FROM client WHERE id=?", (client_id,))
    return json.loads((c or {}).get("settings") or "{}")


def _save_client_settings(client_id, s):
    db.x("UPDATE client SET settings=? WHERE id=?", (json.dumps(s), client_id))


def _client_column_map(client_id, headers):
    return _client_settings(client_id).get("column_maps", {}).get(_column_map_signature(headers))


def remember_column_map(client_id, headers, col_map):
    s = _client_settings(client_id)
    s.setdefault("column_maps", {})[_column_map_signature(headers)] = col_map
    _save_client_settings(client_id, s)


def tally_sign_for(client_id):
    """The client's confirmed Tally sign convention: {"debit_negative": bool} or None if never confirmed."""
    t = _client_settings(client_id).get("tally_sign")
    return t if t and t.get("confirmed") else None


def _remember_tally_sign(client_id, debit_negative, actor):
    s = _client_settings(client_id)
    s["tally_sign"] = {"debit_negative": bool(debit_negative), "confirmed": True, "by": actor,
                       "at": _now()}
    _save_client_settings(client_id, s)


def _now():
    import datetime as _dt
    return _dt.datetime.now().isoformat(timespec="seconds")


# ---------------------------------------------------------------------------------------------- balance
def balance_state(eng_id):
    """Totals and verdict for the loaded TB, summed as Decimal. diff_status: exact / within_tolerance /
    unbalanced / empty / invalid (a line without an amount)."""
    rows = db.q("SELECT final_closing FROM tb_line WHERE eng_id=?", (eng_id,))
    tol = tolerance()
    null_lines = sum(1 for r in rows if r["final_closing"] is None)
    debit = credit = Decimal(0)
    for r in rows:
        v = r["final_closing"]
        if v is None:
            continue
        d = Decimal(repr(float(v)))
        if d > 0:
            debit += d
        else:
            credit += -d
    diff = debit - credit
    if not rows:
        status = "empty"
    elif null_lines:
        status = "invalid"
    elif diff == 0:
        status = "exact"
    elif abs(diff) <= tol:
        status = "within_tolerance"
    else:
        status = "unbalanced"
    return {"lines": len(rows), "debit_total": float(debit), "credit_total": float(credit), "diff": float(diff),
            "diff_text": f"{abs(diff):,.2f}", "diff_status": status, "tolerance": float(tol),
            "balanced": status in ("exact", "within_tolerance"), "null_lines": null_lines}


# ---------------------------------------------------------------------------------------------- tools
@tool("intake.scan_folder", "write", "List the files at a folder path, with a guessed class, before importing")
def scan_folder(eng_id: int, folder: str, actor=None):
    e = _eng_or_403(eng_id, actor)
    folder = (folder or "").strip()
    if not folder or not os.path.isdir(folder):
        raise ValueError("That folder does not exist on this computer")
    base = os.path.realpath(folder)
    already = {r["sha256"] for r in db.q("SELECT sha256 FROM raw_file WHERE eng_id=?", (eng_id,))}
    cap = max_file_bytes()
    out = []
    for root, dirs, files in os.walk(folder):
        dirs[:] = [d for d in dirs if not d.startswith(".")]
        for fn in files:
            if fn.startswith("."):
                continue
            p = os.path.join(root, fn)
            if not _inside(base, p):
                out.append({"path": p, "name": fn, "size": None, "kind": "OTHER", "already_imported": False,
                             "skipped": "resolves outside the chosen folder"})
                continue
            try:
                size = os.path.getsize(p)
            except OSError:
                continue
            if size > cap:
                out.append({"path": p, "name": fn, "size": size, "kind": classify_kind(fn),
                             "already_imported": False, "skipped": "larger than the size limit"})
                continue
            sha = _sha256(p)
            try:
                sniff = _sniff_if_tabular(p, fn)
            except importer.TBTooLarge:
                sniff = None
            out.append({"path": p, "name": fn, "size": size,
                         "kind": classify_kind(fn, confident_tb=bool(sniff and sniff["confident"])),
                         "already_imported": sha in already,
                         "sheets": sniff["sheets"] if sniff else None})
    return {"folder": folder, "files": out, "eng_id": eng_id, "client_id": e["client_id"]}


@tool("intake.upload", "write", "Save a picked / dropped file for this engagement, ready to run Intake on")
def upload(eng_id: int, filename: str, content_b64: str, actor=None):
    import base64
    _eng_or_403(eng_id, actor)
    safe = re.sub(r"[^\w.\- ]", "_", os.path.basename(filename or "file"))
    if not safe:
        raise ValueError("A file name is required")
    path = os.path.join(incoming_dir(eng_id), safe)
    data = base64.b64decode(content_b64)
    if len(data) > max_file_bytes():
        raise importer.TBTooLarge(f"{safe} is {len(data) / 2 ** 20:,.1f} MB, over the "
                                   f"{max_file_bytes() / 2 ** 20:,.0f} MB limit (office setting intake_max_file_mb)")
    with open(path, "wb") as f:
        f.write(data)
    return {"ok": True, "name": safe, "size": os.path.getsize(path)}


@tool("intake.files", "read", "The files already stored for this engagement (hash, class, rows)")
def files(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    return {"files": db.q("SELECT * FROM raw_file WHERE eng_id=? ORDER BY created DESC", (eng_id,))}


def _resolve_targets(eng_id, folder, filenames):
    """-> [(path, name)]. Every path is checked to resolve inside the chosen folder (or this engagement's
    incoming folder); absolute paths, '..' and links that leave the folder are refused."""
    if folder:
        folder = folder.strip()
        if not os.path.isdir(folder):
            raise ValueError("That folder does not exist on this computer")
        base = os.path.realpath(folder)
        out = []
        for root, dirs, fs in os.walk(folder):
            dirs[:] = [d for d in dirs if not d.startswith(".")]
            for fn in fs:
                if fn.startswith("."):
                    continue
                p = os.path.join(root, fn)
                if not _inside(base, p):
                    raise ValueError(f"'{fn}' resolves outside the chosen folder (a link or shortcut?) and was not read")
                _check_size(p, fn)
                out.append((p, fn))
        return out
    base = incoming_dir(eng_id)
    base_real = os.path.realpath(base)
    if filenames:
        out = []
        for fn in filenames:
            if (not isinstance(fn, str) or os.path.isabs(fn) or re.match(r"^[A-Za-z]:", fn)
                    or fn.startswith(("/", "\\")) or ".." in re.split(r"[\\/]", fn)):
                raise ValueError(f"'{fn}' is not allowed: use the plain name of an uploaded file")
            p = os.path.join(base, fn)
            if not _inside(base_real, p):
                raise ValueError(f"'{fn}' resolves outside this engagement's uploaded files")
            if not os.path.isfile(p):
                raise ValueError(f"Not found in the uploaded files: {fn}")
            _check_size(p, fn)
            out.append((p, fn))
        return out
    all_incoming = [(os.path.join(base, fn), fn) for fn in os.listdir(base) if os.path.isfile(os.path.join(base, fn))]
    if not all_incoming:
        raise ValueError("Point Intake at a folder, or upload a file first")
    for p, fn in all_incoming:
        _check_size(p, fn)
    return all_incoming


def _store_raw_file(eng_id, path, filename, kind, rows=None):
    sha = _sha256(path)
    size = os.path.getsize(path)
    existing = db.q1("SELECT id FROM raw_file WHERE eng_id=? AND sha256=?", (eng_id, sha))
    if existing:
        return existing["id"], sha, True
    try:
        rid = db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)",
                   (eng_id, kind, filename, sha, size, rows))
    except sqlite3.IntegrityError:  # the same file arrived twice at once: use the row the other call stored
        again = db.q1("SELECT id FROM raw_file WHERE eng_id=? AND sha256=?", (eng_id, sha))
        if not again:
            raise
        return again["id"], sha, True
    return rid, sha, False


def _proposal(eng, filename, sniff):
    """A proposal only (the user confirms): the financial year read from the file name / headers / title cells,
    and the entity type taken from the engagement."""
    texts = [filename]
    if sniff:
        texts += list(sniff["headers"]) + [r[0] for r in sniff["sample_rows"][:5] if r]
    cands = importer.propose_fy(texts)
    fy = cands[0]["fy"] if cands else None
    return {"fy": fy, "candidates": cands[:3], "engagement_fy": eng["fy"],
            "fy_matches_engagement": (fy == eng["fy"]) if fy else None,
            "entity_type": eng["entity_type"], "division": eng["division"],
            "note": "Proposed from the file name and header text; confirm before relying on it."}


def _reimport_tb(eng_id, raw_file_id, rows):
    """Replace the engagement's TB lines. Confirmed mappings are carried to a new line only when its identity
    (normalised ledger name + group) is unchanged and unique; everything else is dropped and counted."""
    old = db.q("SELECT m.*, t.ledger_name AS t_name, t.group_name AS t_group FROM mapping m "
               "JOIN tb_line t ON t.id=m.tb_line_id WHERE m.eng_id=? AND m.status='confirmed'", (eng_id,))
    old_by_key = {}
    for m in old:
        old_by_key.setdefault(m["ledger_key"] or mapping_engine.ledger_identity(m["t_name"], m["t_group"]), []).append(m)
    keys = [mapping_engine.ledger_identity(r["ledger_name"], r["group_name"]) for r in rows]
    new_count = {}
    for k in keys:
        new_count[k] = new_count.get(k, 0) + 1
    carried = 0
    with db.tx():
        dropped = db.q1("SELECT COUNT(DISTINCT entry_no) n FROM tb_adjustment WHERE eng_id=?", (eng_id,))["n"]
        if dropped:      # entries posted against the old lines cannot follow a replaced trial balance: withdraw them visibly
            db.x("DELETE FROM tb_adjustment WHERE eng_id=?", (eng_id,))
            db.x("DELETE FROM fa_post WHERE eng_id=?", (eng_id,))
            db.x("UPDATE adjustment SET status='superseded' WHERE eng_id=? AND status='posted'", (eng_id,))
            db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
                 (eng_id, "tb_adjustment", 0, "reimport", str(dropped), "0", "intake", None,
                  "TB re-import replaced the ledgers: adjustment entries and depreciation postings were withdrawn; post them again", _now()))
        db.x("DELETE FROM adverse_decision WHERE eng_id=?", (eng_id,))
        db.x("DELETE FROM mapping WHERE eng_id=?", (eng_id,))
        db.x("DELETE FROM tb_line WHERE eng_id=?", (eng_id,))
        carry = {c["ledger_key"]: c for c in db.q("SELECT * FROM py_carry WHERE eng_id=?", (eng_id,))}
        ordinal, used, file_codes = {}, set(), set()
        file_openings = any(r.get("opening") for r in rows)
        for r, key in zip(rows, keys):
            n = ordinal.get(key, 0)
            ordinal[key] = n + 1
            ck = f"{key}#{n}"
            if r.get("py_final") is None and ck in carry:     # rolled over from last year's signed-off statements
                r["py_final"] = carry[ck]["py_final"]
                used.add(ck)
            if ck in carry and not r.get("opening") and carry[ck].get("opening"):     # the file gives no opening: use last year's close plus profit
                r["opening"] = carry[ck]["opening"]
                used.add(ck)
            tid = db.x("INSERT INTO tb_line(eng_id, raw_file_id, ledger_name, group_name, opening, debit, credit, "
                       "closing, adj_debit, adj_credit, final_closing, ledger_key, py_final, py_opening) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                       (eng_id, raw_file_id, r["ledger_name"], r["group_name"], r["opening"], r["debit"],
                        r["credit"], r["closing"], r["adj_debit"], r["adj_credit"], r["final_closing"], key, r.get("py_final"),
                        r.get("py_opening")))
            prev = old_by_key.get(key)
            if r.get("master_code") and not (prev and len(prev) == 1 and new_count[key] == 1):
                db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status, ledger_key, note) "
                     "VALUES (?,?,?,'tb_file',1.0,'proposed',?,?)",
                     (eng_id, tid, r["master_code"], key, "Ref code given in the trial balance file"))
                file_codes.add(r["master_code"])
            elif prev and len(prev) == 1 and new_count[key] == 1:
                m = prev[0]
                db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status, ledger_key, "
                     "confirmed_by, confirmed_at, note) VALUES (?,?,?,?,?,'confirmed',?,?,?,?)",
                     (eng_id, tid, m["code"], m["source"], m["confidence"], key, m["confirmed_by"],
                      m["confirmed_at"], m["note"]))
                file_codes.add(m["code"])
                carried += 1
        for ck, c in carry.items():      # last year's ledgers the new file no longer lists still belong in the prior-year column
            if ck in used or not c.get("ledger_name"):
                continue
            synthetic = c.get("synthetic") or (not c.get("py_final") and c["ledger_name"].startswith("Opening balance b/f (profit of FY"))
            if synthetic and (file_openings or c.get("code") in file_codes):     # the file already carries that opening
                continue
            tid = db.x("INSERT INTO tb_line(eng_id, raw_file_id, ledger_name, group_name, opening, debit, credit, closing, adj_debit, "
                       "adj_credit, final_closing, ledger_key, py_final) VALUES (?,?,?,?,?,0,0,0,0,0,0,?,?)",
                       (eng_id, raw_file_id, c["ledger_name"], c["group_name"] or "", c.get("opening") or 0, ck.rsplit("#", 1)[0], c["py_final"]))
            if c.get("code"):
                db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status, ledger_key, confirmed_by, confirmed_at, note) "
                     "VALUES (?,?,?,'rollover',1.0,'confirmed',?,?,?,?)", (eng_id, tid, c["code"], ck.rsplit("#", 1)[0], "rollover", _now(),
                                                                          "in last year's trial balance, not in this year's file"))
        counts = {"carried": carried, "dropped": len(old) - carried, "new": len(rows) - carried}
        if old:
            db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) "
                 "VALUES (?,?,?,?,?,?,?,?,?,?)",
                 (eng_id, "mapping", 0, "reimport", None, json.dumps(counts), "intake", None,
                  "TB re-import: confirmed mappings carried by ledger identity", _now()))
    return counts


def _run_intake_graph(eng_id, targets, opts, actor):
    """targets: [(path, filename), ...] already resolved. opts: column_overrides, sheet, tb_file,
    include_excluded, accept_missing_closing, tally_debit_negative."""
    eng = db.q1("SELECT * FROM engagement WHERE id=?", (eng_id,))
    overrides = opts.get("column_overrides") or {}
    sheets = opts.get("sheet") or {}
    full = []

    def node_classify(ctx):
        classified = []
        for path, filename in targets:
            sniff = _sniff_if_tabular(path, filename, sheets.get(filename))
            kind = classify_kind(filename, confident_tb=bool(sniff and sniff["confident"]))
            rid, sha, dup = _store_raw_file(eng_id, path, filename, kind,
                                             rows=len(sniff["all_rows"]) if sniff else None)
            classified.append({"raw_file_id": rid, "path": path, "name": filename, "kind": kind,
                                 "sha256": sha, "dup": dup, "_sniff": sniff})
        ctx.state["classified"] = [{k: v for k, v in c.items() if k != "_sniff"} for c in classified]
        full.extend(classified)
        ctx.log("classify", f"{len(classified)} file(s)")
        return ("next", "load_tb")

    def node_load_tb(ctx):
        tb_files = [f for f in full if f["kind"] == "TB"]
        if not tb_files:
            ctx.log("load_tb", "no trial balance file given")
            return ("end", None)
        ctx.state["tb_files"] = [f["name"] for f in tb_files]
        chosen_name = opts.get("tb_file")
        if chosen_name:
            tb_files = [f for f in tb_files if f["name"] == chosen_name]
            if not tb_files:
                ctx.find("TB_FILE_NOT_FOUND", "blocking", "Chosen trial balance file not found",
                          f"{chosen_name} is not among the trial balance files: {', '.join(ctx.state['tb_files'])}")
                return ("end", None)
        if len(tb_files) > 1:
            names = ", ".join(f["name"] for f in tb_files)
            ctx.find("TB_MULTIPLE", "blocking", "More than one trial balance file",
                      f"{len(tb_files)} files look like a trial balance ({names}); nothing was loaded. "
                      f"Choose which one to use.")
            return ("end", None)
        f = tb_files[0]
        try:
            result = importer.detect_and_parse(
                f["path"], f["name"], column_map=overrides.get(f["name"]), sheet=sheets.get(f["name"]),
                include_names=opts.get("include_excluded"), max_rows=max_rows(),
                max_uncompressed=max_file_bytes() * 10, tally_debit_negative=opts.get("tally_debit_negative", True),
                tolerance=tolerance())
        except importer.TBParseError as ex:
            detail = f"{f['name']}: {ex}"
            ctx.find("TB_UNPARSEABLE", "blocking", "Some amounts could not be read", detail)
            ctx.state["parse_errors"] = ex.errors
            return ("end", None)
        except importer.TBTooLarge as ex:
            ctx.find("TB_TOO_LARGE", "blocking", "Trial balance too large", f"{f['name']}: {ex}")
            return ("end", None)
        if result.get("needs_wizard"):
            ctx.find("TB_NEEDS_WIZARD", "blocking", "Column mapping needed",
                      f"{f['name']}: the columns could not be read automatically; use the mapping wizard")
            ctx.state["wizard"] = {"file": f["name"], "headers": result["headers"],
                                     "sample_rows": result["sample_rows"], "auto_col_map": result["auto_col_map"]}
            return ("end", None)
        if result.get("excluded_rows") and "master_code" in (result.get("col_map") or {}):
            # a row with a Ref code is a mapped ledger whatever its name says ("Net impairment losses ..."): only
            # uncoded rows may be dropped as totals
            again = importer.detect_and_parse(
                f["path"], f["name"], column_map=result["col_map"], sheet=sheets.get(f["name"]),
                include_names=list(opts.get("include_excluded") or []) + [x["name"] for x in result["excluded_rows"]],
                max_rows=max_rows(), max_uncompressed=max_file_bytes() * 10, tolerance=tolerance())
            ex_rows = {x["row"] for x in result["excluded_rows"]}
            kept = [r for r in again["rows"] if r["row"] not in ex_rows or r.get("master_code")]
            kept_rows = {r["row"] for r in kept}
            result = dict(again, rows=kept, excluded_rows=[x for x in result["excluded_rows"] if x["row"] not in kept_rows])
            result["diff_decimal"] = sum((Decimal(repr(r["final_closing"])) for r in kept), Decimal(0))
            result["diff"] = float(result["diff_decimal"])
        sn = f.get("_sniff")
        py_open_col = next((i for i, h in enumerate((sn or {}).get("headers") or [])
                            if importer.normalise_header(h) in PY_OPENING_HEADERS), None)
        if py_open_col is not None and result.get("layout") != "tally_xml":
            data_rows = sn["all_rows"]
            for r in result["rows"]:
                src = data_rows[r["row"] - 2] if 0 <= r["row"] - 2 < len(data_rows) else []
                v = src[py_open_col] if py_open_col < len(src) else None
                if v is not None and str(v).strip():
                    try:
                        r["py_opening"] = float(importer.parse_amount_decimal(v))
                    except importer.AmountParseError:
                        ctx.find("TB_PY_OPENING_UNREADABLE", "warning", "Opening PY amount could not be read",
                                  f"{f['name']} row {r['row']} {r['ledger_name']}: '{v}' left blank")
        if not result["rows"]:
            ctx.find("TB_EMPTY", "blocking", "Trial balance has no ledger rows", f"{f['name']}: no rows could be read")
            return ("end", None)

        missing = result.get("missing_closing") or []
        if missing and not opts.get("accept_missing_closing"):
            shown = ", ".join(missing[:15]) + (f" (+{len(missing) - 15} more)" if len(missing) > 15 else "")
            ctx.find("TB_TALLY_NO_CLOSING", "blocking", "Tally ledgers without a closing balance",
                      f"{f['name']}: {len(missing)} ledger(s) have no closing balance in the export ({shown}); "
                      f"nothing was loaded. Check the export, or accept them as nil.")
            ctx.state["missing_closing"] = missing
            return ("end", None)
        if missing:
            ctx.find("TB_TALLY_NO_CLOSING_ACCEPTED", "warning", "Tally ledgers loaded as nil",
                      f"{len(missing)} ledger(s) without a closing balance were loaded as nil at your request: "
                      f"{', '.join(missing[:15])}")
        if result["layout"] == "tally_xml":
            prev = importer.tally_preview(result["rows"])
            ctx.state["tally_preview"] = prev
            if prev["sanity"] == "inverted":
                ctx.find("TB_TALLY_SIGN_CHECK", "warning", "Tally sign convention looks inverted",
                          "Asset groups total as credit and liability groups as debit under the chosen convention; "
                          "an inverted sign still balances. Re-run with the other choice if this is wrong.")

        coded = [r for r in result["rows"] if r.get("master_code")]
        if coded:
            fmt = masters_loader.format_for_engagement(eng["entity_type"], eng["division"])
            valid = {ln["code"]: ln for ln in masters_loader.master_lines(fmt) if ln.get("statement") not in ("RP", "SOCE")}
            lower = {k.lower(): k for k in valid}
            bad = []
            for r in coded:
                k = lower.get(str(r["master_code"]).lower())
                if k:
                    r["master_code"] = k
                else:
                    bad.append(r)
            if bad:
                shown = "; ".join(f"row {r['row']} {r['ledger_name']}: '{r['master_code']}'" for r in bad[:15])
                ctx.find("TB_BAD_MASTER_CODE", "blocking", "Some Ref codes are not in this entity's master",
                          f"{f['name']}: {len(bad)} ref code(s) are not lines of the {fmt} master, so nothing was loaded "
                          f"({shown}{' ...' if len(bad) > 15 else ''}). Use the mapped-TB template for this entity type, "
                          f"or clear the Ref code to let FinStruct propose a line.")
                return ("end", None)
            ctx.find("TB_MAPPED", "info", "Mapped trial balance",
                      f"{len(coded)} of {len(result['rows'])} ledger(s) came with a Ref code. They are loaded as "
                      f"your proposals (source: file); confirm them on the Mapping screen.")
        diff = result["diff_decimal"]
        tol = tolerance()
        if abs(diff) > tol:
            ctx.find("TB_UNBALANCED", "blocking", "Trial balance does not balance",
                      f"{f['name']}: debit total differs from credit total by {abs(diff):,.2f} "
                      f"(tolerance {tol:,.2f})", amount=float(diff))
        elif diff != 0:
            ctx.find("TB_WITHIN_TOLERANCE", "warning", "Trial balance differs by a small amount",
                      f"{f['name']}: debit total differs from credit total by {abs(diff):,.2f}, within the "
                      f"tolerance of {tol:,.2f}", amount=float(diff))
        if result["excluded_rows"]:
            ex = result["excluded_rows"]
            ctx.find("TB_ROWS_EXCLUDED", "warning", "Rows left out as totals",
                      f"{len(ex)} row(s) looked like totals and were left out: "
                      + ", ".join(f"{x['name']} (row {x['row']})" for x in ex[:20])
                      + ". If one is a real ledger, run Intake again including it.")
        ctx.state["excluded_rows"] = result["excluded_rows"]

        ctx.state["remap"] = _reimport_tb(eng_id, f["raw_file_id"], result["rows"])
        ctx.state["tb_rows"] = len(result["rows"])
        ctx.state["tb_diff"] = float(diff)
        ctx.state["tb_layout"] = result["layout"]
        ctx.state["tb_warnings"] = result["warnings"]
        ctx.state["tb_sheets"] = result.get("sheets")
        ctx.state["tb_sheet"] = result.get("sheet")
        ctx.state["proposal"] = _proposal(eng, f["name"], f["_sniff"])
        p = ctx.state["proposal"]
        if p["fy"] and p["fy_matches_engagement"] is False:
            ctx.find("TB_FY_MISMATCH", "warning", "File looks like a different financial year",
                      f"{f['name']} reads as FY {p['fy']} but this engagement is FY {eng['fy']}.")
        graph.set_fact(eng_id, "tb_layout", result["layout"], f"detected from {f['name']}", actor="agent")
        return ("end", None) if abs(diff) > tol else ("next", "propose_mappings")

    def node_propose(ctx):
        mapping_engine.propose_for_engagement(eng_id)
        ctx.log("propose_mappings", "proposals refreshed for every unconfirmed ledger")
        return ("end", None)

    nodes = {"classify": node_classify, "load_tb": node_load_tb, "propose_mappings": node_propose}
    out = graph.run(eng_id, "intake", nodes, "classify")
    blocking = [f for f in out["findings"] if f["severity"] == "blocking"]
    out["status"] = "blocked" if blocking else "done"
    out["blocked_reason"] = blocking[0]["detail"] if blocking else None
    out["wizard"] = out["state"].get("wizard")
    for k in ("remap", "excluded_rows", "tb_files", "proposal", "parse_errors", "tally_preview"):
        out[k] = out["state"].get(k)
    out["sheets"], out["sheet"] = out["state"].get("tb_sheets"), out["state"].get("tb_sheet")
    return out


@tool("intake.run", "write", "Classify, store and load files for this engagement (folder or already-uploaded)")
def run(eng_id: int, folder: str = None, filenames: list = None, column_map: dict = None, tb_file: str = None,
        sheet: dict = None, include_excluded: list = None, accept_missing_closing: bool = False,
        tally_debit_negative: bool = None, actor=None):
    e = _eng_or_403(eng_id, actor)
    targets = _resolve_targets(eng_id, folder, filenames)
    sheet = sheet or {}
    pre = []
    for path, filename in targets:
        sniff = _sniff_if_tabular(path, filename, sheet.get(filename))
        pre.append((path, filename, sniff, classify_kind(filename, confident_tb=bool(sniff and sniff["confident"]))))
    tb_cands = [p for p in pre if p[3] == "TB"]
    if tb_file and tb_file not in [p[1] for p in tb_cands]:
        raise ValueError(f"{tb_file!r} is not among the trial balance files: {', '.join(p[1] for p in tb_cands)}")
    focus = [p for p in tb_cands if not tb_file or p[1] == tb_file]
    overrides = {}
    tally_neg = True
    if len(focus) == 1:  # several candidates are never guessed at: the graph blocks and asks the user to choose
        path, filename, sniff, _ = focus[0]
        lower = filename.lower()
        if lower.endswith((".xlsx", ".xls", ".csv", ".txt")) and not (sniff and sniff["confident"]):
            if column_map and filename in column_map:
                overrides[filename] = column_map[filename]
                if sniff:
                    remember_column_map(e["client_id"], sniff["headers"], column_map[filename])
            else:
                remembered = _client_column_map(e["client_id"], sniff["headers"]) if sniff else None
                if remembered:
                    overrides[filename] = remembered
                else:
                    return {"status": "needs_wizard", "file": filename, "headers": sniff["headers"] if sniff else [],
                            "sample_rows": sniff["sample_rows"] if sniff else [],
                            "auto_col_map": sniff["auto_col_map"] if sniff else {}}
        elif lower.endswith(".xml"):
            if tally_debit_negative is not None:
                _remember_tally_sign(e["client_id"], tally_debit_negative, actor)
                tally_neg = bool(tally_debit_negative)
            else:
                conf = tally_sign_for(e["client_id"])
                if conf:
                    tally_neg = conf["debit_negative"]
                else:
                    try:
                        prev = importer.detect_and_parse(path, filename, tally_debit_negative=True)
                    except (importer.TBParseError, importer.TBTooLarge):
                        prev = None  # the graph will block with the unreadable cells; no convention to ask yet
                    if prev is not None:
                        return {"status": "needs_tally_sign", "file": filename, "question": TALLY_QUESTION,
                                "default": True, "preview": importer.tally_preview(prev["rows"]),
                                "missing_closing": prev.get("missing_closing") or []}
    opts = {"column_overrides": overrides, "sheet": sheet, "tb_file": tb_file, "include_excluded": include_excluded,
            "accept_missing_closing": accept_missing_closing, "tally_debit_negative": tally_neg}
    return _run_intake_graph(eng_id, targets, opts, actor)


@tool("intake.tb_summary", "read", "Totals and balance check for the loaded trial balance")
def tb_summary(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    return balance_state(eng_id)
