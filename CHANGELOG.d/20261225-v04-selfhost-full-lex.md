### Added

* Lift internal `wave4/selfhost` compiler limits: 16-arg calls and 64-deep blocks (`parse.sn`), `reach: [U64; 64]`, 128-slot expression check stack, and 64-deep scopes (`check.sn`), and 384-slot `put_expr`, 128-slot hoist stack, and 64-deep `lscope` (`emit.sn`).
* Add `selfhost_stage2_host_compiles_entire_lex_sn_and_matches_stage1_tokens` in `crates/srx-sn/tests/selfhost_stage2.rs` proving deterministic SHA-256 self-compilation of the full 731-line live `lex.sn` and bit-exact Stage 1 vs Stage 2 `lex_all` token-stream parity under strict ISO C11+UBSan.
