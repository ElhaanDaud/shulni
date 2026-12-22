# Shulni Deferred Enforcement Register (`DEFERRED.md`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Shrink-Only Baseline
* **Standard:** ASD-STE100 Issue 9
* **References:** [Roadmap](./design/roadmap.md) | [Feature Freeze](./features/freeze.md) | [Plan DAG](./plan/README.md) | [SN-P06 Empiricism](./principles/empiricism.md)

This register logs every live `v0.0.1` gap between Shulni specifications and current executable compiler enforcement. Entries shrink only as `plan/tasks/` close with tests.

| ID | Spec / Gate Ref | Target Version | Enforced By (When Closed) | Honest `v0.0.1` Status & Rationale |
| :--- | :--- | :--- | :--- | :--- |
| `SN-DEF-001` | `specs/sn.md` §3 | `v0.1.0` / `v0.2.0` | `t-v01-real-types`, `t-v02-generics` | `crates/srx-sn/src/ir.rs` currently lowers `Ty::Generic` and `Ty::Array` to `uint64_t` (`8 B`) and drops enum payloads. |
| `SN-DEF-002` | `specs/memory.md` | `v0.2.0` | `t-v02-borrows-handles` | Second-class non-storable `&`/`&mut` borrow escape checking and language-level `Handle<T>` syntax land in `v0.2.0`. |
| `SN-DEF-003` | `specs/sn.md` §4 | `v0.1.0` | `t-v01-yield-hoisting` | `crates/srx-sn/src/c11.rs` emits a 1-step linear `switch (sn_frame.state)` stub with hardcoded `32 B` subframes instead of full basic-block suspension. |
| `SN-DEF-004` | `specs/sn.md` §2 | `v0.1.0` | `t-v01-ebnf-sync` | `crates/srx-sn/src/guide.rs` `LLGUIDANCE_EBNF` lags `frontend.rs` (`loop`, `?`, `::`, `while`, `return` parity required). |
| `SN-DEF-005` | `specs/sn.md` §9–10 | `v0.2.0` | `t-v02-sn-stdlib` | `crates/sn-base` and `crates/sn-sys` are `#![no_std]` Rust crates today; `.sn`-native modules require `sn.toml` imports (`v0.2.0`). |
| `SN-DEF-006` | `specs/wasm.md`, `G10` | `v0.3.0` | `t-v03-wasm-backend` | `Backend Tier 2` (`sn-emit-wasm` for `wasm32`/`WASI 0.3`) and `10,000`-program differential fuzzing land in Shulni `v0.3.0`. |
| `SN-DEF-007` | `G0`, `G2`, `G5`, `G14`, `G17.1`–`G17.2` | `v0.1.0`–`v0.3.0` | `t-v01-hw-probes`, `t-v03-sharbh-core` | Harnesses exist; physical Pi Zero 2 W, `RP2350`, local `7B`–`14B` 3-arm LLM runs, and NIST ACVP / `dudect` hardware runs remain pending. |
| `SN-DEF-008` | `specs/sn.md` §11, `G8` | `v0.4.0` | `t-v04-selfhost` | `wave4/stage2/*.sn` holds 5 POD kernel modules linked with C driver `srx_sn_stage2.c`; full compiler self-hosting (`Stage 2a == Stage 2b`) lands in `v0.4.0`. |
