# Shulni vs. `anomalyco/blood`: Pre-Freeze Divergence, Baseline Repair, and Interop Design

*   **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
*   **Version:** `0.0.1`
*   **Status:** Draft
*   **Date:** `2026-12-23`
*   **Standard:** ASD-STE100 Issue 9

--------------------------------------------------------------------------------

## Overview

This document defines an evidence-gated adopt-vs-diverge design between **Shulni (`sn` / `.sn`)** and **`anomalyco/blood`** ahead of Shulni's `v0.1.0`–`v0.2.0` grammar and IR freeze. It separates four independent tracks so none stalls `Prangri` (`v0.2.0`) or breaks protected ledgers:

*   **Stage 0 (`v0.1.0` Baseline Repair):** Close verified compiler, hashing, contract, secret-opacity, and probe defects before measuring performance or LLM accuracy.
*   **Stage 1 (`G0` / `G2` Evidence):** Run a time-boxed `<= 2`-week `G0` hardware check and a supplemental `G2` local `7B`–`14B` benchmark against pinned `anomalyco/blood` without altering `.srx/gates.yaml` or `crates/srx-sn/bench/llm/tasks.yaml`.
*   **Stage 2 (`v0.2.0` Gated Adoption):** Ship only low-risk tooling and explicit library types (`guide` pull cards, repaired derived cache, opt-in zero-heap inline buffers) when Stage 1 data supports them.
*   **Stage 3 (`v0.3.0` `wasm32` / `WIT` Boundary):** Quarantine executable `wasm32` interoperability with `anomalyco/blood` to `v0.3.0` alongside `sn-emit-wasm` (`Backend Tier 2`).

### Disambiguation Contract

| Term | Exact Meaning in This Design |
| :--- | :--- |
| **`anomalyco/blood` vs. `jkindrix/blood`** | Compares Shulni only to `anomalyco/blood` (`MIT`: lexical ownership, zero-RC layouts, `needs`/`fails`, refinement types, `@derive`, definition-addressed store, `LLVM` + `wasm32`), not `jkindrix/blood` (blanket generational references, multiple dispatch). |
| **`Shulni` vs. *Shulini*** | `Shulni` names the product, CLI, specs, and benchmark arms. *Shulini* applies only to Sanskrit etymology and Sharbh filename `adr/0009-shulini.md`. |
| **`Tier` namespaces** | **`Check Tier 0`** = bounded incremental checking (`p99 <= 100 ms`, zero SMT). **`Backend Tier 1/2/3`** = strict ISO C11 / `wasm32` `WASI 0.3` / direct native emitters. **`Stage 1/2a/2b`** = compiler self-hosting bootstrap (`G8`). |
| **`edit-CAS` vs. `content store`** | `edit-CAS` = gitignored `@fn:k` patch lease sidecar (`target/sn-cache/`). `content store` = digest-addressed blobs. |

### Tiered Precedence Rule

1.  **Hard non-negotiables (never yield):** `RP2350` bare-metal floor (`<= 256 KiB` static SRAM, zero heap, zero MMU, zero WASI, `G5`), zero `LLVM` on `Backend Tier 1` (strict ISO C11, `ADR-0001`, `G9`), and compiler-enforced `SN-INV-01` affine `Secret<T>` opacity plus external `-fno-lto` PQC archive seam (`G17.3`, `G17.6`).
2.  **Empirical-yield layer:** Ergonomics, syntax, and tooling yield to `G0` hardware numbers and `G2` local `7B`–`14B` `pass@1` and token measurements, alongside Stratum 3 `Handle<T>` (`SlabPool`) and hash-free `edit-CAS`.

## The Problem

Shulni faces a four-part decision problem before freezing `v0.1.0`–`v0.2.0` syntax and IR:

1.  **Unchecked convergence breaks hard invariants:** Copying `anomalyco/blood` features verbatim — heap-falling `23 B` SSO strings, open `needs`/`fails` services, compile-time `@derive` macros, or a content-addressed source database — breaks `RP2350` zero-heap SRAM limits (`SN-MEM-03`), the `16 B` `ModuleSeam` ABI (`G16`), plain-text Git auditability (`SN-AF-004`, `SN-AF-011`), `G11`/`G12` static dispatch safety, and `SN-INV-01` secret opacity.
2.  **Unchecked divergence leaves value unmeasured:** Refusing every Blood idea without testing ignores real ergonomics in `anomalyco/blood` — pull-only offline `blood guide` cards, fast incremental checks, and zero-RC inline value layouts — while Shulni remains at `v0.0.1` with unmeasured head-to-head numbers (`SN-DEF-007`).
3.  **Live `v0.0.1` defects invalidate any current benchmark:** Direct source review found compiler and harness bugs absent from `DEFERRED.md`. CLI `cas-patch` ignores `--cache-dir` and validates files against themselves. `apply_batch_patch` breaks multi-file and same-file batches and writes raw files without atomic rollback. `ir.rs` hashes `Span` line numbers in `body_hash`, hashes callee names only in `dep_env_hash`, discards `scc_summaries`, drops parsed `requires`/`ensures` silently, and uses shallow `SN-INV-01` and substring-based `G12` checks. Both `probes/blood/main.sn` and `probes/rp2350/main.sn` ignore their loop bounds, and `srx-sn` lacks executable verifiers for `tasks.yaml`. Running `G0` or `G2` before repairing these defects produces invalid measurements.
4.  **Protected ledgers block ad-hoc edits:** `.srx/gates.yaml` (`18 + 7` gates), `.srx/c11-toolchains.yaml` (`6` targets), `crates/srx-sn/bench/llm/tasks.yaml` (`30` tasks across `3` arms), and `brand/themes/shulni.toml` cannot change counts or schemas. Any Blood head-to-head harness must live outside those protected files.

## Goals

*   **G-1 (Baseline honesty before measurement):** Close every verified Stage 0 defect in `srx-sn` (`cas-patch`, `apply_batch_patch`, `K-INV-12` JSONL scrub, span-free Merkle hashes, persisted `scc_summaries`, silent `requires`/`ensures` drop, shallow `SN-INV-01`/`G12` checks, `RP2350` `! {Alloc}` rejection, and peak call-graph SRAM budget accounting) before recording `G0` or `G2` results.
*   **G-2 (Evidence-gated feature policy):** Record an explicit `Adopt` / `Adapt` / `Defer` / `Diverge` status for all six rows (`1`, `2`, `3`, `4`, `5a`, `5b`) so `v0.1.0`–`v0.2.0` work does not stall `Prangri` (`10` `pn-*` crates).
*   **G-3 (Reproducible `G0` parity check within `<= 2` weeks):** Execute looping `probes/blood/main.sn` and `probes/rp2350/main.sn` workloads against a hand-written ISO C11 baseline and a pinned `anomalyco/blood` commit (`ARM64` `-O2` parity check with Blood `-O3` logged separately; `RP2350` `<= 256 KiB` static SRAM with Blood marked `N/A`).
*   **G-4 (Statistically valid supplemental `G2` eval):** Run a companion manifest (`crates/srx-sn/bench/blood/eval.yaml`, `>= 50` tasks × `N >= 5` seeds per `7B` and `14B` model, `<= 4,000` turn tokens measured by the actual model BPE tokenizer, `T-21`–`T-25` PQC opacity reported separately) without changing `tasks.yaml` (`30` tasks).
*   **G-5 (Drift-free `guide.rs` contract):** Sync `STDLIB_INDEX_YAML` and `CRYPTO_INDEX_YAML` to live `sn-base`/`sn-sys` exports inside the existing `<= 2,000`-token push budget, with pull-only leaf cards (`<= 400` tokens each) staged for `v0.2.0` if `G2` supports them.
*   **G-6 (`v0.3.0` `wasm32` isolation contract):** Define host-mediated `WIT` boundaries, zero secret bytes across guest linear memory, and numeric `wasmtime` DoS limits (`fuel`, `epoch_interruption`, `StoreLimits`, `cabi_realloc`) without coupling executable `sn-emit-wasm` work to `v0.1.0`–`v0.2.0`.

