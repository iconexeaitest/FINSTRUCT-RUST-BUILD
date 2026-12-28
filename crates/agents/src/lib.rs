//! The built-in agents. An agent gets data in and returns a proposal: no database handle, no session, no clock.
//! The same trial balance, rules and history always give the same run record.
pub mod answer;
mod finish;
mod guardrail;
mod hints;
pub mod learner;
pub mod lessons;
mod library;
mod mask;
pub mod security;
pub mod words;

pub use finish::finish;
use finstruct_engine::{tb::Hint, Category, Format, Master, Paise};
pub use library::same_as;
use library::{group_vote, library_votes, stands_for, GroupHint};
pub use mask::mask;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use words::{key, similar, words};

/// At or above this score, with no agent against, a ledger may be confirmed together with others.
pub const AGREED: u32 = 85;

#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub group: Option<String>,
    pub file_code: Option<String>,
    pub cy: Paise,
    pub py: Paise,
    /// The client's own columns.
    pub hint: Hint,
}

impl Item {
    /// True for a debit balance. A ledger that is nil this year takes last year's side.
    pub fn debit(&self) -> bool {
        if self.cy != 0 {
            self.cy > 0
        } else {
            self.py >= 0
        }
    }
    pub fn nil(&self) -> bool {
        self.cy == 0 && self.py == 0
    }
}

/// A rule the firm has accepted: a ledger with all these words, on this side, belongs to this head.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FirmRule {
    pub words: String,
    pub debit: bool,
    pub code: String,
    /// How often it was used and right since it was approved.
    pub uses: usize,
    pub hits: usize,
    /// It was wrong once in its last uses.
    pub down: bool,
}

