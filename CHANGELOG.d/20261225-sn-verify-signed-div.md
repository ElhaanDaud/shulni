### Fixed

* Give a binary expression with signed integer operands the type `I64` in `sn-verify`, as Backend Tier 1 does. The signed `MIN / -1` check for `/` and `%` now also runs when the dividend is an expression such as `a + 0` or `a - c`, so `sn-verify` no longer reports `proved` for these divisions.