## Non-Goals

*   Adding `LLVM` to `Backend Tier 1` or adopting `anomalyco/blood` as Shulni's compiler backend.
*   Replacing plain-text `.sn` files in Git with a content-addressed source database (`SN-AF-011`).
*   Adding compile-time `@derive` macros (`SN-AF-004`), open `needs` dispatch on `RP2350`, redundant `fails` unwinding channels (`SN-AF-005`), hidden heap fallbacks (`SN-MEM-03`), or `z3-sys` SMT solvers inside `Check Tier 0` (`SN-AF-012`).
*   Redefining `16 B` `srx_slice_t` (`SRX_ABI_VERSION = 1u`, `G16`) as a `24 B` inline SSO string.
*   Modifying `.srx/gates.yaml` counts (`18 + 7`), `.srx/c11-toolchains.yaml` counts (`6`), `crates/srx-sn/bench/llm/tasks.yaml` counts (`30`), or `brand/themes/shulni.toml`.
*   Benchmarking or claiming parity with `jkindrix/blood` features (blanket generational references, multiple dispatch).
*   Implementing executable `sn-emit-wasm` (`v0.3.0`) ahead of `v0.2.0` `Prangri` hosting.

## Open Questions

*   **Question 1 (`requires` / `ensures` Stage 0 behavior — Resolved):** Stage 0 checks expression types, rejects effects and `Secret<T>` reads inside predicates, includes contracts in `sig_hash` and `body_hash`, and lowers every parsed clause in `c11.rs` to a deterministic `if (!(cond)) sn_trap();` check. Linear `O(AST)` interval checks remain staged for `v0.2.0`.
*   **Question 2 (Fixed-capacity inline value defaults — Resolved):** `v0.2.0` opt-in zero-heap inline types use generic-only `InlineStr<N>` and `InlineBuf<T, N>` with no default SSO alias. Callers declare exact capacity `N`, and `16 B` `srx_slice_t` stays unchanged for `ModuleSeam` (`G16`).
*   **Question 3 (`wasmtime` numeric limits for `v0.3.0` — Resolved):** `specs/wasm.md` locks conservative starting defaults overrideable per Cedar/`WIT` policy: `10M` `fuel` ops per call, `5 ms` `epoch_interruption` quantum, `StoreLimits` of `16 MiB` linear memory and `1,024` table elements, and `1 MiB` max `cabi_realloc` allocation per call.
*   **Question 4 (`G2` pinned Blood SHA and grammar parity — Open):** Stage 1 setup must pin one immutable `anomalyco/blood` commit SHA (with `MIT` license receipt) and one matching `llguidance` grammar file for the Blood arm in `crates/srx-sn/bench/blood/eval.yaml`.

## Critical User Journeys (CUJs)

### CUJ 1: Local `7B`–`14B` Agent Edits a `.sn` Module with Pull Cards and `edit-CAS`

*   **Given**: A checked `.sn` module, a rebuilt `target/sn-cache/` sidecar from `srx-sn cas-index --epoch 7`, and a local `7B` or `14B` model prompted with the `<= 2,000`-token `stdlib-index` (plus optional `srx-sn guide <topic>` pull access).
*   **When**: The agent fetches one `<= 400`-token card for an unfamiliar `sn-base` helper, submits a `K <= 4` patch against `@fn:k` handles, and a concurrent edit changes a callee signature on disk before patch apply.
*   **Then**: `srx-sn cas-patch` checks the epoch-scoped 5-tuple against `--cache-dir`, fails closed with exit code `2`, rolls back every file atomically via temp-file rename, scrubs secret strings from JSONL (`K-INV-12`), and emits a hash-free refreshed handle with `requires_human_approval: true` if signature widening occurred.

### CUJ 2: Compiler Engineer Runs Supplemental `G0` and `G2` Head-to-Head Evaluation

*   **Given**: Stage 0 defects are closed, `t-v01-yield-hoisting` (`SN-DEF-003`) is implemented, `probes/blood/main.sn` and `probes/rp2350/main.sn` execute looping workloads, and a pinned `anomalyco/blood` binary is installed (or absent on CI).
*   **When**: The engineer invokes the supplemental `crates/srx-sn/bench/blood/` harness on ARM64 Linux/macOS and local GPU runners.
*   **Then**: When Blood or hardware is absent, the runner exits `0` with an explicit `unmeasured` notice. When present, `G0` records Shulni `-O2` vs. C11 `-O2` parity (`<= 10%` median overhead), Blood `-O3` reference timing, `10k LOC` warm `Check Tier 0` `p99 <= 100 ms`, and `RP2350` SRAM `<= 256 KiB` (Blood marked `N/A`). `G2` runs `>= 50` tasks × `N >= 5` with `T-21`–`T-25` reported separately and leaves `.srx/gates.yaml` and `tasks.yaml` byte-identical.

### CUJ 3: Embedded Engineer Verifies `RP2350` Static SRAM and Zero-Heap Rules

*   **Given**: A freestanding `.sn` firmware module targeting `RP2350` (`thumbv8m.main`, `520 KiB` total SRAM, `24 KiB` reserved `CryptoArena`).
*   **When**: The engineer runs `srx-sn check --profile rp2350`, `srx-sn budget`, and `arm-none-eabi-gcc -std=c11 -ffreestanding -fstack-usage`.
*   **Then**: Any `! {Alloc}` capability or `Aes256GcmSivHostOnly` suite fails at compile time (`SN-MEM-03`). `srx-sn budget` reports peak call-graph stack depth, arena slices, ISR reserve, and `24 KiB` `CryptoArena` totaling `<= 256 KiB` SRAM with zero `malloc`/`free`/`sbrk` symbols in `nm` and zero `LLVM` host dependency.

### CUJ 4: `v0.3.0` Host Runtime Isolates Shulni and Blood `wasm32` Guests

*   **Given**: A host application running `wasmtime` with Cedar/`WIT` capability policies, an external `-fno-lto` PQC archive on the host, a Shulni `Backend Tier 2` (`WASI 0.3`) guest, and an untrusted `anomalyco/blood` `wasm32` guest.
*   **When**: The Shulni guest sends a bounded byte payload to the Blood guest and requests a PQC signature over a digest handle.
*   **Then**: Cross-guest payloads copy across host-mediated `WIT` `(ptr, len)` imports with zero shared linear memory. Both guests execute under explicit `fuel`, `epoch_interruption`, `StoreLimits`, and `cabi_realloc` caps. Zero plaintext `Secret<T>` bytes enter either guest; the host PQC archive executes solely behind an opaque `u64` handle.

