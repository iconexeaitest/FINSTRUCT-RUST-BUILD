"""SQLite storage. One file per office install; WAL mode for 1-2 concurrent users."""
import contextlib
import os
import sqlite3
import sys
import threading


# data\ sits in the FinStruct folder (install.bat installs in place); a PyInstaller FinStruct.exe keeps it beside the exe
_HOME = os.path.dirname(sys.executable) if getattr(sys, "frozen", False) else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DATA_DIR = os.environ.get("FINSTRUCT_DATA") or os.path.join(_HOME, "data")
DB_PATH = os.path.join(DATA_DIR, "finstruct.db")
_local = threading.local()

ENTITY_TYPES = ("COMPANY", "LLP", "PARTNERSHIP", "PROPRIETORSHIP", "AOP_BOI", "TRUST", "NPO", "SECTION8")
DIVISIONS = ("DIV1", "DIV2")
OUR_ROLES = ("COMPILATION", "AUDIT", "AUDIT_WITH_DRAFTING")

SCHEMA = """
CREATE TABLE IF NOT EXISTS client (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, pan TEXT, settings TEXT DEFAULT '{}',
  created TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS engagement (
  id INTEGER PRIMARY KEY, client_id INTEGER NOT NULL, entity_type TEXT NOT NULL, division TEXT, fy TEXT NOT NULL,
  our_role TEXT NOT NULL, status TEXT DEFAULT 'open', settings TEXT DEFAULT '{}', created TEXT DEFAULT CURRENT_TIMESTAMP,
  UNIQUE(client_id, fy));
CREATE TABLE IF NOT EXISTS credential (
  client_id INTEGER, kind TEXT, key_id TEXT, nonce BLOB, ciphertext BLOB, updated TEXT DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (client_id, kind));
CREATE TABLE IF NOT EXISTS raw_file (
  id INTEGER PRIMARY KEY, eng_id INTEGER NOT NULL, kind TEXT, name TEXT, sha256 TEXT, size INTEGER, rows INTEGER,
  created TEXT DEFAULT CURRENT_TIMESTAMP, UNIQUE(eng_id, sha256));
CREATE TABLE IF NOT EXISTS tb_line (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER NOT NULL, raw_file_id INTEGER, ledger_name TEXT, group_name TEXT,
  opening REAL DEFAULT 0, debit REAL DEFAULT 0, credit REAL DEFAULT 0, closing REAL DEFAULT 0,
  adj_debit REAL DEFAULT 0, adj_credit REAL DEFAULT 0, final_closing REAL DEFAULT 0,
  created TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE INDEX IF NOT EXISTS ix_tb_line ON tb_line(eng_id);
CREATE TABLE IF NOT EXISTS mapping (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER NOT NULL, tb_line_id INTEGER NOT NULL, code TEXT, source TEXT,
  confidence REAL, status TEXT DEFAULT 'proposed', created TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE INDEX IF NOT EXISTS ix_mapping ON mapping(eng_id, tb_line_id);
CREATE TABLE IF NOT EXISTS adjustment (
  id INTEGER PRIMARY KEY, eng_id INTEGER NOT NULL, kind TEXT, narration TEXT, debit_code TEXT, credit_code TEXT,
  amount REAL, status TEXT DEFAULT 'proposed', created_by TEXT, created TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS ppe_asset (
  id INTEGER PRIMARY KEY, eng_id INTEGER NOT NULL, category TEXT, description TEXT, opening_wdv REAL DEFAULT 0,
  additions REAL DEFAULT 0, deletions REAL DEFAULT 0, rate REAL, depreciation REAL DEFAULT 0,
  closing_wdv REAL DEFAULT 0, created TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS fs_line (
  id INTEGER PRIMARY KEY, eng_id INTEGER NOT NULL, statement TEXT, head TEXT, label TEXT, amount REAL,
  py_amount REAL, sort_order INTEGER, created TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS note (
  id INTEGER PRIMARY KEY, eng_id INTEGER NOT NULL, code TEXT, title TEXT, body TEXT, status TEXT DEFAULT 'draft',
  created TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS document (
  id INTEGER PRIMARY KEY, eng_id INTEGER NOT NULL, raw_file_id INTEGER, doc_type TEXT, title TEXT, path TEXT,
  sha256 TEXT, created TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS fact (
  eng_id INTEGER, key TEXT, value TEXT, evidence TEXT, actor TEXT, updated TEXT, PRIMARY KEY (eng_id, key));
CREATE TABLE IF NOT EXISTS finding (
  id INTEGER PRIMARY KEY, eng_id INTEGER, source TEXT, code TEXT, severity TEXT, title TEXT, detail TEXT,
  amount REAL, law_refs TEXT, proposal TEXT, status TEXT DEFAULT 'open', remark TEXT, updated TEXT);
CREATE INDEX IF NOT EXISTS ix_finding ON finding(eng_id, source);
CREATE TABLE IF NOT EXISTS precedent (
  code TEXT, status TEXT, remark TEXT, uses INTEGER DEFAULT 1, updated TEXT, PRIMARY KEY (code, status, remark));
CREATE TABLE IF NOT EXISTS agent_run (
  id INTEGER PRIMARY KEY, eng_id INTEGER, graph TEXT, status TEXT, state TEXT, trace TEXT, started TEXT, finished TEXT);
CREATE TABLE IF NOT EXISTS edit_log (
  id INTEGER PRIMARY KEY, eng_id INTEGER, tbl TEXT, row_id INTEGER, field TEXT, old_value TEXT, new_value TEXT,
  actor TEXT, role TEXT, reason TEXT, at TEXT);
CREATE INDEX IF NOT EXISTS ix_edit_log ON edit_log(eng_id, tbl);
CREATE TABLE IF NOT EXISTS audit (
  id INTEGER PRIMARY KEY, ts TEXT, actor TEXT, tool TEXT, eng_id INTEGER, inp TEXT, outp TEXT,
  prev_hash TEXT, hash TEXT);
CREATE TABLE IF NOT EXISTS rules (
  key TEXT PRIMARY KEY, value TEXT, source TEXT, checked_on TEXT, updated TEXT);
CREATE TABLE IF NOT EXISTS app_user (
  username TEXT PRIMARY KEY, role TEXT, salt TEXT, pwhash TEXT, active INTEGER DEFAULT 1,
  must_change INTEGER DEFAULT 0, failed INTEGER DEFAULT 0, locked_until TEXT, created TEXT, last_login TEXT);
CREATE TABLE IF NOT EXISTS tb_adjustment (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER NOT NULL, entry_no INTEGER NOT NULL, tb_line_id INTEGER NOT NULL,
  debit REAL DEFAULT 0, credit REAL DEFAULT 0, narration TEXT, created_by TEXT, created TEXT);
CREATE INDEX IF NOT EXISTS ix_tb_adjustment ON tb_adjustment(eng_id, entry_no);
CREATE TABLE IF NOT EXISTS adverse_decision (
  eng_id INTEGER NOT NULL, tb_line_id INTEGER NOT NULL, decision TEXT, mapped_code TEXT, amount REAL, reason TEXT,
  decided_by TEXT, decided_at TEXT, PRIMARY KEY (eng_id, tb_line_id));
CREATE TABLE IF NOT EXISTS model_call (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER, ts TEXT, actor TEXT, provider TEXT, model TEXT, task TEXT, masked INTEGER,
  sent TEXT, in_chars INTEGER, out_chars INTEGER, outcome TEXT, note TEXT);
CREATE INDEX IF NOT EXISTS ix_model_call ON model_call(eng_id);
CREATE TABLE IF NOT EXISTS model_suggestion (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER NOT NULL, slot TEXT, text TEXT, source TEXT, details TEXT, status TEXT DEFAULT 'open',
  created TEXT, created_by TEXT, decided_by TEXT, decided_at TEXT);
CREATE TABLE IF NOT EXISTS report_template (
  eng_id INTEGER NOT NULL, part TEXT NOT NULL, source TEXT, text TEXT, filename TEXT, sha256 TEXT, created_by TEXT, created TEXT,
  PRIMARY KEY (eng_id, part));
CREATE TABLE IF NOT EXISTS py_carry (
  eng_id INTEGER NOT NULL, ledger_key TEXT NOT NULL, py_final REAL, PRIMARY KEY (eng_id, ledger_key));
CREATE TABLE IF NOT EXISTS layout (
  id INTEGER PRIMARY KEY AUTOINCREMENT, client_id INTEGER NOT NULL, name TEXT NOT NULL, fmt TEXT, spec TEXT,
  updated TEXT, updated_by TEXT, UNIQUE(client_id, name));
CREATE TABLE IF NOT EXISTS fa_asset (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER NOT NULL, kind TEXT, category TEXT, description TEXT,
  cost_open REAL DEFAULT 0, accdep_open REAL DEFAULT 0, add_cost REAL DEFAULT 0, add_date TEXT, del_cost REAL DEFAULT 0,
  del_accdep REAL DEFAULT 0, del_date TEXT, proceeds REAL DEFAULT 0, life_key TEXT, life_years REAL, life_reason TEXT,
  residual_pct REAL DEFAULT 5, method TEXT DEFAULT 'SLM', it_rate_key TEXT);
CREATE INDEX IF NOT EXISTS ix_fa_asset ON fa_asset(eng_id);
CREATE TABLE IF NOT EXISTS fa_block (
  eng_id INTEGER NOT NULL, rate_key TEXT NOT NULL, wdv_open REAL DEFAULT 0, proceeds REAL DEFAULT 0, PRIMARY KEY (eng_id, rate_key));
CREATE TABLE IF NOT EXISTS fa_post (eng_id INTEGER NOT NULL, entry_no INTEGER NOT NULL, kind TEXT, amount REAL);
CREATE TABLE IF NOT EXISTS office_setting (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE IF NOT EXISTS user_client (username TEXT, client_id INTEGER, PRIMARY KEY (username, client_id));
CREATE TABLE IF NOT EXISTS rp_import (
  eng_id INTEGER NOT NULL, year TEXT NOT NULL, file_name TEXT, sha256 TEXT, rows INTEGER, opening REAL,
  imported_by TEXT, imported_at TEXT, PRIMARY KEY (eng_id, year));
CREATE TABLE IF NOT EXISTS rp_cashbook (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER NOT NULL, year TEXT NOT NULL, line_no INTEGER, txn_date TEXT,
  head TEXT, code TEXT, type TEXT, amount REAL, nature TEXT);
CREATE INDEX IF NOT EXISTS ix_rp_cashbook ON rp_cashbook(eng_id, year);
CREATE TABLE IF NOT EXISTS rp_result (
  eng_id INTEGER PRIMARY KEY, payload TEXT, stamp TEXT, generated_by TEXT, generated_at TEXT);
CREATE TABLE IF NOT EXISTS consol_group (
  id INTEGER PRIMARY KEY AUTOINCREMENT, parent_eng_id INTEGER NOT NULL UNIQUE, fmt TEXT, fy TEXT, updated_by TEXT, updated TEXT);
CREATE TABLE IF NOT EXISTS consol_member (
  group_id INTEGER NOT NULL, eng_id INTEGER NOT NULL, ownership_pct TEXT, acquisition_date TEXT, investment_code TEXT,
  cost TEXT, share_capital_at_acq TEXT, reserves_at_acq TEXT, PRIMARY KEY (group_id, eng_id));
CREATE TABLE IF NOT EXISTS consol_elim (
  id INTEGER PRIMARY KEY AUTOINCREMENT, group_id INTEGER NOT NULL, eng_a INTEGER, code_a TEXT, eng_b INTEGER, code_b TEXT,
  amount TEXT, amount_b TEXT, narration TEXT);
CREATE TABLE IF NOT EXISTS consol_result (
  group_id INTEGER PRIMARY KEY, payload TEXT, stamp TEXT, generated_by TEXT, generated_at TEXT);
CREATE TABLE IF NOT EXISTS tax_setting (
  eng_id INTEGER PRIMARY KEY, regime TEXT, turnover_within_limit INTEGER, tax_depreciation REAL, book_depreciation REAL,
  mat_book_profit REAL, dt_rate REAL, ppe_opening_dt REAL, evidence TEXT, actor TEXT, updated TEXT);
CREATE TABLE IF NOT EXISTS tax_item (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER NOT NULL, kind TEXT NOT NULL, section TEXT, description TEXT,
  amount REAL, reason TEXT, temporary INTEGER DEFAULT 0, direction TEXT, recognise INTEGER DEFAULT 1, opening_dt REAL DEFAULT 0,
  oci_dt REAL DEFAULT 0, actor TEXT, updated TEXT);
CREATE INDEX IF NOT EXISTS ix_tax_item ON tax_item(eng_id);
CREATE TABLE IF NOT EXISTS cfs_adjustment (
  id INTEGER PRIMARY KEY AUTOINCREMENT, eng_id INTEGER NOT NULL, year TEXT NOT NULL DEFAULT 'CY', description TEXT NOT NULL,
  from_activity TEXT NOT NULL, from_line TEXT, to_activity TEXT NOT NULL, amount REAL NOT NULL, reason TEXT,
  actor TEXT, updated TEXT);
CREATE INDEX IF NOT EXISTS ix_cfs_adjustment ON cfs_adjustment(eng_id);
"""

