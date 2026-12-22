"""S2 stage check: folder intake, file classing, the Intake agent graph's start/end conditions from PLAN.md
("every file is stored and classed and the TB total equals the source with debits equal to credits, otherwise
ends 'blocked' naming the file and reason"), re-import replacing rather than duplicating, and scope filtering.
All trial balances built here are synthetic test fixtures, clearly marked as such in their file names.
"""
import csv
import os

import pytest

from tests.conftest import fresh_data_dir


def _client_and_eng(harness, entity_type, division=None, name="Synthetic Co"):
    c = harness.call_as("client.create", "tester", "admin", {"name": name})
    e = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type=entity_type,
                      division=division, fy="2025-26", our_role="AUDIT")
    return c["client_id"], e["eng_id"]


def _write_csv(path, rows):
    with open(path, "w", newline="", encoding="utf-8") as f:
        csv.writer(f).writerows(rows)


FORMAT_CASES = [
    ("COMPANY", "DIV1"), ("COMPANY", "DIV2"), ("SECTION8", None), ("LLP", None), ("PARTNERSHIP", None),
    ("PROPRIETORSHIP", None), ("AOP_BOI", None), ("TRUST", None), ("NPO", None),
]


@pytest.mark.parametrize("entity_type,division", FORMAT_CASES)
def test_synthetic_balanced_tb_imports_clean_for_every_entity_type(entity_type, division, tmp_path):
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness, entity_type, division)
        p = tmp_path / f"SYNTHETIC_{entity_type}_TB.csv"
        _write_csv(p, [("Ledger", "Debit", "Credit"), ("Cash in hand", "10,000", ""), ("Any Liability", "", "10,000")])
        out = harness.call_as("intake.run", "tester", "maker", {"eng_id": eng_id, "folder": str(tmp_path)})
        assert out["status"] == "done", out
        summary = harness.call_as("intake.tb_summary", "tester", "maker", {"eng_id": eng_id})
        assert summary["lines"] == 2 and summary["balanced"]
        files = harness.call_as("intake.files", "tester", "maker", {"eng_id": eng_id})
        assert len(files["files"]) == 1 and files["files"][0]["kind"] == "TB"
        # every ledger already carries a mapping proposal (propose_mappings ran as part of the graph)
        mp = harness.call_as("mapping.list", "tester", "maker", {"eng_id": eng_id})
        assert len(mp["rows"]) == 2 and all(r["status"] == "proposed" for r in mp["rows"])


def test_unbalanced_synthetic_tb_ends_blocked_naming_file_and_reason(tmp_path):
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness, "LLP")
        p = tmp_path / "SYNTHETIC_UNBALANCED_TB.csv"
        _write_csv(p, [("Ledger", "Debit", "Credit"), ("Cash in hand", "10,000", ""), ("Any Liability", "", "7,000")])
        out = harness.call_as("intake.run", "tester", "maker", {"eng_id": eng_id, "folder": str(tmp_path)})
        assert out["status"] == "blocked"
        assert "SYNTHETIC_UNBALANCED_TB.csv" in out["blocked_reason"]
        assert "differs" in out["blocked_reason"]
        summary = harness.call_as("intake.tb_summary", "tester", "maker", {"eng_id": eng_id})
        assert not summary["balanced"]


def test_reimport_replaces_not_duplicates(tmp_path):
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness, "LLP")
        d1 = tmp_path / "first"
        d1.mkdir()
        _write_csv(d1 / "SYNTHETIC_TB_V1.csv", [("Ledger", "Debit", "Credit"), ("A", "100", ""), ("B", "", "100")])
        out1 = harness.call_as("intake.run", "tester", "maker", {"eng_id": eng_id, "folder": str(d1)})
        assert out1["status"] == "done"
        assert harness.call_as("intake.tb_summary", "tester", "maker", {"eng_id": eng_id})["lines"] == 2

        d2 = tmp_path / "second"
        d2.mkdir()
        _write_csv(d2 / "SYNTHETIC_TB_V2.csv", [("Ledger", "Debit", "Credit"), ("A", "50", ""), ("B", "", "30"), ("C", "", "20")])
        out2 = harness.call_as("intake.run", "tester", "maker", {"eng_id": eng_id, "folder": str(d2)})
        assert out2["status"] == "done"
        summary = harness.call_as("intake.tb_summary", "tester", "maker", {"eng_id": eng_id})
        assert summary["lines"] == 3  # replaced, not 2 + 3
        # both source files remain recorded in raw_file history (classing / hashing never drops a record)
        files = harness.call_as("intake.files", "tester", "maker", {"eng_id": eng_id})
        assert len(files["files"]) == 2