## Technical Plan (Architecture)

The architecture splits changes across four decoupled stages guarded by Shulni's hard non-negotiables (`RP2350` `<= 256 KiB` static SRAM, zero `LLVM` on `Backend Tier 1`, and `SN-INV-01` PQC opacity):

```mermaid
flowchart LR
    S0["Stage 0: v0.1.0 Baseline Repair (cas, ir, c11, guide, probes)"] --> S1["Stage 1: G0 (<= 2 wk) & Supplemental G2 Eval (bench/blood/)"]
    S1 -->|"Data justifies"| S2["Stage 2: v0.2.0 Gated Tooling & InlineStr<N>/InlineBuf<T, N>"]
    S1 -->|"Independent track"| S3["Stage 3: v0.3.0 Backend Tier 2 (WASI 0.3) & Blood WIT Guest"]
    Inv["Hard Floor: RP2350 <= 256 KiB, Zero LLVM Tier 1, SN-INV-01"] -.-> S0
    Inv -.-> S1
    Inv -.-> S2
    Inv -.-> S3
```

### 1. Six-Row Adopt-vs-Diverge Architecture Matrix

Candidate #5 splits into **5a** (open `needs`/`fails`) and **5b** (`@derive` codegen) because their dispatch, IR, and security impacts differ.

| ID | `anomalyco/blood` Mechanism | Shulni Owner | Decision | Milestone | Gate | Precedence & Architecture Contract |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1** | Offline compiler guide cards (`blood guide`) | `crates/srx-sn/src/guide.rs` | **Adapt** (single source, pull-only) | `v0.1.0` sync; `v0.2.0` CLI pull | `G2`, `G15` | Auto-sync `STDLIB_INDEX_YAML` (`<= 2,000` tokens) and `CRYPTO_INDEX_YAML` (`<= 260` tokens) to checked exports. Add pull-only `srx-sn guide <topic>` (`<= 400` tokens/card, zero `::` before `t-v02-modules`) only without expanding default push context. |
| **2** | Definition-addressed incremental cache & selective test reruns | `crates/srx-sn/src/cas.rs`, `ir.rs` | **Adapt** (derived cache only) | `v0.1.0` hash fix; `v0.2.0` cross-file | `G1`, `G15` | **Diverge** on content-addressed source DB (`SN-AF-011`). Plain-text `.sn` in Git stays canonical. Repair `target/sn-cache/` sidecars and Merkle SCC memoization; defer selective test reruns until a `.sn` test runner exists. |
| **3** | Bounded compile-time refinement types (zero-SMT `Check Tier 0`) | `frontend.rs`, `ir.rs`, `c11.rs` | **Defer** (full types); **Fix silent drop now** | `v0.1.0` traps; `v0.2.0+` intervals | `G1`, `G2`, `G9` | Do not add type-position refinement syntax. Stage 0 lowers pure, non-secret `requires`/`ensures` to deterministic `if (!(cond)) sn_trap();` (Q1 resolved). Any `v0.2.0+` interval check stays `O(AST)` per SCC, zero SMT (`SN-AF-012`), blind to `Secret<T>`. |
| **4** | Lexical ownership & zero-RC inline layouts (`23 B` `str`, `buf<T>`) | `specs/memory.md`, `sn-base/src/slice.rs` | **Diverge** on `Str` change; **Adapt** opt-in types | `v0.2.0` (`t-v02-sn-stdlib`) | `G5`, `G16` | Keep `16 B`, 4-byte-aligned `srx_slice_t` unchanged for `ModuleSeam` (`SRX_ABI_VERSION = 1u`) and retain Stratum 3 `Handle<T>`. Add generic-only, zero-heap `InlineStr<N>` and `InlineBuf<T, N>` (Q2 resolved) returning `Result<_, CapacityError>`. Ban `Secret<T>` inline (`SN-MEM-04`). |
| **5a** | Open user-defined `needs` / `fails` services | `ir.rs`, `ADR-0003` | **Diverge / Reject** (core kernel) | Permanent on `RP2350`; host `v0.3.0+` | `G11`, `G12`, `G17.6` | Keep closed 8-bit `EffectSet(u16)` (`Alloc`, `BlockFfi`, `Entropy`, `Io`, `PqcKem`, `PqcSign`, `Task`, `Timer`). Model domain errors with `Result<T, E>` (no `fails` channel, `SN-AF-005`) and pure abstractions with monomorphized capability structs. |
| **5b** | Compile-time `@derive` codegen | `frontend.rs`, `SN-AF-004` | **Diverge / Reject** (macros) | Revisit CLI templates post-`G2` | `G2`, `G15`, `SN-INV-01` | Keep procedural macros banned (`SN-P12`). If `G2` shows boilerplate hurting `pass@1`, emit explicit plain-text `.sn` via `srx-sn gen` committed in Git and checked by `SN-INV-01` before generating `Clone`/`Debug`/`Eq`/`Serialize`. |

### 2. Stage 0 (`v0.1.0`) Baseline Repair Architecture

Stage 0 repairs live `v0.0.1` compiler defects inside `crates/srx-sn/` without changing any protected ledger counts:

*   **`cas.rs` and `main.rs` (`edit-CAS` lease integrity):**
    *   Read `--cache-dir` in `cmd_cas_patch` instead of rebuilding sidecars from live disk files. Fail closed with exit code `2` on stale epoch/hash 5-tuples.
    *   Key sidecar files by `path_hash + content_hash` (eliminates collisions between identical file contents) and bump `Sidecar.schema_version` from `1` to `2` (unknown/old versions trigger deterministic rebuild).
    *   Refactor `apply_batch_patch` to accept a per-file `Sidecar` map, apply function-slice patches by span (preventing same-file multi-op clobbering), and roll back via atomic temp-file write plus `rename`.
    *   Route `format_diagnostic_jsonl` through `c11::scrub_source_map_for_diagnostics` (`K-INV-12`) and emit the failing function's real `@fn:k` handle instead of the error loop index.
    *   Reconcile `specs/sn.md` §5 field wording (`file_blake3` -> `file_hash` / algorithm-tagged digest) so spec and code agree.
*   **`ir.rs` (Merkle hashing, contracts, type/secret safety, target profiles):**
    *   Strip `Span` fields before hashing `body_hash` so blank lines and comments do not invalidate cache entries.
    *   Compute transitive `dep_env_hash` over callee `sig_hash`, `inferred_effects`, `frame_bytes`, and referenced `struct`/`enum`/`const`/`extern` layout hashes. Expand `sig_text` to include `is_pub`, `is_crypto_leaf`, parameter names, `contracts`, and `inferred_effects`.
    *   Persist and load `scc_summaries` inside gitignored `target/sn-cache/` (`<= 50 MiB` LRU, keyed by `target_profile`, `abi_hash`, and compiler build hash).
    *   Add explicit `TargetProfile` (`Host` | `Rp2350`) enforcing `SN-MEM-03` (compile-time rejection of `! {Alloc}` and `Aes256GcmSivHostOnly` on `RP2350`).
    *   Validate `requires` / `ensures` clauses in `FnIr`: check expression types, reject yielding/effectful calls and `Secret<T>` reads, include clauses in `sig_hash`/`body_hash`, and pass lowered AST nodes to `c11.rs` (Q1 resolved).
    *   Replace shallow `expr_is_secret` (`Expr::Ident` only), `Expr::MethodCall` skips, and `ConstDecl`/`ExternDecl` skips with recursive type-indexed taint tracking. Replace substring lock matching (`"lock"`/`"guard"`) with type-level guard tracking carried inside `check_nested_stmts`.
    *   Replace flat `8 B`/local and hardcoded `32 B` `subframe_unions` with actual `IrTy` byte sizes and callee `frame_layout.frame_bytes`.
