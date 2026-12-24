### Fixed

* Keep the parentheses around a right operand with the same precedence, around a prefix or binary operand of a method call, field, index, or `?`, and around a binary operand of `&` in `srx-sn fmt` output. Before, `a * (b % c)` became `a * b % c` and `(-x).m()` became `-x.m()`, so the formatted program computed a different value.
