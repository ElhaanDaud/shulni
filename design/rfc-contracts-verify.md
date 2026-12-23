# Opt-In Function Contracts, Contract-Locked `edit-CAS`, and Isolated Verification

*   **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
*   **Version:** `0.0.1`
*   **Status:** Draft
*   **Date:** `2026-12-23`
*   **Standard:** ASD-STE100 Issue 9

--------------------------------------------------------------------------------

## Overview

This design defines how **Shulni (`sn` / `.sn`)** hardens its existing `requires` and `ensures` contract syntax, prevents contract weakening during local `7B`–`14B` `edit-CAS` optimization loops, and isolates future static verification outside `Check Tier 0` and outside the `G8` self-hosting compiler closure.

The design coordinates with [design/rfc-blood-matrix.md](./rfc-blood-matrix.md), which owns shared Stage 0 `edit-CAS` cache, batch-rollback, and span-free hash repairs. This document owns the contract-specific architecture across three separated tracks:

1.  **Stage 0 (`v0.1.0` Contract Hygiene in `crates/srx-sn`):** Close active parser, `SN-INV-01` secret-opacity, purity, return-binder, and `edit-CAS` contract-hashing defects inside `Check Tier 0` (`p99 <= 100 ms`, zero SMT).
2.  **Near-Term Optimization Loops (`v0.1.0`–`v0.2.0`):** Pair stateless `cas-patch --lock-contracts` in `SharbhDev/shulni` with host-side `Backend Tier 1` C11 + UBSan/ASan differential equivalence testing orchestrated by `srx-agent` in `SharbhDev/sharbh` (`ADR-0005`).
3.  **Deferred Static Verification (`SN-W-05`, Post-`v0.2.0` / Post-`v0.4.0`):** Place static verification in a separate, workspace-excluded `crates/sn-verify` crate (`Verify Lane V1` pure-Rust bounds/interval checker after `v0.2.0` borrows and typed SSA land; `Verify Lane V2` optional out-of-process `cvc5` `SMT-LIB 2.6` replay after `v0.4.0` `G8` self-hosting).

### Terminology Disambiguation

| Term | Exact Meaning in This Design |
| :--- | :--- |
| **`Check Tier 0`** | Mandatory `srx-sn check` static pass (`G1`: `p99 <= 100 ms` on `10k LOC`, zero SMT, zero external dependencies). |
| **`Backend Tier 1 / 2 / 3`** | Strict ISO C11 (`sn-emit-core`), `wasm32`/`WASI 0.3` (`sn-emit-wasm`), and direct native emitters (`OQ-5`). |
| **`Stage 1 / 2a / 2b`** | Compiler self-hosting bootstrap stages (`G8`, bit-identical `Stage 2a == Stage 2b`). |
| **`Verify Lane V1 / V2`** | Isolated verification lanes inside excluded `crates/sn-verify`: `V1` pure-Rust interval/bounds checker and falsifier; `V2` optional out-of-process `cvc5` `SMT-LIB 2.6` (`QF_BV`) per `SN-P05`. |
| **`edit-CAS`** | Sidecar `@fn:k` function lease and atomic patch mechanism (`target/sn-cache/`), distinct from `BLAKE3` `content store` blobs. |

## The Problem

Comparing Shulni against `Fire v0.0.3.12` (`dossiers/fire/README.md`) exposed four concrete gaps between Shulni's current `v0.0.1` implementation and safe, agent-driven optimization:

1.  **Live contracts parse and format, then disappear silently:** `frontend.rs`, `guide.rs` (`LLGUIDANCE_EBNF`), `pkg.rs`, and `tasks.yaml` (`T-12`) already accept `requires` and `ensures` clauses, but `ir.rs` drops `FnDecl.contracts` completely. Today, a contract clause can inspect `Secret<T>` (`SN-INV-01` bypass) or call `! {Io}` functions (effect-purity bypass) and still pass `srx-sn check`.
2.  **Parser, return-binder, and `edit-CAS` blind spots block safe agent loops:** `parse_fn` leaves `allow_struct_lit = true` while parsing contracts, so a contract ending in an uppercase identifier before `{` misparses the function body as a struct literal. `ensures` has no reserved return-value binder (`result` is unscoped in `pkg.rs`). Neither `sig_hash` nor `body_hash` covers contracts, `dep_env_hash` hashes only callee names, `check --json` emits `@fn:{i}` from diagnostic index `i` instead of the real `@fn:k` lease handle, and `cmd_cas_patch` lacks an immutable post-edit contract check. An optimizing agent can weaken `ensures` to `true` without triggering human approval (`SN-P03`).
3.  **Partial contracts enable Goodhart's Law specification gaming:** Pure scalar or slice-length contracts rarely encode full functional equivalence. Without an equivalence oracle against the original body, a `7B`–`14B` model optimizing `ensures result <= buf.len` can legally return `0` and pass contract checks while breaking program behavior.
4.  **Embedding a formal prover in `srx-sn` now violates hard Shulni invariants:** Mandatory `Z3`, `Zig`, `Python`, or `Lean 4` breaks `SN-P01`, `SN-AF-012` (`z3-sys` ban), `G1` (`<= 100 ms`), and `512 MiB` SBC RAM limits (`G4`). A bespoke solver inside `crates/srx-sn` would build on an unfinished AST/type-checker (missing typed SSA CFG and `v0.2.0` `&`/`&mut` slices, `SN-DEF-002`), breach `features/freeze.md`, bloat `v0.4.0` `G8` self-hosting, and stall `t-v01-hw-probes` and `Prangri` hosting.

## Goals

