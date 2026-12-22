<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v04-selfhost"
kind = "task"
title = "Complete full Stage 2a==2b self-host, sn-lsp, and OQ-5"
status = "todo"
priority = "p2"
epic = "e-v04-selfhost-lsp"
depends_on = ["t-v03-sharbh-core"]

[ext]
milestone = "v0.4.0"
satisfies_gates = ["G8", "G11"]
```

# Complete full Stage 2a==2b self-host, sn-lsp, and OQ-5

Closes `SN-DEF-008` with 3-OS SHA-256 bootstrap parity, incremental `sn-lsp`, DWARF v5 maps, and `OQ-5` native emitter evaluation.
