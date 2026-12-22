"""Isolates FINSTRUCT_DATA to a fresh temp directory before any test imports backend.db, so the test suite never
touches a real install's database. Must run at collection time, before test modules import backend.* at module level.

Most tests share one session-wide temp database (like ARW's own test style: unique names per test avoid collisions).
Tests that need a genuinely empty database (first-run setup, schema creation) use the `fresh_data_dir` context
manager below, which points backend.db at its own temp file for the duration of a `with` block.
"""
import contextlib
import os
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)

_TMP = tempfile.mkdtemp(prefix="finstruct_test_")
os.environ["FINSTRUCT_DATA"] = _TMP
os.environ.setdefault("FINSTRUCT_ALLOW_HOSTS", "1")

import pytest  # noqa: E402

import backend.main  # noqa: E402,F401 - importing it once registers every tool (client.*, user.*, backup.*) via
                      # their @tool decorators, so harness.REGISTRY is complete regardless of test file order


@pytest.fixture(autouse=True)
def _clean_sessions():
    """Each test starts with no signed-in sessions (settings.SESSIONS is a process-wide dict)."""
    from backend import settings
    settings.SESSIONS.clear()
    yield
    settings.SESSIONS.clear()


@contextlib.contextmanager
def fresh_data_dir():
    """Points backend.db (and so every tool that calls db.connect()) at a brand-new, empty temp database for the
    life of the `with` block, then restores the previous one."""
    from backend import db
    old_dir, old_path = db.DATA_DIR, db.DB_PATH
    tmp = tempfile.mkdtemp(prefix="finstruct_test_fresh_")
    db.reset_connection()
    db.DATA_DIR, db.DB_PATH = tmp, os.path.join(tmp, "finstruct.db")
    try:
        yield tmp
    finally:
        db.reset_connection()
        db.DATA_DIR, db.DB_PATH = old_dir, old_path
