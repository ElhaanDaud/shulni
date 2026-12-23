<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v03-wasm-backend"
kind = "task"
title = "Build Backend Tier 2 sn-emit-wasm (WASI 0.3) and G10"
status = "done"
priority = "p1"
epic = "e-v03-sharbh-wasi"
depends_on = ["t-v02-sn-stdlib"]

[ext]
milestone = "v0.3.0"
satisfies_gates = ["G10"]
```

# Build Backend Tier 2 sn-emit-wasm (WASI 0.3) and G10

Closed `SN-DEF-006` via `crates/srx-sn/src/wasm.rs` (`emit-wasm`, `pkg-emit-wasm`), `WASI 0.3` `WIT` capability mapping, `TrapKind::ShiftRange`/`Bounds`, and `10,000`-program `G10` differential parity (`crates/srx-sn/tests/wasm_g10.rs`).