/// A ledger a person confirmed before.
#[derive(Clone, Debug)]
pub struct Past {
    pub name: String,
    pub debit: bool,
    pub code: String,
    pub same_client: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Vote {
    /// R firm rules, P past confirmations, M mapping chosen in the file, F code in the file, H other columns of the file, G group in the books, L Schedule III library, S similar names,
    /// A an outside model the office turned on. An A vote is added last and never changes a head, a score or a hold.
    pub agent: char,
    pub code: String,
    pub score: u32,
    pub why: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proposal {
    pub id: i64,
    pub code: Option<String>,
    pub score: u32,
    pub votes: Vec<Vote>,
    /// Why a person must look at this ledger on its own.
    pub hold: Option<String>,
    /// Something to know that does not stop the ledger.
    pub note: Option<String>,
    pub category: Option<Category>,
    pub category_why: Option<String>,
    pub category_ask: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub agent: String,
    pub job: String,
    pub result: String,
    /// done, waiting (for a person) or problem
    pub state: String,
}

pub(crate) fn step(agent: &str, job: &str, result: String, state: &str) -> Step {
    Step { agent: agent.into(), job: job.into(), result, state: state.into() }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub steps: Vec<Step>,
    pub proposals: Vec<Proposal>,
}

#[derive(Default)]
pub struct Knowledge {
    pub format: Format,
    /// How far the trial balance may be out, by the office's setting.
    pub tolerance: Paise,
    pub rules: Vec<FirmRule>,
    pub past: Vec<Past>,
}

type Ballot = BTreeMap<i64, Vec<Vote>>;

/// The orchestrator, up to the person gate.
pub fn map_ledgers(items: &[Item], k: &Knowledge) -> Run {
    let mut steps = Vec::new();
    let total: [Paise; 2] = [items.iter().map(|i| i.cy).sum(), items.iter().map(|i| i.py).sum()];
    let within = total.iter().all(|d| d.abs() <= k.tolerance);
    let grouped = items.iter().filter(|i| i.group.is_some()).count();
    steps.push(step(
        "Intake agent",
        "Read the trial balance",
        format!(
            "{} ledgers, {} with a group. {}",
            items.len(),
            grouped,
            if total == [0, 0] {
                "Both years sum to zero"
            } else if within {
                "Out by a small difference that the office accepts"
            } else {
                "Does not sum to zero"
            }
        ),
        if within { "done" } else { "problem" },
    ));
    if !within {
        return Run { steps, proposals: Vec::new() };
    }
    let suspect: BTreeMap<i64, String> = items.iter().filter_map(|i| security::unsafe_text(i).map(|w| (i.id, w))).collect();
    steps.push(step(
        "Security agent",
        "Look for formulas, instructions and hidden text in ledger names",
        if suspect.is_empty() { "Nothing found".into() } else { format!("{} held", suspect.len()) },
        "done",
    ));
    // What was learnt under another format names heads that this one does not have.
    let (format, master) = (k.format, Master::of(k.format));
    let k_rules: Vec<FirmRule> = k.rules.iter().filter(|r| master.get(&r.code).is_some()).cloned().collect();
    let k_past: Vec<Past> = k.past.iter().filter(|p| master.get(&p.code).is_some()).cloned().collect();
    // The swarm: every voter reads the same ledgers at the same time and none sees another's vote.
    let (rules, past, file, group, library, alike, hint) = std::thread::scope(|s| {
        let r = s.spawn(|| ballot(items, |i| rule_votes(i, &k_rules)));
        let p = s.spawn(|| ballot(items, |i| past_votes(i, &k_past)));
        let f = s.spawn(|| ballot(items, file_votes));
        let g = s.spawn(|| ballot(items, |i| group_vote(i, format).and_then(|h| h.vote).into_iter().collect()));
        let l = s.spawn(|| ballot(items, |i| library_votes(i, format)));
        let a = s.spawn(|| ballot(items, |i| similar_votes(i, &k_past, master)));
        let h = s.spawn(|| ballot(items, |i| hints::hint_votes(i, format)));
        let get = |h: std::thread::ScopedJoinHandle<'_, Ballot>| h.join().unwrap_or_default();
        (get(r), get(p), get(f), get(g), get(l), get(a), get(h))
    });
    for (name, job, b) in [
        ("Memory agent", "Apply lessons the reviewer approved", &rules),
        ("Memory agent", "Recall ledgers a person confirmed before", &past),
        ("Knowledge agent", "Match names to the Schedule III library", &library),
        ("Knowledge agent", "Read the ledger's group in Tally or Zoho", &group),
        ("File reader", "Read Schedule III codes given in the file", &file),
        ("File reader", "Read the mapping, the account class and the mapping key in the file", &hint),
        ("Name matcher", "Compare names with heads and past ledgers", &alike),
    ] {
        steps.push(step(name, job, format!("Voted on {} of {}", b.len(), items.len()), "done"));
    }
    let mut proposals: Vec<Proposal> = items
        .iter()
        .map(|i| {
            let votes = [&rules, &past, &file, &hint, &group, &library, &alike].iter().filter_map(|b| b.get(&i.id)).flatten().cloned().collect();
            evaluate(i, votes, group_vote(i, format), master)
        })
        .collect();
    for p in &mut proposals {
        if let Some(why) = suspect.get(&p.id) {
            (p.hold, p.score) = (Some(why.clone()), p.score.min(60));
        }
    }
    let caught = guardrail::check(items, &mut proposals, master);
    let asks = if format == Format::Div2 { categorise(&mut proposals) } else { 0 };
    let pl = proposals.iter().filter(|p| p.category.is_some()).count();
    if format == Format::Div2 {
        steps.push(step(
            "Knowledge agent",
            "Put income and expenses into the new categories",
            format!("{pl} ledgers placed, {asks} for a person to answer"),
            if asks > 0 { "waiting" } else { "done" },
        ));
    }
    let agreed = proposals.iter().filter(|p| p.hold.is_none() && p.score >= AGREED).count();
    let held = proposals.iter().filter(|p| p.hold.is_some()).count();
    steps.push(step("Evaluator", "Compare the votes and hold what does not agree", format!("{agreed} agreed, {} to check, {held} held", proposals.len() - agreed - held), "done"));
    steps.push(step(
        "Guardrail agent",
        "Check every proposal before a person sees it",
        if caught.is_empty() {
            format!("{} proposals pass: one per ledger, each a real head with a vote behind it", proposals.len())
        } else {
            format!("{} held or removed: {}", caught.len(), caught.iter().take(3).cloned().collect::<Vec<_>>().join("; "))
        },
        if caught.is_empty() { "done" } else { "problem" },
    ));
    steps.push(step("Person", "Confirm every ledger", "No head is final until a person confirms it".into(), "waiting"));
    Run { steps, proposals }
}

fn ballot(items: &[Item], f: impl Fn(&Item) -> Vec<Vote>) -> Ballot {
    items.iter().map(|i| (i.id, f(i))).filter(|(_, v)| !v.is_empty()).collect()
}

/// The rule for a ledger: the one with the most words is the most particular one.
pub fn rule_for<'a>(i: &Item, rules: &'a [FirmRule]) -> Option<&'a FirmRule> {
    rules.iter().filter(|r| lessons::fits(r, i)).max_by_key(|r| (r.words.split(' ').count(), std::cmp::Reverse(r.words.clone())))
}

