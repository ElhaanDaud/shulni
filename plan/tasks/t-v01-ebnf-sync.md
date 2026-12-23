<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v01-ebnf-sync"
kind = "task"
title = "Sync guide.rs LLGUIDANCE_EBNF with frontend.rs grammar"
status = "done"
priority = "p0"
epic = "e-v01-bootstrap"
depends_on = ["t-canon-site-wire"]

[ext]
milestone = "v0.1.0"
satisfies_gates = ["G2", "G15"]
```

# Sync guide.rs LLGUIDANCE_EBNF with frontend.rs grammar

Closes `SN-DEF-004` by syncing `const`, `@crypto_leaf`, `while`, `loop`, `break`, `continue`, `return`, compound assignments, optional `;`, method calls, indexing, `?`, and operator precedence across `specs/sn.md` §2 and `guide.rs`. `::` paths and enum payload patterns stay staged for `t-v01-real-types` and `t-v02-modules`.
