<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v02-borrows-handles"
kind = "task"
title = "Enforce non-storable borrows and Handle<T> SlabPool"
status = "todo"
priority = "p1"
epic = "e-v02-prangri-host"
depends_on = ["t-v02-generics"]

[ext]
milestone = "v0.2.0"
satisfies_gates = ["G6", "G12"]
```

# Enforce non-storable borrows and Handle<T> SlabPool

Closes `SN-DEF-002` by enforcing `SN-MEM-01` through `SN-MEM-04` inside `srx-sn`.
