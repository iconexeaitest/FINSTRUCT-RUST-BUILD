"""Review fixes: partners' / members' accounts at rollover, OCI reserves by nature, the synthetic opening on re-import, and
consolidation members on client import. All data is SYNTHETIC."""
import csv

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_TB, DIV2_TB

# Partnership, two partners. Sum: -400,000 -100,000 +10,000 -150,000 +500,000 +470,000 -800,000 +300,000 +120,000 +50,000 = 0
# Profit after appropriation = 800,000 - 300,000 - 120,000 - 50,000 = 330,000
PART_TB = [("Fixed capital A", "PT_EL001", -200000), ("Fixed capital B", "PT_EL001", -200000),
           ("A current account", "PT_EL002", -60000), ("B current account", "PT_EL002", -40000), ("A drawings", "NC_AS003", 10000),
           ("Sundry creditors firm", "PT_EL013", -150000), ("Plant", "NC_AS012", 500000), ("Cash in hand", "NC_AS015", 470000),
           ("Sales", "NC_IN001", -800000), ("Administrative expenses", "NC_EX009", 300000),
           ("Remuneration to working partners", "PT_EX004", 120000), ("Profit transferred to partners", "PT_EX006", 50000)]


def _eng(harness, name, et, rows, division=None):
    from backend import db
    c = harness.call_as("client.create", "t", "admin", {"name": name})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type=et, division=division,
                       fy="2025-26", our_role="AUDIT")["eng_id"]
    for led, code, fin in rows:
        tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing) VALUES (?,?,?,?,?,?)",
                   (eng, led, "", 0, fin, fin))
        db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
    db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)", (eng, "TB", "SYNTHETIC_TB.csv", f"r{eng}", 1, len(rows)))
    out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
    assert not out["blocked"], out.get("reasons")
    return eng, out


def _roll(harness, eng):
    from backend import db
    db.x("UPDATE engagement SET status='locked' WHERE id=?", (eng,))
    return harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})


def _openings(eng):
    from backend import db
    return {t["ledger_name"]: t["opening"] for t in db.q("SELECT ledger_name, opening FROM tb_line WHERE eng_id=?", (eng,))}


def _findings(eng):
    from backend import db
    return {f["code"]: f for f in db.q("SELECT * FROM finding WHERE eng_id=? AND source='rollover'", (eng,))}


def test_partners_accounts_carry_individually_and_profit_waits_for_allocation_without_a_ratio():
    with fresh_data_dir():
        from backend import harness
        eng, out = _eng(harness, "Two Partners", "PARTNERSHIP", PART_TB)
        assert out["totals"]["profit_for_year"] == 330000.0
        r = _roll(harness, eng)
        o = _openings(r["eng_id"])
        assert (o["A current account"], o["B current account"], o["A drawings"]) == (-60000, -40000, 10000)
        assert o["Profit for FY 2025-26 to be allocated"] == -330000.0
        f = _findings(r["eng_id"])
        assert f["rollover_profit_unallocated"]["amount"] == 330000.0 and f["rollover_profit_unallocated"]["status"] == "open"
        assert "A drawings" in f["rollover_movements_carried"]["detail"]
        assert r["warnings"]


def test_partners_profit_is_shared_by_the_recorded_ratio():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _eng(harness, "Ratio Partners", "PARTNERSHIP", PART_TB)
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "profit_ratio",
                                                                  "value": "A current account:60, B current account:40", "evidence": "Partnership deed"})
        r = _roll(harness, eng)
        o = _openings(r["eng_id"])
        assert o["A current account"] == -60000 - 198000 and o["B current account"] == -40000 - 132000
        assert not any(n.startswith("Profit for FY") for n in o)
        assert "rollover_profit_unallocated" not in _findings(r["eng_id"])


def test_ratio_that_does_not_name_the_ledgers_is_not_applied():
    with fresh_data_dir():
        from backend import finish, harness
        assert finish.parse_profit_ratio("A:1, B:3") == {"a": 0.25, "b": 0.75}
        assert finish.parse_profit_ratio("A:50, A:50") is None and finish.parse_profit_ratio("A=50") is None
        eng, _ = _eng(harness, "Bad Ratio", "PARTNERSHIP", PART_TB)
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "profit_ratio", "value": "Ram:50, Shyam:50",
                                                                  "evidence": "Partnership deed"})
        r = _roll(harness, eng)
        o = _openings(r["eng_id"])
        assert o["A current account"] == -60000 and o["Profit for FY 2025-26 to be allocated"] == -330000.0
        assert "does not name exactly these ledgers" in _findings(r["eng_id"])["rollover_profit_unallocated"]["detail"]