*   **G-1 (Zero silent drops in `Check Tier 0`):** Parse, name-resolve, type-check (`Bool`), purity-check (`! {}`), and `SN-INV-01`-check every `requires` and `ensures` clause in `srx-sn check` while preserving `G1` (`p99 <= 100 ms` on `10k LOC`, zero SMT) and fixing the greedy-`{` `parse_fn` bug and `result` return binder.
*   **G-2 (Tamper-proof contract locks in `edit-CAS`):** Fold canonical `contract_hash` into `sig_hash` and `FunctionLease` (`schema_version: 2`, synced with `wave4/stage2/cas.sn`), validate candidate patches in memory under `cas-patch --lock-contracts` before atomic rename, fail closed with `FixKind::ContractChange` (`auto_fixable: false`, `requires_human_approval: true`) on any contract mutation, and emit accurate `@fn:k` handles in `check --json`.
*   **G-3 (Zero-solver equivalence protection for `7B`–`14B` optimization loops):** Define the stateless `shulni` primitives (`cas-patch --lock-contracts`, optional host-only `emit-c11 --contracts=trap`, and `K-INV-12`-scrubbed hash-free JSONL diagnostics) that let `srx-agent` run C11 + UBSan/ASan differential equivalence loops (`fn_v0(x) == fn_v1(x)` plus `ensures`) without solver dependencies or `return 0` gaming.
*   **G-4 (Honest deferred accounting and zero protected-ledger churn):** Log unverified static contracts as `SN-DEF-009` in `DEFERRED.md` (`SN-P06`) with zero changes to `features/freeze.md`, `.srx/gates.yaml` (`18 + 7`), `.srx/c11-toolchains.yaml` (`6`), `tasks.yaml` (`30`), or `brand/themes/shulni.toml`.
*   **G-5 (Clean post-`v0.2.0`/`v0.4.0` verification seam):** Define the isolated `crates/sn-verify` boundary (`Verify Lane V1` pure-Rust bounds checker and `Verify Lane V2` optional out-of-process `cvc5` with deterministic `--rlimit` and separate cache directory) excluded permanently from `G8` `Stage 2a == Stage 2b` self-hosting and paying `0 B` runtime SRAM/flash on `RP2350`.

## Non-Goals

*   Mandatory `Z3`, `cvc5`, `Zig`, `Python`, `Go`, or `Lean 4` dependencies in core `crates/srx-sn` builds or CI, or linking `z3-sys` (`SN-AF-012`).
*   Building static verification before `t-v01-hw-probes`, a real typed SSA CFG, and `v0.2.0` Stratum 2 `&`/`&mut` borrows and `.sn`-native slices (`SN-DEF-002`, `SN-DEF-005`) land.
*   Quantifiers (`forall`/`exists`), proof tactics (`by decide`), `old(...)` heap predicates, loop-invariant synthesis, or verifying effectful functions (`! {Io, Timer, Task, Alloc, BlockFfi, Pqc*}`), cyclic `Handle<T>` graphs, `Prangri` UI trees, or `@crypto_leaf` kernels.
*   Iterative optimization loop orchestration, retry scheduling, or model invocation inside `SharbhDev/shulni` (owned by `SharbhDev/sharbh` `srx-agent` per `ADR-0005`).
*   Proof-guided elision of `Backend Tier 1` C11 overflow, division, shift, or bounds traps (`G9`).

## Open Questions

None open. `OQ-1` resolves mechanically to reusing `sn_trap()` with `.map.yaml` `SourceMapEntry` line mapping via `map-trap --line` (zero new C runtime symbols). `OQ-2` is resolved by author decision: place the zero-dependency C11 differential equivalence runner inside workspace-excluded `crates/sn-verify` (`sn-verify --mode=diff`).

## Critical User Journeys (CUJs)

### CUJ 1: Fail-Closed `Check Tier 0` Contract Validation

*   **Given:** A developer or agent writes a `.sn` module containing `requires` and `ensures` clauses, including one clause ending in an uppercase constant before `{`, one referencing `result` inside `ensures`, and one referencing a `Secret<T>` parameter or a `! {Io}` call.
*   **When:** The developer or CI runs `srx-sn check --json <file.sn>` (or `srx-sn pkg-check <sn.toml>`).
*   **Then:** `parse_fn` parses the contract cleanly without consuming `{` as a struct literal; `ir.rs` resolves `result` to the function return type, validates `Bool` typing, rejects the `Secret<T>` and `! {Io}` clauses with `SN-INV-01` and purity diagnostics bound to the real `@fn:k` lease handle, completes in `p99 <= 100 ms` on `10k LOC` with zero SMT invocation, and exits with code `1`.

### CUJ 2: Contract-Locked `7B`–`14B` Optimization Loop (`edit-CAS` + C11 Equivalence)

*   **Given:** A pure scalar or fixed-array `.sn` function with `requires`/`ensures` clauses indexed in `target/sn-cache/` (`schema_version: 2`, carrying `contract_hash` and `sig_hash`), and an `srx-agent` loop optimizing the function body using a local `7B`–`14B` model.
*   **When:** Attempt 1 tries to weaken `ensures` to `true` via `srx-sn cas-patch --lock-contracts`; Attempt 2 keeps contracts intact and rewrites the body to `return 0`; Attempt 3 rewrites the body with a valid optimization.
*   **Then:** Attempt 1 fails closed in memory before disk write with exit code `2` and `FixKind::ContractChange` (`auto_fixable: false`, `requires_human_approval: true`). Attempt 2 passes `cas-patch --lock-contracts` into an isolated candidate check, then fails the host C11 + UBSan differential equivalence harness with a 1-line `K-INV-12`-scrubbed concrete counterexample (`fn_v0(inputs) != fn_v1(inputs)`), triggering rollback. Attempt 3 preserves `contract_hash`, passes `Check Tier 0`, passes C11 + UBSan differential equivalence and `ensures` checks, and commits atomically with zero runtime overhead on `RP2350`.

### CUJ 3: Optional Isolated Static Verification (`crates/sn-verify`, Post-`v0.2.0` / Post-`v0.4.0`)

