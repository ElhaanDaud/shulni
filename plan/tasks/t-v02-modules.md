<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v02-modules"
kind = "task"
title = "Implement sn.toml package manifest and module loader"
status = "done"
priority = "p1"
epic = "e-v02-prangri-host"
depends_on = ["t-v01-yield-hoisting"]

[ext]
milestone = "v0.2.0"
satisfies_gates = ["G1", "G15"]
```

# Implement sn.toml package manifest and module loader

Add deterministic multi-file module graphs, visibility checks, and `SHA-256` lockfile support.
