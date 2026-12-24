### Fixed

* Do not record a linear relation between the new and the old value of the same variable in `sn-verify`. An assignment such as `y = y + 1` or `let x = x + 1` no longer makes the rest of the function unreachable, so `sn-verify` checks the obligations after it.
