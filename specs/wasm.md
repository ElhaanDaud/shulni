# Normative Specification: `Backend Tier 2` (`wasm32` / `WASI 0.3`) (`specs/wasm.md`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Planned (`Shulni v0.3.0` — see `SN-DEF-006`)
* **Standard:** ASD-STE100 Issue 9
* **References:** [Specs Index](./README.md) | [ADR-0004](../adr/0004-wasm-backend.md) | [SN-P10 Seams](../principles/seams.md) | [RFC Blood Matrix](../design/rfc-blood-matrix.md)

This specification defines `sn-emit-wasm` (`Backend Tier 2`), scheduled for **Shulni `v0.3.0`** ahead of `Sharbh v0.4.0` (`srx-wasm`) and aligned with `Prangri v0.3.0` (`pn-web`).

## 1. Target Requirements

* **Linear-memory `wasm32` / `WASI 0.3` Component Model:** Emit deterministic pure WASM modules without requiring `WasmGC` so standard `wasmtime` hosts execute guests directly.
* **`pn-web` bundle budget:** Keep compiled `pn-web` gzip output `<= 2.0 MiB` (`<= 1.5 MiB` target) with zero `wgpu` or `naga` dependency.
* **Effect mapping:** Map `! {Io, Timer, Task, Entropy}` strictly onto declared `WIT` capability imports; deny undeclared host imports at link time.
* **Timing boundary:** `wasmtime` guest `fuel` does **not** hide host wall-clock timing; host crypto calls (`PqcKem`, `PqcSign`) execute in constant-time external archives outside the guest.

## 2. Host-Tier DoS Presets and Guest Isolation (`Q3`)

Hosts isolate Shulni and untrusted `anomalyco/blood` `wasm32` guests behind named presets:

* **`sbc-tight`:** Targets `512 MiB` single-board computers (`SBCs`, `<= 32 MiB` idle `VmRSS`). Enforces strict linear-memory, table, fuel, epoch-deadline, and `cabi_realloc` caps.
* **`desktop-cli`:** Targets desktop and CLI guests (such as `bgrep` and `bjq`). Raises memory and allocation ceilings while keeping bounded deadlines.
* **Required `wasmtime` controls:** Configure `fuel`, cooperative `epoch_interruption` (`N × quantum`), `StoreLimits` (linear memory and tables), per-call and cumulative `cabi_realloc` limits with store reset policy, and chunked streaming (`64–256 KiB` frames) for oversized payloads.
* **Memory and secret isolation:** Enforce zero shared linear memory between guests. Marshal `srx_slice_t` and Blood inline strings through canonical `WIT` `(ptr, len)` copies. Keep zero plaintext `Secret<T>` bytes inside guest memory. Use per-instance opaque `u64` handle tables with Cedar authorization checks and PQC call rate limits.

Finalize exact numeric defaults during `v0.3.0` profiling on real `pn-web` and Blood guests.

## 3. Differential Equivalence Gate (`G10`)

* Run `>= 10,000` differential fuzz programs covering the shared pure `sn-base` subset across `Backend Tier 1` (ISO C11) and `Backend Tier 2` (`wasm32`/`WASI 0.3`).
* Require byte-identical return values and matching deterministic trap kinds aligned with `crates/sn-base/src/math.rs`: `TrapKind::AddOverflow`, `TrapKind::SubUnderflow`, `TrapKind::MulOverflow`, `TrapKind::DivByZero`, `TrapKind::DivOverflow`, `TrapKind::ShiftRange`, and `TrapKind::Bounds`.
* Test `anomalyco/blood` interoperability via host-mediated `WIT` fixtures only.

## 4. Interim Bridge Before `v0.3.0`

* Before `sn-emit-wasm` ships, compile strict `Backend Tier 1` C11 with `clang --target=wasm32-wasip2` when early WebAssembly validation is needed.
