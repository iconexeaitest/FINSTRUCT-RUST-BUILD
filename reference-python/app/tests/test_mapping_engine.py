"""S2 stage check: the mapping engine's proposal order, restricted to the engagement's own format, and the
PLAN.md rule that a crosswalk "manual_review" entry is never auto-mapped by any tier.
"""
import pytest

from backend import mapping_engine
from tests.conftest import fresh_data_dir


def _client_and_eng(harness, entity_type, fy, division=None, client_id=None, name="Engine Co"):
    if client_id is None:
        client_id = harness.call_as("client.create", "tester", "admin", {"name": name})["client_id"]
    eng_id = harness.call("engagement.create", role="admin", client_id=client_id, entity_type=entity_type,
                           division=division, fy=fy, our_role="AUDIT")["eng_id"]
    return client_id, eng_id


def _add_tb_line(eng_id, ledger_name, final_closing=1000.0):
    from backend import db
    return db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, final_closing) VALUES (?,?,?,?)",
                (eng_id, ledger_name, "", final_closing))


def _confirm(eng_id, tb_line_id, code, source="user", confidence=1.0):
    from backend import db
    db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,?,?,'confirmed')",
         (eng_id, tb_line_id, code, source, confidence))


def test_exact_match_on_sub_heading():
    with fresh_data_dir():
        from backend import harness
        _, eng_id = _client_and_eng(harness, "LLP", "2025-26")
        tb_id = _add_tb_line(eng_id, "Freehold land")
        from backend import masters_loader
        lines = masters_loader.master_lines("LLP")
        p = mapping_engine.propose_one(1, eng_id, "LLP", "Freehold land", lines)
        assert p["code"] == "LL_AS001" and p["source"] == "exact" and p["confidence"] == 1.0


def test_fuzzy_match_accepted_above_floor_and_rejected_below():
    with fresh_data_dir():
        from backend import masters_loader
        lines = masters_loader.master_lines("LLP")
        close = mapping_engine.propose_one(1, 999, "LLP", "Freehold Land ", lines)
        assert close["source"] in ("exact", "fuzzy")
        gibberish = mapping_engine.propose_one(1, 999, "LLP", "zzzzzzzzzzzzzzzzzz9999", lines)
        assert gibberish["source"] == "none" and gibberish["code"] is None


def test_format_restriction_llp_candidate_not_offered_to_a_prop_engagement():
    with fresh_data_dir():
        from backend import masters_loader
        prop_lines = masters_loader.master_lines("PROP")
        codes = {ln["code"] for ln in prop_lines}
        assert "LL_EL001" not in codes  # an LLP-only code must never appear as a PROP candidate


def test_client_last_year_carries_forward_a_confirmed_code():
    with fresh_data_dir():
        from backend import harness, masters_loader
        client_id, eng1 = _client_and_eng(harness, "LLP", "2024-25")
        t1 = _add_tb_line(eng1, "Factory Land")
        _confirm(eng1, t1, "LL_AS001")
        _, eng2 = _client_and_eng(harness, "LLP", "2025-26", client_id=client_id)
        lines = masters_loader.master_lines("LLP")
        p = mapping_engine.propose_one(client_id, eng2, "LLP", "Factory Land", lines)
        assert p == {"code": "LL_AS001", "source": "client_last_year", "confidence": 1.0}


def test_crosswalk_manual_review_entry_is_never_auto_mapped():
    """LLP/LL_AS010 is pinned manual_review in the S1 crosswalk (net block -> gross-cost mismatch). A client
    whose last confirmed mapping used that legacy code must get no proposal at all - not even by falling
    through to office-learned, exact or fuzzy - per PLAN.md ("manual_review entries ... never guessed")."""
    with fresh_data_dir():
        from backend import harness, masters_loader
        cw = mapping_engine.load_crosswalk()["formats"]["LLP"]["LL_AS010"]
        assert cw["action"] == "manual_review"
        client_id, eng1 = _client_and_eng(harness, "LLP", "2024-25")
        t1 = _add_tb_line(eng1, "Plant and Machinery (net)")
        _confirm(eng1, t1, "LL_AS010", source="legacy_v1")  # a FinStruct 1.0 code, carried as if migrated
        _, eng2 = _client_and_eng(harness, "LLP", "2025-26", client_id=client_id)
        lines = masters_loader.master_lines("LLP")
        # same ledger text next year: even though "Plant and Machinery (net)" might otherwise fuzzy-match a
        # master line, the manual_review stop must win and short-circuit every later tier.
        p = mapping_engine.propose_one(client_id, eng2, "LLP", "Plant and Machinery (net)", lines)
        assert p == {"code": None, "source": "manual_review", "confidence": 0.0}


def test_crosswalk_map_entry_translates_the_legacy_code():
    with fresh_data_dir():
        from backend import harness, masters_loader
        cw = mapping_engine.load_crosswalk()["formats"]["LLP"]["LL_EL001"]
        assert cw["action"] == "map"
        target = cw["target"]
        client_id, eng1 = _client_and_eng(harness, "LLP", "2024-25")
        t1 = _add_tb_line(eng1, "DP Capital")
        _confirm(eng1, t1, "LL_EL001", source="legacy_v1")
        _, eng2 = _client_and_eng(harness, "LLP", "2025-26", client_id=client_id)
        lines = masters_loader.master_lines("LLP")
        p = mapping_engine.propose_one(client_id, eng2, "LLP", "DP Capital", lines)
        assert p == {"code": target, "source": "client_last_year_crosswalk", "confidence": 0.95}


def test_office_learned_only_after_the_nth_client():
    with fresh_data_dir():
        from backend import harness, masters_loader, settings
        settings.office_set("mapping_office_promote_min_clients", 3)
        lines = masters_loader.master_lines("LLP")
        for i in range(2):
            cid, eid = _client_and_eng(harness, "LLP", "2025-26", name=f"Office Co {i}")
            t = _add_tb_line(eid, "Weird Custom Ledger")
            _confirm(eid, t, "LL_AS001")
        # only 2 clients so far: not yet promoted
        p2 = mapping_engine.propose_one(999, 999, "LLP", "Weird Custom Ledger", lines)
        assert p2["source"] != "office_learned"

        cid3, eid3 = _client_and_eng(harness, "LLP", "2025-26", name="Office Co 2")
        t3 = _add_tb_line(eid3, "Weird Custom Ledger")
        _confirm(eid3, t3, "LL_AS001")
        p3 = mapping_engine.propose_one(999, 999, "LLP", "Weird Custom Ledger", lines)
        assert p3 == {"code": "LL_AS001", "source": "office_learned", "confidence": 0.9}


def test_propose_for_engagement_never_overwrites_a_confirmed_mapping():
    with fresh_data_dir():
        from backend import db, harness
        _, eng_id = _client_and_eng(harness, "LLP", "2025-26")
        t = _add_tb_line(eng_id, "Freehold land")
        _confirm(eng_id, t, "LL_AS999_MADE_UP", source="user", confidence=1.0)
        mapping_engine.propose_for_engagement(eng_id)
        row = db.q1("SELECT * FROM mapping WHERE tb_line_id=?", (t,))
        assert row["code"] == "LL_AS999_MADE_UP" and row["status"] == "confirmed"
