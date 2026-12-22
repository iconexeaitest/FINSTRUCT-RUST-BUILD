---
paths:
  - "crates/engine/**"
---
# Engine rules
- Amounts are `Paise` (`i64`), debit positive and credit negative, exactly as in the trial balance.
- A statement line is built from master codes, never from a caption typed in code. Captions come from `data/masters/`.
- Ask `Format` (`is_company`, `is_non_profit`, `signs`) instead of comparing codes. A code of one format is refused in another.
- Every statement function is pure: same input, same output. No clock, no database, no logging.
- Each total has a tie-out in `checks.rs`. A failed tie-out is a finding for review, never a balancing row.
- The cash flow must equal the movement in cash for any input that sums to zero. `tests/random_books.rs` proves it on generated books.