def test_needs_wizard_then_resolves_with_column_map_and_is_remembered(tmp_path):
    with fresh_data_dir():
        from backend import harness
        client_id, eng_id = _client_and_eng(harness, "LLP")
        d = tmp_path / "f1"
        d.mkdir()
        _write_csv(d / "TRIAL BALANCE ONE.csv", [("Col A", "Col B", "Col C"), ("Cash", "1000", "0"), ("Capital", "0", "1000")])
        first = harness.call_as("intake.run", "tester", "maker", {"eng_id": eng_id, "folder": str(d)})
        assert first["status"] == "needs_wizard"
        assert first["file"] == "TRIAL BALANCE ONE.csv"
        assert harness.call_as("intake.files", "tester", "maker", {"eng_id": eng_id})["files"] == []

        col_map = {"ledger": 0, "debit_bal": 1, "credit_bal": 2}
        resolved = harness.call_as("intake.run", "tester", "maker",
                                     {"eng_id": eng_id, "folder": str(d), "column_map": {"TRIAL BALANCE ONE.csv": col_map}})
        assert resolved["status"] == "done"

        # a second engagement for the SAME client, same header shape, no override: remembered per client
        e2 = harness.call("engagement.create", role="admin", client_id=client_id, entity_type="LLP",
                           fy="2026-27", our_role="AUDIT")["eng_id"]
        d2 = tmp_path / "f2"
        d2.mkdir()
        _write_csv(d2 / "TRIAL BALANCE TWO.csv", [("Col A", "Col B", "Col C"), ("Cash", "500", "0"), ("Capital", "0", "500")])
        second = harness.call_as("intake.run", "tester", "maker", {"eng_id": e2, "folder": str(d2)})
        assert second["status"] == "done", second


def test_upload_then_run_without_a_folder(tmp_path):
    with fresh_data_dir():
        import base64
        from backend import harness
        _, eng_id = _client_and_eng(harness, "PROPRIETORSHIP")
        content = "Ledger,Debit,Credit\nCash,1000,\nCapital,,1000\n".encode()
        harness.call_as("intake.upload", "tester", "maker",
                          {"eng_id": eng_id, "filename": "SYNTHETIC.csv", "content_b64": base64.b64encode(content).decode()})
        out = harness.call_as("intake.run", "tester", "maker", {"eng_id": eng_id})
        assert out["status"] == "done"


def test_classify_kind_underscore_before_tb_is_not_a_word_boundary_miss():
    """Caught in browser testing: re's \\b treats "_" as a word character, so "BIG LLP_SAMPLE_TB.xlsx" (the
    office's own sample file name) was classed OTHER instead of TB."""
    from backend.intake import classify_kind
    assert classify_kind("BIG LLP_SAMPLE_TB.xlsx") == "TB"
    assert classify_kind("SMALL LLP_SAMPLE_TB.xlsx") == "TB"
    assert classify_kind("Trial Balance 2025-26.xlsx") == "TB"
    assert classify_kind("outbound_report.xlsx") == "OTHER"  # "tb" inside a word, not standalone


def test_scan_folder_lists_files_and_guessed_kind(tmp_path):
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness, "LLP")
        _write_csv(tmp_path / "SYNTHETIC Trial Balance.csv", [("Ledger", "Debit", "Credit"), ("A", "1", "")])
        (tmp_path / "Fixed Asset Register.csv").write_text("a,b\n1,2\n", encoding="utf-8")
        out = harness.call_as("intake.scan_folder", "tester", "maker", {"eng_id": eng_id, "folder": str(tmp_path)})
        kinds = {f["name"]: f["kind"] for f in out["files"]}
        assert kinds["SYNTHETIC Trial Balance.csv"] == "TB"
        assert kinds["Fixed Asset Register.csv"] == "FIXED_ASSET_REGISTER"


def test_no_files_at_all_is_an_error(tmp_path):
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness, "LLP")
        with pytest.raises(ValueError):
            harness.call_as("intake.run", "tester", "maker", {"eng_id": eng_id})


def test_restricted_actor_outside_visible_clients_is_refused(tmp_path):
    with fresh_data_dir():
        from backend import harness, settings
        settings.create_user("restrictedintake", "Ledger#2026", "maker")
        _, eng_id = _client_and_eng(harness, "LLP")
        other_client = harness.call_as("client.create", "tester", "admin", {"name": "Other Client"})["client_id"]
        harness.call_as("user.clients", "admin", "admin", {"username": "restrictedintake", "client_ids": [other_client]})
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("intake.scan_folder", "restrictedintake", "maker", {"eng_id": eng_id, "folder": str(tmp_path)})
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("intake.run", "restrictedintake", "maker", {"eng_id": eng_id, "folder": str(tmp_path)})