MIGRATIONS = [
    # (table, column, type) - applied in order; a column already present is left alone
    ("tb_line", "ledger_key", "TEXT"),
    ("mapping", "ledger_key", "TEXT"),
    ("mapping", "confirmed_by", "TEXT"),
    ("mapping", "confirmed_at", "TEXT"),
    ("mapping", "note", "TEXT"),
    ("tb_line", "py_final", "REAL"),
    ("adjustment", "payload", "TEXT"),
    ("document", "stamp", "TEXT"),
    ("fs_line", "note", "TEXT"),
    ("py_carry", "ledger_name", "TEXT"),
    ("py_carry", "group_name", "TEXT"),
    ("py_carry", "code", "TEXT"),
    ("py_carry", "opening", "REAL"),
    ("py_carry", "synthetic", "INTEGER DEFAULT 0"),
    ("document", "edited", "INTEGER DEFAULT 0"),
    ("document", "edited", "INTEGER DEFAULT 0"),
    ("tb_line", "py_opening", "REAL"),
]

# tables whose ids must never be reused after a delete (a reused id re-attached old mappings to new ledgers)
_AUTOINCREMENT_TABLES = ("tb_line", "mapping")
_INDEXES = ("CREATE INDEX IF NOT EXISTS ix_tb_line ON tb_line(eng_id)",
            "CREATE INDEX IF NOT EXISTS ix_mapping ON mapping(eng_id, tb_line_id)")


