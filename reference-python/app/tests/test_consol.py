"""Consolidated statements (consol.*). SYNTHETIC data only; expected figures are worked by hand in the comments."""
import pytest

import backend.consol  # noqa: F401 - registers the consol.* tools (main.py does not import it yet)
from tests.conftest import fresh_data_dir

# Division I. Signed final balances, debit positive; each TB sums to nil.
# Parent: -500,000 -100,000 +130,000 +40,000 +500,000 -20,000 -300,000 +250,000 = 0; profit 50,000
PARENT = [("Share capital", "CO_EL001", -500000), ("Surplus", "CO_EL007", -100000), ("Investment in S Ltd", "CO_AS016", 130000),
          ("Debtors incl S Ltd", "CO_AS121", 40000), ("Cash", "CO_AS035", 500000), ("Creditors", "CO_EL026", -20000),
          ("Sales", "CO_PL001", -300000), ("Expenses", "CO_PL057", 250000)]
# Subsidiary: -100,000 -60,000 -30,000 +150,000 +90,000 -200,000 +150,000 = 0
#   equity lines E = 160,000; profit 50,000; net assets NA = 210,000
SUB = [("Share capital", "CO_EL001", -100000), ("Surplus", "CO_EL007", -60000), ("Creditors incl P Ltd", "CO_EL026", -30000),
       ("Plant", "CO_AS004", 150000), ("Cash", "CO_AS035", 90000), ("Sales", "CO_PL001", -200000), ("Expenses", "CO_PL057", 150000)]


def _eng(harness, name, rows, division="DIV1", fy="2025-26"):
    from backend import db
    c = harness.call_as("client.create", "t", "admin", {"name": name})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division=division,
                       fy=fy, our_role="AUDIT")["eng_id"]
    for led, code, fin in rows:
        tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing) VALUES (?,?,?,?,?,?)",
                   (eng, led, "", 0, fin, fin))
        db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
    db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)", (eng, "TB", "SYNTHETIC_TB.csv", f"c{eng}", 1, len(rows)))
    out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
    assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]] or [t for t in out["tie_outs"] if not t["ok"]]
    return eng


def _sub(eng, pct=80, cost=130000, sc=100000, res=20000, acq="2023-04-01", code="CO_AS016"):
    return {"eng_id": eng, "ownership_pct": pct, "acquisition_date": acq, "investment_code": code, "cost": cost,
            "share_capital_at_acq": sc, "reserves_at_acq": res}


def _row(st, label):
    return next(r for r in st["rows"] if r["label"] == label)


def _group(harness, parent_rows=PARENT, **kw):
    p = _eng(harness, "P Ltd", parent_rows)
    s = _eng(harness, "S Ltd", SUB)
    harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s, **kw)]})
    return p, s


def _pair(harness, p, s, amount=10000, amount_b=None):
    pr = {"eng_a": p, "code_a": "CO_AS121", "eng_b": s, "code_b": "CO_EL026", "amount": amount, "narration": "P debtor = S creditor"}
    if amount_b is not None:
        pr["amount_b"] = amount_b
    return harness.call_as("consol.eliminations", "u", "maker", {"eng_id": p, "pairs": [pr]})


def _gen(harness, p):
    return harness.call_as("consol.generate", "u", "maker", {"eng_id": p})


