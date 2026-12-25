### Added

* Add `g10_stdlib_sn_sys_c11_vs_wasm_parity_and_size_budget`, `g10_wave1_proto_c11_vs_wasm_exhaustive_parity`, and `g10_wave3_runtime_c11_vs_wasm_parity` in `crates/srx-sn/tests/wasm_g10.rs`.
* Add `compile_and_run_c11_ubsan` helper for strict ISO C11 plus UBSan checks on POSIX toolchains.

### Changed

* Harden `g10_stdlib_sn_base_wasm_validation_execution_and_size_budget` to execute `sn_base_self_test` and `math__wrap_{add,sub,mul}_u64` on both C11+UBSan and `wasm32` with zero fallback.
