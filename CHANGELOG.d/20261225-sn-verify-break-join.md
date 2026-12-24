### Fixed

* Join the state at each `break` into the state after a `while` loop in `sn-verify`, and do not assume a false loop condition after a `while` loop with a `break` in the V2 SMT export. The old model checked the code after a search loop only for the exit where the condition is false, so `sn-verify` reported `proved` for out-of-range indexes and false `ensures` clauses.
