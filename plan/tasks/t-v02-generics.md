<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v02-generics"
kind = "task"
title = "Add monomorphized generics and closed static interfaces"
status = "done"
priority = "p1"
epic = "e-v02-prangri-host"
depends_on = ["t-v02-modules"]

[ext]
milestone = "v0.2.0"
satisfies_gates = ["G11", "G16"]
```

# Add monomorphized generics and closed static interfaces

Closes `SN-DEF-001` completely with monomorphized emission and closed-enum dispatch.