def _make_autoincrement(c, tbl):
    sql = c.execute("SELECT sql FROM sqlite_master WHERE type='table' AND name=?", (tbl,)).fetchone()[0]
    if "AUTOINCREMENT" in sql.upper():
        return
    cols = [r[1] for r in c.execute(f"PRAGMA table_info({tbl})").fetchall()]
    new_sql = sql.replace("id INTEGER PRIMARY KEY", "id INTEGER PRIMARY KEY AUTOINCREMENT", 1)
    new_sql = new_sql.replace(f"CREATE TABLE {tbl}", f"CREATE TABLE {tbl}__new", 1).replace(
        f'CREATE TABLE "{tbl}"', f"CREATE TABLE {tbl}__new", 1)
    c.execute(new_sql)
    col_list = ", ".join(cols)
    c.execute(f"INSERT INTO {tbl}__new({col_list}) SELECT {col_list} FROM {tbl}")
    c.execute(f"DROP TABLE {tbl}")
    c.execute(f"ALTER TABLE {tbl}__new RENAME TO {tbl}")


def _migrate(c):
    for tbl, col, typ in MIGRATIONS:
        cols = {r[1] for r in c.execute(f"PRAGMA table_info({tbl})").fetchall()}
        if col not in cols:
            c.execute(f"ALTER TABLE {tbl} ADD COLUMN {col} {typ}")
    for tbl in _AUTOINCREMENT_TABLES:
        _make_autoincrement(c, tbl)
    for ix in _INDEXES:
        c.execute(ix)
    c.commit()


