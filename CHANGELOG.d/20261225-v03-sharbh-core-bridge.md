### Added

* Add `AdeTrack`, `AdeCrate`, `resolve_ade_backend_route`, and `sn-bridge list-ade` for all 7 Sharbh ADE `SRX_BACKEND_<CRATE>` rollback switches (`G3`, `G16`).
* Emit canonical `@no_trap` and `@trusted_extern` `.sn` declarations plus typed Rust `Host` traits and `dispatch_*` wrappers from `sn-bridge`.
* Track zero-drift `G16` C11 headers under `crates/sn-bridge/abi/*.h` and `stdlib/sharbh-core/abi/sharbh_core.h`.
* Add contract tests for `G7` platform trap-sink source-map v2 metadata, `G3` 288-case `srx-lint` shadow parity, and `G12` 10,000 mid-flight drain cancels.
