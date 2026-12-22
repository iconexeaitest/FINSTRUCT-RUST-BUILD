"""S9: the language-model layer. Everything works with the model Off; with a (fake) model on, mapping proposals are checked
against the master, wording is kept only if grounded, outbound text is masked and logged, and the agent role can accept nothing.
No test calls the network: providers are replaced by a fake transport or a stub SDK client."""
import json

import pytest

from tests.conftest import fresh_data_dir
from tests.test_agents import _stage
from tests.test_statements import DIV1_TB, _gen


class Fake:
    """Records every call and returns what the test says."""

    def __init__(self, reply):
        self.reply, self.calls = reply, []

    def __call__(self, provider, model, system, user, max_tokens):
        self.calls.append({"provider": provider, "model": model, "system": system, "user": user})
        return self.reply(user) if callable(self.reply) else self.reply


@pytest.fixture
def on(request):
    from backend import model
    old = model._TRANSPORT
    yield lambda reply: setattr(model, "_TRANSPORT", Fake(reply)) or model._TRANSPORT
    model._TRANSPORT = old


def _turn_on(harness, eng, provider="claude"):
    harness.call_as("model.configure", "a", "admin", {"provider": provider})
    harness.call_as("model.enable", "u", "maker", {"eng_id": eng, "enabled": True})


def _ready(harness):
    eng, ids = _stage(harness, DIV1_TB)
    harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
    _gen(harness, eng)
    return eng, ids


def test_grounding_checks_numbers_sections_rules_and_dates():
    from backend.model import grounded
    corpus = "Total income 20,00,000.00 profit 680000 31 March 2026 section 134 Rule 8A"
    assert grounded("Income was Rs. 20,00,000.00 and profit 6,80,000 for the year ended 31 March 2026 under section 134 and Rule 8A.", corpus)["ok"]
    bad = grounded("Income was Rs. 21,00,000.00 under section 143(3) on 5 April 2026 per Rule 11.", corpus)
    assert not bad["ok"] and {"21,00,000.00", "section 143(3)", "2026-04-05", "Rule 11"} <= set(bad["ungrounded"])
    assert grounded("There were 3 meetings and note 5.", corpus)["ok"]
    assert grounded("As at 31st March, 2026 profit was Rs. 6.8 lakh.", corpus)["ok"]
    for lie in ("profit 68", "profit of nine crore twenty lakh rupees", "Rs9999999", "(Rs.8888888)", "under Section 143 (12)", "profit was 7.5 lakh"):
        assert not grounded(lie, corpus)["ok"], lie          # one-digit numbers are list or note numbers


def test_everything_works_with_the_model_off():
    with fresh_data_dir():
        from backend import db, harness
        eng, _ = _ready(harness)
        assert harness.call_as("model.status", "u", "maker", {"eng_id": eng})["provider"] == "off"
        r = harness.call_as("model.map_ledgers", "u", "maker", {"eng_id": eng})
        assert r["proposed"] == 0 and "Off" in r["reason"]
        d = harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "state_of_affairs"})
        assert d["source"] == "template" and "total income" in d["text"] and "6,80,000.00" in d["text"]
        c = harness.call_as("model.chat", "u", "maker", {"eng_id": eng, "message": "What is open?"})
        assert c["enabled"] is False and c["digest"]
        assert db.q1("SELECT COUNT(*) n FROM model_call")["n"] == 0                 # nothing was sent anywhere
        harness.call_as("model.accept", "u", "maker", {"eng_id": eng, "suggestion_id": d["suggestion_id"]})
        f = db.q1("SELECT value, evidence FROM fact WHERE eng_id=? AND key='state_of_affairs'", (eng,))
        assert "6,80,000.00" in json.loads(f["value"]) and "accepted by u" in f["evidence"]


