### Fixed

* Give `if` and `match` values the same type in the C11 and wasm backends, so that a signed arm gives signed operations and C11 does not cut a 64-bit arm value.