def test_goodwill_nci_post_acquisition_reserves_and_balanced_sheet():
    with fresh_data_dir():
        from backend import harness
        p, s = _group(harness)
        el = _pair(harness, p, s)
        assert el["auto"][0]["goodwill"] == 34000.0
        out = _gen(harness, p)
        assert out["blocked"] is False and out["ties_ok"], out.get("reasons")
        w = out["working"]["subsidiaries"][0]
        # equity at acquisition A = 100,000 + 20,000 = 120,000; parent's 80% = 96,000; goodwill = 130,000 - 96,000 = 34,000
        assert w["equity_at_acq"] == 120000.0 and w["parent_share_at_acq"] == 96000.0 and w["goodwill"] == 34000.0
        assert w["capital_reserve"] == 0.0
        # NCI = 20% x 210,000 = 42,000 (24,000 at acquisition + 18,000 since); NCI profit = 20% x 50,000 = 10,000
        assert w["nci"] == 42000.0 and w["nci_at_acq"] == 24000.0 and w["nci_post_acq"] == 18000.0
        assert w["nci_share_of_profit"] == 10000.0
        # group share of post-acquisition reserves = 80% x (160,000 - 120,000) = 32,000
        assert w["group_share_post_acq_reserves"] == 32000.0
        pl, bs = out["statements"]["PL"], out["statements"]["BS"]
        # group profit 50,000 + 50,000 = 100,000; owners 90,000; NCI 10,000
        assert _row(pl, "Profit for the year")["amount"] == 100000.0
        assert _row(pl, "Owners of the parent")["amount"] == 90000.0
        assert _row(pl, "Minority interest")["amount"] == 10000.0
        assert _row(pl, "Total income")["amount"] == 500000.0
        # assets: plant 150,000 + goodwill 34,000 + debtors 40,000 - 10,000 + cash 590,000 = 804,000 (investment gone)
        assert _row(bs, "Intangible assets")["amount"] == 34000.0
        assert _row(bs, "Trade receivables")["amount"] == 30000.0
        assert not any(r["label"] == "Non-current investments" for r in bs["rows"])
        assert _row(bs, "Total assets")["amount"] == 804000.0
        # equity and liabilities: capital 500,000 (S's removed) + reserves 100,000 + 90,000 + 32,000 = 222,000
        #   + minority 42,000 + creditors 20,000 + 30,000 - 10,000 = 40,000 -> 804,000
        assert _row(bs, "Share capital")["amount"] == 500000.0
        assert _row(bs, "Reserves and surplus")["amount"] == 222000.0
        assert _row(bs, "Minority interest")["amount"] == 42000.0
        assert _row(bs, "Trade payables")["amount"] == 40000.0
        assert _row(bs, "Total equity and liabilities")["amount"] == 804000.0
        ties = {t["name"]: t for t in out["tie_outs"]}
        assert ties["consol_bs_balances"]["ok"] and ties["consol_bs_balances"]["left"] == ties["consol_bs_balances"]["right"] == 804000.0
        assert ties["consol_profit_split"]["ok"]
        # journal: Dr 10,000 + 100,000 + 60,000 + 34,000 + NCI profit 10,000 = 214,000
        #          Cr 10,000 + 130,000 + NCI 42,000 + post-acq 32,000 = 214,000
        assert ties["consol_journal_balances"]["ok"] and ties["consol_journal_balances"]["left"] == 214000.0
        labels = [r["label"] for r in bs["rows"]]
        assert labels.index("Reserves and surplus") < labels.index("Minority interest") < labels.index("Trade payables")
        got = harness.call_as("consol.get", "u", "maker", {"eng_id": p})
        assert got["generated"] and got["current"] and got["working"]["nci"] == 42000.0


def test_cost_below_share_of_equity_gives_capital_reserve():
    with fresh_data_dir():
        from backend import harness
        # investment 90,000; cash 540,000 keeps the parent TB at nil
        parent = [r if r[0] not in ("Investment in S Ltd", "Cash") else (r[0], r[1], 90000 if r[0].startswith("Inv") else 540000) for r in PARENT]
        p, s = _group(harness, parent, cost=90000)
        _pair(harness, p, s)
        out = _gen(harness, p)
        assert not out["blocked"] and out["ties_ok"]
        w = out["working"]
        # 80% x 120,000 = 96,000 - cost 90,000 = capital reserve 6,000, no goodwill
        assert w["subsidiaries"][0]["capital_reserve"] == 6000.0 and w["goodwill"] == 0.0 and w["capital_reserve"] == 6000.0
        bs = out["statements"]["BS"]
        assert not any(r["label"] == "Intangible assets" for r in bs["rows"])
        # reserves 100,000 + 90,000 + 32,000 + 6,000 = 228,000; assets 150,000 + 30,000 + 630,000 = 810,000
        assert _row(bs, "Reserves and surplus")["amount"] == 228000.0
        assert _row(bs, "Total assets")["amount"] == 810000.0 == _row(bs, "Total equity and liabilities")["amount"]