def test_a_provider_needs_the_engagement_switch_and_the_agent_cannot_accept(on):
    with fresh_data_dir():
        from backend import harness
        fake = on(lambda u: "x")
        eng, _ = _ready(harness)
        harness.call_as("model.configure", "a", "admin", {"provider": "claude"})
        d = harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "state_of_affairs"})
        assert d["source"] == "template" and not fake.calls                         # provider on, engagement switch off
        harness.call_as("model.enable", "u", "maker", {"eng_id": eng, "enabled": True})
        harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "state_of_affairs"})
        assert len(fake.calls) == 1
        for name, args in (("model.accept", {"suggestion_id": 1}), ("model.reject", {"suggestion_id": 1}), ("model.enable", {"enabled": True}),
                           ("model.chat", {"message": "hi"}), ("model.map_ledgers", {}), ("model.draft", {"slot": "state_of_affairs"}), ("model.eval_mapping", {})):
            with pytest.raises(harness.PermissionDenied):
                harness.call_as(name, "bot", "agent", {"eng_id": eng, **args})
        for name, args in (("model.configure", {"provider": "claude"}), ("model.set_key", {"api_key": "k" * 30}), ("model.test", {})):
            with pytest.raises(harness.PermissionDenied):
                harness.call_as(name, "u", "maker", args)


def test_remote_calls_are_masked_and_logged_local_calls_are_not(on):
    with fresh_data_dir():
        from backend import db, harness
        fake = on(lambda u: "x")
        eng, ids = _ready(harness)
        for k, v in (("cin", "U12345TN2000PTC123456"), ("firm_name", "Rao and Co"), ("registered_office", "12 Anna Salai Chennai")):
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "MCA master data"})
        db.x("UPDATE tb_line SET ledger_name='Sundry Debtors - Ramesh Traders' WHERE id=?", (ids["Sundry debtors"],))
        db.x("DELETE FROM mapping WHERE tb_line_id=?", (ids["Sundry debtors"],))
        _turn_on(harness, eng)
        harness.call_as("model.map_ledgers", "u", "maker", {"eng_id": eng})
        sent = fake.calls[0]["user"] + fake.calls[0]["system"]
        client = db.q1("SELECT name FROM client WHERE id=(SELECT client_id FROM engagement WHERE id=?)", (eng,))["name"]
        assert "Ramesh Traders" not in sent and "Sundry Debtors - [PARTY]" in sent and client not in sent
        assert "400,000.00" in sent                                                  # ledger names and amounts are sent
        row = harness.call_as("model.log", "u", "maker", {"eng_id": eng})["calls"][0]
        assert row["masked"] == 1 and "Ramesh" not in row["sent"] and row["task"] == "map_ledgers"
        from backend.model import mask
        t = mask("Contact ABCDE1234F, 98765 43210? mail me at a.b@x.in or 9876543210; CIN U12345TN2000PTC123456; Rao and Co at 12 Anna Salai Chennai; GST 33ABCDE1234F1Z5", eng)
        for leak in ("ABCDE1234F", "9876543210", "a.b@x.in", "U12345TN2000PTC123456", "Rao and Co", "Anna Salai", "33ABCDE1234F1Z5"):
            assert leak not in t, leak
        harness.call_as("model.configure", "a", "admin", {"provider": "local", "local_url": "http://127.0.0.1:11434"})
        harness.call_as("model.chat", "u", "maker", {"eng_id": eng, "message": "Summarise"})
        assert fake.calls[-1]["provider"] == "local"
        local = harness.call_as("model.log", "u", "maker", {"eng_id": eng})["calls"][0]
        assert local["masked"] == 0