fn rule_votes(i: &Item, rules: &[FirmRule]) -> Vec<Vote> {
    rule_for(i, rules)
        .map(|r| {
            let record = if r.uses > 0 { format!(", right {} of {} times", r.hits, r.uses) } else { String::new() };
            Vote { agent: 'R', code: r.code.clone(), score: if r.down { lessons::DOWN } else { lessons::FULL }, why: format!("Firm rule for \"{}\"{record}", r.words) }
        })
        .into_iter()
        .collect()
}

fn past_votes(i: &Item, past: &[Past]) -> Vec<Vote> {
    let k = key(&i.name);
    if k.is_empty() {
        return Vec::new();
    }
    let mut hits: BTreeMap<&str, (usize, bool)> = BTreeMap::new();
    for p in past.iter().filter(|p| p.debit == i.debit() && key(&p.name) == k) {
        let e = hits.entry(p.code.as_str()).or_default();
        e.0 += 1;
        e.1 |= p.same_client;
    }
    hits.into_iter()
        .map(|(code, (n, same))| Vote {
            agent: 'P',
            code: code.into(),
            score: if same { 96 } else { 90 },
            why: format!("A person confirmed this name {} before{}", if n == 1 { "once".into() } else { format!("{n} times") }, if same { ", for this client" } else { "" }),
        })
        .collect()
}

fn file_votes(i: &Item) -> Vec<Vote> {
    i.file_code.iter().map(|c| Vote { agent: 'F', code: c.clone(), score: 88, why: "Code given in the file".into() }).collect()
}

fn similar_votes(i: &Item, past: &[Past], master: &Master) -> Vec<Vote> {
    let w = words(&i.name);
    if w.len() < 2 {
        return Vec::new();
    }
    let mut best: Option<(u32, String, String)> = None;
    let mut offer = |score: u32, code: &str, name: &str| {
        if best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, code.into(), name.into()));
        }
    };
    for l in master.lines.iter().filter(|l| l.mappable() && (l.signed || l.is_debit() == i.debit())) {
        offer(similar(&w, &words(&l.sub_heading)), &l.code, &l.label());
        offer(similar(&w, &words(&l.label())), &l.code, &l.label());
    }
    for p in past.iter().filter(|p| p.debit == i.debit()) {
        offer(similar(&w, &words(&p.name)), &p.code, &p.name);
    }
    let Some((score, code, name)) = best.filter(|b| b.0 >= 65) else { return Vec::new() };
    // The same words can head a current and a non-current line; a vote for either would be a guess.
    let twin = master.lines.iter().any(|l| l.code != code && l.mappable() && master.get(&code).is_some_and(|m| m.heading == l.heading && m.sub_heading == l.sub_heading));
    if twin {
        return Vec::new();
    }
    vec![Vote { agent: 'S', code, score: score * 8 / 10, why: format!("{score}% like \"{name}\"") }]
}