*   **`c11.rs` and `inspect.rs` (lowering honesty & SRAM budgets):**
    *   Emit `if (!(cond)) sn_trap();` at function entry (`requires`) and before return (`ensures`) for pure, non-secret contracts.
    *   Eliminate silent `IrTy::U64` / `"0u"` fallbacks on unknown symbols/calls, reject misplaced `?` at compile time instead of emitting `sn_trap()`, and reject mismatched error payload types instead of zero-initializing via `coerce_value`.
    *   Scan emitted C11 symbols and reject `subtle`, `zeroize`, `HostOsSlab`, or `McuStaticVault` tokens (`G17.3`). Guard freestanding `<string.h>` assumptions on `RP2350`.
    *   Update `inspect::compute_corpus_budget` to sum worst-case call-graph peak depth plus arena slices, ISR reserve, and `24 KiB` `CryptoArena` against the `256 KiB` `RP2350` ceiling.
    *   Verify `t-v01-yield-hoisting` (`SN-DEF-003`, marked `done` in `plan/tasks/t-v01-yield-hoisting.md`) covers multi-block suspension and computed subframe union sizes across `probes/blood/main.sn` and `probes/rp2350/main.sn` before running `G0`.
*   **`guide.rs` (export sync & real tokenizer check):**
    *   Verify `STDLIB_INDEX_YAML` and `CRYPTO_INDEX_YAML` against live `crates/sn-base` and `crates/sn-sys` exports (`I8`, `I16`, `Str`, `Option<T>`, `Result<T, E>`, `trap_*_i64`, `SRX_ABI_VERSION`, `TrapKind`, `sn-sys::digest`, `sn-sys::sha3`).
    *   Remove duplicate `CRYPTO_INDEX_YAML` embedded inside `STDLIB_INDEX_YAML`, rename the `pure` effect group to `non_yielding`, and align `break_stmt`/`continue_stmt` rules between `LLGUIDANCE_EBNF` and `frontend.rs`.
    *   Add a real target-model BPE tokenizer measurement hook in Stage 1 so `<= 2,000` index and `<= 4,000` turn limits are not undercounted by `max(subwords, bytes/4)`.

### 3. Stage 1 (`G0` / `G2`) Supplemental Benchmark Architecture

All Blood head-to-head manifests and baselines live under **`crates/srx-sn/bench/blood/`** so `.srx/gates.yaml` (`18 + 7`), `.srx/c11-toolchains.yaml` (`6`), and `crates/srx-sn/bench/llm/tasks.yaml` (`30` tasks, `3` arms) stay byte-identical.

*   **`G0` Hardware & Check Spike (`<= 2` weeks):**
    *   Replace dead-parameter stubs in `probes/blood/main.sn` (`rounds`) and `probes/rp2350/main.sn` (`limit`) with looping, stateful workloads plus matched C11 baselines and a pinned `anomalyco/blood` semantic twin (`MIT` receipt, zero vendored Blood code).
    *   *ARM64 effect overhead:* Run `>= 10,000` warm iterations (`p50`/`p95`/`p99` + cycle count). Compare Shulni `-std=c11 -O2` vs. hand-written C11 `-std=c11 -O2` (`<= 10%` median overhead threshold). Log Blood `-O3` (`--lto=thin` separately) as reference only, never as optimizer-parity proof.
    *   *`RP2350` static SRAM (`G5` + `G17.4`):* Measure `arm-none-eabi-gcc -std=c11 -ffreestanding -fstack-usage` map sum + ISR + `24 KiB` `CryptoArena` `<= 256 KiB` with zero `malloc`/`free`/`sbrk` symbols in `nm`. Record Blood as `N/A` (no freestanding `thumbv8m.main` zero-heap target).
    *   *Warm `Check Tier 0` (`G1`):* Time a `10k LOC` `.sn` fixture with persisted `target/sn-cache/` SCC summaries (`p99 <= 100 ms`, zero SMT). Verify Merkle invalidation fan-out and stale `@fn:k` exit code `2`.
    *   *CI fallback:* Exit `0` with explicit `unmeasured` notice when `anomalyco/blood`, ARM64, or `RP2350` hardware is absent. Record exact commit SHAs, compiler flags, and toolchain digests on every run.
*   **`G2` Supplemental Local-LLM Evaluation (`crates/srx-sn/bench/blood/eval.yaml`):**
    *   Implement executable runners for `tasks.yaml` verifier labels (`abi_size_offset`, `sn_ir_02_pass`, `sn_ir_03_pass`, `contract_parse_check`, `cas_stale_reject`, `spsc_lossless`, etc.) before scoring. Stage `T-12`, `T-15`, and `T-26`–`T-30` transparently relative to `t-v02-sn-stdlib`.
    *   Scale to **`>= 50` tasks × `N >= 5` seeds** across `qwen2.5-coder-7b-instruct-q4_k_m` and `qwen2.5-coder-14b-instruct-q4_k_m` so 95% Wilson/bootstrap CIs can distinguish real gaps (unlike `30 × 3`). Control for pretraining recall using novel API names.
    *   Compare five harness-matched arms under equal ceilings (`<= 2,000` index tokens, `<= 4,000` turn tokens, `<= 3` repair turns, `llguidance` decoding parity): `raw_rust`, `constrained_rust`, `shulni_minimal`, `shulni_with_guide_pull`, and `blood_with_guide`.
    *   Count every prompt, fetched guide card, and repair-turn token plus wall-clock time. Report `T-21`–`T-25` (`pqc_opacity`) separately so Blood's lack of `SN-INV-01` never disappears into aggregate `pass@1`.
    *   *Revision trigger:* Open a scoped RFC for one mechanism only if `blood_with_guide` beats `shulni_minimal` by `>= 10` percentage points (non-overlapping 95% CI) in that task category.

### 4. Stage 2 (`v0.2.0`) Gated Tooling & Value-Type Architecture

*   **Pull-only `srx-sn guide <topic>`:** Slices single-source metadata generated from checked `.sn`-native `sn-base`/`sn-sys` signatures (`<= 400` tokens/card, 1-line runnable example, fuzzy suggestion on unknown topic, no `::` paths until `t-v02-modules`). Never auto-injected into default prompts.
*   **Cross-file derived cache (`target/sn-cache/`, `schema_version: 2`):** Extends repaired `ir.rs`/`cas.rs` hashes with `struct`/`enum`/`const` layout hashes across `sn.toml` imports (`t-v02-modules`), keeping the `50 MiB` LRU cap measured on a `100k LOC` fixture. Selective test reruns activate only after a `.sn` test runner exists, forcing unconditional reruns on impure `extern fn` tests.
*   **Generic-only inline value types (Q2 resolved):** Adds `InlineStr<N>` and `InlineBuf<T, N>` inside `.sn`-native `sn-base` (`t-v02-sn-stdlib`) with exact caller-declared `N`, zero heap fallback (`Result<_, CapacityError>`), compile-time rejection of `Secret<T>` storage (`SN-MEM-04`), and explicit `FrameLayout` accounting. Leaves `16 B` `srx_slice_t` unchanged on `ModuleSeam` (`G16`).
*   **Conditional `srx-sn gen` CLI:** Shipped only if `G2` shows explicit boilerplate hurting `pass@1`. Writes canonical plain-text `.sn` into Git with a staleness check in `srx-sn check` and enforces `SN-INV-01` before generating `Clone`/`Debug`/`Eq`/`Serialize`.

