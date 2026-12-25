### Added

* Add `crates/srx-sn/tests/g3_lint_shadow.rs` with exhaustive C11/UBSan and `wasm32` parity across all 10 `rules.sn` functions.
* Add byte-identical repository-corpus and edge-case shadow parity checks plus `SRX_BACKEND_SRX_LINT` rollback contract tests.

### Fixed

* Parenthesize `(first_byte == 45 || first_byte == 42) && second_byte == 32` in `crates/srx-sn/wave1/lint/rules.sn` (`ste_is_procedural_bullet`).
* Resolve unit and tagged enum variant match patterns on integer scrutinees in `crates/srx-sn/src/wasm.rs`.

### Changed

* Advance `G3` in `.srx/gates.yaml` from `scaffold` to `harness_ready` with evidence `crates/srx-sn/tests/g3_lint_shadow.rs` (`25/25` gates now `harness_ready`).