def test_intercompany_pair_that_does_not_agree_blocks_with_the_difference():
    with fresh_data_dir():
        from backend import harness
        p, s = _group(harness)
        _pair(harness, p, s, amount=10000, amount_b=9000)
        out = _gen(harness, p)
        assert out["blocked"] and out["gaps"][0]["kind"] == "intercompany_mismatch" and out["gaps"][0]["difference"] == 1000.0
        # eliminating more than the debtor line carries (40,000) is a gap too
        _pair(harness, p, s, amount=50000)
        out = _gen(harness, p)
        assert out["blocked"] and any(g["kind"] == "over_elimination" and g["difference"] == 10000.0 for g in out["gaps"])
        with pytest.raises(ValueError, match="debit line against a credit line"):
            harness.call_as("consol.eliminations", "u", "maker", {"eng_id": p, "pairs": [
                {"eng_a": p, "code_a": "CO_AS121", "eng_b": s, "code_b": "CO_AS035", "amount": 1}]})
        with pytest.raises(ValueError, match="eliminated automatically"):
            harness.call_as("consol.eliminations", "u", "maker", {"eng_id": p, "pairs": [
                {"eng_a": p, "code_a": "CO_AS121", "eng_b": s, "code_b": "CO_EL001", "amount": 1}]})


def test_member_without_current_statements_blocks_and_stale_result_is_flagged():
    with fresh_data_dir():
        from backend import db, harness
        p, s = _group(harness)
        _pair(harness, p, s)
        assert not _gen(harness, p)["blocked"]
        db.x("UPDATE tb_line SET final_closing=-200001 WHERE eng_id=? AND ledger_name='Sales'", (s,))
        db.x("UPDATE tb_line SET final_closing=90001 WHERE eng_id=? AND ledger_name='Cash'", (s,))
        assert harness.call_as("consol.get", "u", "maker", {"eng_id": p})["current"] is False
        out = _gen(harness, p)
        assert out["blocked"] and "S Ltd" in out["reasons"][0]


def test_group_inputs_are_validated():
    with fresh_data_dir():
        from backend import harness
        p = _eng(harness, "P Ltd", PARENT)
        s = _eng(harness, "S Ltd", SUB)
        with pytest.raises(ValueError, match="after the end of financial year"):
            harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s, acq="2026-06-01")]})
        with pytest.raises(ValueError, match="more than 0 and at most 100"):
            harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s, pct=0)]})
        with pytest.raises(ValueError, match="asset line"):
            harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s, code="CO_EL001")]})
        c = harness.call_as("client.create", "t", "admin", {"name": "Ind AS Sub"})
        d2 = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV2",
                          fy="2025-26", our_role="AUDIT")["eng_id"]
        with pytest.raises(ValueError, match="same format"):
            harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(d2)]})
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("consol.generate", "bot", "agent", {"eng_id": p})


def test_div2_nci_takes_its_share_of_profit_and_oci():
    with fresh_data_dir():
        from backend import harness
        # parent: -300,000 -40,000 +100,000 +290,000 -100,000 +50,000 = 0; profit 50,000
        parent = [("Equity share capital", "IA_EL001", -300000), ("Retained earnings", "IA_EL006", -40000),
                  ("Investment in S2", "IA_AS021", 100000), ("Bank", "IA_AS046", 290000), ("Sales", "IA_PL001", -100000),
                  ("Expenses", "IA_PL040", 50000)]
        # sub: -100,000 -50,000 +190,000 -80,000 +50,000 -10,000 = 0; E 150,000, profit 30,000, OCI 10,000, NA 190,000
        sub = [("Equity share capital", "IA_EL001", -100000), ("Retained earnings", "IA_EL006", -50000), ("Bank", "IA_AS046", 190000),
               ("Sales", "IA_PL001", -80000), ("Expenses", "IA_PL040", 50000), ("Remeasurement gain", "IA_OC001", -10000)]
        p = _eng(harness, "P2 Ltd", parent, division="DIV2")
        s = _eng(harness, "S2 Ltd", sub, division="DIV2")
        harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [
            _sub(s, pct=60, cost=None, sc=100000, res=10000, acq="2022-04-01", code="IA_AS021")]})
        out = _gen(harness, p)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        w = out["working"]["subsidiaries"][0]
        # cost = whole investment line 100,000; A = 110,000; 60% = 66,000; goodwill 34,000
        assert w["cost"] == 100000.0 and w["goodwill"] == 34000.0
        # NCI = 40% x 190,000 = 76,000; profit share 12,000; OCI share 4,000; post-acq 60% x 40,000 = 24,000
        assert w["nci"] == 76000.0 and w["nci_share_of_profit"] == 12000.0 and w["nci_share_of_oci"] == 4000.0
        assert w["group_share_post_acq_reserves"] == 24000.0
        st = out["statements"]
        assert _row(st["PL"], "Profit for the year")["amount"] == 80000.0
        assert _row(st["PL"], "Owners of the parent")["amount"] == 68000.0
        assert _row(st["PL"], "Non-controlling interests")["amount"] == 12000.0
        # TCI 90,000: owners 68,000 + 6,000 = 74,000; NCI 16,000
        assert _row(st["OCI"], "Total comprehensive income for the year")["amount"] == 90000.0
        assert _row(st["OCI"], "Owners of the parent")["amount"] == 74000.0
        assert _row(st["OCI"], "Non-controlling interests")["amount"] == 16000.0
        bs = st["BS"]
        # other equity 40,000 + 68,000 + 6,000 + 24,000 = 138,000; assets goodwill 34,000 + bank 480,000 = 514,000
        assert _row(bs, "Other equity")["amount"] == 138000.0
        assert _row(bs, "Goodwill")["amount"] == 34000.0
        assert _row(bs, "Non-controlling interests")["amount"] == 76000.0
        assert _row(bs, "Total assets")["amount"] == 514000.0 == _row(bs, "Total equity and liabilities")["amount"]
        labels = [r["label"] for r in bs["rows"]]
        assert labels.index("Total assets") < labels.index("Equity share capital")       # Division II: assets first


