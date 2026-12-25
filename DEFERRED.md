# Shulni Deferred Enforcement Register (`DEFERRED.md`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Shrink-Only Baseline
* **Standard:** ASD-STE100 Issue 9
* **References:** [Roadmap](./design/roadmap.md) | [Feature Freeze](./features/freeze.md) | [Plan DAG](./plan/README.md) | [SN-P06 Empiricism](./principles/empiricism.md)

This register logs every live `v0.0.1` gap between Shulni specifications and current executable compiler enforcement. Entries shrink only as `plan/tasks/` close with tests.

| ID | Spec / Gate Ref | Target Version | Enforced By (When Closed) | Honest `v0.0.1` Status & Rationale |
| :--- | :--- | :--- | :--- | :--- |
| `SN-DEF-007` | `G0`, `G2`, `G5`, `G14`, `G17.1`–`G17.2` | `v0.1.0`–`v0.3.0` | `t-v01-hw-probes`, `t-v03-sharbh-core` | Harnesses exist; physical Pi Zero 2 W, `RP2350`, local `7B`–`14B` 3-arm LLM runs, and NIST ACVP / `dudect` hardware runs remain pending. |
| `SN-DEF-008` | `specs/sn.md` §11, `G8` | `v0.4.0` | `t-v04-selfhost` | `wave4/stage2/*.sn` holds 5 POD kernel modules linked with `srx_sn_stage2.c`. `wave4/selfhost/` hosts a zero-recursion pure-`.sn` mini-compiler with `mod`/`use`/`pub use` re-exports, `const`, `struct` (with array fields), `enum`, `Unit`, `Result<T, E>`, `Option<T>`, `?`, exhaustive `match`, fixed arrays and array literals, array-ref params, multi-arg calls, `if`/`else if`, `loop`, `for..in`, `break`/`continue`, `&T`/`&mut T` borrows, hex/bin/underscore ints, bitwise `&`/`|`/`^`/`<<`/`>>`, unary `!`/`~`, `+=`/`-=`, `@no_trap`, and `requires-else` across 35 samples with Tier 1/Tier 2 digest parity. Full-language 3-OS `Stage 2a == Stage 2b` self-host lands in `v0.4.0`. |
