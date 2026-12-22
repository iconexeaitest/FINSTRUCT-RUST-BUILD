"""Database backups: copy of the whole database (SQLite online backup) into data/backups; one automatic copy
per day, last 14 kept. Client file export/import and year-end rollover are FinStruct stage S10 (Finish), not S0."""
import datetime as _dt
import glob
import os
import sqlite3

from . import db
from .harness import tool

BK_DIR = lambda: os.path.join(db.DATA_DIR, "backups")  # noqa: E731


def backup_now(tag="manual"):
    os.makedirs(BK_DIR(), exist_ok=True)
    path = os.path.join(BK_DIR(), f"finstruct-{_dt.datetime.now():%Y%m%d-%H%M%S}-{tag}.db")
    dst = sqlite3.connect(path)
    db.connect().backup(dst)
    dst.close()
    files = sorted(glob.glob(os.path.join(BK_DIR(), "finstruct-*.db")))
    for f in files[:-14]:
        os.remove(f)
    return path


def daily_backup():
    os.makedirs(BK_DIR(), exist_ok=True)
    today = f"finstruct-{_dt.date.today():%Y%m%d}"
    if not any(os.path.basename(f).startswith(today) for f in glob.glob(os.path.join(BK_DIR(), "finstruct-*.db"))):
        if db.q1("SELECT COUNT(*) n FROM client")["n"]:
            return backup_now("daily")
    return None


@tool("backup.now", "admin", "Copy the whole database into data/backups (administrator)")
def backup_tool():
    p = backup_now()
    return {"ok": True, "file": os.path.basename(p)}


@tool("backup.list", "admin", "Database backups in data/backups")
def backup_list():
    out = []
    for f in sorted(glob.glob(os.path.join(BK_DIR(), "finstruct-*.db")), reverse=True):
        out.append({"file": os.path.basename(f), "size_mb": round(os.path.getsize(f) / 2 ** 20, 1)})
    return {"backups": out, "folder": BK_DIR()}
