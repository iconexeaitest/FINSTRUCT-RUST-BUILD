"""Credential vault: AES-256-GCM, per-client keys derived from a protected master key.

Master key protection, in order of preference:
  1. Windows DPAPI (current user) - key file is DPAPI-wrapped.
  2. Passphrase in FINSTRUCT_PASSPHRASE - key derived with scrypt (n=2**15).
  3. Dev mode (non-Windows, no passphrase) - plain key file with a warning; never for production.
Plaintext lives only in memory; every decrypt is written to the audit log by the caller.
"""
import ctypes
import hashlib
import os
import sys

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

from . import db

KEY_FILE = os.path.join(db.DATA_DIR, "master.key")
_master = None
MODE = None


def _dpapi(data: bytes, protect: bool) -> bytes:
    from ctypes import wintypes

    class BLOB(ctypes.Structure):
        _fields_ = [("cbData", wintypes.DWORD), ("pbData", ctypes.POINTER(ctypes.c_char))]

    buf = ctypes.create_string_buffer(data, len(data))
    blob_in = BLOB(len(data), buf)
    blob_out = BLOB()
    fn = ctypes.windll.crypt32.CryptProtectData if protect else ctypes.windll.crypt32.CryptUnprotectData
    if not fn(ctypes.byref(blob_in), None, None, None, None, 0, ctypes.byref(blob_out)):
        raise OSError("DPAPI call failed")
    out = ctypes.string_at(blob_out.pbData, blob_out.cbData)
    ctypes.windll.kernel32.LocalFree(blob_out.pbData)
    return out


def master_key() -> bytes:
    global _master, MODE
    if _master:
        return _master
    os.makedirs(db.DATA_DIR, exist_ok=True)
    pw = os.environ.get("FINSTRUCT_PASSPHRASE")
    if pw:
        salt_file = KEY_FILE + ".salt"
        if not os.path.exists(salt_file):
            with open(salt_file, "wb") as f:
                f.write(os.urandom(16))
        salt = open(salt_file, "rb").read()
        _master = hashlib.scrypt(pw.encode(), salt=salt, n=2 ** 15, r=8, p=1, dklen=32, maxmem=64 * 1024 * 1024)
        MODE = "passphrase"
        return _master
    if os.path.exists(KEY_FILE):
        raw = open(KEY_FILE, "rb").read()
    else:
        raw = None
    if sys.platform == "win32":
        if raw is None:
            k = AESGCM.generate_key(bit_length=256)
            with open(KEY_FILE, "wb") as f:
                f.write(_dpapi(k, True))
            _master = k
        else:
            _master = _dpapi(raw, False)
        MODE = "dpapi"
    else:
        if raw is None:
            raw = AESGCM.generate_key(bit_length=256)
            with open(KEY_FILE, "wb") as f:
                f.write(raw)
            os.chmod(KEY_FILE, 0o600)
        _master = raw
        MODE = "dev"
    return _master


def _client_key(client_id: int) -> bytes:
    return HKDF(algorithm=hashes.SHA256(), length=32, salt=None,
                info=f"finstruct-client-{client_id}".encode()).derive(master_key())


def put(client_id: int, kind: str, secret: str):
    nonce = os.urandom(12)
    ct = AESGCM(_client_key(client_id)).encrypt(nonce, secret.encode(), f"{client_id}:{kind}".encode())
    db.x("INSERT OR REPLACE INTO credential(client_id, kind, key_id, nonce, ciphertext) VALUES (?,?,?,?,?)",
         (client_id, kind, "v1", nonce, ct))


def get(client_id: int, kind: str):
    r = db.q1("SELECT nonce, ciphertext FROM credential WHERE client_id=? AND kind=?", (client_id, kind))
    if not r:
        return None
    return AESGCM(_client_key(client_id)).decrypt(r["nonce"], r["ciphertext"], f"{client_id}:{kind}".encode()).decode()


def has(client_id: int, kind: str) -> bool:
    return db.q1("SELECT 1 AS x FROM credential WHERE client_id=? AND kind=?", (client_id, kind)) is not None


def delete(client_id: int, kind: str):
    db.x("DELETE FROM credential WHERE client_id=? AND kind=?", (client_id, kind))