def _eng_py(harness, name, rows, division="DIV1", fy="2025-26"):
    """Helper to create an engagement with (ledger, code, cy_final, py_final, opening)."""
    from backend import db
    c = harness.call_as("client.create", "t", "admin", {"name": name})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division=division,
                       fy=fy, our_role="AUDIT")["eng_id"]
    for led, code, fin, py_fin, op in rows:
        tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing, py_final) VALUES (?,?,?,?,?,?,?)",
                   (eng, led, "", op, fin, fin, py_fin))
        db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
    db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)", (eng, "TB", "SYNTHETIC_TB.csv", f"c{eng}", 1, len(rows)))
    out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
    assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]] or [t for t in out["tie_outs"] if not t["ok"]]
    return eng


def test_mid_year_acquisition_time_apportions_pl_and_net_assets():
    with fresh_data_dir():
        from backend import harness
        # FY 2025-26: 365 days. 2025-08-25 is 146 days after 2025-04-01 -> pre_frac = 146/365 = 0.4, post_frac = 0.6.
        # Sub: SC 100,000, Surplus 60,000, Sales 200,000, Expenses 150,000 -> full profit 50,000.
        # Pre-acq profit = 0.4 * 50,000 = 20,000; Post-acq profit = 0.6 * 50,000 = 30,000.
        # Equity at acq = 100,000 + 60,000 + 20,000 = 180,000. Parent 80% = 144,000. Cost 150,000 -> Goodwill = 6,000.
        # NCI at year-end = 20% * (160,000 + 50,000) = 42,000 (36,000 at acq + 6,000 post-acq profit).
        parent = [r if r[0] not in ("Investment in S Ltd", "Cash") else (r[0], r[1], 150000 if r[0].startswith("Inv") else 480000) for r in PARENT]
        p = _eng(harness, "P Ltd", parent)
        s = _eng(harness, "S Ltd", SUB)
        harness.call_as("consol.group_create", "u", "maker", {
            "eng_id": p,
            "subsidiaries": [_sub(s, pct=80, cost=150000, sc=100000, res=60000, acq="2025-08-25")],
        })
        out = _gen(harness, p)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        w = out["working"]["subsidiaries"][0]
        assert w["pre_acq_fraction"] == pytest.approx(0.4)
        assert w["post_acq_fraction"] == pytest.approx(0.6)
        assert w["pre_acq_profit"] == pytest.approx(20000.0)
        assert w["post_acq_profit"] == pytest.approx(30000.0)
        assert w["equity_at_acq"] == pytest.approx(180000.0)
        assert w["goodwill"] == pytest.approx(6000.0)
        assert w["nci"] == pytest.approx(42000.0)
        assert w["nci_at_acq"] == pytest.approx(36000.0)
        assert w["nci_share_of_profit"] == pytest.approx(6000.0)
        pl, bs = out["statements"]["PL"], out["statements"]["BS"]
        # Consolidated sales = 300,000 + 0.6 * 200,000 = 420,000; profit = 50,000 + 30,000 = 80,000 (owners 74,000, NCI 6,000)
        assert _row(pl, "Total income")["amount"] == pytest.approx(420000.0)
        assert _row(pl, "Profit for the year")["amount"] == pytest.approx(80000.0)
        assert _row(pl, "Owners of the parent")["amount"] == pytest.approx(74000.0)
        assert _row(pl, "Minority interest")["amount"] == pytest.approx(6000.0)
        assert _row(bs, "Total assets")["amount"] == _row(bs, "Total equity and liabilities")["amount"]