*   **Given:** A pure `.sn` module compiled after `v0.2.0` typed SSA and slice/borrow semantics land, and a CI job or developer opting into `sn-verify --json --mode=fast` (or `--mode=smt --solver=cvc5 --rlimit=500000`).
*   **When:** `sn-verify` checks the module's contracts using exact `Backend Tier 1` C11 fixed-width wrapping/trapping bitvector semantics (`QF_BV`).
*   **Then:** `sn-verify` writes provenance-keyed cache records to `target/sn-verify-cache/` (separate from the `50 MiB` `target/sn-cache/` LRU cap), emits hash-free, `K-INV-12`-scrubbed JSONL records with explicit 4-state verdicts (`verified | refuted | unknown_budget | unsupported`), never alters `emit-c11` output or `G8` `Stage 2a == Stage 2b` reproducibility, and leaves core `srx-sn` builds completely free of solver dependencies.

## Technical Plan (Architecture)

### 1. System Architecture and Authority Seams

Responsibilities split across three isolated components matching [ADR-0005](../adr/0005-trinity-authority.md) and preserving `G8` self-hosting parity:

```mermaid
flowchart LR
    Src["Canonical .sn Source"] --> T0["crates/srx-sn (Check Tier 0: Parse, Purity, SN-INV-01, contract_hash)"]
    T0 --> CAS["srx-sn cas-patch --lock-contracts (In-Memory Check + Schema v2 Lease)"]
    T0 --> C11["srx-sn emit-c11 (Default Erase / Host-Only --contracts=trap)"]
    C11 --> Diff["crates/sn-verify --mode=diff (C11 + UBSan Equivalence)"]
    T0 --> V1["crates/sn-verify --mode=fast (Post-v0.2.0 Pure-Rust V1)"]
    V1 --> V2["crates/sn-verify --mode=smt (Post-v0.4.0 Optional cvc5 V2)"]
    Diff --> VCache["target/sn-verify-cache/ (Separate Cap)"]
    V1 --> VCache
    V2 --> VCache
    CAS --> Agent["SharbhDev/sharbh srx-agent (7B-14B Optimization Loop)"]
    Diff --> Agent
```

*   **`crates/srx-sn` (Workspace Member, Self-Hosted in `v0.4.0`):** Owns `Check Tier 0` contract parsing, scoping, type/purity/`SN-INV-01` validation, `contract_hash`, stateless `cas-patch --lock-contracts`, and `Backend Tier 1` C11 emission. Keeps zero external Cargo dependencies and zero SMT code.
*   **`crates/sn-verify` (Workspace-Excluded Crate, Host-Only, Never Self-Hosted for `G8`):** Pure-Rust `std`-only binary (`#![forbid(unsafe_code)]`, `unwrap_used = "deny"`, `expect_used = "deny"`). Ships `--mode=diff` first, then adds `Verify Lane V1` (`--mode=fast`) post-`v0.2.0` and optional `Verify Lane V2` (`--mode=smt --solver=cvc5`) post-`v0.4.0`.
*   **`SharbhDev/sharbh` (`srx-agent`):** Owns iterative `7B`–`14B` prompt retries, loop turn caps (`<= 3` retries per optimization target), and candidate performance scoring over `srx-sn` and `sn-verify` JSONL outputs.

### 2. Component 1: `Check Tier 0` Contract Hardening (`crates/srx-sn`)

All checks run inside `srx-sn check` and `srx-sn pkg-check` in `O(AST)` time with zero solver calls (`G1`: `p99 <= 100 ms` on `10k LOC`):

1.  **Parser & AST (`frontend.rs`):**
    *   Add `pub span: Span` to `Contract { pub is_ensures: bool, pub expr: Expr, pub span: Span }` so diagnostics and `.map.yaml` entries point to the exact contract line.
    *   In `parse_fn`, set `self.allow_struct_lit = false` before parsing each `requires` or `ensures` expression and restore `prev_allow` afterward, matching `while`/`for`/`if`/`match`. This stops a trailing uppercase identifier before `{` from consuming the function body as a `StructLit`.
    *   Add `FixKind::ContractChange` (`as_str() => "contract_change"`, `auto_fixable() => false`, `requires_human_approval() => true`).
2.  **Module Rewriting & Return Binder (`pkg.rs`):**
    *   Reserve `result` strictly inside `ensures` expression scopes.
    *   In `AstRewriter` (when rewriting `f2.contracts`), push `"result"` into `local_scopes` for clauses with `ct.is_ensures == true` so imported `const result` symbols never rewrite the return-value binder.
    *   Reject any function parameter named `result` on functions that declare an `ensures` clause (`CONTRACT_SHADOW_RESULT`) to avoid silent shadowing.
3.  **IR Lowering, Purity, and `SN-INV-01` Enforcement (`ir.rs`):**
    *   Extend `FnIr` with `pub contracts: Vec<Contract>` and `pub contract_hash: String`.
    *   Walk every contract in `lower_and_check` with a pure-expression validator:
        *   Resolve names against `(f.params)` for `requires` and `(f.params + result: f.ret_ty)` for `ensures`.
        *   Require every contract expression to type-check to `IrTy::Bool` (`CONTRACT_NOT_BOOL`).
        *   Enforce purity (`! {}`): reject effectful calls, `extern fn` calls, `Expr::Loop`, `While`, `For`, `Yield`, `?` propagation, and `F32`/`F64` expressions (`CONTRACT_IMPURE` / `CONTRACT_UNSUPPORTED_EXPR`).
        *   Enforce Rank 1 `SN-INV-01` (`SN-P02`): reject any contract on `@crypto_leaf` functions and reject any reference to a `Secret<T>` parameter or `ret_is_secret` `result` with `FixKind::PqcUnsafe`.
    *   Compute `contract_hash = sha256_hex(canonical_span_free_contracts)` (deterministic empty sentinel when `f.contracts.is_empty()`), and include `contract_hash` inside `sig_text` when computing `FnIr.sig_hash`. Because `rfc-blood-matrix.md` updates `dep_env_hash` to include callee `sig_hash` values, callee contract edits automatically invalidate caller leases and verification caches.
