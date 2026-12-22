---
paths:
  - "crates/agents/**"
---
# Agent rules
- An agent receives read-only data and returns a proposal. It gets no database handle and no session.
- Every proposal says who proposed it, the reason in words, and a score.
- Agents that disagree are held for a person. A held ledger is never confirmed in bulk.
- The orchestrator is deterministic: same books and rules, same run record.
- An outside AI model is off by default. If added, it sees masked text only and its vote cannot settle a conflict.
- Do not load ICAI or IFRS standard text into a master or an agent. It needs a licence or written permission. Use our own wording and name the source.
