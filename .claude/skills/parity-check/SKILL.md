---
name: parity-check
description: Compare the Rust engine and workbook with the answer keys. Use after any change to the engine, the workbook, a master or a rule.
---
1. Run `cargo test -p finstruct-engine --test parity` for the two answer keys: Indian Terrain Fashions FY 2025-26 (published, 27 figures over two years) and Meridian Home Appliances (synthetic).
2. Run `cargo test -p finstruct-workbook` to recalculate the linked workbook and compare each statement cell with the engine.
3. Allowed difference: 0.01 crore, and only for the published rounding listed in `tests/data/README.md`. Anything else is a defect.
4. If a figure moved on purpose, change the answer key only with its source beside it, and say so in the commit message.
