### Added

* Add repeatable `@ident` attributes, `@no_trap`, `@trusted_extern`, and `requires ... else <err>` guards to the Shulni frontend, checker, and formatter.
* Add `Sidecar` schema `v3` contract locking (`cas-patch --lock-contracts`) and linear `O(AST)` `@no_trap` validation.
* Add `SnFaultKind` discriminants (`1..=11`), opt-in `--trap-sink=platform` emission, `.map.yaml` `v2`, `map-trap --map-dir`, and the freestanding `RP2350` `.noinit` shim.
* Wire seam-contract attributes and guard counts into `sn-lsp` and `wave4/selfhost`, with `G10` differential parity and fuzz-smoke coverage.
* Adopt `@no_trap`, `@trusted_extern`, and `requires ... else <err>` across stdlib packages, `RP2350` and Blood probes, `wave1`, `wave3`, and `wave4/stage2` modules.
* Expose seam-contract telemetry and `safe_div`/`raw_div` presets in `sn-island`, add the `/waves/invariants/` negative proof and `/learn/contracts/` drill in `sn-site`, and refresh `dossiers/rattle/README.md`.
* Prove 100% `@no_trap` and 100% `Proved` status across `sn-base`, `sn-sys`, `prangri-core`, and `sharbh-core` under `--strict-no-trap`, and annotate 16 pure helpers in `wave4/selfhost`.

### Fixed

* Propagate non-zero divisor facts for all unsigned `>` comparisons (`requires align > 1 else ...`) during `@no_trap` checking.
* Accept unit enum variants as `requires ... else <err>` fallbacks for integer return types.