def test_mapping_proposals_are_checked_capped_and_never_confirmed(on):
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = _ready(harness)
        for n in ("Sundry debtors", "Salaries", "Cash in hand"):
            db.x("DELETE FROM mapping WHERE tb_line_id=?", (ids[n],))
        order = {}

        def reply(user):
            rows = [l for l in user.split("Ledgers (number | name | group | balance):\n")[1].splitlines() if l.strip()]
            out = []
            for l in rows:
                i, name = int(l.split(" | ")[0]), l.split(" | ")[1]
                order[name] = i
            return json.dumps({"mappings": [
                {"i": order["Sundry debtors"], "code": "CO_AS121", "confidence": 0.99},       # right, capped to 0.80
                {"i": order["Salaries"], "code": "CO_EL026", "confidence": 0.9},              # a credit line for a debit balance: wrong side
                {"i": order["Cash in hand"], "code": "NOT_A_CODE", "confidence": 0.9}]})       # not in the master
        on(reply)
        _turn_on(harness, eng)
        r = harness.call_as("model.map_ledgers", "u", "maker", {"eng_id": eng})
        assert r["proposed"] == 1 and r["discarded"] == 2
        m = db.q1("SELECT code, source, confidence, status FROM mapping WHERE tb_line_id=?", (ids["Sundry debtors"],))
        assert (m["code"], m["source"], m["status"]) == ("CO_AS121", "model", "proposed") and m["confidence"] == 0.8
        assert db.q1("SELECT 1 x FROM mapping WHERE tb_line_id=?", (ids["Cash in hand"],)) is None
        # a confirmed mapping is never touched, and a confirmation is still a person's act
        lst = harness.call_as("mapping.list", "u", "maker", {"eng_id": eng})
        assert next(x for x in lst["rows"] if x["ledger_name"] == "Sundry debtors")["status"] == "proposed"
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("mapping.confirm", "bot", "agent", {"eng_id": eng, "tb_line_id": ids["Sundry debtors"], "code": "CO_AS121"})


def test_mapping_evaluation_shows_when_the_model_is_not_worse(on, monkeypatch):
    with fresh_data_dir():
        from backend import harness
        rows = [(n, c, f, o) for n, c, f, o in DIV1_TB] + [("Zq obscure sundry", "CO_AS041", 1000, 0)]
        rows = [(n, c, (f - 1000 if n == "Equity share capital" else f), o) for n, c, f, o in rows]
        eng, _ = _stage(harness, rows)

        def echo(right):
            def reply(user):
                led = [l for l in user.split("Ledgers (number | name | group | balance):\n")[1].splitlines() if l.strip()]
                return json.dumps({"mappings": [{"i": int(l.split(" | ")[0]), "code": "CO_AS041" if right else "CO_AS010", "confidence": 0.7} for l in led if (right and ("Zq" in l or "[PARTY] sundry" in l)) or not right]})
            return reply
        on(echo(True))
        _turn_on(harness, eng)
        good = harness.call_as("model.eval_mapping", "u", "maker", {"eng_id": eng})
        assert good["ok"] and good["hard_cases"] >= 1 and good["not_worse"] and good["assisted_correct"] > good["baseline_correct"]
        # a case the rules got right but were unsure of (confidence 0.6): a wrong model answer would overwrite it
        from backend import mapping_engine
        real = mapping_engine.propose_one

        def unsure(client_id, eng_id, fmt, ledger_name, lines, amount=None, ctx=None):
            p = real(client_id, eng_id, fmt, ledger_name, lines, amount=amount, ctx=ctx)
            return {**p, "code": "CO_PL021", "confidence": 0.6} if ledger_name == "Salaries" else p
        monkeypatch.setattr(mapping_engine, "propose_one", unsure)
        on(echo(False))
        bad = harness.call_as("model.eval_mapping", "u", "maker", {"eng_id": eng})
        assert not bad["not_worse"]                                                  # the evaluation can tell a worse model


