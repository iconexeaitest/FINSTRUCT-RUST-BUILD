"""Schema migration from an empty database (S0 stage check): every table PLAN.md lists for S0 exists after the
first connect(), and running the schema script again (as every app start does) is a no-op."""
import os
import sqlite3
import tempfile

REQUIRED_TABLES = {
    "client", "engagement", "raw_file", "tb_line", "mapping", "adjustment", "ppe_asset", "fs_line", "note",
    "document", "fact", "finding", "precedent", "agent_run", "edit_log", "audit", "rules", "app_user",
    "office_setting", "user_client",
}


def _table_names(con):
    return {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()}


def test_fresh_empty_database_creates_every_required_table():
    from backend import db
    fd, path = tempfile.mkstemp(suffix=".db")
    os.close(fd)
    os.remove(path)  # start from a path that does not exist yet, like a brand-new install
    try:
        con = sqlite3.connect(path)
        con.executescript(db.SCHEMA)
        db._migrate(con)
        names = _table_names(con)
        missing = REQUIRED_TABLES - names
        assert not missing, f"Missing tables after a fresh connect: {missing}"
        con.close()
    finally:
        if os.path.exists(path):
            os.remove(path)


def test_schema_script_is_idempotent():
    from backend import db
    fd, path = tempfile.mkstemp(suffix=".db")
    os.close(fd)
    os.remove(path)
    try:
        con = sqlite3.connect(path)
        con.executescript(db.SCHEMA)
        db._migrate(con)
        before = _table_names(con)
        con.executescript(db.SCHEMA)  # every statement is CREATE TABLE/INDEX IF NOT EXISTS
        db._migrate(con)
        after = _table_names(con)
        assert before == after
        con.close()
    finally:
        if os.path.exists(path):
            os.remove(path)


def test_engagement_unique_client_fy_constraint():
    from backend import db
    fd, path = tempfile.mkstemp(suffix=".db")
    os.close(fd)
    os.remove(path)
    try:
        con = sqlite3.connect(path)
        con.executescript(db.SCHEMA)
        db._migrate(con)
        con.execute("INSERT INTO client(name) VALUES ('Test client')")
        con.execute("INSERT INTO engagement(client_id, entity_type, division, fy, our_role) VALUES (1,'COMPANY','DIV1','2025-26','AUDIT')")
        con.commit()
        import pytest
        with pytest.raises(sqlite3.IntegrityError):
            con.execute("INSERT INTO engagement(client_id, entity_type, division, fy, our_role) VALUES (1,'COMPANY','DIV1','2025-26','AUDIT')")
        con.close()
    finally:
        if os.path.exists(path):
            os.remove(path)


def test_connect_uses_wal_and_foreign_keys():
    from tests.conftest import fresh_data_dir
    from backend import db
    with fresh_data_dir():
        c = db.connect()
        mode = c.execute("PRAGMA journal_mode").fetchone()[0]
        fk = c.execute("PRAGMA foreign_keys").fetchone()[0]
        assert mode.lower() == "wal"
        assert fk == 1
        assert _table_names(c) >= REQUIRED_TABLES