def test_as21_excess_losses_allocated_to_majority_and_recovered_on_profit():
    with fresh_data_dir():
        from backend import harness
        # Part A: Loss beyond minority interest.
        # Sub opening equity E = 10,000 (SC 10,000, Surplus 0); CY loss = -50,000 -> NA = -40,000.
        # 80% owned: NCI at start = 2,000; unadjusted NCI = -8,000.
        # AS 21: NCI floored at 0; NCI absorbs 2,000 (nci_profit = -2,000); majority absorbs excess 8,000.
        sub_loss = [("Share capital", "CO_EL001", -10000), ("Creditors", "CO_EL026", -50000),
                    ("Cash", "CO_AS035", 10000), ("Sales", "CO_PL001", -50000), ("Expenses", "CO_PL057", 100000)]
        p1 = _eng(harness, "P Loss", PARENT)
        s1 = _eng(harness, "S Loss", sub_loss)
        harness.call_as("consol.group_create", "u", "maker", {
            "eng_id": p1, "subsidiaries": [_sub(s1, pct=80, cost=130000, sc=10000, res=0, acq="2023-04-01")]})
        out1 = _gen(harness, p1)
        assert not out1["blocked"] and out1["ties_ok"], out1.get("reasons")
        w1 = out1["working"]["subsidiaries"][0]
        assert w1["nci"] == 0.0
        assert w1["nci_share_of_profit"] == -2000.0
        assert w1["excess_loss_absorbed"] == 8000.0
        assert w1["excess_loss_unrecovered"] == 8000.0
        # Group profit = 50,000 - 50,000 = 0; owners = 0 - (-2,000) = +2,000? Wait: P +50,000, S -50,000 -> total 0;
        # NCI -2,000 -> owners = +2,000? Wait: 80% of -50,000 is -40,000, minus 8,000 excess = -48,000; 50,000 - 48,000 = 2,000!
        assert _row(out1["statements"]["PL"], "Owners of the parent")["amount"] == 2000.0
        assert _row(out1["statements"]["PL"], "Minority interest")["amount"] == -2000.0

        # Part B: Subsequent profit recovery.
        # Sub opening equity E = -40,000 (SC 10,000, Accumulated deficit +50,000 DR), CY profit = +60,000 -> NA = +20,000.
        # Prior excess loss absorbed by majority = 20% * 40,000 = 8,000.
        # Majority recovers 8,000 from NCI's 20% * 60,000 (12,000) -> nci_profit = 4,000, nci = 4,000!
        sub_rec = [("Share capital", "CO_EL001", -10000), ("Surplus", "CO_EL007", 50000), ("Creditors", "CO_EL026", -50000),
                   ("Cash", "CO_AS035", 70000), ("Sales", "CO_PL001", -100000), ("Expenses", "CO_PL057", 40000)]
        p2 = _eng(harness, "P Rec", PARENT)
        s2 = _eng(harness, "S Rec", sub_rec)
        harness.call_as("consol.group_create", "u", "maker", {
            "eng_id": p2, "subsidiaries": [_sub(s2, pct=80, cost=130000, sc=10000, res=0, acq="2023-04-01")]})
        out2 = _gen(harness, p2)
        assert not out2["blocked"] and out2["ties_ok"], out2.get("reasons")
        w2 = out2["working"]["subsidiaries"][0]
        assert w2["nci"] == 4000.0
        assert w2["nci_share_of_profit"] == 4000.0
        assert w2["excess_loss_recovered"] == 8000.0
        assert w2["excess_loss_unrecovered"] == 0.0
        # Consolidated profit = 50,000 + 60,000 = 110,000; NCI = 4,000; Owners = 106,000 (48,000 + 8,000 recovery + 50,000)
        assert _row(out2["statements"]["PL"], "Owners of the parent")["amount"] == 106000.0
        assert _row(out2["statements"]["PL"], "Minority interest")["amount"] == 4000.0


