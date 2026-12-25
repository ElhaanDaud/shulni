### Added

* Add `g10_ten_thousand_expanded_multitype_c11_vs_wasm_differential_parity` in `crates/srx-sn/tests/wasm_g10.rs` (`20` modules × `500` functions, `16` families, `20,000` total C11 vs. `wasm32` programs).
* Cover high-bit `U64`, signed `I64`, narrow `U8`/`U16`/`I8`/`I16`, `U32`/`I32`, signed `for` ranges, `loop`/`break`/`continue`, `Option`/`Result` with `?`, payload enums, `&mut` nested structs, fixed arrays, short-circuit guards, nested `if`/`match`, `@no_trap` guards, and `Handle` with `~`.

### Changed

* Advance `G10` in `.srx/gates.yaml` from `planned` to `harness_ready` with evidence `crates/srx-sn/tests/wasm_g10.rs` (`18 + 7` counts unchanged).
