<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v01-ebnf-sync"
kind = "task"
title = "Sync guide.rs LLGUIDANCE_EBNF with frontend.rs grammar"
status = "todo"
priority = "p0"
epic = "e-v01-bootstrap"
depends_on = ["t-canon-site-wire"]

[ext]
milestone = "v0.1.0"
satisfies_gates = ["G2", "G15"]
```

# Sync guide.rs LLGUIDANCE_EBNF with frontend.rs grammar

Closes `SN-DEF-004` by unifying `loop`, `while`, `continue`, `return`, `?`, and `::` paths across `specs/sn.md`, `frontend.rs`, and `guide.rs`.
