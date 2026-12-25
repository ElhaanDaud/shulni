### Added

* Scale `wave4/selfhost` static capacities (`SRC_CAP=4096`, `TOK_CAP=1024`, `OUT_CAP=16384`, `FN_CAP=32`, `PARAM_CAP=64`, `STMT_CAP=256`, `EXPR_CAP=512`, `CALL_ARG_CAP=256`) within the `256 KiB` `McuStaticVault` SRAM and WASM budgets.
* Add samples `47` (`@no_trap` non-zero modulo and 20-element bool/integer array repeats) and `48` (10-function call chain) across 48 Stage 2 samples.
* Add `--compile-file` mode and verbatim `lex.sn` core self-compilation with deterministic SHA-256 and strict C11+UBSan execution parity in `crates/srx-sn/tests/selfhost_stage2.rs`.

### Fixed

* Permit non-zero integer-literal `/` and `%` inside `@no_trap` functions in `crates/srx-sn/wave4/selfhost/src/check.sn` to match Stage 1 semantics.
* Emit `EX_BOOL` array repeats cleanly, remove the 16-element truncation cap in `EX_ARR_REPEAT`, skip zero-init loops for `[false; N]`, and fix `ULLULL` output in `crates/srx-sn/wave4/selfhost/src/emit.sn`.