### 5. Stage 3 (`v0.3.0`) `wasm32` / `WIT` Isolation Architecture

Executable `wasm32` interop stays decoupled from `v0.1.0`–`v0.2.0` and ships alongside `sn-emit-wasm` (`Backend Tier 2`, `t-v03-wasm-backend`, `G10`). Pre-`v0.3.0` smoke checks use `clang --target=wasm32-wasip2` over `Backend Tier 1` C11.

```mermaid
flowchart LR
    Host["Host wasmtime Runtime (Cedar/WIT, StoreLimits, fuel, epoch, cabi_realloc)"]
    Pqc["Host -fno-lto PQC Archive (Constant-Time)"]
    SnGuest["Shulni Guest (Backend Tier 2: wasm32 / WASI 0.3)"]
    BlGuest["Blood Guest (anomalyco/blood wasm32 via wasm-ld)"]

    Host -->|"WIT imports (closed 8-effect map)"| SnGuest
    Host -->|"WIT imports (deny-by-default)"| BlGuest
    Host -->|"Opaque u64 handles only (zero Secret bytes)"| Pqc
    SnGuest -.->|"Host-mediated WIT copy (no shared linear memory)"| BlGuest
```

*   **Default `wasmtime` DoS caps (Q3 resolved):** `10M` `fuel` ops per call, `5 ms` `epoch_interruption` quantum, `StoreLimits` of `16 MiB` linear memory and `1,024` table elements, and `1 MiB` max `cabi_realloc` allocation per call. Cedar/`WIT` policy overrides downward by default or upward explicitly for audited CLI guests (for example `bgrep`).
*   **Memory and secret isolation:** Zero shared linear memory between Shulni and Blood guests. Copy payloads via `WIT` canonical `(ptr, len)` lifting/lowering (`srx_slice_t` and Blood `23 B` inline `str`/`buf<T>` marshal at the boundary). Zero plaintext `Secret<T>` bytes enter either guest; `wasmtime` `fuel` does not hide wall-clock timing, so PQC executes strictly inside the host `-fno-lto` archive behind opaque `u64` handles.
*   **`TrapKind` and `G10` scope:** Reconcile `specs/wasm.md` `TrapKind` variants with `crates/sn-base/src/math.rs` (`AddOverflow`, `SubUnderflow`, `MulOverflow`, `DivByZero`, `DivOverflow`, plus `ShiftRange` and `Bounds`). Run `G10` (`>= 10,000` differential fuzz programs) strictly between Shulni `Backend Tier 1` and `Backend Tier 2`. Test `anomalyco/blood` strictly through `WIT` contract fixtures, never inside `G10` equivalence.

## Alternatives Considered

### Alternative A: Freeze `v0.1.0`–`v0.2.0` Grammar Now and Copy Blood Syntax (`needs`/`fails`, `@derive`, SSO `str`)

*   **Pros**: Matches `anomalyco/blood` ergonomics quickly for developers familiar with Blood's service signatures and compile-time boilerplate generation.
*   **Cons**: Breaks `RP2350` zero-heap determinism (`SN-MEM-03`), explodes static `Frame_<fn>` sizes via open monomorphization or indirect vtables (`G11`), duplicates `Result<T, E>` with a second error channel, hides effect/allocation costs and potential `Secret<T>` leaks inside `@derive` expansions (`SN-INV-01`, `SN-AF-004`), and breaks `16 B` `srx_slice_t` (`G16`).
*   **Reason for Rejection**: Rejected by author: violates Shulni's hard non-negotiables (`RP2350`, ISO C11, `SN-INV-01`) and `SN-P06` because no `G0`/`G2` data exists yet.

### Alternative B: Replace Shulni Core with `anomalyco/blood` for `Prangri` and `Sharbh`

*   **Pros**: Uses an already self-hosting `MIT` compiler with working refinement types, `@derive`, `LLVM` `-O3` output, and shipped CLI tools (`bgrep`, `bfd`, `bdu`, `bjq`, `bawk`).
*   **Cons**: Introduces mandatory `LLVM`/`Clang` host toolchain weight, drops bare-metal `RP2350` no-MMU compilation (`<= 256 KiB` SRAM), removes Stratum 3 `Handle<T>` (`SlabPool`) for cyclic GUI/editor graphs, and removes compiler-enforced `SN-INV-01` PQC opacity and `-fno-lto` archive isolation.
*   **Reason for Rejection**: Rejected by author: cannot satisfy `RP2350`, zero-`LLVM` `Backend Tier 1`, or `SN-INV-01` PQC security requirements.

### Alternative C: Defer All `anomalyco/blood` Study Until After `v1.0.0`

*   **Pros**: Removes all pre-`v1.0.0` comparison overhead from the `v0.1.0`–`v0.2.0` schedule.
*   **Cons**: Leaves `G0` dossier claims `Unmeasured` (`SN-DEF-007`), misses low-cost tooling wins (single-source `guide.rs` cards and repaired Merkle SCC persistence), and delays fixing verified `v0.0.1` compiler defects discovered during the Blood audit.
*   **Reason for Rejection**: Rejected by author: Stage 0 repairs and a time-boxed `<= 2`-week `G0` spike close concrete honesty gaps without stalling `Prangri` (`v0.2.0`).

### Alternative D: Bundle Full `blood guide` Prose Inside `STDLIB_INDEX_YAML`

*   **Pros**: Eliminates extra pull tool-call roundtrips during `7B`–`14B` agent loops.
*   **Cons**: Breaches the `G15` `<= 2,000`-token push index ceiling and crowds out `tasks.yaml` `4,000`-token turn budgets (where `T-20` already consumes `2,700` prompt tokens).
*   **Reason for Rejection**: Rejected by author: violates `G15` KV-cache budgets; pull-only `<= 400`-token leaf cards preserve default headroom.

### Alternative E: Embed an SMT Solver (`z3-sys`) for Blood-Style Refinement Types

*   **Pros**: Proves broader arithmetic and array-bounds predicates statically without runtime traps.
*   **Cons**: Violates `SN-AF-012` / `V-SN-02` (bans `z3-sys`), breaks deterministic `Check Tier 0` latency (`p99 <= 100 ms` on `10k LOC`), and produces solver-dependent error messages that degrade `7B`–`14B` repair accuracy.
*   **Reason for Rejection**: Rejected by author: deterministic traps (`requires`/`ensures` in Stage 0) and optional bounded `O(AST)` checks keep `Check Tier 0` fast and predictable.

### Alternative F: Add Blood as a Fourth Arm Inside `crates/srx-sn/bench/llm/tasks.yaml`

