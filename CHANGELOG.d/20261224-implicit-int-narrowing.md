### Fixed

* Reject an integer literal value that is out of the range of its target integer type in `check` with `IR_INT_RANGE`. The old C11 output wrapped `let s: U8 = 300` to `44`, and the old wasm output stored `300` in the `U8` local.
* Apply this rule also to folded literal arithmetic and to a `for` variable with literal bounds.
* Report an implicit conversion of a typed integer value to an integer type that cannot hold every source value with the `IR_INT_NARROW` warning. Both backends wrap such a value modulo `2^N`.
