<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v03-sharbh-core"
kind = "task"
title = "Add FoundationBridge seams and host Sharbh ADE core"
status = "todo"
priority = "p1"
epic = "e-v03-sharbh-wasi"
depends_on = ["t-v03-wasm-backend", "t-v02-prangri-10"]

[ext]
milestone = "v0.3.0"
satisfies_gates = ["G3", "G7", "G12", "G16", "G17"]
```

# Add FoundationBridge seams and host Sharbh ADE core

Host `srxd`, `srx-pty`, `srx-editor`, `srx-kit`, `srx-agent`, `srx-vcs`, and `srx-lint` behind coarse handle-batched FFI seams.
