<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v04-selfhost"
kind = "task"
title = "Complete full Stage 2a==2b self-host, sn-lsp, and OQ-5"
status = "in_progress"
priority = "p2"
epic = "e-v04-selfhost-lsp"
depends_on = ["t-v03-sharbh-core"]

[ext]
milestone = "v0.4.0"
satisfies_gates = ["G8", "G11"]
```

# Complete full Stage 2a==2b self-host, sn-lsp, and OQ-5

Closes `SN-DEF-008` with 3-OS SHA-256 bootstrap parity, incremental `sn-lsp`, DWARF v5 maps, and `OQ-5` native emitter evaluation.

* **Completed:** `wave4/selfhost` compiles 41 samples (16 valid, 25 static errors) with Tier 1 C11+UBSan and Tier 2 WASM digest parity. Language coverage includes tail expressions, `extern fn`, `@no_trap`, `@trusted_extern`, `@allow_secret`, and `@crypto_leaf` (`G17.3` C11 exclusion). `sn-lsp` supports incremental sync (`change: 2`), content-hash caching, in-memory package overlays, and cross-file diagnostic invalidation.
* **Remaining:** Expand `wave4/selfhost` to compile its own compiler modules, prove 3-OS `Stage 2a == Stage 2b` SHA-256 parity (`G8`), and finish `OQ-5` evaluation.
