# Normative Specification: `Backend Tier 2` (`wasm32` / `WASI 0.3`) (`specs/wasm.md`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Planned (`Shulni v0.3.0` — see `SN-DEF-006`)
* **Standard:** ASD-STE100 Issue 9
* **References:** [Specs Index](./README.md) | [ADR-0004](../adr/0004-wasm-backend.md) | [SN-P10 Seams](../principles/seams.md)

This specification defines `sn-emit-wasm` (`Backend Tier 2`), scheduled for **Shulni `v0.3.0`** ahead of `Sharbh v0.4.0` (`srx-wasm`) and aligned with `Prangri v0.3.0` (`pg-web`).

## 1. Target Requirements

* **Linear-memory `wasm32` / `WASI 0.3` Component Model:** Emit deterministic pure WASM modules without requiring `WasmGC` so standard `wasmtime` hosts execute guests directly.
* **`pg-web` bundle budget:** Keep compiled `pg-web` gzip output `<= 2.0 MiB` (`<= 1.5 MiB` target) with zero `wgpu` or `naga` dependency.
* **Effect mapping:** Map `! {Io, Timer, Task, Entropy}` strictly onto declared `WIT` capability imports; deny undeclared host imports at link time.
* **Timing boundary:** `wasmtime` guest `fuel` does **not** hide host wall-clock timing; host crypto calls (`PqcKem`, `PqcSign`) execute in constant-time external archives outside the guest.

## 2. Differential Equivalence Gate (`G10`)

* Run `>= 10,000` differential fuzz programs covering the shared pure `sn-base` subset across `Backend Tier 1` (ISO C11) and `Backend Tier 2` (`wasm32`/`WASI 0.3`).
* Require byte-identical return values and matching deterministic trap kinds (`TrapKind::Overflow`, `TrapKind::ShiftRange`, `TrapKind::DivZero`, `TrapKind::Bounds`).

## 3. Interim Bridge Before `v0.3.0`

* Before `sn-emit-wasm` ships, compile strict `Backend Tier 1` C11 with `clang --target=wasm32-wasip2` when early WebAssembly validation is needed.