def test_unrealised_profit_inventory_and_fixed_assets_with_dt_and_nci():
    with fresh_data_dir():
        from backend import harness
        # Add Inventory 50,000 to Sub (reducing Cash from 90,000 to 40,000)
        sub_inv = [r if r[0] != "Cash" else ("Cash", "CO_AS035", 40000) for r in SUB] + [("Finished goods", "CO_AS030", 50000)]
        p = _eng(harness, "P UP", PARENT)
        s = _eng(harness, "S UP", sub_inv)
        harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s)]})
        # 1. Downstream inventory: P -> S, UP = 10,000, tax = 25% -> DT = 2,500, net = 7,500 (100% owners)
        # 2. Upstream fixed asset: S -> P, UP = 20,000, excess dep = 4,000, net UP = 16,000, tax = 25% -> DT = 4,000, net = 12,000
        #    Upstream NCI adj = 20% * 12,000 = 2,400!
        harness.call_as("consol.unrealised_set", "u", "maker", {
            "eng_id": p,
            "items": [
                {"seller_eng_id": p, "buyer_eng_id": s, "asset_type": "inventory", "asset_code": "CO_AS030",
                 "pl_code": "CO_PL018", "unrealised_profit": 10000, "tax_rate": 25, "narration": "Downstream stock"},
                {"seller_eng_id": s, "buyer_eng_id": p, "asset_type": "fixed_asset", "asset_code": "CO_AS004",
                 "pl_code": "CO_PL057", "unrealised_profit": 20000, "excess_depreciation": 4000, "dep_code": "CO_PL057",
                 "tax_rate": 25, "narration": "Upstream PPE"},
            ],
        })
        out = _gen(harness, p)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        w = out["working"]
        # Base profit = 100,000; - 7,500 (downstream) - 12,000 (upstream) = 80,500
        assert w["profit_for_year"] == pytest.approx(80500.0)
        # Base NCI profit = 10,000; - 2,400 (upstream) = 7,600
        assert w["nci_share_of_profit"] == pytest.approx(7600.0)
        assert w["profit_owners"] == pytest.approx(72900.0)
        # Base NCI = 42,000; - 2,400 = 39,600
        assert w["nci"] == pytest.approx(39600.0)
        bs = out["statements"]["BS"]
        assert _row(bs, "Inventories")["amount"] == pytest.approx(40000.0)
        assert _row(bs, "Property, Plant and Equipment")["amount"] == pytest.approx(134000.0)
        assert _row(bs, "Deferred tax assets (net)")["amount"] == pytest.approx(6500.0)
        assert _row(bs, "Total assets")["amount"] == _row(bs, "Total equity and liabilities")["amount"]


def test_intra_group_dividends_elimination():
    with fresh_data_dir():
        from backend import harness
        # Sub paid 20,000 dividend: Surplus reduced from -60,000 to -40,000; Cash reduced from 90,000 to 70,000.
        # Parent received 80% = 16,000 in Dividend income (CO_PL006), Cash +16,000 (516,000).
        parent_div = [r if r[0] != "Cash" else ("Cash", "CO_AS035", 516000) for r in PARENT] + [("Dividend income", "CO_PL006", -16000)]
        sub_div = [r if r[0] not in ("Surplus", "Cash") else (r[0], r[1], -40000 if r[0] == "Surplus" else 70000) for r in SUB]
        p = _eng(harness, "P Div", parent_div)
        s = _eng(harness, "S Div", sub_div)
        harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s)]})
        harness.call_as("consol.dividends_set", "u", "maker", {
            "eng_id": p,
            "dividends": [{"payer_eng_id": s, "recipient_eng_id": p, "amount": 16000, "income_code": "CO_PL006"}],
        })
        out = _gen(harness, p)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        # Parent profit before elim = 66,000; after eliminating 16,000 dividend = 50,000.
        # Group profit = 50,000 + 50,000 = 100,000 (owners 90,000, NCI 10,000).
        assert out["working"]["profit_for_year"] == pytest.approx(100000.0)
        assert out["working"]["profit_owners"] == pytest.approx(90000.0)
        # NCI = 20% * (100,000 + 40,000 + 50,000) = 38,000 (42,000 without the dividend - 4,000 paid to NCI)
        assert out["working"]["nci"] == pytest.approx(38000.0)
        # Equity excl. year profit E = 100,000 + 40,000 = 140,000; at acquisition A = 120,000 -> 80% * 20,000 = 16,000,
        # plus the 16,000 intra-group dividend added back (it is not group profit) = 32,000, the same as with no dividend.
        assert out["working"]["group_share_post_acq_reserves"] == pytest.approx(32000.0)
        bs = out["statements"]["BS"]
        assert _row(bs, "Total assets")["amount"] == _row(bs, "Total equity and liabilities")["amount"]


