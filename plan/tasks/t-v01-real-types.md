<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v01-real-types"
kind = "task"
title = "Lower Result, Option, tagged enums, and fixed arrays"
status = "done"
priority = "p0"
epic = "e-v01-bootstrap"
depends_on = ["t-v01-ebnf-sync"]

[ext]
milestone = "v0.1.0"
satisfies_gates = ["G9", "G16"]
```

# Lower Result, Option, tagged enums, and fixed arrays

Closes the `v0.1.0` half of `SN-DEF-001` inside `ir.rs` and `c11.rs` with zero `uint64_t` erasure on `Option<T>`, `Result<T, E>`, tagged enums, and `[T; N]` fixed arrays. User-defined parametric generics remain tracked for `t-v02-generics`.