4.  **Grammar & Diagnostics Sync (`guide.rs`, `main.rs`):**
    *   Split `contract_expr` from general `expr` in `LLGUIDANCE_EBNF` (`guide.rs`) to forbid `loop`, `while`, `for`, `match`, `?`, and bare struct literals inside contracts, and document `result` inside `STDLIB_INDEX_YAML` within the `MAX_STDLIB_INDEX_TOKENS = 2000` (`G15`) cap.
    *   Fix `cmd_check` (`main.rs`) to resolve each diagnostic's `@fn:k` handle from `ModuleIr.functions` by span instead of fabricating `@fn:{i}` from diagnostic index `i`.

### 3. Component 2: Tamper-Proof `edit-CAS` Contract Locking (`cas.rs`, `main.rs`, `wave4/stage2/cas.sn`)

Building on the shared Stage 0 `cas-patch` persistence and atomic-rollback repair owned by [rfc-blood-matrix.md](./rfc-blood-matrix.md):

1.  **Sidecar Schema v2 (`cas.rs`):**
    *   Bump `Sidecar.schema_version` from `1` to `2` (older `schema_version: 1` sidecars trigger deterministic cache regeneration).
    *   Add `pub contract_hash: String` to `FunctionLease` and `pub expect_contract_hash: String` to `PatchOp`, serialized in `render_sidecar_yaml`.
2.  **Stage 2 Self-Hosting Parity (`wave4/stage2/cas.sn`):**
    *   Add `contract_hash64: U64` to `CasLeasePod`, `CasContractLocked` to `CasStatus` (exit code `2`), and `FixContractChange` to `CasFixKind` (`auto_fixable: false, requires_human_approval: true`) in `cas_fix_policy`, keeping `abi/cas.h` `_Static_assert` checks in sync (`G8`, `G16`).
3.  **In-Memory Verify-Before-Commit Lock (`cas-patch --lock-contracts` in `main.rs` and `cas.rs`):**
    *   Validate pre-patch leases against persisted `target/sn-cache/<hash16>.yaml` (`--cache-dir`).
    *   Parse and run `Check Tier 0` on candidate `new_content` **in memory** prior to writing any `.tmp.<pid>` file.
    *   For every leased handle `@fn:k` under `--lock-contracts`, require `new_fn.sig_hash == old_lease.sig_hash`, `new_fn.contract_hash == old_lease.contract_hash`, and `new_fn.inferred_effects == old_lease.inferred_effects`.
    *   If any check fails, leave disk untouched and emit a hash-free JSONL record with `fix_kind: "contract_change"`, `auto_fixable: false`, `requires_human_approval: true`, and exit code `2`.

### 4. Component 3: `Backend Tier 1` C11 Lowering and Opt-In Host Traps (`c11.rs`)

*   **Default (`--contracts=erase`):** Emits zero contract code and byte-identical `abi/<crate>.h` headers (`0 B` SRAM/flash cost on `RP2350`, `G5`, `G16`). Proved or unproved contracts never elide `sn_div_u64`, `sn_shl_u64`, `sn_shr_u64`, or array bounds traps (`G9`).
*   **Opt-In Host Test Mode (`--contracts=trap`):**
    *   Compile-time error if `--profile rp2350` is active or if any `@crypto_leaf` function carries a contract.
    *   Lowers `requires` clauses at function entry as `if (!(<cond>)) { sn_trap(); }`, emitting a `.map.yaml` `SourceMapEntry` pointing to `Contract.span.line`.
    *   Captures return values into a typed local `_sn_result` before emitting `ensures` checks (`if (!(<cond>)) { sn_trap(); }`) with `result` bound to `_sn_result`, followed by `return _sn_result;`.
    *   Reuses existing `sn_trap()` and `srx-sn map-trap --line` (`OQ-1` resolved) so host harnesses identify whether a `requires` or `ensures` line trapped without expanding the C runtime ABI.

### 5. Component 4: Isolated Verification Crate (`crates/sn-verify`)

`crates/sn-verify` is excluded from workspace default builds (`exclude = ["crates/sn-verify", ...]`) and excluded from `G8` self-hosting. It links `srx-sn` as a local path library (zero external crates) and exposes three explicit modes:

| Mode | Availability | Mechanism | Guarantees & Scope |
| :--- | :--- | :--- | :--- |
| `--mode=diff` | Near-term (`v0.1.0`+) | Emits ISO C11 via `srx-sn emit-c11 --contracts=trap` for baseline `fn_v0` and candidate `fn_v1`, compiles a deterministic C11 test driver with `-std=c11 -pedantic-errors -Werror -fsanitize=undefined,address`, and runs boundary vectors (`0, 1, MIN, MAX, MAX-1, len=0, len=CAP`) plus `10^4` seeded PRNG inputs. | Defeats `return 0` spec gaming by checking `fn_v0(x) == fn_v1(x)` plus `ensures` under real C11 UB/overflow semantics with zero solvers. |
| `--mode=fast` (`Verify Lane V1`) | Post-`v0.2.0` (after typed SSA CFG + `SN-DEF-002`) | Pure-Rust interval + difference-bound abstract interpreter plus bounded boundary falsifier over pure scalar, `[T; N]`, and slice-length IR. | Deterministic, millisecond-class, zero external tools; returns `unknown_budget` on non-linear math or unbounded loops. |
| `--mode=smt` (`Verify Lane V2`) | Post-`v0.4.0` (`SN-W-05` / `SN-P05`) | Emits deterministic `SMT-LIB 2.6` (`QF_BV` matching exact `c11.rs` wrapping/trapping ops) to an optional external `cvc5` binary over stdio with deterministic `--rlimit=<N>` (never wall-clock-only timeouts). | Gated on `10,000`-program differential fuzzing (`0` disagreements against C11 execution); zero linked `z3-sys`. |