*   **Pros**: Keeps all benchmark arms inside one existing manifest file.
*   **Cons**: Breaks the protected `30`-task, `3`-arm contract in `AGENTS.md` §2 and couples Blood pre-`1.0` churn to Shulni's core `G2` ledger.
*   **Reason for Rejection**: Rejected by author: protected counts stay read-only; supplemental runs live under `crates/srx-sn/bench/blood/eval.yaml`.

### Alternative G: Stage 0 `CONTRACT_UNCHECKED` Reject or Constant Solver for `requires`/`ensures`

*   **Pros**: `CONTRACT_UNCHECKED` adds zero runtime branches on `RP2350`; a constant solver discharges literal checks at compile time.
*   **Cons**: `CONTRACT_UNCHECKED` breaks `T-12` (`contract_parse_check`) and blocks executable contract examples before `v0.2.0`; a Stage 0 constant solver expands compiler scope ahead of `G0`/`G2` and risks creeping into an ad-hoc solver.
*   **Reason for Rejection**: Rejected by author (Q1): lowering pure, non-secret `requires`/`ensures` directly to deterministic `if (!(cond)) sn_trap();` closes silent dropping immediately with minimal compiler change.

### Alternative H: Default `ShortStr = InlineStr<23>` or `InlineStr<31>` Alias

*   **Pros**: Matches `anomalyco/blood`'s `23 B` inline string ergonomics without writing an explicit capacity `N` at call sites.
*   **Cons**: `24 B` (`InlineStr<23>`) is 50% larger than `16 B` `srx_slice_t` and `32 B` (`InlineStr<31>`) doubles it, inflating hoisted `Frame_<fn>` SRAM on `RP2350` or truncating common labels without profiling data.
*   **Reason for Rejection**: Rejected by author (Q2): generic-only `InlineStr<N>` and `InlineBuf<T, N>` keep capacity explicit per site until `Prangri` (`v0.2.0`) workloads measure real sizes.

### Alternative I: Tight `1 MiB` SBC-First Defaults or Unset `wasmtime` Caps for `v0.3.0`

*   **Pros**: `1 MiB` caps shrink host DoS blast radius on `512 MiB` ARM SBCs; leaving knobs unset avoids guessing before `v0.3.0` profiling.
*   **Cons**: `1 MiB` linear memory breaks general-purpose Blood CLI guests (for example `bgrep`/`bjq`), and unset caps risk shipping an unconfigured `wasmtime` embedder.
*   **Reason for Rejection**: Rejected by author (Q3): conservative defaults (`10M` fuel, `5 ms` epoch, `16 MiB` linear memory, `1,024` table elements, `1 MiB` `cabi_realloc`) stay fail-closed while remaining overrideable per Cedar/`WIT` policy.

--------------------------------------------------------------------------------

## Non-Functional Requirements

*   **Security & Privacy (`SN-INV-01`, `K-INV-12`, `G17.3`, `G17.6`):**
    *   `ir.rs` rejects `Secret<T>` inside `requires`/`ensures`, `InlineStr<N>`, `InlineBuf<T, N>`, `ConstDecl`, untagged `ExternDecl`, and `MethodCall` escapes.
    *   `cas::format_diagnostic_jsonl` scrubs all diagnostic messages via `c11::scrub_source_map_for_diagnostics` before writing to stdout or agent logs.
    *   `c11.rs` rejects `@crypto_leaf`, `subtle`, `zeroize`, `HostOsSlab`, and `McuStaticVault` symbols inside `Backend Tier 1` C11 output.
    *   Zero plaintext `Secret<T>` bytes cross `WIT` into either Shulni or Blood `wasm32` guests; PQC executes only inside host `-fno-lto` archives behind opaque `u64` handles.
*   **Performance, Memory & Token Budgets (`G1`, `G5`, `G15`):**
    *   `Check Tier 0` warm incremental check on `10k LOC`: `p99 <= 100 ms`, zero SMT solver.
    *   `RP2350` static SRAM (peak call-graph stack + arenas + ISR + `24 KiB` `CryptoArena`): `<= 256 KiB`, zero heap symbols.
    *   `target/sn-cache/` derived cache: `<= 50 MiB` LRU cap (profiled at `100k LOC` in Stage 2).
    *   `STDLIB_INDEX_YAML` `<= 2,000` tokens, `CRYPTO_INDEX_YAML` `<= 260` tokens, pull-only guide cards `<= 400` tokens each, total turn prompt `<= 4,000` tokens measured by the real `qwen2.5-coder` BPE tokenizer.
    *   `wasmtime` starting defaults: `10M` fuel ops/call, `5 ms` epoch quantum, `16 MiB` linear memory, `1,024` table elements, `1 MiB` max `cabi_realloc` allocation per call.
*   **Rollout & Rollback:**
    *   Every `target/sn-cache/` schema bump (`1 -> 2`) treats older or unknown cache files as safe misses triggering deterministic rebuilds (zero data loss because `.sn` in Git is authoritative).
    *   `G0` and `G2` companion runners exit `0` with explicit `unmeasured` notices when `anomalyco/blood`, ARM64, or `RP2350` hardware is absent.
    *   Any Stage 2 opt-in addition (`guide <topic>`, `InlineStr<N>`, `srx-sn gen`) reverts cleanly without breaking `SRX_ABI_VERSION = 1u` (`ModuleSeam`) or protected ledgers.

--------------------------------------------------------------------------------

### Additional Resources

*   [dossiers/blood/README.md](../dossiers/blood/README.md)
*   [specs/sn.md](../specs/sn.md), [specs/memory.md](../specs/memory.md), [specs/wasm.md](../specs/wasm.md)
*   [adr/0001-stage1-c11.md](../adr/0001-stage1-c11.md), [adr/0002-memory-model.md](../adr/0002-memory-model.md), [adr/0003-effects-dispatch.md](../adr/0003-effects-dispatch.md)
*   [DEFERRED.md](../DEFERRED.md), [design/roadmap.md](./roadmap.md), [.srx/gates.yaml](../.srx/gates.yaml)

### Future Improvements

*   **Bounded `O(AST)` interval propagation (`v0.2.0+`):** Discharge provable array/shift/divisor `requires`/`ensures` checks at compile time once Stage 0 runtime traps and `ir.rs` type checking stabilize.
*   **Selective `.sn` test reruns (`v0.2.0+`):** Activate reverse-`dep_edges` test skipping after a native `.sn` test runner ships, keeping unconditional reruns for impure `extern fn` tests.
*   **`srx-sn gen` plain-text templates (`v0.2.0+`):** Evaluate only if Stage 1 `G2` shows boilerplate hurting `pass@1` by `>= 10` percentage points (non-overlapping 95% CI).

--------------------------------------------------------------------------------

## Detailed Implementation Plan

Protected files explicitly left **unmodified**: `.srx/gates.yaml` (`18 + 7` gates), `.srx/c11-toolchains.yaml` (`6` targets — CI digest pinning happens out-of-band without changing counts), `crates/srx-sn/bench/llm/tasks.yaml` (`30` tasks, `3` arms), and `brand/themes/shulni.toml`.

### Target Files to Create/Modify

#### 1. `crates/srx-sn/src/cas.rs` (Modify — Stage 0)