def test_division_ii_oci_is_routed_to_reserves_by_nature():
    # DIV2_TB plus FVOCI equity gain 20,000 Cr and tax on OCI 5,000 Dr; cash +15,000 keeps it balanced.
    rows = [(n, c, f) for n, c, f, _ in DIV2_TB if n != "Cash in hand"] + [
        ("Cash in hand", "IA_AS046", 225000), ("FVOCI equity gain", "IA_OC002", -20000), ("Tax on OCI items", "IA_OC005", 5000)]
    with fresh_data_dir():
        from backend import harness
        eng, out = _eng(harness, "OCI Co", "COMPANY", rows, "DIV2")
        r = _roll(harness, eng)
        o = _openings(r["eng_id"])
        ext = {n: v for n, v in o.items() if "OCI of FY" in n}
        # two items in section A moved, so the tax cannot follow one of them: it goes to 'Other items of OCI'
        assert sorted(ext.values()) == [-30000.0, -20000.0, 5000.0]
        assert any(n.startswith("Opening balance b/f (Remeasurement of defined benefit plans") and v == -30000 for n, v in ext.items())
        assert any(n.startswith("Opening balance b/f (Equity instruments through other comprehensive income") and v == -20000 for n, v in ext.items())
        assert any(n.startswith("Opening balance b/f (Other items of other comprehensive income") and v == 5000 for n, v in ext.items())
        assert r["oci_carried"] == 45000.0


def test_reimport_with_openings_or_a_ledger_on_the_code_does_not_add_the_synthetic_profit_again(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng, out = _eng(harness, "Reimport Co", "COMPANY", [(n, c, f) for n, c, f, _ in DIV1_TB], "DIV1")
        new = _roll(harness, eng)["eng_id"]
        profit = out["totals"]["profit_for_year"]

        def imp(name, header, extra):
            d = tmp_path / name
            d.mkdir()
            with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
                w = csv.writer(fh)
                w.writerow(header)
                for n, code, fin, _ in DIV1_TB:
                    w.writerow([n, *extra(n, code, fin)])
                if header[-1] == "Ref code":
                    w.writerow(["Surplus in P&L", 0, "CO_EL007"])
            harness.call_as("intake.run", "u", "maker", {"eng_id": new, "folder": str(d)})
            return {t["ledger_name"]: t["opening"] for t in db.q("SELECT * FROM tb_line WHERE eng_id=?", (new,))}

        o = imp("plain", ["Ledger", "Final Closing CY"], lambda n, c, f: [f])
        assert o["Opening balance b/f (profit of FY 2025-26)"] == -profit
        o = imp("withopen", ["Ledger", "Opening balance", "Final Closing CY"], lambda n, c, f: [f if c.startswith("CO_EL") else 0, f])
        assert "Opening balance b/f (profit of FY 2025-26)" not in o
        o = imp("withcode", ["Ledger", "Final Closing CY", "Ref code"], lambda n, c, f: [f, c])
        assert "Opening balance b/f (profit of FY 2025-26)" not in o


def test_client_import_matches_subsidiary_by_name_and_fy_and_drops_an_unmatched_group():
    import backend.consol  # noqa: F401
    from tests.test_consol import PARENT, SUB, _eng as _co, _sub
    with fresh_data_dir():
        from backend import db, harness
        p = _co(harness, "P Ltd", PARENT)
        s = _co(harness, "S Ltd", SUB)
        harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s)]})
        cid = db.q1("SELECT client_id FROM engagement WHERE id=?", (p,))["client_id"]
        exp = harness.call_as("finish.client_export", "a", "admin", {"client_id": cid})
        imp = harness.call_as("finish.client_import", "a", "admin", {"path": exp["path"]})
        newp = db.q1("SELECT id FROM engagement WHERE client_id=?", (imp["client_id"],))["id"]
        g = db.q1("SELECT * FROM consol_group WHERE parent_eng_id=?", (newp,))
        assert db.q1("SELECT eng_id FROM consol_member WHERE group_id=?", (g["id"],))["eng_id"] == s and not imp["warnings"]
        # on an install where S Ltd's engagement id belongs to an unrelated client, the old id must not be reused
        db.x("UPDATE client SET name='Unrelated Co' WHERE id=(SELECT client_id FROM engagement WHERE id=?)", (s,))
        imp = harness.call_as("finish.client_import", "a", "admin", {"path": exp["path"]})
        newp = db.q1("SELECT id FROM engagement WHERE client_id=?", (imp["client_id"],))["id"]
        assert db.q1("SELECT 1 x FROM consol_group WHERE parent_eng_id=?", (newp,)) is None
        assert any("S Ltd" in w for w in imp["warnings"])
