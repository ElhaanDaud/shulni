<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v02-prangri-10"
kind = "task"
title = "Host all 10 Prangri pg-* runtime crates in Shulni"
status = "todo"
priority = "p1"
epic = "e-v02-prangri-host"
depends_on = ["t-v02-sn-stdlib", "t-v01-hw-probes"]

[ext]
milestone = "v0.2.0"
satisfies_gates = ["G4", "G6", "G13", "G14", "G16"]
```

# Host all 10 Prangri pg-* runtime crates in Shulni

Migrate `pg-core`, `pg-diff`, `pg-layout`, `pg-platform`, `pg-render`, `pg-sbc`, `pg-seam`, `pg-shell`, `pg-web`, and `pg-widgets`.
