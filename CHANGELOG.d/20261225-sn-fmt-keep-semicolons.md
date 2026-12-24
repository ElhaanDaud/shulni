### Fixed

* Keep the `;` that ends a statement in `srx-sn fmt` output when the next statement starts with `-` or `&`, or when the statement is a bare `return` with a next statement. Before, the parser joined the two statements, so `a;` and `-1` became `a - 1` and `return;` followed by `let` did not parse.
