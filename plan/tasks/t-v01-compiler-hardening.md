<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v01-compiler-hardening"
kind = "task"
title = "Harden edit-CAS, IR hashing, contracts, and target profiles"
status = "done"
priority = "p0"
epic = "e-v01-bootstrap"
depends_on = ["t-v01-yield-hoisting"]

[ext]
milestone = "v0.1.0"
satisfies_gates = ["G1", "G9", "G15", "G17.6"]
```

# Harden edit-CAS, IR hashing, contracts, and target profiles

Tracks Phase 0 compiler hardening from `design/rfc-blood-matrix.md` across Checkpoints 1–3 (`b74fa58`, `f9bd6a1`, `b20d1e5`) and `design/rfc-contracts-verify.md` Phases A–B (`3077106`, `6e9f979`).
