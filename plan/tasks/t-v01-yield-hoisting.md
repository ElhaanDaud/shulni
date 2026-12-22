<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v01-yield-hoisting"
kind = "task"
title = "Implement multi-block Yield state-machine hoisting"
status = "todo"
priority = "p0"
epic = "e-v01-bootstrap"
depends_on = ["t-v01-real-types"]

[ext]
milestone = "v0.1.0"
satisfies_gates = ["G11", "G12"]
```

# Implement multi-block Yield state-machine hoisting

Closes `SN-DEF-003` with basic-block suspension, offset-only live slices, and computed subframe union sizes.