/// Adds the votes up. Anything short of agreement is held with the reason in words.
fn evaluate(i: &Item, mut votes: Vec<Vote>, group: Option<GroupHint>, master: &Master) -> Proposal {
    votes.sort_by(|a, b| b.score.cmp(&a.score).then(a.code.cmp(&b.code)));
    let name = |c: &str| {
        let Some(l) = master.get(c) else { return c.to_string() };
        match l.current {
            Some(now) if l.statement == "BS" => format!("{} ({})", l.label(), if now { "current" } else { "non-current" }),
            _ => l.label(),
        }
    };
    let mut best: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for v in &votes {
        let e = best.entry(v.code.as_str()).or_default();
        e.0 = e.0.max(v.score);
        e.1 += 1;
    }
    let mut ranked: Vec<(String, u32)> = best.iter().map(|(c, (s, n))| (c.to_string(), (s + 4 * (n - 1)).min(99))).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut p = Proposal {
        id: i.id,
        code: None,
        score: 0,
        votes: votes.clone(),
        hold: None,
        note: group.as_ref().and_then(|g| g.note.clone()),
        category: None,
        category_why: None,
        category_ask: None,
    };
    let Some((code, mut score)) = ranked.first().cloned() else {
        p.hold = Some(balancing(&i.name).unwrap_or("No agent recognised this ledger").into());
        return p;
    };
    let line = master.get(&code);
    let decided = votes.iter().any(|v| matches!(v.agent, 'R' | 'P' | 'M'));
    // A column of the file and another agent that agree settle what the name leaves open, such as when a balance falls due.
    let settled = votes.iter().any(|v| v.agent == 'H' && v.code == code) && votes.iter().any(|v| v.agent != 'H' && v.code == code);
    let rival = ranked.iter().skip(1).find(|r| {
        // A person's earlier decision outranks a guess from the name, but never another decision.
        let r_decided = votes.iter().any(|v| v.code == r.0 && matches!(v.agent, 'R' | 'P' | 'M' | 'F'));
        if decided || settled {
            r_decided
        } else {
            r_decided || r.1 + 20 >= score
        }
    });
    if let Some(r) = rival {
        p.hold = Some(format!("Agents do not agree: {} or {}", name(&code), name(&r.0)));
    } else if let Some(g) = group.as_ref().filter(|g| line.is_some_and(|l| (l.statement == "BS") != (g.statement == "BS"))) {
        p.hold = Some(format!("The books keep this under \"{}\", but the name points to {}", g.name, name(&code)));
    } else if let Some(s) = hints::statement(i).filter(|s| !decided && line.is_some_and(|l| (l.statement == "BS") != (*s == "BS"))) {
        p.hold =
            Some(format!("The file puts this in {}, but the name points to {}", if s == "BS" { "the balance sheet" } else { "the statement of profit and loss" }, name(&code)));
    } else if line.is_some_and(|l| !l.signed && !i.nil() && l.is_debit() != i.debit() && !(hints::contra(i) && l.is_debit())) {
        p.hold = Some(format!("A {} balance is unusual for {}", if i.debit() { "debit" } else { "credit" }, name(&code)));
    }
    if let Some(says) = balancing(&i.name).filter(|_| !decided) {
        p.hold = Some(says.into());
    }
    let mut code = code;
    if let Some((right, says)) = p.hold.is_none().then(|| contradicted(&i.name, &code, master)).flatten().filter(|_| !decided) {
        p.hold = Some(match right {
            Some(r) => format!("The name says {says}, so {} is proposed. Agents first voted for {}", name(r), name(&code)),
            None => format!("The name says {says}, which {} is not", name(&code)),
        });
        if let Some(r) = right {
            p.votes.push(Vote { agent: 'L', code: r.into(), score: 60, why: format!("The name says {says}") });
            code = r.into();
        }
    }
    // A second head with a vote behind it means the agents did not agree, however far behind it is.
    // The name matcher only offers what looks alike, so on its own it does not count as another opinion.
    if !decided && !settled && votes.iter().any(|v| v.agent != 'S' && v.code != ranked[0].0) {
        score = score.min(AGREED - 1);
    }
    p.code = Some(code);
    p.score = if p.hold.is_some() { score.min(60) } else { score };
    p
}

/// The year's result is worked out from the income and the expenses. A ledger that carries it as well, or that only
/// makes the two sides equal, stands for something a person has to find.
fn balancing(name: &str) -> Option<&'static str> {
    let w = words(name);
    let all = |list: &[&str]| list.iter().all(|x| w.iter().any(|y| y == x));
    let year = ["current", "year"];
    let hit = all(&["suspense"])
        || all(&["balancing", "figure"])
        || all(&["difference", "opening"])
        || all(&year) && w.len() == 3 && ["loss", "profit", "result", "surplus", "deficit"].iter().any(|r| all(&[r]));
    hit.then_some(
        "This looks like the year's result or a balancing figure. The result is worked out from income and expenses, so find what this amount stands for before you place it",
    )
}

