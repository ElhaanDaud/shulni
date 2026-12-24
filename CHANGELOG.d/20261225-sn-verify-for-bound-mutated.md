### Fixed

* Do not relate the loop variable of `for i in s..e` to `s` or `e` in `sn-verify` when the loop body changes that bound. The old analyzer kept `s <= i` for all iterations, so `sn-verify` reported `proved` for an index that is out of range after the first iteration.
