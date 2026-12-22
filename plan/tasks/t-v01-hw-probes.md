<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v01-hw-probes"
kind = "task"
title = "Execute physical G0, G2, G5, and G14 benchmark runs"
status = "todo"
priority = "p1"
epic = "e-v01-bootstrap"
depends_on = ["t-v01-yield-hoisting"]

[ext]
milestone = "v0.1.0"
satisfies_gates = ["G0", "G2", "G5", "G14"]
```

# Execute physical G0, G2, G5, and G14 benchmark runs

Run pinned 3-arm `7B`–`14B` `G2` evaluation, Pi Zero 2 W `G14` probe, and `RP2350` `G5` static `.su`/`.stack_sizes` closure.
