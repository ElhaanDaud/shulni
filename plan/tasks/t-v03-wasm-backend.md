<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v03-wasm-backend"
kind = "task"
title = "Build Backend Tier 2 sn-emit-wasm (WASI 0.3) and G10"
status = "todo"
priority = "p1"
epic = "e-v03-sharbh-wasi"
depends_on = ["t-v02-sn-stdlib"]

[ext]
milestone = "v0.3.0"
satisfies_gates = ["G10"]
```

# Build Backend Tier 2 sn-emit-wasm (WASI 0.3) and G10

Closes `SN-DEF-006` ahead of `Sharbh v0.4.0` (`srx-wasm`) and passes `10,000`-program differential fuzz parity.