def test_ungrounded_wording_falls_back_to_the_template(on):
    with fresh_data_dir():
        from backend import harness
        eng, _ = _ready(harness)
        _turn_on(harness, eng)
        on(lambda u: "Income soared to Rs. 99,99,999 as required by section 143(3) on 5 April 2026.")
        d = harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "state_of_affairs"})
        assert d["source"] == "template" and d["details"]["rejected_model_text"] and "99,99,999" in d["details"]["ungrounded"]
        on(lambda u: "In the year ended 31 March 2026 the Company earned total income of Rs. 20,00,000.00 with profit for the year of Rs. 6,80,000.00.")
        d = harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "state_of_affairs"})
        assert d["source"] == "model" and "6,80,000.00" in d["text"]
        # the auditor's rough points can be polished but not enlarged
        on(lambda u: "Note 5 describes a lawsuit by XYZ for Rs. 50,00,000.")
        k = harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "emphasis_of_matter", "rough": "- lawsuit by XYZ, note 5, outcome uncertain"})
        assert k["source"] == "template" and "50,00,000" in k["details"]["ungrounded"] and "lawsuit by XYZ" in k["text"]
        with pytest.raises(ValueError):
            harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "key_audit_matters"})      # needs rough points


def test_chat_flags_figures_that_are_not_in_the_data(on):
    with fresh_data_dir():
        from backend import harness
        eng, _ = _ready(harness)
        _turn_on(harness, eng)
        on(lambda u: "Profit for the year is 6,80,000.00 and the tax was 12,34,567.")
        c = harness.call_as("model.chat", "u", "maker", {"eng_id": eng, "message": "What is the profit?"})
        assert c["enabled"] and not c["grounded"] and "12,34,567" in c["ungrounded"] and "6,80,000.00" not in c["ungrounded"]


def test_claude_sdk_path_uses_the_right_models_fallback_and_survives_failures(monkeypatch):
    with fresh_data_dir():
        import anthropic
        from backend import db, harness, model
        eng, _ = _ready(harness)
        harness.call_as("model.set_key", "a", "admin", {"api_key": "sk-ant-synthetic-key-0000000000"})
        assert harness.call_as("model.status", "u", "maker", {})["has_key"] is True and "sk-ant" not in json.dumps(harness.call_as("model.status", "u", "maker", {}))
        _turn_on(harness, eng)
        seen = []

        class Block:
            type, text = "text", "OK"

        class Resp:
            def __init__(self, stop="end_turn"):
                self.stop_reason, self.content = stop, [Block()]

        class Messages:
            def __init__(self, tag, behaviour):
                self.tag, self.behaviour = tag, behaviour

            def create(self, **kw):
                seen.append((self.tag, kw))
                if self.behaviour == "raise":
                    raise anthropic.APIConnectionError(request=None)
                return Resp("refusal" if self.behaviour == "refuse" else "end_turn")

        class Client:
            behaviour = "ok"

            def __init__(self, **kw):
                self.messages = Messages("plain", Client.behaviour)
                self.beta = type("B", (), {"messages": Messages("beta", Client.behaviour)})()
        monkeypatch.setattr(anthropic, "Anthropic", Client)
        t, _ = model.ask(eng, "t", "sys", "user", "claude-haiku-5-5", "u")
        assert t == "OK" and seen[-1][0] == "plain" and "fallbacks" not in seen[-1][1] and seen[-1][1]["model"] == "claude-haiku-5-5"
        t, _ = model.ask(eng, "t", "sys", "user", "claude-opus-5-5", "u")
        kw = seen[-1][1]
        assert seen[-1][0] == "beta" and kw["fallbacks"] == "default" and kw["betas"] == ["server-side-fallback-2026-07-01"] and "temperature" not in kw
        Client.behaviour = "refuse"
        assert model.ask(eng, "t", "sys", "user", "claude-opus-5-5", "u")[0] is None
        Client.behaviour = "raise"
        t, info = model.ask(eng, "t", "sys", "user", "claude-haiku-5-5", "u")
        assert t is None and info["reason"] == "APIConnectionError"
        outcomes = [r["outcome"] for r in db.q("SELECT outcome FROM model_call ORDER BY id")]
        assert outcomes == ["ok", "ok", "refused", "error"]
        db.x("DELETE FROM credential")
        assert model.ask(eng, "t", "sys", "user", "claude-haiku-5-5", "u")[0] is None            # no key: logged, not raised


