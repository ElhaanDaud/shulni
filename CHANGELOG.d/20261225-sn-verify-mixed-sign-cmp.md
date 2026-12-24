### Fixed

* Do not refine a branch condition in `sn-verify` when Backend Tier 1 C11 compares the operands as `int64_t` and an operand can be larger than `I64::MAX`. The old analyzer used the mathematical values, so `sn-verify` reported `proved` for an index that a mixed `I64` and `U64` comparison let through.