/// When a name states non-current, secured or unsecured and the head is the opposite: the head that fits, if there is one.
fn contradicted<'a>(name: &str, code: &str, master: &'a Master) -> Option<(Option<&'a str>, &'static str)> {
    let head = master.get(code).filter(|l| l.statement == "BS")?;
    let text = name.to_lowercase().replace(['-', '_', '\u{2013}', '\u{2014}'], " ");
    let has = |w: &str| text.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    let long = text.contains("non current") || has("noncurrent");
    let kind = |t: &str| {
        if t.contains("unsecured") {
            Some(false)
        } else if t.contains("secured") {
            Some(true)
        } else {
            None
        }
    };
    let stated = if has("unsecured") {
        Some(false)
    } else if has("secured") {
        Some(true)
    } else {
        None
    };
    let sub = head.sub_heading.to_lowercase();
    let term = long && head.current == Some(true);
    let security = stated.is_some() && kind(&sub).is_some() && kind(&sub) != stated;
    if !term && !security {
        return None;
    }
    // Headings and sub-headings are compared without the words that tell the two sides apart.
    let plain = |t: &str| {
        let t = t.to_lowercase().replace("unsecured", "").replace("secured", "").replace("non-current", "").replace("current", "");
        t.split('(').next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let current = if long { Some(false) } else { head.current };
    let right = master
        .lines
        .iter()
        .find(|l| {
            l.mappable()
                && l.statement == "BS"
                && l.current == current
                && l.is_debit() == head.is_debit()
                && plain(&l.heading) == plain(&head.heading)
                && plain(&l.sub_heading) == plain(&head.sub_heading)
                && kind(&l.sub_heading.to_lowercase()) == if kind(&sub).is_some() { stated.or(kind(&sub)) } else { None }
        })
        .map(|l| l.code.as_str());
    Some((
        right,
        if term {
            "non-current"
        } else if stated == Some(true) {
            "secured"
        } else {
            "unsecured"
        },
    ))
}

/// Places profit and loss ledgers in an Ind AS 118 category. Returns how many need an answer.
fn categorise(proposals: &mut [Proposal]) -> usize {
    let master = Master::div2();
    let mut asks = 0;
    for p in proposals {
        let Some(code) = p.code.as_deref().filter(|c| master.get(c).is_some_and(|l| l.statement == "PL")) else { continue };
        let rule = master.category(code);
        asks += usize::from(rule.ask.is_some());
        (p.category, p.category_why, p.category_ask) = (Some(rule.cat), Some(rule.why), rule.ask);
    }
    asks
}

/// The head a balance usually moves to when it sits on the wrong side of `code`.
pub fn opposite(format: Format, code: &str) -> Option<&'static str> {
    if format == Format::Div2 {
        return opposite_ind_as(code);
    }
    stands_for(format, code).into_iter().find_map(|c| same_as(format, opposite_ind_as(c)?)).and_then(|c| Master::of(format).get(c)).map(|l| l.code.as_str())
}

fn opposite_ind_as(code: &str) -> Option<&'static str> {
    Some(match code {
        "IA_AS041" | "IA_AS042" | "IA_AS043" | "IA_AS044" | "IA_AS025" => "IA_EL046",
        "IA_EL037" | "IA_EL038" | "IA_EL023" | "IA_EL024" => "IA_AS059",
        "IA_AS059" => "IA_EL038",
        "IA_EL046" => "IA_AS042",
        "IA_AS046" | "IA_AS047" => "IA_EL032",
        "IA_EL032" => "IA_AS047",
        "IA_AS061" => "IA_EL045",
        "IA_EL045" => "IA_AS061",
        "IA_AS058" => "IA_EL050",
        "IA_EL050" => "IA_AS058",
        "IA_AS030" => "IA_EL029",
        "IA_EL029" => "IA_AS030",
        _ => return None,
    })
}