def test_own_templates_previous_year_roll_forward_and_company_category(tmp_path):
    with fresh_data_dir():
        from docx import Document
        from backend import db, harness
        eng, _ = _ready(harness)
        harness.call_as("applicability.set_category", "u", "maker", {"eng_id": eng, "category": "Private company", "evidence": "Certificate of incorporation"})
        f = {k: json.loads(v) for k, v in ((r["key"], r["value"]) for r in db.q("SELECT key, value FROM fact WHERE eng_id=?", (eng,)))}
        assert f["is_public"] is False and f["is_opc"] is False
        with pytest.raises(ValueError):
            harness.call_as("applicability.set_category", "u", "maker", {"eng_id": eng, "category": "Co-operative", "evidence": "abc"})
        for k, v in (("firm_name", "Rao and Co"), ("place", "Chennai")):
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "Engagement letter"})
        d = Document()
        d.add_paragraph("INDEPENDENT AUDITOR'S REPORT for {{company}}")
        d.add_paragraph("Our opinion on the year ended {{fy_end}} issued from {{place}} by {{firm_name}}; udin {{udin}}.")
        d.add_paragraph("{{legal}}")
        p = tmp_path / "ours.docx"
        d.save(str(p))
        harness.call_as("template.import", "u", "maker", {"eng_id": eng, "part": "IAR", "source": "custom", "path": str(p)})
        r = harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})
        t = r["text"]
        client = db.q1("SELECT name FROM client WHERE id=(SELECT client_id FROM engagement WHERE id=?)", (eng,))["name"]
        assert f"INDEPENDENT AUDITOR'S REPORT for {client}" in t and "year ended 31 March 2026" in t and "Chennai by Rao and Co" in t
        assert "udin [[udin]]" in t and "Template tag {{udin}} has no fact behind it" in r["missing"]
        assert "Rule 11" in t and t.count("Report on Other Legal and Regulatory Requirements") == 1 and "<!--" not in t
        # last year's report: year-end dates and labels move forward, other figures are only listed
        d2 = Document()
        d2.add_paragraph("We audited the Balance Sheet as at 31st March, 2025 and the results for 2024-25. Profit was 12,34,567 as at March 31, 2025.")
        p2 = tmp_path / "last.docx"
        d2.save(str(p2))
        harness.call_as("template.import", "u", "maker", {"eng_id": eng, "part": "IAR", "source": "previous", "path": str(p2)})
        t2 = harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})["text"]
        assert "31st March, 2025" not in t2 and "31st March, 2026" in t2 and "March 31, 2026" in t2 and "2025-26" in t2 and "12,34,567" in t2
        assert "Rolled forward 3 date" in t2 and "12,34,567" in t2.split("check these figures yourself:")[1].split("\n")[0]
        assert harness.call_as("template.list", "u", "maker", {"eng_id": eng})["parts"][0]["source"] == "previous"
        harness.call_as("template.clear", "u", "maker", {"eng_id": eng, "part": "IAR"})
        assert "Template notes" not in harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})["text"]
        with pytest.raises(ValueError):
            harness.call_as("template.import", "u", "maker", {"eng_id": eng, "part": "IAR", "source": "custom", "path": str(tmp_path / "x.pdf")})
        # CARO clauses: Nidhi only for Nidhi companies, group clause not for standalone statements
        for k, v in dict(is_section8=False, special_act=False, is_bank_or_insurance=False, holding_or_subsidiary=False, holding_or_subsidiary_of_public=False,
                         is_dormant=False, is_startup=False, paid_up_capital=150000000, turnover_prev_year=900000000, reserves_surplus=1, max_borrowings_bank_fi=1,
                         max_borrowings_any=1, total_revenue=1, turnover_latest_audited=1, is_nidhi=False).items():
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "synthetic"})
        t3 = harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})["text"]
        assert "3(xii)** Nidhi companies only: Not applicable" in t3 and "3(xxi)" in t3 and "Not applicable to standalone" in t3