#### Verdict Schema, Telemetry, and Cache Isolation

*   **Separate Cache Directory:** Persists verification receipts in gitignored `target/sn-verify-cache/<hash16>.yaml` (separate `50 MiB` cap, never evicting `edit-CAS` sidecars in `target/sn-cache/`).
*   **Provenance Key:** `(verifier_version, backend_version, mode, rlimit, body_hash, contract_hash, dep_env_hash)`.
*   **Hash-Free JSONL Output (`--json`):** Every event passes `c11::scrub_source_map_for_diagnostics` (`K-INV-12`), omits raw 64-hex hashes, and emits:
    *   `h` (real `@fn:k`), `ep` (epoch), `mode` (`diff | fast | smt`), `verdict` (`verified | refuted | unknown_budget | unsupported`), `clause_kind` (`requires | ensures | equiv`), `clause_idx`, `tier0_check_ms`, `verify_ms`, `cache_hit`, `steps_used`, `step_budget`, `fix_kind`, and a capped 1-line concrete `cex` witness (for example, `inputs=(0, 255) old=42 new=0`).

## Alternatives Considered

### Alternative A: Keep Status Quo (Parse and Silently Drop `requires`/`ensures`)

*   **Pros:** Zero immediate engineering work and zero changes to `FnIr` or `Sidecar` schemas.
*   **Cons:** Leaves an active `SN-INV-01` secret-opacity bypass, an effect-purity bypass, a greedy-`{` parser bug in `parse_fn`, missing `result` scoping in `pkg.rs`, unhashed contracts in `edit-CAS`, and undocumented spec drift violating `SN-P06`.
*   **Reason for Rejection:** Rejected by author: silent dropping turns declared contracts into misleading comments and leaves live security and `edit-CAS` integrity holes in `srx-sn`.

### Alternative B: Delete `requires`/`ensures` Syntax Completely Pre-`v0.2.0`

*   **Pros:** Removes dead grammar from `frontend.rs` and `LLGUIDANCE_EBNF` (`guide.rs`), reducing `llguidance` grammar surface for `7B`–`14B` models until post-`v0.2.0`.
*   **Cons:** Churns `specs/sn.md`, `guide.rs`, `pkg.rs`, and `T-12` in `crates/srx-sn/bench/llm/tasks.yaml`, while leaving the underlying `edit-CAS` lease validation and `@fn:k` handle bugs unaddressed.
*   **Reason for Rejection:** Rejected by author: Stage 0 hygiene closes the security, parser, and `edit-CAS` gaps cleanly while preserving `T-12` and avoiding unnecessary grammar churn.

### Alternative C: Mandatory `Z3` Checking Inside `srx-sn check` (Fire Model)

*   **Pros:** Discharges scalar arithmetic and bounds contracts before code emission without a separate verification subcommand.
*   **Cons:** Violates `G1` (`p99 <= 100 ms`, zero SMT in `Check Tier 0`), breaks `SN-P01` (zero external core dependencies) and `SN-AF-012` (`z3-sys` ban), risks cross-OS solver non-determinism (`SN-P04`), and exceeds `512 MiB` SBC RAM budgets (`G4`).
*   **Reason for Rejection:** Rejected by author: incompatible with Shulni's `Check Tier 0` latency floor, zero-dependency core compiler posture, and constrained-hardware targets.

### Alternative D: Embed `srx-sn verify` or `srx-sn diff-harness` Directly Inside `crates/srx-sn`

*   **Pros:** Zero new crates under `crates/`; exposes verification directly from the single `srx-sn` binary.
*   **Cons:** Breaches `features/freeze.md` (`SN-FF-001`..`SN-FF-032`), builds static verification on an incomplete AST/type-checker before `v0.2.0` borrows and slices exist (`SN-DEF-002`), expands the `v0.4.0` `G8` `Stage 2a == Stage 2b` self-hosting compiler closure, and diverts work from `t-v01-hw-probes` and `Prangri` hosting.
*   **Reason for Rejection:** Rejected by author: placing verification in workspace-excluded `crates/sn-verify` keeps `crates/srx-sn` and `G8` self-hosting clean while still sharing one zero-dependency runner across standalone `shulni` CI and `srx-agent`.

### Alternative E: Keep C11 Differential Equivalence Strictly Inside `SharbhDev/sharbh` (`srx-agent`)

*   **Pros:** Zero new crates in `SharbhDev/shulni`; keeps all test-driver code inside `SharbhDev/sharbh`.
*   **Cons:** Prevents standalone `SharbhDev/shulni` contributors and standalone CI from running contract-locked differential equivalence tests without checking out `SharbhDev/sharbh`.
*   **Reason for Rejection:** Rejected by author (`OQ-2`): workspace-excluded `crates/sn-verify --mode=diff` serves both standalone `shulni` CI and `srx-agent` without coupling compiler internals to agent loop orchestration.

### Alternative F: Proof-Guided Elision of `Backend Tier 1` C11 Safety Traps

*   **Pros:** Could slightly reduce flash size and cycle count on `RP2350` by deleting division, shift, or array bounds guards when `V1` proves them redundant.
*   **Cons:** Turns any bug in the abstract interpreter or SMT encoding into silent undefined behavior (`G9`) and expands the Trusted Computing Base of `Backend Tier 1`.
*   **Reason for Rejection:** Rejected by author: `Backend Tier 1` C11 safety traps stay intact regardless of static verification output.

--------------------------------------------------------------------------------