*   **Type / Scope**: Pure Rust `std` module (`edit-CAS` sidecar store and JSONL encoder).
*   **Proposed Changes**:
    *   Bump `Sidecar.schema_version` from `1` to `2`; treat unknown or older versions as cache misses triggering deterministic rebuilds.
    *   Change sidecar filename derivation from `&file_hash[..16]` to `sha256(path + "\0" + file_hash)[..16]` so identical contents at distinct paths never collide.
    *   Change `apply_batch_patch` signature to accept a per-file map of `Sidecar` records and patch function byte/line spans rather than overwriting the full file with `op.new_content`.
    *   Replace rollback `fs::write` with atomic `<path>.tmp.<pid>` write plus `rename`.
    *   Call `c11::scrub_source_map_for_diagnostics` inside `format_diagnostic_jsonl` to enforce `K-INV-12`, and accept the failing function's real `@fn:k` handle instead of a loop index.
    *   Extend sidecar schema with an optional `scc_summaries` section storing `(scc_hash, sig_hash, inferred_effect_hash, inferred_frame_bytes, target_profile, abi_hash, compiler_hash)` inside the existing `50 MiB` LRU cap.

#### 2. `crates/srx-sn/src/main.rs` (Modify — Stages 0 & 2)

*   **Type / Scope**: Pure Rust `std` CLI dispatcher.
*   **Proposed Changes**:
    *   In `cmd_cas_patch`, load the persisted sidecar from `--cache-dir` (fail closed with exit code `2` on missing/stale epoch or hash 5-tuple) instead of rebuilding from the live file on disk.
    *   Pass the actual failing function `@fn:k` handle into `format_diagnostic_jsonl` inside `check --json`.
    *   Add `--profile host|rp2350` flag to `check`, `emit-c11`, and `budget`, defaulting to `host`.
    *   (Stage 2, gated on `G2`) Add `srx-sn guide <topic>` subcommand returning one `<= 400`-token pull-only card sliced from `guide.rs` with fuzzy suggestions on unknown topics.

#### 3. `crates/srx-sn/src/ir.rs` (Modify — Stage 0)

*   **Type / Scope**: Pure Rust `std` typed SSA IR and static checker.
*   **Proposed Changes**:
    *   Strip `Span` fields before computing `body_hash` so blank lines and comments do not invalidate cache entries.
    *   Compute transitive `dep_env_hash` over callee `sig_hash`, `inferred_effects`, `frame_bytes`, and referenced `struct`/`enum`/`const`/`extern` layout hashes. Include `is_pub`, `is_crypto_leaf`, parameter names, `contracts`, and `inferred_effects` in `sig_text`.
    *   Wire persistent `scc_summaries` load/store through `cas.rs` (fallback cleanly to recompute on miss or schema mismatch).
    *   Add `TargetProfile` (`Host`, `Rp2350`) and enforce `SN-MEM-03`: reject `! {Alloc}` and `Aes256GcmSivHostOnly` under `Rp2350`.
    *   Add `contracts: Vec<ContractIr>` to `FnIr`; validate expression types, reject effectful/yielding calls and `Secret<T>` reads inside `requires`/`ensures` predicates, and include contracts in hashes (Q1 resolved).
    *   Replace shallow `expr_is_secret` (`Expr::Ident` only), `Expr::MethodCall` skips, and `ConstDecl`/`ExternDecl` skips with recursive type-indexed taint checking (`SN-INV-01`).
    *   Replace substring lock heuristics (`"lock"`/`"guard"`, `"unlock"`/`"drop_guard"`) with type-level guard tracking carried through `check_nested_stmts` (`G12`).
    *   Replace flat `8 B` per `let` with `layout_of(ty)` (verifying computed subframe union sizes already landed with `t-v01-yield-hoisting` / `SN-DEF-003`).
    *   Add basic expression/assignment/call-arity/return/match-exhaustiveness checks so invalid programs fail in `ir.rs` rather than falling through to `c11.rs`.

#### 4. `crates/srx-sn/src/c11.rs` (Modify — Stage 0)

*   **Type / Scope**: Pure Rust `std` strict ISO C11 emitter (`Backend Tier 1`).
*   **Proposed Changes**:
    *   Emit `if (!(cond)) sn_trap();` at function entry for each `requires` clause and before each `return` for each `ensures` clause (Q1 resolved).
    *   Remove silent `IrTy::U64` and `"0u"` fallbacks on unknown symbols/calls/methods (surface compile errors instead).
    *   Reject `?` inside functions not returning `Option`/`Result`, and reject mismatched error payload types instead of zero-initializing via `coerce_value`.
    *   Scan emitted C11 symbols and fail closed on `subtle`, `zeroize`, `HostOsSlab`, or `McuStaticVault` tokens (`G17.3`).
    *   Guard freestanding `<string.h>` usage for `RP2350` builds so missing libc symbols fail predictably at link check.

#### 5. `crates/srx-sn/src/inspect.rs` (Modify — Stage 0)

*   **Type / Scope**: Pure Rust `std` graph, budget, and fix-plan JSON reporter.
*   **Proposed Changes**:
    *   Update `compute_corpus_budget` to calculate peak call-graph stack depth (from `dep_edges` + `frame_layout.frame_bytes`), arena bytes, ISR reserve, and `24 KiB` `CryptoArena` against the `256 KiB` `RP2350` ceiling instead of a flat sum.
    *   Emit cache hit/miss counters for `scc_summaries` triage against `G1` (`p99 <= 100 ms`).

#### 6. `crates/srx-sn/src/guide.rs` (Modify — Stages 0 & 2)

*   **Type / Scope**: Pure Rust `std` stdlib index and `llguidance` EBNF exporter.
*   **Proposed Changes**:
    *   Remove the duplicated `CRYPTO_INDEX_YAML` block from inside `STDLIB_INDEX_YAML` and expose a single validated view.
    *   Sync exported items against live `crates/sn-base` and `crates/sn-sys` APIs (`I8`, `I16`, `Str`, `Option<T>`, `Result<T, E>`, `trap_*_i64`, `SRX_ABI_VERSION`, `TrapKind`, `sn-sys::digest`, `sn-sys::sha3`).
    *   Rename the `pure` effect category to `non_yielding` and align `break_stmt`/`continue_stmt` rules with `frontend.rs` parsing.
    *   Keep `validate_stdlib_index` checking `<= 2,000` tokens (`CRYPTO_INDEX_YAML <= 260`), and expose per-topic card slices (`<= 400` tokens, zero `::` paths before `t-v02-modules`) for Stage 2 `srx-sn guide <topic>`.

#### 7. `crates/srx-sn/probes/blood/main.sn` and `crates/srx-sn/probes/blood/baseline.c` (Modify — Stage 1)

*   **Type / Scope**: Wave 0 `G0` ARM64 effect-overhead probe and C11 baseline.
*   **Proposed Changes**:
    *   Replace the straight-line stub in `main.sn` with a looping `rounds`-driven workload matching `srx_blood_baseline_run` (`100,000` rounds across three handlers plus `Io`/`Timer` boundaries).
    *   Add optional wall-clock/cycle timing hooks (`p50`/`p95`/`p99` over `>= 10,000` warm iterations) to `baseline.c` and the Shulni driver behind `#ifdef SRX_BLOOD_BENCH`, preserving deterministic checksum assertions under default `conformance.rs` runs.

#### 8. `crates/srx-sn/probes/rp2350/main.sn` and `crates/srx-sn/probes/rp2350/spsc_harness.c` (Modify — Stage 1)

