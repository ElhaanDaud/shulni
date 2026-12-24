### Fixed

* Decode a string literal in the `srx-sn` lexer as UTF-8. Before, the lexer read each byte as one character, so `"é"` compiled to 4 bytes in C11 and wasm output and each `srx-sn fmt` run changed the literal again.
