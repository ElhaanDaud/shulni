<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v02-prangri-10"
kind = "task"
title = "Host all 10 Prangri pn-* runtime crates in Shulni"
status = "todo"
priority = "p1"
epic = "e-v02-prangri-host"
depends_on = ["t-v02-sn-stdlib", "t-v01-hw-probes"]

[ext]
milestone = "v0.2.0"
satisfies_gates = ["G4", "G6", "G13", "G14", "G16"]
```

# Host all 10 Prangri pn-* runtime crates in Shulni

Migrate `pn-core`, `pn-diff`, `pn-layout`, `pn-platform`, `pn-render`, `pn-sbc`, `pn-seam`, `pn-shell`, `pn-web`, and `pn-widgets`.