def test_associates_and_joint_ventures_equity_method():
    with fresh_data_dir():
        from backend import harness
        # Parent has Investment in S (130,000) and Investment in Associate A (50,000); Cash 450,000.
        parent_a = [r if r[0] != "Cash" else ("Cash", "CO_AS035", 450000) for r in PARENT] + [("Inv in Assoc A", "CO_AS017", 50000)]
        # Associate A: SC 100,000, Surplus 20,000 (E=120,000), Sales 100,000, Exp 60,000 (PAT=40,000), Cash 160,000.
        # At acq: SC 100,000, Res 0 -> A = 100,000. 30% of A = 30,000; cost 50,000 -> embedded goodwill = 20,000.
        # Post-acq res = 30% * (120,000 - 100,000) = 6,000. Share of profit = 30% * 40,000 = 12,000.
        # Carrying amount = 50,000 + 6,000 + 12,000 = 68,000.
        assoc = [("Share capital", "CO_EL001", -100000), ("Surplus", "CO_EL007", -20000),
                 ("Cash", "CO_AS035", 160000), ("Sales", "CO_PL001", -100000), ("Expenses", "CO_PL057", 60000)]
        p = _eng(harness, "P Assoc", parent_a)
        s = _eng(harness, "S Assoc", SUB)
        a = _eng(harness, "Assoc A", assoc)
        harness.call_as("consol.group_create", "u", "maker", {
            "eng_id": p,
            "subsidiaries": [_sub(s)],
            "associates": [{"eng_id": a, "kind": "associate", "ownership_pct": 30, "acquisition_date": "2023-04-01",
                            "investment_code": "CO_AS017", "cost": 50000, "share_capital_at_acq": 100000, "reserves_at_acq": 0}],
        })
        out = _gen(harness, p)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        aw = out["working"]["associates"][0]
        assert aw["goodwill_embedded"] == pytest.approx(20000.0)
        assert aw["post_acq_reserves"] == pytest.approx(6000.0)
        assert aw["share_of_profit"] == pytest.approx(12000.0)
        assert aw["carrying_amount"] == pytest.approx(68000.0)
        pl, bs = out["statements"]["PL"], out["statements"]["BS"]
        assert _row(pl, "Share of profit / (loss) of associates and joint ventures")["amount"] == pytest.approx(12000.0)
        assert _row(pl, "Profit for the year")["amount"] == pytest.approx(112000.0)
        assert _row(bs, "Non-current investments")["amount"] == pytest.approx(68000.0)
        assert _row(bs, "Total assets")["amount"] == _row(bs, "Total equity and liabilities")["amount"]