*   **Type / Scope**: Wave 0 `G5` `RP2350` SRAM and `SPSC` probe.
*   **Proposed Changes**:
    *   Update `core1_drain` in `main.sn` to loop up to `limit` items instead of popping once.
    *   Add `-fstack-usage` and linker-map accounting metadata covering ISR reserve and `24 KiB` `CryptoArena` inside `<= 256 KiB` static SRAM, verifying zero `malloc`/`free`/`sbrk` symbols via `nm`.

#### 9. `crates/srx-sn/bench/blood/main.blood`, `eval.yaml`, and `README.md` (Create — Stage 1)

*   **Type / Scope**: Supplemental `G0`/`G2` Blood comparison manifests (outside protected `tasks.yaml` and `.srx/gates.yaml`).
*   **Proposed Changes**:
    *   `README.md`: Pin immutable `anomalyco/blood` commit SHA + `MIT` license check receipt (Q4 open item), record clean-room non-vendoring rule, and document exact CI skip behavior (exit `0` with `unmeasured` notice when Blood, ARM64, or `RP2350` is absent).
    *   `main.blood`: Semantic twin of `probes/blood/main.sn` using `needs { Io, Timer }` compiled with Blood `-O3` (`--lto=thin` recorded separately as non-parity).
    *   `eval.yaml`: Supplemental `>= 50`-task × `N >= 5`-seed local-LLM evaluation spec across `raw_rust`, `constrained_rust`, `shulni_minimal`, `shulni_with_guide_pull`, and `blood_with_guide` (`qwen2.5-coder-7b-instruct-q4_k_m` and `14b`), real Qwen BPE token accounting (`<= 2,000` index / `<= 4,000` turn / `<= 3` repair turns), executable verifier mappings, and mandatory separate reporting of `T-21`–`T-25` (`pqc_opacity`).

#### 10. `crates/srx-sn/tests/conformance.rs` (Modify — Stage 0)

*   **Type / Scope**: Rust integration and C11 sanitizer conformance test suite.
*   **Proposed Changes**:
    *   Add regression tests for: `cas-patch` CLI stale handle exit `2`, multi-file and same-file `K <= 4` atomic batch patch + rollback, `path_hash + content_hash` collision safety, `K-INV-12` JSONL scrubbing, span-free `body_hash` and transitive `dep_env_hash` invalidation, persisted `scc_summaries` reload, `requires`/`ensures` compile-time rejection of effects/`Secret<T>` and runtime `sn_trap()` emission, `SN-MEM-03` (`RP2350` `! {Alloc}` rejection), recursive `SN-INV-01` taint (`MethodCall`, `ConstDecl`, `ExternDecl`, call returns), type-level `G12` lock checks, `c11.rs` symbol-ban check (`G17.3`), and `guide.rs` export parity.

#### 11. `crates/sn-base/src/` (`inline_str.sn`, `inline_buf.sn` in Stage 2) (Create — Stage 2)

*   **Type / Scope**: `.sn`-native `sn-base` library modules (`t-v02-sn-stdlib`).
*   **Proposed Changes**:
    *   Add generic-only `InlineStr<N>` and `InlineBuf<T, N>` (Q2 resolved) with explicit caller capacity `N`, zero heap fallback (`Result<_, CapacityError>`), compile-time `Secret<T>` exclusion (`SN-MEM-04`), and zero changes to `16 B` `srx_slice_t` (`ModuleSeam`, `G16`).

#### 12. `specs/sn.md`, `specs/wasm.md`, `DEFERRED.md`, `design/rfc-blood-matrix.md`, and `plan/tasks/` (Modify/Create — Docs & Hygiene PR)

*   **Type / Scope**: Normative specs, gap register, non-normative RFC, and plan task metadata.
*   **Proposed Changes**:
    *   `design/rfc-blood-matrix.md` (Create, when promoted): Canonical non-normative adopt-vs-diverge matrix linking `dossiers/blood/README.md`, `specs/*`, and `crates/srx-sn/bench/blood/`.
    *   `plan/tasks/t-v01-blood-baseline.md` (Create): Tracks Stage 0 fixes and Stage 1 supplemental `G0`/`G2` execution without changing protected counts.
    *   `DEFERRED.md` (Modify): Record any Stage 0 items still open if split across commits, and verify `SN-DEF-003` closure status matches `t-v01-yield-hoisting`.
    *   `specs/sn.md` (Modify in separate hygiene PR): Fix `Shulini` -> `Shulni`, `Stage 1` -> `Backend Tier 1`, `srx-xtask`/`srx-docgen` -> `sn-xtask`, `file_blake3` -> `file_hash`, `9`-verb vs. `10`-verb `PqcEngine` count, and "sole Wave 0–3 backend" wording.
    *   `specs/wasm.md` (Modify in Stage 3 / hygiene PR): Align `TrapKind` variants with `crates/sn-base/src/math.rs`, record Q3 `wasmtime` starting caps (`10M` fuel, `5 ms` epoch, `16 MiB` linear memory, `1,024` table elements, `1 MiB` `cabi_realloc`), and record zero-shared-memory `WIT` Blood guest rules.

### Verification Plan

*   **Compilation & Formatting:**
    *   `cargo fmt --all -- --check`
    *   `cargo clippy --workspace --all-targets -- -D warnings`
*   **Unit & Conformance Tests (Stage 0):**
    *   `cargo test --workspace`
    *   `cargo test -p srx-sn --test conformance` (strict ISO C11 `-std=c11 -pedantic-errors -Werror` with UBSan/ASan/MSan/TSan matrix on available OS toolchains per `G9`).
*   **Repo & Site Gates:**
    *   `cargo xtask docs check --strict`
    *   `cargo xtask plan check`
    *   `cargo xtask agents check`
    *   `cargo xtask gates check` (confirms `.srx/gates.yaml` `18 + 7`, `.srx/c11-toolchains.yaml` `6`, `tasks.yaml` `30` remain unchanged)
    *   `cargo xtask site check`
    *   `cargo xtask hook pre-commit`
*   **Stage 1 Supplemental Benchmarks (`G0` / `G2`):**
    *   `srx-sn check --profile rp2350 crates/srx-sn/probes/rp2350/main.sn` and `srx-sn budget` (`<= 256 KiB` SRAM, zero `malloc`/`free`/`sbrk` in `nm`).
    *   `probes/blood/baseline.c` vs. lowered `probes/blood/main.sn` (`-std=c11 -O2`, `>= 10,000` iterations, `<= 10%` median overhead) plus pinned Blood `-O3` reference log.
    *   `10k LOC` warm `Check Tier 0` check (`p99 <= 100 ms`, zero SMT, cache hit/miss counters printed).
    *   Supplemental `crates/srx-sn/bench/blood/eval.yaml` run (`>= 50` tasks × `N >= 5` seeds on `7B` and `14B`, real Qwen BPE token counts, `T-21`–`T-25` reported separately).
*   **Stage 3 (`v0.3.0`):**
    *   `G10` differential fuzz (`>= 10,000` programs between Shulni `Backend Tier 1` and `Backend Tier 2`, matching values and `TrapKind`).
    *   One host-mediated `WIT` interop fixture running a Shulni guest and pinned Blood `wasm32` guest under `wasmtime` default caps with zero shared linear memory and zero secret bytes crossing `WIT`.

--------------------------------------------------------------------------------

*Drafted with EGM*
