"""Credential vault: round-trip through AES-256-GCM, and the ciphertext never holds the plaintext."""
from tests.conftest import fresh_data_dir


def test_vault_roundtrip_and_ciphertext_does_not_leak_plaintext():
    with fresh_data_dir():
        from backend import vault, db
        vault.KEY_FILE_SAVED = vault.KEY_FILE
        vault.KEY_FILE = __import__("os").path.join(db.DATA_DIR, "master.key")
        vault._master, vault.MODE = None, None  # force the key to be (re)derived against the fresh data dir
        try:
            vault.put(1, "portal_password", "s3cret-Pass")
            assert vault.get(1, "portal_password") == "s3cret-Pass"
            raw = db.q1("SELECT ciphertext FROM credential WHERE client_id=1 AND kind='portal_password'")["ciphertext"]
            assert b"s3cret" not in raw
            assert vault.get(1, "no_such_kind") is None
            assert vault.has(1, "portal_password") and not vault.has(1, "no_such_kind")
            vault.delete(1, "portal_password")
            assert not vault.has(1, "portal_password")
        finally:
            vault.KEY_FILE = vault.KEY_FILE_SAVED
            vault._master, vault.MODE = None, None


def test_vault_keys_are_per_client():
    with fresh_data_dir():
        from backend import vault, db
        vault.KEY_FILE = __import__("os").path.join(db.DATA_DIR, "master.key")
        vault._master, vault.MODE = None, None
        try:
            vault.put(1, "api_key", "client-one-secret")
            vault.put(2, "api_key", "client-two-secret")
            assert vault.get(1, "api_key") == "client-one-secret"
            assert vault.get(2, "api_key") == "client-two-secret"
        finally:
            vault._master, vault.MODE = None, None
