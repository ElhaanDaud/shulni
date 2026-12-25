### Added

* Add implicit tail-expression returns to the `wave4/selfhost` Stage 2 parser (`parse.sn`).
* Add `extern fn` declarations and repeatable `@no_trap`, `@trusted_extern`, `@allow_secret`, and `@crypto_leaf` attributes across `lex.sn`, `parse.sn`, `check.sn`, and `emit.sn`.
* Enforce `@crypto_leaf` C11 exclusion (`ERR_CRYPTO_LEAF_C11`) and untrusted `@no_trap extern fn` rejection (`ERR_EXTERN_NO_TRAP_UNTRUSTED`) in `check.sn`.
* Add Stage 2 samples `36..=41` with `Backend Tier 1` (C11+UBSan) and `Backend Tier 2` (`wasm32`/`WASI 0.3`) digest parity in `selfhost_stage2.rs`.