## Non-Functional Requirements

*   **Security & Privacy (`SN-P02`, `G17.2`, `G17.6`, `K-INV-12`):** `Check Tier 0` rejects any contract on `@crypto_leaf` functions and any mention of `Secret<T>` parameters or secret return values with `FixKind::PqcUnsafe`. Opt-in `--contracts=trap` fails at compile time on `--profile rp2350` or `@crypto_leaf`. Every JSONL diagnostic and `sn-verify` counterexample passes `c11::scrub_source_map_for_diagnostics` and strips raw 64-hex hashes.
*   **Performance, Memory & Token Budgets (`G1`, `G4`, `G5`, `G15`):**
    *   `Check Tier 0` contract validation stays `O(AST)` with zero SMT calls (`p99 <= 100 ms` on `10k LOC`, verified by a contract-populated conformance test alongside `v_sn_03`).
    *   Default `emit-c11 --contracts=erase` adds `0 B` SRAM and `0 B` flash on `RP2350` (`<= 256 KiB` static SRAM) and `0 B` `VmRSS` on `512 MiB` SBCs.
    *   `STDLIB_INDEX_YAML` stays within `<= 2,000` tokens (`G15`) after documenting `result` binder rules.
    *   `target/sn-verify-cache/` uses an isolated `50 MiB` LRU cap so verification receipts never evict active `edit-CAS` sidecars in `target/sn-cache/`.
*   **Rollout & Rollback Safety:** Three independent opt-in layers allow instant rollback with zero repo migration:
    1.  Contract-free modules emit byte-identical C11 and `abi/*.h` headers (`G3`, `G16`).
    2.  `cas-patch` enforces contract immutability only under explicit `--lock-contracts`; `emit-c11` defaults to `--contracts=erase`.
    3.  `Sidecar.schema_version = 2` is regenerable; older `schema_version: 1` files rebuild deterministically without manual cleanup.

--------------------------------------------------------------------------------

### Additional Resources

