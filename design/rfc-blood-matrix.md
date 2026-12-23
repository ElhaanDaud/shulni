# Shulni versus `anomalyco/blood`: Pre-Freeze Divergence and Interoperability Design

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Draft
* **Date:** `2026-12-23`
* **Standard:** ASD-STE100 Issue 9
* **References:** [Blood Dossier](../dossiers/blood/README.md) | [Compiler Spec](../specs/sn.md) | [Memory Spec](../specs/memory.md) | [WASI Spec](../specs/wasm.md) | [Roadmap](./roadmap.md) | [Deferred Register](../DEFERRED.md) | [Gates Ledger](../.srx/gates.yaml)

---

## 1. Overview

This document defines an evidence-gated adopt-or-diverge design between **Shulni** (`sn` / `.sn`, pure-Rust compiler `srx-sn`) and [anomalyco/blood](https://github.com/anomalyco/blood) (`MIT`). It separates four work phases so compiler defect fixes and benchmark preparation do not stall [Prangri](https://prangri.sharbh.dev/) (`10` `pn-*` GUI crates, `v0.2.0`) or mutate frozen ledgers:

* **Phase 0 (`v0.1.0` defect closure):** Close verified `v0.0.1` defects in `crates/srx-sn` (including package commands in `pkg.rs`). Track these as standalone `plan/tasks/` items independent of Blood policy debates.
* **Phase 1 (`G0` / `G2` evaluation):** Run a 2-week `G0` hardware check separately from a supplemental `G2` local-LLM benchmark (`crates/srx-sn/bench/blood/`). Leave `.srx/gates.yaml` and `crates/srx-sn/bench/llm/tasks.yaml` unchanged.
* **Phase 2 (`v0.2.0` gated adoption):** Add pull-only guide cards and explicit zero-heap inline value types only when Phase 1 data supports them.
* **Phase 3 (`v0.3.0` `wasm32` / `WIT` boundary):** Defer executable WebAssembly (`wasm32`) interoperability with `anomalyco/blood` to `v0.3.0` alongside `sn-emit-wasm` (`Backend Tier 2`).

### Disambiguation and Key Terms

| Term | Exact Meaning in This Document |
| :--- | :--- |
| **`anomalyco/blood` vs. `jkindrix/blood`** | This design covers `anomalyco/blood` (`MIT`: lexical ownership, zero reference-counting layouts, `needs`/`fails`, refinement types, `@derive`, definition-addressed store, `LLVM` and `wasm32`). It excludes `jkindrix/blood` (blanket generational references, multiple dispatch). |
| **`Shulni` vs. *Shulini*** | `Shulni` names the product, language, compiler specs, and benchmark arms (note: protected `tasks.yaml` retains legacy key `shulini_minimal`). *Shulini* applies only to Sanskrit etymology and Sharbh filename `adr/0009-shulini.md`. |
| **`Tier` and `Stage` namespaces** | `Check Tier 0` means bounded incremental checking (`p99 <= 100 ms`, zero SMT). `Backend Tier 1/2/3` mean strict ISO C11, `wasm32` / `WASI 0.3`, and direct native emitters. `Stage 1/2a/2b` apply only to compiler self-hosting (`G8`). |
| **`Phase 0–3`** | Rollout tracks in this design document. Separate from `Stage`, `Tier`, `Wave`, and Track A/B labels. |
| **`edit-CAS` vs. `content store`** | `edit-CAS` is the Compare-And-Swap function patch-lease protocol backed by Git-ignored `target/sn-cache/` sidecars using `@fn:k` handles. `content store` holds `BLAKE3` digest-addressed blobs (Wave 0 uses `SHA-256` interim). |
| **`SRX` / `srx-sn`** | `SRX` is the Sharbh (`sr`/`srx`, host ADE kernel) runtime prefix used on `SRX_ABI_VERSION`, `.srx/`, `srx_slice_t`, and bootstrap CLI `srx-sn`. |
| **`ModuleSeam` / `srx_slice_t`** | Cross-crate C-ABI seam header (`abi/*.h`, `SRX_ABI_VERSION = 1u`). `srx_slice_t` is a `16 B`, 4-byte-aligned tuple `{ arena_id: U32, offset: U32, len: U32, reserved: U32 }` with zero raw pointers across yield points. |
| **`Stratum 1/2/3` memory** | 3-Stratum Memory Model ([ADR-0002](../adr/0002-memory-model.md)): (1) values and lexical arenas, (2) non-storable second-class `&`/`&mut` parameters, (3) generational `Handle<T>` backed by `SlabPool`. |
| **`Frame_<fn>` / `CryptoArena`** | `Frame_<fn>` holds hoisted state-machine locals across yield points. `CryptoArena` is the `24 KiB` reserved SRAM buffer for post-quantum cryptography (`PQC`) inside the `256 KiB` `RP2350` ceiling (`520 KiB` total SRAM; remaining `264 KiB` holds bootloader, DMA, and host headroom). |
| **`K <= 4` / `--epoch` / `5-tuple`** | An `edit-CAS` batch modifies at most `K <= 4` functions. `--epoch` scopes handle validity per prompt turn. The lease 5-tuple checks `(prompt_epoch, @fn:k, expect_body_hash, expect_sig_hash, file_hash)`. |
| **`PQC` / `WIT` / `Cedar` / `llguidance`** | `PQC` means Post-Quantum Cryptography (`PqcKem` key encapsulation, `PqcSign` signatures). `WIT` means WebAssembly Interface Types. `Cedar` enforces host capability policy. `llguidance` constrains LLM token decoding to an EBNF grammar. |

### Precedence Rule

1. **Permanent invariants (never yield):** Keep the `RP2350` bare-metal floor (`<= 256 KiB` static SRAM, zero heap, zero MMU, zero WASI; `G5`). Exclude `LLVM` from `Backend Tier 1` (strict ISO C11; [ADR-0001](../adr/0001-stage1-c11.md), `G9`). Keep the 3-Stratum Memory Model including Stratum 3 `Handle<T>` (`SlabPool`) ([ADR-0002](../adr/0002-memory-model.md)). Enforce `SN-INV-01` affine `Secret<T>` opacity and the external `-fno-lto` PQC archive seam (`G17.3`, `G17.6`).
2. **Empirical layer:** Ergonomics, syntax, and tooling follow `G0` hardware data and `G2` local `7B`–`14B` `pass@1` and token measurements.

---

## 2. The Problem

Shulni faces four concrete decisions before freezing `v0.1.0`–`v0.2.0` syntax and IR:

1. **Unchecked convergence breaks invariants:** Copying Blood small-string optimization (`SSO`) `23 B` heap-fallback strings breaks `SN-MEM-03` (`RP2350` zero heap). Open `needs`/`fails` services break `G11`/`G12` static safety. Compile-time `@derive` macros violate `SN-AF-004`, and a content-addressed source database violates `SN-AF-011`. Redefining `Str` breaks `16 B` `srx_slice_t` (`G16`).
2. **Unchecked divergence skips evaluation:** Rejecting every Blood mechanism leaves offline guide cards, incremental caching, and inline value layouts untested. Shulni remains at `v0.0.1` with unmeasured comparisons ([DEFERRED.md](../DEFERRED.md) `SN-DEF-007`).
3. **Live `v0.0.1` defects distort benchmarks:** Direct source inspection found defects absent from [DEFERRED.md](../DEFERRED.md). `cas-patch` ignores `--cache-dir` and validates files against themselves. `apply_batch_patch` breaks multi-file batches and overwrites full files. `ir.rs` includes `Span` line numbers in `body_hash`, hashes callee names only in `dep_env_hash`, drops `requires`/`ensures`, and skips `Secret<T>` checks on `MethodCall`, `ConstDecl`, and `ExternDecl`. Package check commands (`pkg-check`, `pkg-emit-c11`) share the `@fn:{i}` diagnostic handle bug and lack `--profile rp2350`. Probes ignore loop bounds (`rounds`, `limit`), and `tasks.yaml` lacks executable verifiers.
4. **Protected ledgers have frozen counts and schemas:** `.srx/gates.yaml` (`18 + 7` gates), `.srx/c11-toolchains.yaml` (`6` targets), `crates/srx-sn/bench/llm/tasks.yaml` (`30` tasks), and `brand/themes/shulni.toml` (flat TOML theme used across Shulni tools) cannot change counts or schemas.

---

## 3. Goals

* **Goal-1 (Close Phase 0 defects before measurement):** Repair `cas-patch`, `apply_batch_patch`, `K-INV-12` JSONL scrubbing, Merkle hashing, `requires`/`ensures` handling, `SN-INV-01`/`G12` gaps, `pkg.rs` `--profile` wiring, and `RP2350` SRAM accounting before recording `G0` or `G2` results.
* **Goal-2 (Record policy for six candidate rows):** Assign `Adapt`, `Defer`, or `Diverge / Reject` to rows `1`, `2`, `3`, `4`, `5a`, and `5b` without delaying `Prangri` (`v0.2.0`).
* **Goal-3 (Complete `G0` check within `2` weeks):** Run looping `probes/blood/main.sn` and `probes/rp2350/main.sn` against ISO C11 and pinned `anomalyco/blood`. Record ARM64 `-O2` parity, Blood `-O3` reference timing, and `RP2350` `<= 256 KiB` SRAM (record Blood as `N/A`).
* **Goal-4 (Run supplemental `G2` evaluation):** Reuse `T-01`–`T-30` by reference inside `crates/srx-sn/bench/blood/eval.yaml`, add executable verifiers, and log target-model BPE tokens and GPU budget. Report `T-21`–`T-25` (`pqc_opacity`) separately. Leave `tasks.yaml` unchanged.
* **Goal-5 (Synchronize `guide.rs` exports):** Verify `STDLIB_INDEX_YAML` (`<= 2,000` tokens) and `CRYPTO_INDEX_YAML` (`<= 260` tokens) against live `crates/sn-base` and `crates/sn-sys` exports via an automated parity test.
* **Goal-6 (Specify `v0.3.0` `wasm32` isolation):** Define host-mediated `WIT` boundaries, zero secret bytes in guest memory, per-instance opaque handle tables, and named host memory presets (`sbc-tight`, `desktop-cli`). Defer executable `sn-emit-wasm` (`SN-DEF-006`) to `v0.3.0`.

---

## 4. Non-Goals

* Adding `LLVM` to `Backend Tier 1` or adopting `anomalyco/blood` as Shulni's compiler backend.
* Replacing plain-text `.sn` files in Git with a content-addressed source database (`SN-AF-011`).
* Adding compile-time `@derive` macros (`SN-AF-004`), open `needs` dispatch on `RP2350`, separate `fails` error channels (`SN-AF-005`), implicit heap fallbacks (`SN-MEM-03`), or `z3-sys` SMT solvers in `Check Tier 0` (`SN-AF-012`).
* Redefining `16 B` `srx_slice_t` (`SRX_ABI_VERSION = 1u`, `G16`) as a `24 B` inline SSO string.
* Changing `.srx/gates.yaml` (`18 + 7`), `.srx/c11-toolchains.yaml` (`6`), `crates/srx-sn/bench/llm/tasks.yaml` (`30`), or `brand/themes/shulni.toml`.
* Claiming parity with `jkindrix/blood` features (blanket generational references, multiple dispatch).
* Implementing `sn-emit-wasm` (`v0.3.0`) before `v0.2.0` `Prangri` hosting.

---

## 5. Resolved Decisions and Open Questions

### Resolved Decisions

* **Q1 (`requires` / `ensures` Phase 0 behavior):** Type-check predicates, reject effects and `Secret<T>` reads, include clauses in `sig_hash` and `body_hash`, and lower pure clauses to deterministic `sn_trap()` checks via one `__sn_ret` epilogue. Defer `O(AST)` interval checks to `v0.2.0+`.
* **Q2 (`InlineStr` / `InlineBuf` capacity rule):** Use generic-only `InlineStr<N>` and `InlineBuf<T, N>` in `v0.2.0` `.sn`-native `sn-base` with no default SSO alias. Leave `16 B` `srx_slice_t` unchanged for `ModuleSeam` (`G16`).
* **Q3 (`wasmtime` DoS cap strategy for `v0.3.0`):** Add host-tier presets (`sbc-tight` for `512 MiB` single-board computers (`SBCs`), `desktop-cli` for desktop/CLI guests) and required knobs (`fuel`, `epoch_interruption`, `StoreLimits`, per-call and cumulative `cabi_realloc`, per-instance PQC handle tables) to [specs/wasm.md](../specs/wasm.md). Finalize numeric defaults during `v0.3.0` profiling on real `pn-web` and Blood guests.

### Open Questions

* **Q4 (Pinned Blood commit and `llguidance` grammar):** Phase 1 setup must pin one `anomalyco/blood` commit SHA (with `MIT` receipt) and one matching `llguidance` grammar file for `crates/srx-sn/bench/blood/eval.yaml`.

---

## 6. Critical User Journeys (CUJs)

### CUJ 1: Local `7B`–`14B` Agent Patches a `.sn` Module via `edit-CAS`

* **Given:** A checked `.sn` module, a lease sidecar under `target/sn-cache/leases/`, and a local `7B` or `14B` model prompted with the `<= 2,000`-token `stdlib-index`.
* **When:** The agent submits a `K <= 4` patch against `@fn:k` handles after a concurrent edit modifies a callee signature on disk.
* **Then:** `srx-sn cas-patch` loads the prior lease in `O(1)` by canonical `path_hash`, exits `2` on 5-tuple mismatch, recovers cleanly on error, scrubs secret values in JSONL (`K-INV-12`), and emits a hash-free refreshed handle with `requires_human_approval: true` when signatures or contracts weaken.

### CUJ 2: Compiler Engineer Runs Supplemental `G0` and `G2` Evaluation

* **Given:** The team closed Phase 0 defects (note: `t-v01-yield-hoisting` is already `status = "done"` in [t-v01-yield-hoisting.md](../plan/tasks/t-v01-yield-hoisting.md)), replaced dead-parameter probe stubs, and installed pinned `anomalyco/blood` (or runs on CI without it).
* **When:** The engineer executes `G0` first (`<= 2` weeks), then runs `crates/srx-sn/bench/blood/eval.yaml` on a local GPU runner.
* **Then:** Missing hardware or Blood binaries cause exit `0` with an `unmeasured` notice. Complete runs log Shulni `-O2` versus C11 `-O2` parity (`<= 10%` median overhead), Blood `-O3` reference timing, `10k LOC` `Check Tier 0` `p99 <= 100 ms`, `RP2350` SRAM `<= 256 KiB` (Blood: `N/A`), and `G2` results with `T-21`–`T-25` reported separately. Protected ledgers remain byte-identical.

### CUJ 3: Embedded Engineer Verifies `RP2350` Static SRAM and Zero-Heap Rules

* **Given:** A freestanding dual-core (`Core 0` / `Core 1`) `.sn` module or package targeting `RP2350` (`520 KiB` total SRAM; `24 KiB` reserved `CryptoArena`; `<= 256 KiB` static budget).
* **When:** The engineer runs `srx-sn check --profile rp2350` (or `pkg-check --profile rp2350`), `srx-sn budget`, and `arm-none-eabi-gcc -std=c11 -ffreestanding -fstack-usage`.
* **Then:** `! {Alloc}` fails at compile time (`SN-MEM-03`), and `Aes256GcmSivHostOnly` fails under `sn-base::crypto` (`G17.4`). Authoritative post-link ELF/`.su`/`.stack_sizes` sums (`core0` + `core1` + shared `SpscRing` + `.data`/`.bss` + dual ISR reserves + `24 KiB` `CryptoArena`) stay `<= 256 KiB` with zero `malloc`/`free`/`sbrk` symbols in `nm`.

### CUJ 4: `v0.3.0` Host Runtime Isolates Shulni and Blood `wasm32` Guests

* **Given:** A host `wasmtime` runtime with Cedar policy, an external `-fno-lto` PQC archive, a Shulni `Backend Tier 2` (`WASI 0.3`) guest, and an untrusted `anomalyco/blood` `wasm32` guest.
* **When:** The Shulni guest sends a bounded payload to the Blood guest and invokes a host PQC signature.
* **Then:** Payloads copy through host-mediated `WIT` calls (streaming chunks when over `cabi_realloc` cap) with zero shared linear memory. Both guests run under preset `fuel`, `epoch_interruption`, `StoreLimits`, and cumulative allocation limits. Zero plaintext `Secret<T>` bytes enter either guest; per-instance opaque `u64` handles gate rate-limited host PQC calls.

---

## 7. Technical Plan (Architecture)

Four decoupled phases enforce Shulni's permanent invariants (`RP2350 <= 256 KiB`, zero `LLVM` on `Backend Tier 1`, 3-Stratum memory, and `SN-INV-01` PQC opacity):

```mermaid
flowchart LR
    P0["Phase 0: v0.1.0 Defect Closure (cas, ir, c11, pkg, guide)"] --> P1["Phase 1: G0 (<= 2 wk) then Supplemental G2"]
    P1 -->|"Phase 1 data supports adoption"| P2["Phase 2: v0.2.0 Pull Cards and InlineStr(N) / InlineBuf(T, N)"]
    P1 -->|"Independent track"| P3["Phase 3: v0.3.0 Backend Tier 2 (WASI 0.3) and Blood WIT"]
    Inv["Permanent Invariants: RP2350, Zero LLVM Tier 1, Handle(T), SN-INV-01"] -.-> P0
    Inv -.-> P1
    Inv -.-> P2
    Inv -.-> P3
```

### Adopt-vs-Diverge Architecture Matrix

Row 5 splits into **5a** (open `needs`/`fails`) and **5b** (`@derive` codegen) because their dispatch, IR, and security impacts differ.

| ID | `anomalyco/blood` Mechanism | Shulni Owner | Decision | Milestone | Gate | Architecture Contract |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1** | Offline guide cards (`blood guide`) | `crates/srx-sn/src/guide.rs` | **Adapt** (pull-only, export-checked) | `v0.1.0` parity test; `v0.2.0` CLI pull | `G2`, `G15` | Check `STDLIB_INDEX_YAML` (`<= 2,000` tokens) and `CRYPTO_INDEX_YAML` (`<= 260` tokens) against live `crates/sn-base` and `crates/sn-sys` exports. Add pull-only `srx-sn guide <topic>` (`<= 400` tokens/card) in `v0.2.0` without expanding default push context. |
| **2** | Definition-addressed incremental store | `crates/srx-sn/src/cas.rs`, `ir.rs` | **Adapt** (derived cache only if `G1` needs it) | `v0.1.0` hash fix; `v0.2.0` cache | `G1`, `G15` | **Diverge** on content-addressed source database (`SN-AF-011`). Plain-text `.sn` in Git remains authoritative. Separate mutable lease slots (`target/sn-cache/leases/`) from optional immutable IR cache (`target/sn-cache/ir/`). |
| **3** | Bounded refinement types (zero-SMT `Check Tier 0`) | `frontend.rs`, `ir.rs`, `c11.rs` | **Defer** (types); **Fix silent drop now** | `v0.1.0` traps; `v0.2.0+` intervals | `G1`, `G2`, `G9` | Do not add type-position refinement syntax. Phase 0 lowers pure, non-secret `requires`/`ensures` to deterministic `sn_trap()` checks (Q1). Future `O(AST)` intervals stay zero-SMT (`SN-AF-012`) and do not inspect `Secret<T>`. |
| **4** | Lexical ownership and zero-RC inline layouts (`23 B` `str`, `buf<T>`) | [memory.md](../specs/memory.md), `sn-base` | **Diverge** on `Str`; **Adapt** opt-in types | `v0.2.0` (`t-v02-sn-stdlib`) | `G5`, `G16` | Keep `16 B` `srx_slice_t` unchanged on `ModuleSeam` (`SRX_ABI_VERSION = 1u`) and retain Stratum 3 `Handle<T>`. Add generic-only, zero-heap `InlineStr<N>` and `InlineBuf<T, N>` (Q2) returning `Result<_, CapacityError>`. Ban `Secret<T>` inline (`SN-MEM-04`). |
| **5a** | Open user-defined `needs` / `fails` services | `ir.rs`, [ADR-0003](../adr/0003-effects-dispatch.md) | **Diverge / Reject** (core kernel) | Permanent on `RP2350`; host dispatch eval `v0.3.0+` | `G11`, `G12`, `G17.6` | Keep closed `EffectSet(u16)` (`8` active bits, `8` reserved: `Alloc`, `BlockFfi`, `Entropy`, `Io`, `PqcKem`, `PqcSign`, `Task`, `Timer`). Use `Result<T, E>` (no `fails` channel, `SN-AF-005`) and monomorphized capability structs. |
| **5b** | Compile-time `@derive` codegen | `frontend.rs`, `SN-AF-004` | **Diverge / Reject** (macros) | Future only if `G2` warrants | `G2`, `G15`, `G17.6` | Keep the ban on procedural macros (`SN-P12`). Plain-text Git source avoids hidden effects, allocations, and `SN-INV-01` leaks (`Secret<T>` opacity). |

### Phase 0 (`v0.1.0`) Defect-Closure Summary

Phase 0 fixes verified defects across both single-file and package pipelines (`pkg.rs` is already shipped; [t-v02-modules.md](../plan/tasks/t-v02-modules.md) is `done`, and [t-v01-yield-hoisting.md](../plan/tasks/t-v01-yield-hoisting.md) already closes `SN-DEF-003`):

| Area | Verified Gap | Owner | Architectural Contract |
| :--- | :--- | :--- | :--- |
| **`edit-CAS` leases** | CLI ignores `--cache-dir`, content-keyed filenames break stale lookup, temp-path collision, non-atomic rollback, no `flock` | `cas.rs`, `main.rs` | Key leases by canonical `path_hash` under `target/sn-cache/leases/` with advisory lock (`flock`). Merge same-file spans in descending offset order (reject overlaps). Report real `@fn:k` handles in both `check` and `pkg-check`. |
| **Diagnostics scrubbing** | `format_diagnostic_jsonl` skips `K-INV-12`; prefix list wipes whole messages | `cas.rs`, `c11.rs`, `inspect.rs` | Apply span-level redaction (not full-message wipe) on JSONL diagnostics. Document fixed-prefix limits explicitly. |
| **Derived IR cache** | `Span` pollutes `body_hash`; `dep_env_hash` hashes names only; `.yaml`-only cap leaks files | `ir.rs`, `cas.rs` | Strip `Span` before hashing; hash transitive callee and type layouts. Measure `10k LOC` warm time first; if persistence is needed, store `scc_summaries` in separate `target/sn-cache/ir/` counted in the `50 MiB` cap (including stale `.tmp.*`). |
| **Target profiles & `pkg.rs`** | No `--profile rp2350`; package commands bypass profile gates | `ir.rs`, `pkg.rs`, `main.rs` | Route single-file and package commands through one `CompileConfig` mirroring `sn-base::TargetProfile`. Reject `! {Alloc}` (`SN-MEM-03`) and `Aes256GcmSivHostOnly` (`G17.4`) on `RP2350`; include `sn.lock` digest in package cache keys. |
| **Contracts (`Q1`)** | Parsed `requires`/`ensures` drop silently | `ir.rs`, `c11.rs`, `cas.rs` | Type-check pure, non-secret predicates, include in hashes, mark contract weakening `requires_human_approval: true`, and trap via one `__sn_ret` epilogue. |
| **Opacity & dispatch** | Incomplete `Secret<T>` taint; substring lock checks; denylist C11 scan | `ir.rs`, `c11.rs` | Track `Secret<T>` and lock guards recursively by type. Invert `G17.3` crypto exclusion to an IR/object-symbol (`nm`) allowlist, keeping the 4-token scan as defense-in-depth. |
| **Lowering & SRAM** | Silent `U64`/`"0u"` fallbacks; single-core flat SRAM sum; pure recursion allowed | `c11.rs`, `inspect.rs` | Reject unknown types, misplaced `?`, and mismatched error payloads at compile time. Reject unannotated pure recursion on `RP2350`. Mark `budget` advisory behind post-link `core0` + `core1` + `SpscRing` + `.data`/`.bss` + dual ISR + `24 KiB` `CryptoArena` sums. |
| **Guide & tokenizer** | Duplicated crypto block; missing `sn-base`/`sn-sys` exports; heuristic tokens | `guide.rs`, `bench/blood/` | Compose `CRYPTO_INDEX_YAML` from one source; add a pure-`std` pub-export parity test covering `sn-base` and `sn-sys` (documenting `aead`/`vault` exclusion rule for Stage 1 C11). Run exact `qwen2.5-coder` BPE counting out-of-process in the Phase 1 harness. |

### Phase 1 (`G0` / `G2`) Supplemental Benchmark Architecture

Keep `.srx/gates.yaml` (`18 + 7`), `.srx/c11-toolchains.yaml` (`6`), and `crates/srx-sn/bench/llm/tasks.yaml` (`30` tasks) frozen. Place supplemental Blood files under `crates/srx-sn/bench/blood/`.

* **`G0` hardware check (`<= 2` weeks, decoupled from `G2` GPU runs):**
  * Replace dead-parameter stubs in `probes/blood/main.sn` and `probes/rp2350/main.sn` with looping workloads matching existing `probes/blood/baseline.c` (`100,000` rounds across 3 handlers) and `probes/rp2350/spsc_harness.c`.
  * *ARM64 effect overhead:* Run `>= 10,000` warm iterations (`p50`/`p95`/`p99` and cycles) comparing Shulni `-std=c11 -O2` versus hand-written C11 `-std=c11 -O2` (`<= 10%` median overhead). Log Blood `-O3` (`--lto=thin` separately) as reference only, not as optimizer-parity evidence.
  * *`RP2350` SRAM (`G5`, `G17.4`):* Sum post-link ELF/`.su`/`.stack_sizes` totals (`<= 256 KiB`, zero `malloc`/`free`/`sbrk` in `nm`). Record Blood as `N/A`.
  * *`Check Tier 0` (`G1`):* Time a `10k LOC` fixture (`p99 <= 100 ms`, zero SMT). Verify Merkle invalidation and exit `2` on stale `@fn:k`.
  * *CI fallback:* Exit `0` with an `unmeasured` notice when Blood, ARM64, or `RP2350` hardware is absent. Log exact SHAs, compiler flags, SoC/OS metadata, and toolchain digests.
* **`G2` supplemental local-LLM evaluation (`crates/srx-sn/bench/blood/eval.yaml`):**
  * Implement executable runners for `tasks.yaml` verifier labels first. Reference `T-01`–`T-30` by ID (zero duplication) and add only delta tasks plus Blood arm bindings. Map legacy `tasks.yaml` key `shulini_minimal` explicitly.
  * Defer `T-12` (contracts), `T-15` (CLI `edit-CAS`), and `T-26`–`T-30` (`.sn` stdlib) explicitly if executed before `t-v02-sn-stdlib`.
  * Budget local GPU wall-clock hours explicitly before launching (`30`–`50` tasks × `N >= 3` seeds × `2` models × `5` arms; cluster-bootstrap 95% confidence intervals over tasks, not seeds). Run a pre-registered syntax/grammar/tokenizer validity screen before full seeds.
  * Compare `raw_rust`, `constrained_rust`, `shulni_minimal` (`shulini_minimal`), `shulni_with_guide_pull`, and `blood_with_guide` under equal real-BPE limits (`<= 2,000` push index, `<= 4,000` per turn, `<= 3` repair turns). Report `T-21`–`T-25` (`pqc_opacity`) separately.
  * *Revision trigger:* Open a scoped RFC for one mechanism only if `blood_with_guide` beats **`shulni_with_guide_pull`** (not guide-less `shulni_minimal`) by `>= 10` percentage points (non-overlapping task-clustered 95% confidence interval).

### Phase 2 (`v0.2.0`) Gated Tooling and Value Types

* **Pull-only `srx-sn guide <topic>`:** Slice single-source metadata (`<= 400` tokens/card, one-line runnable example, fuzzy match on unknown topic) without injecting cards into default prompts.
* **Generic-only inline value types (Q2):** Add `InlineStr<N>` and `InlineBuf<T, N>` inside `.sn`-native `sn-base` (`t-v02-sn-stdlib`) with explicit `N`, zero heap fallback (`Result<_, CapacityError>`), `SN-MEM-04` `Secret<T>` rejection, and an `RP2350` max-`N` / monomorphization lint. Leave `16 B` `srx_slice_t` unchanged on `ModuleSeam` (`G16`).

### Phase 3 (`v0.3.0`) `wasm32` / `WIT` Isolation Boundary

Executable `wasm32` interoperability ships with `sn-emit-wasm` (`Backend Tier 2`, `t-v03-wasm-backend`, `G10`), not in `v0.1.0`–`v0.2.0`. Preliminary compilation checks use `clang --target=wasm32-wasip2` (`WASI 0.2` preview) over `Backend Tier 1` C11.

```mermaid
flowchart LR
    Host["Host wasmtime Runtime (Cedar, StoreLimits, fuel, epoch, realloc)"]
    Pqc["Host -fno-lto PQC Archive (Constant-Time, Rate-Limited)"]
    SnGuest["Shulni Guest (Backend Tier 2: wasm32 / WASI 0.3)"]
    BlGuest["Blood Guest (anomalyco/blood wasm32 via wasm-ld)"]

    Host -->|"WIT imports (Io, Timer, Task, Entropy)"| SnGuest
    Host -->|"WIT imports (deny-by-default)"| BlGuest
    Host -->|"Per-instance opaque u64 handles (zero Secret bytes)"| Pqc
    SnGuest -->|"WIT send (no shared memory)"| Host
    Host -->|"WIT copy or chunked stream"| BlGuest
```

* **Host-tier presets and caps (Q3):** Define two presets in [specs/wasm.md](../specs/wasm.md): `sbc-tight` (for `512 MiB` SBC `<= 32 MiB` idle `VmRSS`) and `desktop-cli` (for larger Blood CLI guests such as `bgrep` and `bjq`). Enforce `fuel`, cooperative `epoch_interruption` deadline (`N × quantum`), `StoreLimits` (linear memory and tables), cumulative per-invocation `cabi_realloc` limits with store reset policy, and chunked streaming (`64–256 KiB` frames) for payloads larger than the realloc cap. Finalize numbers during `v0.3.0` profiling on Pi Zero 2 W and desktop targets.
* **Memory and secret isolation:** Zero shared linear memory between guests. Marshal `srx_slice_t` and Blood inline `str`/`buf<T>` via canonical `WIT` `(ptr, len)` copies. Zero plaintext `Secret<T>` bytes enter either guest. Use per-instance opaque `u64` handle tables (never global raw IDs) and rate-limit host PQC calls (`wasmtime` `fuel` does not hide wall-clock timing).
* **`TrapKind` and `G10` scope:** Reconcile [specs/wasm.md](../specs/wasm.md) `TrapKind` names with [crates/sn-base/src/math.rs](../crates/sn-base/src/math.rs) (`AddOverflow`, `SubUnderflow`, `MulOverflow`, `DivByZero`, `DivOverflow`, adding `ShiftRange` and `Bounds` as a SemVer-breaking change because `TrapKind` lacks `#[non_exhaustive]`). Run `G10` (`>= 10,000` differential fuzz programs) only between Shulni `Backend Tier 1` and `Backend Tier 2`; test Blood via `WIT` fixtures only.

---

## 8. Alternatives Considered

### Alternative A: Freeze `v0.1.0`–`v0.2.0` Grammar Now and Copy Blood Syntax

* **Pros:** Matches `anomalyco/blood` ergonomics (`needs`/`fails`, `@derive`, SSO `str`) without inventing separate syntax.
* **Cons:** Breaks `RP2350` zero-heap determinism (`SN-MEM-03`), inflates static `Frame_<fn>` sizes (`G11`), duplicates `Result<T, E>`, hides effects and `Secret<T>` leaks in `@derive` (`SN-INV-01`, `SN-AF-004`), and breaks `16 B` `srx_slice_t` (`G16`).
* **Reason for Rejection:** Violates Shulni's permanent invariants (`RP2350`, ISO C11, `SN-INV-01`) and `SN-P06` before `G0`/`G2` data exists.

### Alternative B: Replace Shulni Core with `anomalyco/blood`

* **Pros:** Uses a self-hosting `MIT` compiler with refinement types, `@derive`, `LLVM` `-O3`, and shipped CLI tools (`bgrep`, `bfd`, `bdu`, `bjq`, `bawk`).
* **Cons:** Requires `LLVM`/`Clang` host toolchains, lacks an `RP2350` no-MMU target (`<= 256 KiB` SRAM), lacks Stratum 3 `Handle<T>` (`SlabPool`), and lacks compiler-enforced `SN-INV-01` PQC opacity and `-fno-lto` archive isolation.
* **Reason for Rejection:** Cannot satisfy `RP2350`, zero-`LLVM` `Backend Tier 1`, or `SN-INV-01` security invariants.

### Alternative C: Defer All `anomalyco/blood` Study Until After `v1.0.0`

* **Pros:** Removes comparison work from the `v0.1.0`–`v0.2.0` schedule.
* **Cons:** Leaves `G0` dossier claims `Unmeasured` (`SN-DEF-007`), skips pull-card and cache improvements, and delays closing verified `v0.0.1` compiler defects.
* **Reason for Rejection:** Phase 0 bugfixes and a 2-week `G0` spike close concrete defects without blocking `Prangri` (`v0.2.0`).

### Alternative D: Bundle Full `blood guide` Prose Inside `STDLIB_INDEX_YAML`

* **Pros:** Avoids extra pull tool-call roundtrips during `7B`–`14B` agent loops.
* **Cons:** Exceeds the `G15` `<= 2,000`-token push ceiling and consumes the `4,000`-token turn budget (`T-20` already uses `2,700` prompt tokens).
* **Reason for Rejection:** Violates `G15` KV-cache limits; pull-only `<= 400`-token cards preserve default headroom.

### Alternative E: Embed an SMT Solver (`z3-sys`) for Refinement Types

* **Pros:** Proves broader arithmetic and bounds predicates statically without runtime traps.
* **Cons:** Violates `SN-AF-012` / `V-SN-02` (bans `z3-sys`), breaks deterministic `Check Tier 0` latency (`p99 <= 100 ms`), and produces solver-dependent errors that degrade `7B`–`14B` repair accuracy.
* **Reason for Rejection:** Deterministic `sn_trap()` checks (Q1) and future `O(AST)` intervals keep `Check Tier 0` predictable and SMT-free.

### Alternative F: Add Blood as a Fourth Arm Inside `crates/srx-sn/bench/llm/tasks.yaml`

* **Pros:** Keeps all benchmark arms in one manifest file.
* **Cons:** Alters the protected `30`-task manifest (`AGENTS.md` §2 protects count `30`; `tasks.yaml` defines the `3` arms) and couples pre-`1.0` Blood changes to Shulni's core `G2` ledger.
* **Reason for Rejection:** Keeps protected ledgers frozen; supplemental comparisons use `crates/srx-sn/bench/blood/eval.yaml`.

### Alternative G: Phase 0 `CONTRACT_UNCHECKED` Error or Constant Solver for `requires`/`ensures`

* **Pros:** `CONTRACT_UNCHECKED` adds zero runtime branches on `RP2350`; a constant solver clears literal checks statically.
* **Cons:** `CONTRACT_UNCHECKED` breaks `T-12` (`contract_parse_check`); a Phase 0 constant solver expands compiler scope before `G0`/`G2`.
* **Reason for Rejection:** Pure, non-secret `requires`/`ensures` lowered through one `__sn_ret` epilogue trap closes silent dropping with minimal code (Q1).

### Alternative H: Default `ShortStr = InlineStr<23>` or `InlineStr<31>` Alias

* **Pros:** Mirrors Blood's `23 B` inline string without repeating capacity `N`.
* **Cons:** `24 B` (`InlineStr<23>`) is 50% larger than `16 B` `srx_slice_t`, and `32 B` doubles it, risking `RP2350` frame bloat or label truncation without data.
* **Reason for Rejection:** Generic-only `InlineStr<N>` and `InlineBuf<T, N>` keep capacities explicit until `Prangri` profiles real label sizes (Q2).

### Alternative I: Flat `16 MiB` or `1 MiB` Single `wasmtime` Limit

* **Pros:** One numeric table simplifies `specs/wasm.md`.
* **Cons:** Two `16 MiB` guests reserve `32 MiB` linear memory on a `512 MiB` SBC (`<= 32 MiB` idle `VmRSS`), while `1 MiB` breaks CLI guests (`bgrep`/`bjq`). Unset caps risk shipping an unconfigured host.
* **Reason for Rejection:** Named `sbc-tight` and `desktop-cli` presets with chunked streaming handle both hardware tiers (Q3).

---

## 9. Risks and Mitigations

| Risk | Impact | Mitigation |
| :--- | :--- | :--- |
| **Upstream `anomalyco/blood` pre-`1.0` churn** | Breaks reproducibility of `G0`/`G2` results | Pin one commit SHA and `MIT` receipt under `crates/srx-sn/bench/blood/README.md` (Q4); never vendor Blood source. |
| **Phase 0 scope stalls `Prangri` (`v0.2.0`)** | Delays `t-v02-sn-stdlib` and `10` `pn-*` crates | Split P0 compiler bugfixes into standalone `plan/tasks/` items; decouple `G0` (`<= 2` weeks) from `G2` GPU runs and `v0.3.0` `wasm32`. |
| **Zero-dependency `srx-sn` breach by BPE tokenizer** | Violates `specs/sn.md` §1 pure-`std` rule | Keep a conservative heuristic inside `srx-sn`; run exact `qwen2.5-coder` BPE counting out-of-process inside `crates/srx-sn/bench/blood/`. |
| **`InlineStr<N>` / `InlineBuf<T, N>` monomorphization bloat** | Exceeds `256 KiB` `RP2350` SRAM or Flash | Add an `RP2350` max-`N` lint and verify post-link ELF/`.su`/`.stack_sizes` totals across both cores. |
| **`llguidance` grammar asymmetry and timeout skew** | Biases `G2` latency and `pass@1` comparisons | Log mask compile/step latency (`p95 <= 50 ms`) and timeout counts across all arms separately. |
| **Multi-file `edit-CAS` crash mid-rollback** | Leaves torn workspace after `SIGKILL` or disk-full | Serialize with `flock`, merge same-file spans in memory once, write per-file temporary file + `rename`, and maintain a backup/crash-recovery journal. |
| **Global `u64` PQC handles or guest flooding** | Cross-guest handle probing or constant-time DoS | Mandate per-instance opaque handle tables, Cedar authorization checks, and PQC call rate limits in [specs/wasm.md](../specs/wasm.md). |
| **Cache eviction bypass (`.yaml`-only scan)** | Exceeds `50 MiB` `target/sn-cache/` cap | Count all files under `target/sn-cache/leases/` and `target/sn-cache/ir/` including stale `.tmp.*` files. |

---

## 10. Non-Functional Requirements

* **Security and Privacy (`SN-INV-01`, `K-INV-12`, `G17.3`, `G17.6`):** Reject `Secret<T>` inside `requires`/`ensures`, `InlineStr<N>`, `InlineBuf<T, N>`, `ConstDecl`, untagged `ExternDecl`, and `MethodCall`. Redact secret spans in JSONL diagnostics. Enforce crypto exclusion via IR/object-symbol (`nm`) allowlists. Keep plaintext `Secret<T>` bytes out of `wasm32` guests.
* **Performance and Budgets (`G1`, `G5`, `G15`):** `Check Tier 0` warm check on `10k LOC` `p99 <= 100 ms` (zero SMT). `RP2350` post-link SRAM `<= 256 KiB` (zero heap). Derived cache `<= 50 MiB` total. `STDLIB_INDEX_YAML <= 2,000` tokens (including `CRYPTO_INDEX_YAML <= 260` tokens), pull cards `<= 400` tokens each, turn prompt `<= 4,000` tokens cumulative per turn.
* **Rollout and Rollback:** Cache schema bumps (`1 -> 2`) treat older entries as safe misses (Git `.sn` stays authoritative). Missing Blood/hardware triggers exit `0` with `unmeasured`. Phase 2 additions revert without changing `SRX_ABI_VERSION = 1u`.

---

## 11. Additional Resources

* [dossiers/blood/README.md](../dossiers/blood/README.md)
* [specs/sn.md](../specs/sn.md)
* [specs/memory.md](../specs/memory.md)
* [specs/wasm.md](../specs/wasm.md)
* [adr/0001-stage1-c11.md](../adr/0001-stage1-c11.md)
* [adr/0002-memory-model.md](../adr/0002-memory-model.md)
* [adr/0003-effects-dispatch.md](../adr/0003-effects-dispatch.md)
* [DEFERRED.md](../DEFERRED.md)
* [design/roadmap.md](./roadmap.md)
* [.srx/gates.yaml](../.srx/gates.yaml)
* [plan/tasks/t-v01-yield-hoisting.md](../plan/tasks/t-v01-yield-hoisting.md)
* [plan/tasks/t-v02-modules.md](../plan/tasks/t-v02-modules.md)

---

## 12. Future Improvements

* **Bounded `O(AST)` interval propagation (`v0.2.0+`):** Discharge provable bounds and divisor `requires`/`ensures` checks statically after Phase 0 stabilizes.
* **Selective `.sn` test reruns (`v0.2.0+`):** Activate reverse-`dep_edges` skipping after a native `.sn` test runner ships (always re-run impure `extern fn` tests).
* **`srx-sn gen` plain-text templates (`v0.2.0+`):** Evaluate only if `G2` shows boilerplate reducing `pass@1` by `>= 10` percentage points (`blood_with_guide` versus `shulni_with_guide_pull`).

---

## Detailed Implementation Plan

Protected files left **unmodified**: `.srx/gates.yaml` (`18 + 7`), `.srx/c11-toolchains.yaml` (`6`), `crates/srx-sn/bench/llm/tasks.yaml` (`30`), and `brand/themes/shulni.toml`. Note: `t-v01-yield-hoisting` (`SN-DEF-003`) and `t-v02-modules` (`crates/srx-sn/src/pkg.rs`) are already `status = "done"` on `HEAD`.

### Target Files to Create/Modify

#### 1. `crates/srx-sn/src/cas.rs` (Modify — Phase 0)

* **Type / Scope:** Pure Rust `std` `edit-CAS` lease store and JSONL encoder.
* **Proposed Changes:**
  * Increment `Sidecar.schema_version` from `1` to `2` with safe miss/rebuild on older versions.
  * Split `target/sn-cache/leases/` (mutable sidecars keyed by `(prompt_epoch, sha256(path))` storing `hash_alg: "sha256"` and `file_hash` inside) from optional `target/sn-cache/ir/` (immutable content-addressed `scc_summaries`). Retain the last `N` prompt epochs.
  * Add advisory locking (`flock`) around `apply_batch_patch`, accept a per-file map of `Sidecar` records, reject overlapping spans in one file, sort same-file splice ops in descending byte-offset order, merge in memory once, write unique temp path (`sn.tmp.<pid>.<op_idx>`) + `rename`, and add crash-recovery journal notes.
  * Count all files under `target/sn-cache/` (including `ir/` entries and stale `.tmp.*`) inside `enforce_cache_cap` (`50 MiB`).
  * Apply span-level `K-INV-12` secret redaction inside `format_diagnostic_jsonl` and accept the failing function's actual `@fn:k` handle.

#### 2. `crates/srx-sn/src/main.rs` and `crates/srx-sn/src/pkg.rs` (Modify — Phases 0 & 2)

* **Type / Scope:** Pure Rust `std` CLI dispatcher and shipped multi-file package pipeline.
* **Proposed Changes:**
  * Load persisted leases from `--cache-dir` in `cmd_cas_patch` (exit `2` on stale 5-tuple) instead of rebuilding from live disk files.
  * Pass actual `@fn:k` handles to `format_diagnostic_jsonl` in both `cmd_check` and `cmd_pkg_check`.
  * Route `check`, `emit-c11`, `cas-index`, `cas-patch`, `pkg-check`, `pkg-emit-c11`, and `budget` through one shared `CompileConfig` accepting `--profile host|rp2350` (default `host`). Include `sn.lock` digest in package cache keys.
  * (Phase 2, gated on `G2`) Add `srx-sn guide <topic>` returning one `<= 400`-token card from `guide.rs`.

#### 3. `crates/srx-sn/src/ir.rs` (Modify — Phase 0)

* **Type / Scope:** Pure Rust `std` typed SSA IR and static checker.
* **Proposed Changes:**
  * Strip `Span` fields before hashing `body_hash`; clarify in spec that comment edits preserve `body_hash` while invalidating whole-file `file_hash` leases.
  * Hash transitive callee `sig_hash`, `inferred_effects`, `frame_bytes`, and referenced `struct`/`enum`/`const`/`extern` layout hashes in `dep_env_hash`; include `is_pub`, `is_crypto_leaf`, param names, `contracts`, and `inferred_effects` in `sig_text`.
  * Mirror `sn-base::TargetProfile` (`Host`, `Rp2350`) with a parity test; reject `! {Alloc}` (`SN-MEM-03`), `Aes256GcmSivHostOnly` (`G17.4`), and unannotated pure recursion on `Rp2350`.
  * Add `contracts: Vec<ContractIr>` to `FnIr`, validate pure/non-secret predicates, mark contract weakening `requires_human_approval: true` in `edit-CAS`, and include contracts in hashes (Q1).
  * Replace incomplete `expr_is_secret`, `MethodCall`, `ConstDecl`, and `ExternDecl` skips with recursive type-indexed `Secret<T>` taint tracking. Replace substring lock matching with type-level guard tracking inside `check_nested_stmts`.
  * Add basic expression, assignment, call-arity, return, and match-exhaustiveness checks so invalid inputs fail in `ir.rs`.

#### 4. `crates/srx-sn/src/c11.rs` (Modify — Phase 0)

* **Type / Scope:** Pure Rust `std` strict ISO C11 emitter (`Backend Tier 1`).
* **Proposed Changes:**
  * Emit `requires` checks at entry and `ensures` checks once through one `__sn_ret` epilogue binding (Q1).
  * Remove silent `IrTy::U64`/`"0u"` fallbacks, reject misplaced `?`, and reject mismatched error payloads instead of zero-initializing via `coerce_value`.
  * Invert `G17.3` crypto exclusion to an IR/object-symbol (`nm`) allowlist of declared non-crypto ABI helpers, retaining the 4-token text scan as defense-in-depth. Guard freestanding `<string.h>` usage for `RP2350`.

#### 5. `crates/srx-sn/src/inspect.rs` (Modify — Phase 0)

* **Type / Scope:** Pure Rust `std` graph, budget, and fix-plan reporter.
* **Proposed Changes:**
  * Update `compute_corpus_budget` to sum `core0` + `core1` peak call graphs + shared `SpscRing` + static `.data`/`.bss` + dual ISR reserves + `24 KiB` `CryptoArena` against `<= 256 KiB` SRAM, marking output advisory behind post-link ELF/`.su`/`.stack_sizes` sums.
  * Add `scc_summaries` hit/miss counters when disk IR caching is enabled.

#### 6. `crates/srx-sn/src/guide.rs` (Modify — Phases 0 & 2)

* **Type / Scope:** Pure Rust `std` stdlib index and `llguidance` EBNF exporter.
* **Proposed Changes:**
  * Compose `CRYPTO_INDEX_YAML` from one source array (removing the duplicate block inside `STDLIB_INDEX_YAML`).
  * Synchronize `sn-base` and `sn-sys` exports (`I8`, `I16`, `Str`, `Option<T>`, `Result<T, E>`, `trap_*_i64`, `SRX_ABI_VERSION`, `TrapKind`, `digest`, `sha3`) and document why `aead` and `vault` (`McuStaticVault`) remain excluded from Stage 1 C11 (`ADR-0001`).
  * Rename `pure` effect group to `non_yielding` and align `break_stmt`/`continue_stmt` with `frontend.rs`.
  * Keep a conservative upper-bound token estimator inside pure-`std` `srx-sn`; keep exact `qwen2.5-coder` BPE counting out-of-process in `crates/srx-sn/bench/blood/`.

#### 7. `crates/srx-sn/probes/blood/main.sn` and `baseline.c` (Modify — Phase 1)

* **Type / Scope:** `G0` ARM64 effect-overhead probe and existing ISO C11 baseline (`100,000` rounds across 3 handlers).
* **Proposed Changes:**
  * Replace the dead `rounds` stub in `main.sn` with a looping workload matching `srx_blood_baseline_run`.
  * Add `#ifdef SRX_BLOOD_BENCH` warm timing (`>= 10,000` iterations, `p50`/`p95`/`p99` and cycles) without altering default checksum assertions.

#### 8. `crates/srx-sn/probes/rp2350/main.sn` and `spsc_harness.c` (Modify — Phase 1)

* **Type / Scope:** `G5` `RP2350` dual-core SRAM and `SPSC` probe.
* **Proposed Changes:**
  * Loop `core1_drain` up to `limit` items instead of popping once.
  * Add `-fstack-usage` and linker-map accounting scripts summing both cores, `SpscRing`, `.data`/`.bss`, dual ISR reserves, and `24 KiB` `CryptoArena` `<= 256 KiB` with zero `malloc`/`free`/`sbrk` in `nm`.

#### 9. `crates/srx-sn/bench/blood/` (`README.md`, `main.blood`, `eval.yaml`, `verify.py`, `tokenize_bpe.py`, `fixtures/`) (Create — Phase 1)

* **Type / Scope:** Supplemental `G0`/`G2` harness outside protected `tasks.yaml` and `.srx/gates.yaml`.
* **Proposed Changes:**
  * `README.md`: Pin `anomalyco/blood` commit SHA + `MIT` receipt (Q4), hardware/SoC metadata, GPU-hour cap, and clean exit `0` (`unmeasured`) skip rule.
  * `main.blood`: Equivalent workload to `probes/blood/main.sn` timed at `-O3` (`--lto=thin` logged separately).
  * `eval.yaml`: Reference `tasks.yaml` IDs `T-01`–`T-30` read-only, define delta tasks + novel-API recall controls + explicit `shulini_minimal` mapping + Blood arm grammar bindings.
  * `verify.py`: Executable verifier runners for `tasks.yaml` labels (`abi_size_offset`, `sn_ir_02_pass`, `sn_ir_03_pass`, `contract_parse_check`, `cas_stale_reject`, `spsc_lossless`, etc.).
  * `tokenize_bpe.py`: Out-of-process exact `qwen2.5-coder` BPE token counter emitting checked budget receipts.
  * `fixtures/`: Reproducible `10k LOC` (`G1`) and `100k LOC` (cache cap) synthetic `.sn` corpora.

#### 10. `crates/srx-sn/tests/conformance.rs` (Modify — Phase 0)

* **Type / Scope:** Rust integration and C11 sanitizer conformance suite.
* **Proposed Changes:**
  * Cover `cas-patch` stale-lease exit `2`, concurrent `flock`, multi-file and same-file splice ordering + overlap rejection, `enforce_cache_cap` counting `ir/` and `.tmp.*`, span-level `K-INV-12` redaction, span-free `body_hash`, transitive `dep_env_hash`, `pkg-check --profile rp2350`, `requires`/`ensures` `__sn_ret` traps + weakening approval flags, recursive `SN-INV-01`, type-level `G12` locks, `nm` crypto allowlist, `sn-base::TargetProfile` parity, and pure-`std` `guide.rs` export parity.

#### 11. `crates/sn-base/src/inline_str.sn` and `inline_buf.sn` (Create — Phase 2)

* **Type / Scope:** `.sn`-native `sn-base` modules (`t-v02-sn-stdlib`).
* **Proposed Changes:**
  * Implement generic-only `InlineStr<N>` and `InlineBuf<T, N>` (Q2) with zero heap fallback (`Result<_, CapacityError>`), `SN-MEM-04` `Secret<T>` rejection, and `RP2350` max-`N` lint. Leave `16 B` `srx_slice_t` unchanged.

#### 12. `design/rfc-blood-matrix.md`, `plan/tasks/`, `specs/sn.md`, `specs/wasm.md`, and `crates/sn-base/src/math.rs` (Modify/Create — Separate Hygiene / Phase 3 PRs)

* **Type / Scope:** Design promotion, task tracking, normative specs, and `TrapKind` alignment.
* **Proposed Changes:**
  * `design/rfc-blood-matrix.md` (Modify): Promote `Status: Draft` → `Active` once Phase 0–1 sign-off finishes.
  * `plan/tasks/t-v01-blood-baseline.md` (Create): Track standalone P0 Phase 0 fixes and Phase 1 `G0`/`G2` runs without changing protected counts.
  * `specs/sn.md` (Modify — separate hygiene PR): Fix `Shulini` → `Shulni`, `Stage 1` → `Backend Tier 1`, `[workspace].exclude` → `[workspace].members`, `srx-xtask`/`srx-docgen` → `sn-xtask`, `file_blake3` → `hash_alg: "sha256"` + `file_hash`, `9`-verb vs. `10`-verb `PqcEngine`, and "sole Wave 0–3 backend" wording.
  * `specs/wasm.md` and `crates/sn-base/src/math.rs` (Modify — Phase 3): Add `sbc-tight`/`desktop-cli` presets, cumulative `cabi_realloc` + chunked streaming rules, per-instance PQC `u64` handle tables + rate limits, and reconcile `TrapKind` (noting SemVer break due to absent `#[non_exhaustive]`).

### Verification Plan

* **Formatting & Linting:** `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
* **Unit & Conformance (Phase 0):** `cargo test --workspace` and `cargo test -p srx-sn --test conformance` (strict ISO C11 `-std=c11 -pedantic-errors -Werror` with UBSan/ASan/MSan/TSan matrix per `G9`).
* **Repo & Site Checks:** `cargo xtask docs check --strict`, `cargo xtask plan check`, `cargo xtask agents check`, `cargo xtask gates check`, `cargo xtask site check`, and `cargo xtask hook pre-commit`.
* **Phase 1 Benchmarks (`G0` / `G2`):**
  * `srx-sn check --profile rp2350 crates/srx-sn/probes/rp2350/main.sn` and post-link ELF/`.su`/`.stack_sizes` sum `<= 256 KiB` (zero `malloc`/`free`/`sbrk` in `nm`).
  * `probes/blood/baseline.c` versus lowered `probes/blood/main.sn` (`-std=c11 -O2`, `>= 10,000` iterations, `<= 10%` median overhead) plus pinned Blood `-O3` reference log.
  * `10k LOC` warm `Check Tier 0` (`p99 <= 100 ms`, zero SMT, cache hit/miss counters).
  * `crates/srx-sn/bench/blood/verify.py` + `tokenize_bpe.py` + `eval.yaml` run (`T-21`–`T-25` reported separately; task-clustered 95% confidence intervals).
* **Phase 3 (`v0.3.0`):** `G10` differential fuzz (`>= 10,000` programs between `Backend Tier 1` and `Backend Tier 2`) plus host-mediated `WIT` interop fixture running Shulni and pinned Blood `wasm32` guests under `sbc-tight` and `desktop-cli` presets.

---

*Drafted with the Elephant-Goldfish Model (EGM)*
