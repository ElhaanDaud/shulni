<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v02-sn-stdlib"
kind = "task"
title = "Port sn-base and sn-sys core into native .sn modules"
status = "todo"
priority = "p1"
epic = "e-v02-prangri-host"
depends_on = ["t-v02-borrows-handles"]

[ext]
milestone = "v0.2.0"
satisfies_gates = ["G5", "G11", "G15"]
```

# Port sn-base and sn-sys core into native .sn modules

Closes `SN-DEF-005` while holding the `stdlib-index` strictly within `<= 2,000` tokens.