def connect():
    c = getattr(_local, "conn", None)
    if c is None:
        os.makedirs(DATA_DIR, exist_ok=True)
        c = sqlite3.connect(DB_PATH, check_same_thread=False, timeout=30)
        c.row_factory = sqlite3.Row
        c.execute("PRAGMA journal_mode=WAL")
        c.execute("PRAGMA synchronous=FULL")
        c.execute("PRAGMA busy_timeout=30000")
        c.execute("PRAGMA foreign_keys=ON")
        c.executescript(SCHEMA)
        _migrate(c)
        _local.conn = c
    return c


def reset_connection():
    c = getattr(_local, "conn", None)
    if c is not None:
        c.close()
        _local.conn = None


def q(sql, args=()):
    return [dict(r) for r in connect().execute(sql, args).fetchall()]


def q1(sql, args=()):
    r = connect().execute(sql, args).fetchone()
    return dict(r) if r else None


def _commit(c):
    if not getattr(_local, "tx", 0):
        c.commit()


@contextlib.contextmanager
def tx():
    """All writes inside commit together or not at all (nested use joins the outer transaction)."""
    c = connect()
    _local.tx = getattr(_local, "tx", 0) + 1
    try:
        yield c
    except BaseException:
        _local.tx -= 1
        if not _local.tx:
            c.rollback()
        raise
    _local.tx -= 1
    if not _local.tx:
        c.commit()


def x(sql, args=()):
    c = connect()
    try:
        cur = c.execute(sql, args)
    except BaseException:
        if not getattr(_local, "tx", 0):
            c.rollback()  # a failed write must not leave a transaction open (other threads then see "database is locked")
        raise
    _commit(c)
    return cur.lastrowid


def xmany(sql, rows):
    c = connect()
    try:
        c.executemany(sql, rows)
    except BaseException:
        if not getattr(_local, "tx", 0):
            c.rollback()
        raise
    _commit(c)