def test_prior_year_comparatives_and_consolidated_cfs():
    with fresh_data_dir():
        from backend import harness
        # Parent PY: SC -500k, Surp -60k, Inv 130k, Debtors 70k, Cash 420k, Cred -20k, Sales -250k, Exp 210k (PY profit 40k, sum=0)
        # Parent CY: SC -500k, Surp -100k, Inv 130k, Debtors 40k, Cash 500k, Cred -20k, Sales -300k, Exp 250k (CY profit 50k, sum=0)
        p_rows = [
            ("Share capital", "CO_EL001", -500000, -500000, -500000),
            ("Surplus", "CO_EL007", -100000, -60000, -60000),
            ("Investment in S", "CO_AS016", 130000, 130000, 130000),
            ("Debtors", "CO_AS121", 40000, 70000, 70000),
            ("Cash", "CO_AS035", 500000, 420000, 420000),
            ("Creditors", "CO_EL026", -20000, -20000, -20000),
            ("Sales", "CO_PL001", -300000, -250000, 0),
            ("Expenses", "CO_PL057", 250000, 210000, 0),
        ]
        # Sub PY: SC -100k, Surp -20k, Cred -30k, Plant 150k, Cash 40k, Sales -180k, Exp 140k (PY profit 40k, sum=0)
        # Sub CY: SC -100k, Surp -60k, Cred -30k, Plant 150k, Cash 90k, Sales -200k, Exp 150k (CY profit 50k, sum=0)
        s_rows = [
            ("Share capital", "CO_EL001", -100000, -100000, -100000),
            ("Surplus", "CO_EL007", -60000, -20000, -20000),
            ("Creditors", "CO_EL026", -30000, -30000, -30000),
            ("Plant", "CO_AS004", 150000, 150000, 150000),
            ("Cash", "CO_AS035", 90000, 40000, 40000),
            ("Sales", "CO_PL001", -200000, -180000, 0),
            ("Expenses", "CO_PL057", 150000, 140000, 0),
        ]
        p = _eng_py(harness, "P CFS", p_rows)
        s = _eng_py(harness, "S CFS", s_rows)
        harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s)]})
        harness.call_as("consol.eliminations", "u", "maker", {"eng_id": p, "pairs": [
            {"eng_a": p, "code_a": "CO_AS121", "eng_b": s, "code_b": "CO_EL026", "amount": 10000, "py_amount": 5000}
        ]})
        out = _gen(harness, p)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        assert out["has_py"] is True
        pl, bs, cfs = out["statements"]["PL"], out["statements"]["BS"], out["statements"]["CFS"]
        # PY profit = 40,000 + 40,000 = 80,000; PY income = 250k + 180k = 430k
        assert _row(pl, "Profit for the year")["py_amount"] == pytest.approx(80000.0)
        assert _row(pl, "Total income")["py_amount"] == pytest.approx(430000.0)
        assert _row(bs, "Total assets")["py_amount"] == _row(bs, "Total equity and liabilities")["py_amount"]
        # Cash CY = 500k + 90k = 590k; Cash PY = 420k + 40k = 460k -> net increase = 130k
        assert _row(cfs, "Net increase / (decrease) in cash and cash equivalents (A+B+C)")["amount"] == pytest.approx(130000.0)
        assert _row(cfs, "Cash and cash equivalents at the beginning of the year")["amount"] == pytest.approx(460000.0)
        assert _row(cfs, "Cash and cash equivalents at the end of the year")["amount"] == pytest.approx(590000.0)
        ties = {t["name"]: t for t in out["tie_outs"]}
        assert ties["consol_cfs_cash"]["ok"]


def test_div2_consolidated_soce():
    with fresh_data_dir():
        from backend import harness
        p_rows = [
            ("Equity share capital", "IA_EL001", -300000, -300000, -300000),
            ("Retained earnings", "IA_EL006", -40000, -10000, -10000),
            ("Investment in S2", "IA_AS021", 100000, 100000, 100000),
            ("Bank", "IA_AS046", 290000, 240000, 240000),
            ("Sales", "IA_PL001", -100000, -80000, 0),
            ("Expenses", "IA_PL040", 50000, 50000, 0),
        ]
        s_rows = [
            ("Equity share capital", "IA_EL001", -100000, -100000, -100000),
            ("Retained earnings", "IA_EL006", -50000, -10000, -10000),
            ("Bank", "IA_AS046", 190000, 140000, 140000),
            ("Sales", "IA_PL001", -80000, -70000, 0),
            ("Expenses", "IA_PL040", 50000, 40000, 0),
            ("Remeasurement gain", "IA_OC001", -10000, 0, 0),
        ]
        p = _eng_py(harness, "P2 SOCE", p_rows, division="DIV2")
        s = _eng_py(harness, "S2 SOCE", s_rows, division="DIV2")
        harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [
            _sub(s, pct=60, cost=None, sc=100000, res=10000, acq="2022-04-01", code="IA_AS021")]})
        out = _gen(harness, p)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        assert "SOCE" in out["statements"] and "CFS" in out["statements"]
        soce = out["statements"]["SOCE"]
        bs = out["statements"]["BS"]
        # Check SOCE sections and tie-out
        sec_labels = [r["label"] for r in soce["rows"] if r["kind"] == "sec"]
        assert "A. Equity share capital" in sec_labels
        assert "B. Other equity (attributable to owners of the parent)" in sec_labels
        assert "C. Non-controlling interests" in sec_labels
        totals = [r for r in soce["rows"] if r["kind"] == "total"]
        assert totals[0]["amount"] == _row(bs, "Equity share capital")["amount"]
        assert totals[1]["amount"] == _row(bs, "Other equity")["amount"]
        assert totals[2]["amount"] == _row(bs, "Non-controlling interests")["amount"]
        ties = {t["name"]: t for t in out["tie_outs"]}
        assert ties["consol_soce_equity"]["ok"] and ties["consol_cfs_cash"]["ok"]