*   [design/rfc-blood-matrix.md](./rfc-blood-matrix.md) — Shared Stage 0 `edit-CAS`, `dep_env_hash`, and `K-INV-12` baseline repair spec.
*   [dossiers/fire/README.md](../dossiers/fire/README.md) — Live `Fire v0.0.3.12` peer-language audit motivating this design.
*   [principles/soundness.md](../principles/soundness.md) — `SN-P05` zero-SMT `Check Tier 0`, optional async `cvc5`, and `PL-Bench` citation ([arXiv:2612.24169v1](https://arxiv.org/abs/2612.24169v1)).
*   [specs/sn.md](../specs/sn.md) and [specs/memory.md](../specs/memory.md) — Normative `.sn` grammar, exit codes, and 3-Stratum memory model.
*   [adr/0005-trinity-authority.md](../adr/0005-trinity-authority.md) — Repo authority split (`shulni` vs. `sharbh` vs. `prangri`) and protected manifest rules.
*   [DEFERRED.md](../DEFERRED.md) and [features/freeze.md](../features/freeze.md) — Shrink-only gap ledger and locked `v1.0.0` feature register.

### Future Improvements

*   **Bounded-slice element predicates (Post-`v0.2.0`):** Once `t-v02-borrows-handles` (`SN-DEF-002`) and `t-v02-sn-stdlib` (`SN-DEF-005`) finalize Stratum 2 `&`/`&mut` borrow semantics and `.sn`-native `ArenaSlice`, extend `Verify Lane V1` from `.len`/`.offset` metadata to bounded element-index predicates.
*   **Optional `cvc5` proof-receipt replay (`Verify Lane V2`, Post-`v0.4.0`):** After `G8` (`Stage 2a == Stage 2b`) closes and `10,000`-program differential fuzzing confirms zero `QF_BV`-vs-C11 semantic drift, enable optional cached `SMT-LIB 2.6` proof receipts under `crates/sn-verify --mode=smt --solver=cvc5 --rlimit=<N>`.

--------------------------------------------------------------------------------

## Detailed Implementation Plan

All changes below preserve zero external dependencies in `crates/srx-sn`, leave protected manifests untouched (`.srx/gates.yaml`, `.srx/c11-toolchains.yaml`, `crates/srx-sn/bench/llm/tasks.yaml`, `features/freeze.md`, `brand/themes/shulni.toml`), and coordinate shared Stage 0 `edit-CAS` cache/hash repairs with [design/rfc-blood-matrix.md](./rfc-blood-matrix.md).

### Target Files to Create/Modify

#### 1. `crates/srx-sn/src/frontend.rs` (Modify)

*   **Type / Scope:** Compiler Lexer, AST, Parser, and Formatter (`Stage 0`).
*   **Proposed Changes:** Add `pub span: Span` to `Contract` and capture the `requires`/`ensures` keyword span in `parse_fn`. Wrap contract expression parsing in `parse_fn` with `self.allow_struct_lit = false` (restoring `prev_allow`) so trailing identifiers before `{` never parse the function body as a `StructLit`. Add `FixKind::ContractChange` (`as_str() => "contract_change"`, `auto_fixable() => false`, `requires_human_approval() => true`). Update `format_module` tests if contract formatting touches spans.

#### 2. `crates/srx-sn/src/pkg.rs` (Modify)

*   **Type / Scope:** Multi-File Package Loader and AST Rewriter (`Stage 0`).
*   **Proposed Changes:** In `AstRewriter` when rewriting `f2.contracts`, push `"result"` into `local_scopes` strictly for `ct.is_ensures == true` clauses so imported `const result` bindings never rename the return-value binder. Keep `collect_module_refs` scanning contract expressions for cross-module pure helper references.

#### 3. `crates/srx-sn/src/ir.rs` (Modify)

*   **Type / Scope:** `Check Tier 0` IR Lowering, Purity, `SN-INV-01`, and Hashing (`Stage 0`).
*   **Proposed Changes:** Add `pub contracts: Vec<Contract>` and `pub contract_hash: String` to `FnIr`. In `lower_and_check`, validate every contract clause in `O(AST)` time: bind `result` to `(f.ret_ty, f.ret_is_secret)` inside `ensures` only, reject a parameter named `result` when `ensures` is present (`CONTRACT_SHADOW_RESULT`), require `IrTy::Bool` (`CONTRACT_NOT_BOOL`), reject effectful calls, `extern fn` calls, loops (`Loop`, `While`, `For`), `Yield`, `?`, and `F32`/`F64` (`CONTRACT_IMPURE` / `CONTRACT_UNSUPPORTED_EXPR`), and reject contracts on `@crypto_leaf` functions or any `Secret<T>` reference (`FixKind::PqcUnsafe`). Serialize span-free canonical contracts into `contract_hash = sha256_hex(...)` (deterministic sentinel when empty) and fold `contract_hash` into `sig_text` before computing `sig_hash` so `dep_env_hash` (updated per `rfc-blood-matrix.md` to hash callee `sig_hash` values) invalidates callers on callee contract edits.

#### 4. `crates/srx-sn/src/guide.rs` (Modify)

*   **Type / Scope:** `llguidance` EBNF Grammar and `G15` Stdlib Index (`Stage 0`).
*   **Proposed Changes:** Split `contract_expr` from general `expr` inside `LLGUIDANCE_EBNF` so grammar-constrained `7B`–`14B` decoding forbids `loop`, `while`, `for`, `match`, `?`, and bare struct literals in contract heads. Add a compact `result` binder note to `STDLIB_INDEX_YAML` while passing the `MAX_STDLIB_INDEX_TOKENS = 2000` test (`G15`).

#### 5. `crates/srx-sn/src/cas.rs` (Modify)

*   **Type / Scope:** `edit-CAS` Sidecar Schema, Lock Validator, and Hash-Free JSONL (`Stage 0`).
*   **Proposed Changes:** Bump `Sidecar.schema_version` from `1` to `2` (regenerating stale v1 cache files deterministically). Add `pub contract_hash: String` to `FunctionLease` and `pub expect_contract_hash: String` to `PatchOp`, updating `build_sidecar`, `render_sidecar_yaml`, and sidecar parsing. Add `CasError::ContractLocked(String)` and an in-memory candidate validation helper (`validate_locked_candidate`) that parses and lowers `new_content` via `Check Tier 0` and verifies `sig_hash`, `contract_hash`, and `inferred_effects` match the persisted lease before atomic `.tmp.<pid>` rename.

#### 6. `crates/srx-sn/src/c11.rs` (Modify)

*   **Type / Scope:** `Backend Tier 1` Strict ISO C11 Emitter (`Stage 0`).
*   **Proposed Changes:** Add `ContractMode { Erase, Trap }` (default `Erase`, preserving byte-identical C11 and `abi/*.h` output with zero proof-guided elision of `sn_div_u64`/`sn_shl_u64`/bounds traps). When `ContractMode::Trap` is selected, fail at compile time on `--profile rp2350` or `@crypto_leaf` functions; otherwise lower `requires` checks at function entry and `ensures` checks over a `_sn_result` return temporary using existing `sn_trap()`, emitting `.map.yaml` `SourceMapEntry` records referencing each `Contract.span.line` for `map-trap --line`.

#### 7. `crates/srx-sn/src/main.rs` (Modify)

*   **Type / Scope:** `srx-sn` CLI Entry Point (`Stage 0`).
*   **Proposed Changes:** Fix `cmd_check` (`--json`) to resolve each diagnostic's real `@fn:k` handle from `ModuleIr.functions` by span instead of diagnostic index `i`. Add `--lock-contracts` flag to `cmd_cas_patch` (calling `validate_locked_candidate` before disk write and emitting `FixKind::ContractChange` with exit code `2` on drift). Add `--contracts=erase|trap` flag to `cmd_emit_c11` and `cmd_pkg_emit_c11` (default `erase`).

#### 8. `crates/srx-sn/wave4/stage2/cas.sn`, `crates/srx-sn/wave4/stage2/abi/cas.h`, and `crates/srx-sn/wave4/stage2/stage2_driver.c` (Modify)

*   **Type / Scope:** Stage 2 Self-Hosting CAS Contract Parity (`Stage 0`, `G8`, `G16`).
*   **Proposed Changes:** Add `contract_hash64: U64` to `CasLeasePod`, `CasContractLocked` to `CasStatus` (exit code `2`), and `FixContractChange` to `CasFixKind` (`auto_fixable: false, requires_human_approval: true`) in `cas.sn`. Update `cas_check_lease` and `cas_fix_policy`, regenerate `wave4/stage2/abi/cas.h` with matching `_Static_assert` layout checks, and sync `stage2_driver.c` struct initializers.

#### 9. `crates/srx-sn/tests/conformance.rs` (Modify)

*   **Type / Scope:** Compiler Conformance and Regression Test Suite (`Stage 0`).
*   **Proposed Changes:** Add unit and integration tests covering: (a) `requires x <= MAX_VAL { ... }` uppercase-ident-before-`{` parsing; (b) `ensures result >= x` binding, `pkg.rs` `const result` non-collision, and `CONTRACT_SHADOW_RESULT`; (c) `CONTRACT_NOT_BOOL`, `CONTRACT_IMPURE`, and `SN-INV-01` `Secret<T>` / `@crypto_leaf` rejection; (d) `check --json` real `@fn:k` handle reporting; (e) `cas-patch --lock-contracts` rejecting contract weakening with exit code `2` and zero disk mutation; (f) `emit-c11 --contracts=erase` byte-identical output vs. `--contracts=trap` host trapping and `--profile rp2350` rejection; and (g) contract-populated `10k LOC` `Check Tier 0` `<= 100 ms` latency benchmark alongside `v_sn_03`.

#### 10. `DEFERRED.md` and `specs/sn.md` (Modify)

*   **Type / Scope:** Normative Spec and Honest Deferred Ledger (`Stage 0`, `SN-P06`).
*   **Proposed Changes:** Append `SN-DEF-009` to `DEFERRED.md` documenting that `Check Tier 0` validates contract typing, purity, opacity, and `edit-CAS` immutability while static proof lanes (`Verify Lane V1` and `V2`) remain deferred in `crates/sn-verify` until post-`v0.2.0` and post-`v0.4.0`. Update `specs/sn.md` with `result` binder semantics, pure `contract_expr` rules, `Sidecar` schema v2 (`contract_hash`), `--lock-contracts`, and `--contracts=erase|trap`.

#### 11. `Cargo.toml` (Modify)

*   **Type / Scope:** Workspace Root Manifest (`Near-Term`, `OQ-2`).
*   **Proposed Changes:** Add `"crates/sn-verify"` to `[workspace].exclude` so default `cargo build --workspace`, core `srx-sn`, and `G8` self-hosting remain strictly isolated from verification tooling.

#### 12. `crates/sn-verify/Cargo.toml` and `crates/sn-verify/src/{main.rs, diff.rs, cache.rs, jsonl.rs}` (Create)

*   **Type / Scope:** Standalone Host-Only Verification Crate (`Near-Term` `--mode=diff`; `Post-v0.2.0` `v1.rs`; `Post-v0.4.0` `smt.rs`).
*   **Proposed Changes:** Create a zero-external-dependency pure-Rust crate (`edition = "2024"`, `#![forbid(unsafe_code)]`, `unwrap_used = "deny"`, `expect_used = "deny"`, path dependency on `../srx-sn` only).
    *   `diff.rs` (Near-Term): Implement `sn-verify --mode=diff --baseline <old.sn> --candidate <new.sn> --fn @fn:k --json` generating an ISO C11 driver compiled with `-std=c11 -pedantic-errors -Werror -fsanitize=undefined,address` over boundary vectors and `10^4` seeded PRNG inputs, returning concrete `old`/`new` divergence or `map-trap` contract witnesses.
    *   `cache.rs`: Manage isolated `target/sn-verify-cache/<hash16>.yaml` with a dedicated `50 MiB` LRU cap keyed by `(verifier_version, backend_version, mode, rlimit, body_hash, contract_hash, dep_env_hash)`.
    *   `jsonl.rs`: Emit hash-free, `K-INV-12`-scrubbed 4-state JSONL records (`verified | refuted | unknown_budget | unsupported`).
    *   `v1.rs` (Post-`v0.2.0`, gated on typed SSA CFG and `SN-DEF-002`): Pure-Rust interval + difference-bound abstract interpreter and bounded falsifier for `--mode=fast`.
    *   `smt.rs` (Post-`v0.4.0`, gated on `G8` and `SN-W-05`): Optional `SMT-LIB 2.6` (`QF_BV`) stdin/stdout emitter for external `cvc5 --rlimit=<N>` under `--mode=smt`.

#### 13. `crates/sn-verify/tests/diff_contract.rs` (Create)

*   **Type / Scope:** Verification Crate Integration Tests (`Near-Term`).
*   **Proposed Changes:** Verify that `--mode=diff` accepts equivalent pure scalar/fixed-array optimizations, catches `return 0` spec gaming with concrete 1-line `K-INV-12`-scrubbed counterexamples, catches `ensures` traps via `--contracts=trap`, writes strictly to `target/sn-verify-cache/` (never touching `target/sn-cache/`), and passes deterministic cache-hit replay.

### Verification Plan

*   **Compilation and Linting (Workspace + Excluded Crate):**
    *   `cargo fmt --all -- --check`
    *   `cargo clippy --workspace --all-targets -- -D warnings`
    *   `cargo clippy --manifest-path crates/sn-verify/Cargo.toml --all-targets -- -D warnings`
*   **Unit and Conformance Tests:**
    *   `cargo test --workspace` (all existing `sn-base`, `sn-sys`, `srx-sn` tests plus new contract, `SN-INV-01`, `cas-patch --lock-contracts`, `--contracts=trap`, and `10k LOC` `G1 <= 100 ms` conformance tests)
    *   `cargo test --manifest-path crates/sn-verify/Cargo.toml` (differential equivalence, `return 0` detection, cache isolation, hash-free JSONL assertions)
*   **C11 Sanitizer & Stage 2 Parity Verification (`G8`, `G9`, `G16`):**
    *   Compile generated `wave4/stage2/abi/cas.h` and `emit-c11 --contracts=trap` test outputs under host C11 compiler with `-std=c11 -pedantic-errors -Werror -fsanitize=undefined,address`.
    *   Confirm contract-free `.sn` probes produce byte-identical `emit-c11` output and `abi/*.h` headers.
*   **Repository Governance & Documentation Checks:**
    *   `cargo xtask docs check --strict`
    *   `cargo xtask plan check`
    *   `cargo xtask agents check`
    *   `cargo xtask gates check` (confirms `.srx/gates.yaml` `18 + 7`, `.srx/c11-toolchains.yaml` `6`, and `tasks.yaml` `30` remain unchanged)
    *   `cargo xtask site check`
    *   `cargo xtask hook pre-commit`
*   **Deferred `Verify Lane V2` Gate (Post-`v0.4.0` Only):**
    *   `10,000`-program differential fuzzing confirming `0` soundness disagreements between `QF_BV` `SMT-LIB 2.6` verdicts and `Backend Tier 1` C11 execution before enabling `--mode=smt` outside experimental tests.

--------------------------------------------------------------------------------

*Drafted with EGM*
