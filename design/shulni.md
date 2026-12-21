# Sharbh Two-Track Architecture: Track A Baseline and Track B (`Pratyangira` + `Shulini`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Date:** 2026-12-20
* **Version:** `0.0.1`
* **Status:** Draft
* **Standard:** ASD-STE100 Issue 9 (Simplified Technical English)
* **References:** [Master Architecture](https://github.com/SharbhDev/sharbh/blob/main/design/architecture.md) | [Roadmap](https://github.com/SharbhDev/sharbh/blob/main/design/roadmap.md) | [GUI & Web Renderer](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md) | [Dedicated Design System](https://github.com/SharbhDev/sharbh/blob/main/design/brand.md) | [Shulini Spec](../specs/sn.md) | [Design Index](https://github.com/SharbhDev/sharbh/blob/main/dossiers/README.md) | [ADR Index](https://github.com/SharbhDev/sharbh/blob/main/adr/README.md) | [Workspace Rules](https://github.com/SharbhDev/sharbh/blob/main/AGENTS.md)

*Sync note:* Unregistered `srx:sync` markers stay omitted until `srx-docgen` adds sync IDs for this document (same rule as [renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md)).

---

## Overview

This document specifies a two-track architecture for Sharbh. Track A ships production releases on schedule. Track B develops a first-party language and low-memory GUI stack behind pass/fail gates.

* **Track A (Production Baseline):** Uses stable Rust (`Edition 2024`, Cargo resolver `3`, MSRV `1.92.0+`), patched `gpui 0.3.x` (`srx-ui` Checkpoint `0D`), `ratatui 0.30.x` (`srx-tui`), `srx-web`, `srx-mobile`, and `wasmtime` (`WASI 0.3`). It also uses audited `Foundation` crates (`tokio`, `rustls`, `ring`, `iroh`, `cedar-policy`, `rusqlite`, `tree-sitter`, `ropey`, `loro`, `alacritty_terminal`). Track A keeps the `30 + 4 + 2 + 8 = 44` roadmap crate partition defined in [roadmap.md](https://github.com/SharbhDev/sharbh/blob/main/design/roadmap.md) and [renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md). (Root [Cargo.toml](https://github.com/SharbhDev/sharbh/blob/main/Cargo.toml) currently holds `30` active members plus `7` excluded `srx-*` crates = `37` checked-in crates.) Track B delays never block Track A releases, CI merges, or `.githooks/pre-commit`.
* **Track B (Parallel First-Party Stack — `Sharbh -> Pratyangira -> Shulini`):** Evolves outside root [Cargo.toml](https://github.com/SharbhDev/sharbh/blob/main/Cargo.toml) during Waves 0–1 under the **Misery Floor** (constrained hardware, scarce power, and local `7B`–`14B` language models).
  * **Sharbh (`ADE`, Agentic Development Environment):** Migrates selected app crates across Waves 1–3 behind stable seams. Commodity `Foundation` crates stay behind Sharbh traits unless a dedicated ADR overrides one crate.
  * **`srx-sbc` and `Pratyangira` (`srx-gui`):** `Pratyangira` is the brand name for Sharbh's low-memory GUI wing (named after the second wing of Sharabheshwara in [ICONOGRAPHY.md](https://github.com/SharbhDev/sharbh/blob/main/brand/ICONOGRAPHY.md)). Wave 0 proves SBC limits with a throwaway `<= 300 LOC` probe (`G14`). Wave 2 evolves that into `srx-sbc` (minimal KMS/DRM terminal client in [SharbhDev/prangri](https://github.com/SharbhDev/prangri)). Desktop `srx-ui` stays on `gpui 0.3.x` until OS integration leaves justify replacement.
  * **`Shulini` (`.sn`):** Brand name for the first-party language (first wing of Sharabheshwara). `Shulini` is an expression-oriented systems and UI language. Strict ISO C11 (`sn-emit-core`) is its sole Wave 0–3 backend. Direct `wasm32`/`WASI 0.3` (`sn-host`) waits until `v0.4.0` `srx-wasm`.

---

## The Problem

Sharbh needs a path beyond current desktop footprints and Rust authoring overhead without stopping `v0.1.0` through `v0.4.0` releases. Five bottlenecks drive this design:

1. **GUI lifetime and observer friction in Rust:** Cyclic widget trees push Rust UIs toward `Rc<RefCell<...>>` or `Entity<T>` graphs and observer leaks (`VER-SURF-26`, `50` `ThreadFirst` <-> `IdeFull` mode morphs). Incremental UI rebuilds (`<= 5 s` target, `5–10 s` warning, `> 10 s` hard fail in [renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md)) delay agent iteration.
2. **Hardware and power floor mismatch:** Desktop `srx-ui` budgets `<= 180 MiB` idle `PSS` (Proportional Set Size; `> 250 MiB` `VmRSS` Resident Set Size hard fail) and relies on Metal, Vulkan, DirectX, or Mesa `Lavapipe`. That footprint fails a `512 MiB` Linux ARM SBC (`<= 32 MiB` idle `VmRSS` target) and cannot emit static no-MMU binaries for `RP2350` (`520 KiB` SRAM).
3. **Hypothesis — `7B`–`14B` local LLM friction on Rust:** Small local models may spend extra tokens and retries on explicit lifetimes, macros, separate sync/async function types, and multi-page errors. Gate `G2` tests this hypothesis against a harness-matched Rust baseline.
4. **Divergent external experimental languages:** [blood/README.md](https://github.com/SharbhDev/sharbh/blob/main/dossiers/blood/README.md), [fire/README.md](https://github.com/SharbhDev/sharbh/blob/main/dossiers/fire/README.md), and [rattle/README.md](https://github.com/SharbhDev/sharbh/blob/main/dossiers/rattle/README.md) explore effects, AST hashing, and contracts as `Interop` targets. None co-designs syntax, capability seams, and a Misery Floor UI for Sharbh. `anthropics/rattle` is an x86-64 research preview with unaudited folder-specific license exceptions.
5. **Full-rewrite stall risk:** Stopping Track A (`gpui 0.3.x` Checkpoint `0D`, the `srx-ui` gate milestone) to build a compiler and desktop GUI (`2–4` person-years estimated in [renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md)) leaves Sharbh without a shippable product.

---

## Goals

* **Track A Continuity:** Ship Sharbh `v0.1.0` through `v0.4.0` on stable Rust (`1.92.0+`) and patched `gpui 0.3.x`. Keep zero Track B build or runtime dependency in Track A.
* **Dual Hardware Floor (Misery Floor):**
  * **SBC Floor (`sn-emit-core` / `srx-sbc`):** Combined idle `VmRSS <= 32 MiB` (`<= 24 MiB` probe target), `0 Hz` / `< 0.5%` dormant CPU (`0` periodic idle timers over `60 s`), zero `Lavapipe` link, and zero resident `wasmtime` engine on a `512 MiB` Linux ARM SBC.
  * **MCU Floor (`sn-emit-core` / `RP2350`):** Static, no-MMU, zero-heap binaries. Keep post-link static stack, arenas (including `CryptoArena`), and ISR headroom `<= 256 KiB` SRAM on Cortex-M33 (`Thumb-2`) and Hazard3 (`RV32IMAC`).
* **`7B`–`14B` Local LLM Efficiency (`G2`, `G15`):** On a pinned 30–50 task benchmark (`N >= 3`), beat or match **harness-matched constrained Rust** on `pass@1` and total tokens until checks pass. Report confidence intervals.
* **Fast Tier 0 Checks (`G1`):** Keep warm incremental type, region, and effect checks at `p99 <= 100 ms` on a `10k LOC` module. Exclude SMT solvers from Tier 0.
* **Segmented `srx-sbc` First, Desktop Later (`G14`):** Prove `<= 32 MiB` SBC limits via a throwaway `<= 300 LOC` Wave 0 probe (`G14`). Then build `srx-sbc` once in `.sn` in Wave 2. Keep desktop `srx-ui` on `gpui 0.3.x` until desktop OS leaves justify replacement.
* **Quantized Visual Parity (`G13`):** Pass `WCAG 2.1` (`4.5:1`, `7.0:1`, `3.0:1`) and Machado `CVD` (color vision deficiency) `ΔE_OK >= 0.12` on post-quantization `RGB565` and 256-entry `DRM_FORMAT_C8` lookup tables (LUTs) emitted by `srx-docgen` in Wave 2 (after `G0`/`G2`/`G14` pass).
* **Gated Incremental Migration (`G0`–`G17`):** Migrate selected crates across Waves 0–3 with one-restart rollback (`SRX_BACKEND_<CRATE>=rust`, `SRX_GUI_BACKEND=gpui|srx-sbc`). Keep audited `Foundation` crates behind traits unless an ADR overrides one crate.
* **Typed Post-Quantum Cryptography (`G17`):** Enforce compile-time secret opacity (`SN-INV-01` affine `Secret<T>` handle in non-LTO `HostOsSlab` or `McuStaticVault`) and `! {PqcKem, PqcSign, Entropy}` effect checks. Use a hybrid NIST suite (`X25519MLKEM768`, `MLDSA65-Ed25519`, `XChaCha20-Poly1305`, `BLAKE3` / `SHA-384`, verify-only `SLH-DSA` on `RP2350`) inside external pre-linked non-LTO archives.

---

## Non-Goals

* Do not let Track B block Track A releases, CI merges, or `.githooks/pre-commit`.
* Do not edit Track A PQC runtime crates (`srx-policy`, `srx-sandbox`, `srx-relay`) in Track B's Wave 0–1 kickoff. Put those changes in a separate Track A PQC ADR.
* Do not run a full simultaneous rewrite or halt `gpui 0.3.x` Checkpoint `0D`.
* Do not build a Rust-first `Pratyangira` runtime. Allow only the throwaway `<= 300 LOC` Wave 0 probe (`G14`).
* Do not build a direct `sn-host` (`wasm32`/`WASI 0.3`) compiler backend before `v0.4.0` `srx-wasm` ships.
* Do not replace pure-Rust `srx-docgen` in `.githooks/pre-commit` during Waves 0–3.
* Do not replace canonical plain-text `.sn` files in Git with a binary-only AST database.
* Do not add multi-shot resumable effect continuations, `setjmp`/`longjmp`, or GNU C extensions in v1.
* Do not require `LLVM` or Mesa `Lavapipe` on target devices.
* Do not compile cryptographic, `zeroize`, or `subtle` code through Stage 1 ISO C11.
* Do not copy code, grammars, or schemas from `anthropics/rattle` before a folder-level license audit passes.
* Do not link `z3-sys` or invoke `cbindgen` (`MPL-2.0`, banned in [deny.toml](https://github.com/SharbhDev/sharbh/blob/main/deny.toml)).
* Do not duplicate `brand/tokens.toml` `OKLCH`/`WCAG`/`CVD` color math inside `srx-sn` (`srx-docgen` owns it).
* Do not build a general CSS Flexbox engine when weighted split trees and `NormalizedTileGrid` (bounded grid layout) cover terminal and ADE surfaces.
* Do not use `prx` as a crate or CLI prefix. `srx-gui` and `srx-sbc` follow the `srx` crate prefix rule in [AGENTS.md](https://github.com/SharbhDev/sharbh/blob/main/AGENTS.md) §3.

---

## Open Questions

* **OQ-1 (Closed — Stage 1 C11 Toolchain Pin):** Resolved in [specs/sn.md](../specs/sn.md) §7 via `.srx/c11-toolchains.yaml` (pinned compiler versions, per-OS flags/sanitizers, and `sha256_file` digest checks across macOS, Linux, Windows MSVC, and `RP2350`).
* **OQ-2 (Closed — KMS `DRM_FORMAT_C8` Support):** Resolved in [specs/sn.md](../specs/sn.md) §7: `srx-sbc` probes `drmModeGetPlane` at startup for `DRM_FORMAT_C8` plus `GAMMA_LUT` support and falls back automatically to vblank-locked double-buffered `RGB565` (`7.91 MiB` at `1080p`).
* **OQ-3 (Closed in `2a974dc` — Wing Spelling Standardization):** `brand/ICONOGRAPHY.md:33` standardized to `Shulini` (matching `adr/0009-shulini.md` and `.srx/ste-glossary.toml`).
* **OQ-4 (Closed — `llguidance` Dependency Audit):** Verified `MIT` / `Foundation` (`v1.11.0`) in [llguidance Dossier](https://github.com/SharbhDev/sharbh/blob/main/dossiers/llguidance/README.md). Remains strictly optional (`srx-llm --features local-infer`); root `Cargo.toml` defers adding it until Wave 0 `G2` optional-mask testing checks MSRV `1.92.0+` and `p95 <= 50 ms` ([specs/sn.md](../specs/sn.md) §7).
* **OQ-5 (Native Emitters vs. Permanent ISO C11):** After Wave 3, evaluate whether four direct native emitters (`ARM64`, `x86-64`, `Thumb-2`, `RV32IMAC`) justify their maintenance cost over permanent cross-compiled ISO C11.
* **OQ-6 (Closed — `rustls` Hybrid KEM Provider):** Resolved in [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md): keep `aws-lc-rs` and `aws-lc-sys` banned in [deny.toml](https://github.com/SharbhDev/sharbh/blob/main/deny.toml) and wire a custom `rustls::crypto::CryptoProvider` combining `ring` with `libcrux-ml-kem` (`Apache-2.0`) for `RFC 10024` `X25519MLKEM768`.
* **OQ-7 (Closed in [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md) — Draft OIDs, `X-Wing`, and `RP2350` Isolation):** Pins `id-MLDSA65-Ed25519-SHA512` OID `1.3.6.1.5.5.7.6.48` (`COMPSIG-MLDSA65-Ed25519-SHA512`) and `X-Wing` trailing label `0x5c2e2f2f5e5c` (`\.//^\`, `draft-connolly-cfrg-xwing-kem` `-04`..`-11`). Enforces ARMv8-M TrustZone/MPU on Cortex-M33 and PMP on Hazard3, with a fail-closed `RV32IMAC` verify-only waiver until a constant-time kernel clears `G17.2`.

---

## Critical User Journeys (CUJs)

### CUJ 1: Track A Ships Checkpoint `0D` Without Track B Coupling

* **Given:** Track B is active in Wave 0 (`srx-sn` is excluded from root [Cargo.toml](https://github.com/SharbhDev/sharbh/blob/main/Cargo.toml)) and fails an experimental `G2` run.
* **When:** A maintainer runs `cargo test --workspace`, `cargo deny check`, and `cargo xtask docs check` to publish a Track A release.
* **Then:** All Track A checks exit `0`. `.githooks/pre-commit` uses pure-Rust `srx-docgen`. `gpui 0.3.x` Checkpoint `0D` ships without any `.sn` or `srx-sn` artifact.

### CUJ 2: Wave 0 Probe Verifies Misery Hardware Floors (`G14`, `G5`)

* **Given:** Stage 1 `srx-sn` emits strict ISO C11 for a `512 MiB` Raspberry Pi Zero 2 W and an `RP2350` board (`520 KiB` SRAM).
* **When:** CI runs the throwaway `<= 300 LOC` KMS/DRM + glyph cache + stub `srxd` probe on the SBC and a static cooperative state machine on `RP2350`.
* **Then:** The SBC measures `<= 32 MiB` combined idle `VmRSS`, `0` periodic idle timer syscalls over `60 s`, `<= 5%` CPU at `30 Hz` flood, `<= 40 ms` echo `p99`, and zero `Lavapipe` link. `RP2350` post-link `.su`/`.stack_sizes` closure measures `<= 256 KiB` SRAM on Cortex-M33 and Hazard3.

### CUJ 3: Local `7B`–`14B` Agent Patches a `.sn` Function via `edit-CAS` Handle

* **Given:** A local `7B` or `14B` model edits one `.sn` function inside a Refinery worktree (`~/Knowledge/worktrees/sharbh-<slug>`; Refinery is Sharbh's parallel worktree orchestrator).
* **When:** The harness gives the model the target function body, same-module inferred effect rows, `<= 2,000`-token `sn-base`/`sn-sys` signature index, and ephemeral ID `(ep, "@fn:3")`. The harness stores full hashes sidecar-side.
* **Then:** Valid edits pass Tier 0 checks in `p99 <= 100 ms`. Errors emit a 1-line JSONL diagnostic with `fix_kind` and a minimal delta (zero raw hashes). Concurrent rebase conflicts fail closed with a refreshed-handle delta.

### CUJ 4: Wave 1 Integer/String Canary Parity and One-Restart Rollback (`G3`)

* **Given:** `srx-lint` (zero `f64` math) has a `.sn` implementation alongside authoritative Rust `crates/srx-lint`.
* **When:** Contributors run `>= 100` commits **and** a `60-day` soak across macOS ARM64, Linux x86-64/ARM64, and Windows x86-64.
* **Then:** The shadow `.sn` binary produces `100%` byte-identical lint output without blocking commits. Setting `SRX_BACKEND_SRX_LINT=rust` reverts any default flip in `<= 1` command or restart with zero data loss.

### CUJ 5: User Runs `srx-sbc` on SBC and Toggles Clients on Desktop (`StranglerSeam`)

* **Given:** Track A `srx-ui` (`gpui 0.3.x`) and Track B `srx-sbc` (`.sn`) consume `srx-kit` semantic ViewModels and `srx-proto` `UDS` (Unix Domain Socket) RPC against `srxd`.
* **When:** A user runs `srx-sbc` on a `512 MiB` ARM SBC, or toggles `SRX_GUI_BACKEND=gpui|srx-sbc` on a desktop workstation (`srx-gui` is reserved for future desktop replacement).
* **Then:** Both clients honor `brand/tokens.toml` semantics (`SafetyCapsuleStyle` sealed risk-badge style, polarity themes, `cvd_safe`), preserve `ui-state.v1.json` (saved pane/layout state) and active `srxd`/`srx-pty` sessions, and meet their latency class (`<= 40 ms` SBC echo / `30 Hz` stream, or `<= 16.67 ms` Desktop).

---

## Technical Plan (Architecture)

### 1. Two-Track Parallel System Topology

Track A owns four shared seams during Waves 0–2: `brand/tokens.toml` (`srx-docgen`), `srx-proto` (framed `UDS` RPC) plus `ModuleSeam` (tracked C `.h` seam headers / future `WIT`), `srx-kit` `StranglerSeam` (in-process `ViewModel` / `UiIntent`), and `UiTelemetrySink` / `ADEMark` / `VER-SURF-*` (UI telemetry, brand-mark, and surface-test contracts in [renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md#appendix-reference-tables)).

```mermaid
flowchart TD
    subgraph TA["Track A: Production Baseline (Rust 1.92.0+, 44-crate roadmap)"]
        A1["Sharbh Rust Core (srxd, srx, srx-kit)"]
        A2["gpui 0.3.x (srx-ui 0D) + ratatui (srx-tui) + srx-web + srx-mobile"]
        A3["Audited Foundation Crates (rustls, ring, tokio, iroh, cedar, sqlite)"]
        A1 --> A2
        A1 --> A3
    end

    subgraph SEAMS["Shared Seams (Track A Authoritative)"]
        S1["brand/tokens.toml via pure-Rust srx-docgen"]
        S2["srx-proto (UDS) + ModuleSeam (tracked abi/*.h)"]
        S3["srx-kit StranglerSeam (ViewModel / UiIntent)"]
        S4["UiTelemetrySink + ADEMark + VER-SURF-*"]
    end

    subgraph TB["Track B: Parallel Stack (Sharbh, srx-sbc / Pratyangira, Shulini)"]
        B0["Wave 0: Blood Spike (G0) + Pi Probe (G14) + G2 Bench + srx-sn (C11)"]
        B1["Wave 1: srx-lint G3 canary + srx-proto non-crypto + srx-flow/tools"]
        B2["Wave 2: srx-sbc (KMS .sn) + srx-editor/kit/agent/llm/mcp/vcs"]
        B3["Wave 3: App-layer srxd, srx-pty, srx-relay, srx-store, srx-mobile"]
        B4["Wave 4: Self-host Shulini (2a == 2b) + optional native emitters (OQ-5)"]
        B0 --> B1 --> B2 --> B3 --> B4
    end

    TA --> SEAMS
    SEAMS --> B1
    SEAMS --> B2
    SEAMS --> B3
    B2 -. "SRX_GUI_BACKEND=srx-sbc or gpui (desktop)" .-> A2
    B4 -. "Optional Track A app exit after G0-G17 pass" .-> TA
```

### 2. `Shulini` (`.sn`) Language and Compiler (`srx-sn`)

`srx-sn` starts as a Rust bootstrap compiler excluded from root [Cargo.toml](https://github.com/SharbhDev/sharbh/blob/main/Cargo.toml) and invoked with `cargo xtask`. It compiles canonical formatted plain-text `.sn` files through one typed SSA IR.

* **Terminology (`Stage 1` vs. `Stage 2` vs. `native emitters`):**
  * **`Stage 1`:** Rust bootstrap compiler (`crates/srx-sn`) emitting strict ISO C11.
  * **`Stage 2a` / `Stage 2b`:** Self-hosted `srx-sn` written in `.sn`. `Stage 1` compiles `Stage 2a`. `Stage 2a` then compiles `Stage 2b`. Gate `G8` checks `SHA-256(Stage 2a) == SHA-256(Stage 2b)` on 3 OSes.
  * **Native emitters (`OQ-5`):** Optional direct `ARM64`, `x86-64`, `Thumb-2`, and `RV32IMAC` code generators evaluated only after Wave 3.
* **No-lifetimes, no-macros surface syntax:** Uses one loop form, one `match` form, nominal records/enums, and zero implicit coercions. The compiler infers local arena lifetimes and intra-module effect rows. Public module exports require explicit parameter types, return types, effect rows (`! {Io, Timer}`), and optional `requires`/`ensures` clauses.
  * Illustrative `.sn` contract (not production code):

  ```text
  pub fn format_badge(label: Str, width: U16) -> Result<Badge, FitErr> ! {} {
      let clipped = slice_fit(label, width)?
      Ok(Badge { text: clipped, tone: Token::SafetyWarn })
  }
  ```

* **Memory, error, and contract model:**
  * **Memory:** Functions default to lexical arena allocation. Host targets (`Desktop`, `SBC`) also allow an explicit bounded pool allocator behind `! {Alloc}`; `RP2350` forbids heap allocation. Returned values copy out or allocate into a caller-supplied arena.
  * **Errors:** Fallible functions return explicit `Result<T, E>` values propagated with `?` (no hidden exceptions or unwinding).
  * **Contracts & tiers:** `Tier 0` checks types, regions, and effects (`p99 <= 100 ms`). `Tier 1` runs unit tests and debug-mode `requires`/`ensures` assertions. `Tier 2` runs asynchronous `srx-verify` (`cvc5` `Interop`, cached by AST/spec hash).
* **`sn-emit-core` backend (sole Wave 0–3 backend — strict ISO C11):**
  * Emits strict ISO C11 (`-std=c11 -pedantic-errors -Werror`, providing `_Static_assert`, `_Alignas`, and `_Atomic`). Pass `-ffp-contract=off` (`/fp:strict` on MSVC) for any FP module that needs cross-OS bit identity.
  * Lowers integer math to unsigned `uintN_t` wrapping with explicit trap checks, uses `memcpy` for type punning, initializes all locals, and avoids strict-aliasing casts.
  * Writes ephemeral C files under gitignored `target/sn/`. Writes committed `.h` seam headers under tracked `abi/` directories (never under `target/sn/`).
  * Emits deterministic source maps `(file, line, col, fn_path, body_hash)` so `srx doctor` (Sharbh's diagnostic command) and `.srxcap` (Sharbh's diagnostic capture archive) map generated frames back to `.sn` lines.
* **Deferred `sn-host` backend (`wasm32` / `WASI 0.3`):** Deferred until `v0.4.0` `srx-wasm` ships (`adr/0007-sandbox.md`). If early `wasm32` builds are needed before `v0.4.0`, compile strict C11 with `clang --target=wasm32-wasip2`.
* **External non-LTO crypto archive boundary:** Workspace `[profile.dist]` sets `lto = "thin"` and `strip = "symbols"`, which Cargo applies globally. Build cryptographic, `subtle`, `zeroize`, and `HostOsSlab`/`McuStaticVault` code strictly as external pre-linked C-ABI static archives (`.a`, `-fno-lto`, `embed-bitcode=no`). Verify `G9`/`G17` `objdump` checks on the **pre-strip** linked binary and confirm executable sections match the shipped stripped binary byte-for-byte.

### 3. Memory, Effects, Concurrency, and `extern` Capability Leaves

* **Single-shot effects in ISO C11:** A single-shot handler resumes its caller at most once (no backtracking). `sn-emit-core` lowers nested `Io`/`Timer`/`Task` effects into hoisted C11 state-machine structs with offset-only live slices (no raw pointers across yields), zero `setjmp`/`longjmp`, and zero GNU extensions. Low-level lowering limits live in future `specs/sn.md`.
* **Disjoint sub-frame overlapping and `G11` indirect calls:** `sn-emit-core` overlaps disjoint sibling call sub-frames inside C11 unions to keep `RP2350` static SRAM tight. `G11` bans direct/mutual recursion across effect boundaries and unannotated indirect calls. Closures and trait calls use monomorphization or closed-enum defunctionalization.
* **Suspension safety and bounded `Draining` quarantine (`G12`):**
  * The compiler forbids holding locks or mutable borrows across yielding calls (matching `await_holding_lock = "deny"` in [Cargo.toml](https://github.com/SharbhDev/sharbh/blob/main/Cargo.toml)).
  * The OS reactor (`io_uring`, `kqueue`, `IOCP`) owns fixed I/O slabs and issues opaque `u64` `(index, generation)` `BufLease` handles.
  * When code cancels a lexical nursery, in-flight leases enter a bounded `Draining` quarantine until terminal `CQE` (completion queue entry), `kqueue`, or `CancelIoEx` events arrive.
  * Exceeding the `Draining` slot cap returns `Err(SlabExhausted)` backpressure. Stuck operations past a drain deadline escalate to `close()`/`shutdown()` on the FD or worker abort.
  * Uninterruptible C calls (`fsync`, DNS lookup, SQLite steps) carry the `BlockFfi` effect and run in partitioned bounded pools (`net`, `fs`, `db`) so slow DNS never blocks DB or UI reads.
  * One `sn-sys` reactor leaf per target family shards per-core event loops (no `SQPOLL`), forbids active periodic idle timers, forbids spin-backoff waits, and replaces `RP2350` `1 kHz` `SysTick` with tickless `WFI`/`WFE`.
* **Stdlib split and `extern` classes:**
  * Splits the `<= 15`-module stdlib into pure `sn-base` (zero-alloc) and `sn-sys` (OS/hardware effects) to keep the prompt index at `<= 2,000` tokens (`G15`).
  * `SyscallLeaf` wraps small OS/MMIO shims (`unsafe_code = "deny"`, `undocumented_unsafe_blocks = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`, with narrow `#[allow(unsafe_code)]` on `extern` calls only).
  * `FoundationBridge` wraps coarse-grained plain-data RPC adapters for `rustls`, `iroh`, `cedar-policy`, `rusqlite`, `tree-sitter`, `ropey`, `loro` (CRDT persistence library), and `alacritty_terminal`.
  * Every seam carries a `u32` `SRX_ABI_VERSION` (fail closed on mismatch), tracked `.h` headers under `abi/` (zero `cbindgen`), C11 `_Static_assert` plus Rust `size_of`/`offset_of!` tests, and `catch_unwind` guards (`G16`).

### 4. First-Class Post-Quantum Cryptography (PQC) Architecture (`G17`)

`Shulini` enforces PQC safety through types, effect rows, and isolated external archives. Track A runtime PQC changes (`srx-policy`, `srx-sandbox`, `srx-relay`, `srx-pqc-sys`) live in [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md) so Track B never couples into Track A.

* **Layering (`sn-base::crypto` vs. `srx-pqc-sys`):**
  * Pure, `no_std`, zero-alloc `sn-base::crypto` (`#![forbid(unsafe_code)]`) defines `DomainTag`, `Aad`, `KeyHandle`, `Secret<T>`, 6 core verbs (`kem_encap`, `kem_decap`, `sign`, `verify`, `seal`, `open`), plus `keygen`, `wrap`, and `unwrap` (`9` verbs total). Its summary fits in `<= 260` tokens; canonical byte-size tables live in future `specs/sn.md`.
  * `sn-sys::entropy` and external static archive `srx-pqc-sys` (`libcrux-ml-kem`/`libcrux-ml-dsa` `Apache-2.0`, or PQCA `mldsa-native`/`mlkem-native` `Apache-2.0 OR ISC OR MIT`) provide entropy and constant-time kernels. Audit status of each candidate is verified by `G17` before use; RustCrypto `ml-kem`/`ml-dsa` serve strictly as dev-only fuzz oracles.
* **`SN-INV-01` typed-secret opacity (`HostOsSlab` vs. `McuStaticVault`):**
  * **`SN-INV-01`** governs compile-time `Secret<T>` opacity. Runtime `K-INV-12` (`crates/srx-policy/src/secrets.rs`) stays strictly an `aho-corasick` prefix scanner.
  * `Secret<T>` is an affine `u64` `(index, generation)` handle (ABA-safe). It forbids `Clone`, `Display`, `Debug`, `Serialize`, indexing, slicing, `Eq -> Bool` (`ct_eq` only), and untagged `extern` escapes. Public companion metadata (`CryptoSuite`, `key_id`, `epoch`, digest) supports operations logs and `.srxcap`.
  * **`HostOsSlab` (Linux, macOS, Windows):** Uses non-LTO pinned memory (`mlock` / `VirtualLock`; `MADV_DONTDUMP` and process-global `PR_SET_DUMPABLE=0` on Linux; `mlock` + core-limit policy on macOS). Fails closed if `mlock` returns `ENOMEM`/`EPERM` against `RLIMIT_MEMLOCK`. On cancel, marks `SecretLease` `Revoked` and zeroizes after terminal `CQE`, `kqueue`, or `CancelIoEx` (bounded by a slot-drain timeout).
  * **`McuStaticVault` (`RP2350`, no MMU):** Allocates compile-time fixed slot counts per key class (`32 B` seeds, `2,400 B` `ML-KEM-768`, `4,032 B` `ML-DSA-65`) charged inside the `<= 256 KiB` SRAM cap. TrustZone/MPU/PMP isolation and the `RV32IMAC` verify-only waiver are pinned in [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md).
  * **Trap and `wasm32` safety:** C11 arithmetic traps and OOM exit through a task-scoped slab reaper that revokes and zeroizes owned slots without unwinding. On future `sn-host` (`v0.4.0`), `wasmtime` guest fuel does **not** hide host wall-clock timing; host crypto calls must execute in constant time or fixed worst-case padded time.
  * **Prefix scrubber rule (`crates/srx-sandbox/src/scrub.rs`):** Keep `OVERLAP_BYTES = 256` inside `StreamingSecretScrubber`. Raw/base64 lattice keys lack fixed ASCII prefixes and fail `String::from_utf8`. Put short (`< 32 B`) armor headers on exported/wrapped keys, match exact canary bytes in `G17` tests, and treat unarmored raw binary dumps from external tools as outside prefix-scan scope.
  * **JSONL safety:** Mark unsafe PQC edit suggestions (`Secret<T>` removal, capability widening, fixed seed, suite downgrade) `auto_fixable: false` and `requires_human_approval: true`.
* **Hybrid suite, nonces, hashes, and `TOFU` rollback:**
  * **TLS 1.3 KEM (`RFC 10024`):** `X25519MLKEM768` (`1,216 B` client / `1,120 B` server share; NIST Category 3 on `ML-KEM-768`, ~128-bit classical on `X25519`). Note `crates/srx-relay/src/sni.rs` (`handle_stream_inner`) already loops multi-segment TCP reads up to `4,096 B`; Track A ADR adds `1,216 B` tests and checks multi-record `0x16` TLS reassembly. Note `crates/srx-sandbox/src/proxy_server.rs` builds an outbound `rustls::ClientConfig` (not a listener).
  * **Standalone KEM:** Uses `X-Wing` combiner (`0x5c2e2f2f5e5c` trailing label pinned in [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md)).
  * **Composite signing (`MLDSA65-Ed25519`):** Follows `draft-ietf-lamps-pq-composite-sigs` (OID `1.3.6.1.5.5.7.6.48` pinned in [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md)). Verifies both components, binds `CryptoSuite` in `AAD` / `M'` (the RFC domain-separated message prefix, randomizer `r`, and pre-hash `PH`), and fails closed on downgrade.
  * **AEAD and hashing:** Removes caller-supplied nonces from `seal`/`open`. Generates nonces via CSPRNG (`XChaCha20-Poly1305` 192-bit nonce, **sole AEAD allowed on `RP2350`**) or deterministic `AES-256-GCM-SIV` (host targets only; forbidden on MCU). Restricts `AES-256-GCM` to counter-managed TLS 1.3. Uses `SHA-384`, `SHAKE256`, or 48-byte `BLAKE3` XOF for Category 3+ manifest/QR commitments (`BLAKE3` 256-bit default stays for non-PQC content hashes).
  * **`V1 -> V2` `TOFU` (Trust On First Use) pinning:** Once a peer negotiates a `version: 2` PQC envelope (`CapFlags` bit in `16..=63`), the client persists `min_envelope_version = 2` and rejects future `version: 1` handshakes unless an explicit operator reset clears the pin.
* **`RP2350` profile, TRNG, and Track A wire limits:**
  * Stores a wrapped `32 B` `ML-DSA-65` seed in external Flash (device-unique OTP key wrap against SWD dumps). Streams matrix `A` in `1 KiB` `SHAKE128` tiles. Enforces mutual exclusion inside the `<= 24 KiB` `CryptoArena` (**counted inside** the `<= 256 KiB` SRAM cap). Caps crypto leaf Flash at `<= 64 KiB` per ISA (validated by a Wave 0 size table; if exceeded, raise via ADR before Wave 2). Keeps `SLH-DSA` (`FIPS 205`) verify-only on MCU (`0` sign symbols) and records sign latency (ms) and energy (mJ) in `G17.4`.
  * Seeds `CTR_DRBG` / `SHAKE-256` from `RP2350` hardware TRNG (`~7.5 kb/s` at `150 MHz`; never polls raw TRNG or raw `ROSC` ring-oscillator bits). Handles A2/A4 `PCN 28` (Raspberry Pi silicon erratum notice) stepping. Keeps SP 800-90B `RCT` (Repetition Count Test) and `APT` (Adaptive Proportion Test) enabled, documents startup wait time and power-loss reseed rules, fails closed with `Err(EntropyFault)`, and labels it "SP 800-90B-aligned, non-validated."
  * Track A wire ceilings remain intact: `MAX_PUSH_BOX_BYTES = 2,600` (`EncryptedPushBox`), `MAX_HANDSHAKE_FRAME_BYTES = 4,096` (composite `pk + sig` is `5,357 B` plus framing), QR v40 (`2,953 B`, `PairingTicket` holds a `SHA-384`/`BLAKE3`-XOF commitment hash), and frozen `SRX_MOBILE_ABI_VERSION = 1` (8-symbol C-ABI, `HardwareSig` keeps classical enclave co-signatures). Hot-path push boxes carry `16–32 B` symmetric tags; detached manifests carry `ML-DSA-65`/`SLH-DSA`.
  * Static `.sn` `! {PqcKem, PqcSign, Entropy}` checks run at compile time (including `RP2350`). Coarse-grained runtime `Cedar` authorization (`srx.cedarschema`) and `WIT` receipts (`v0.4.0` `srx-wasm`) run only on host IPC boundaries.

### 5. `srx-sbc` and `Pratyangira` (`srx-gui`) Misery UI Architecture

* **Segmented delivery:** Wave 2 `srx-sbc` evolves the `G14` `<= 300 LOC` KMS/DRM probe into a minimal single-purpose SBC terminal/ADE client (no desktop CJK IME or 4K compositor). Desktop `srx-ui` stays on `gpui 0.3.x` (or [renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md) conditional `Phase B2` 3-crate Rust fallback: `srx-gui` + layout + compositor) until OS integration leaves justify replacement.
* **Semantic ViewModels and queued reentrancy:** Shares `srx-kit` ViewModels, focus graph, `BufferRev` (monotone edit counter), and `A11yNodeSpec` (accessibility tree descriptor). UI events push `UiIntent` values into a queued command buffer so layout/paint never re-enters recursively across effect boundaries (`G11`).
* **Three bounded retained-mode arenas:** `FrameArena` (reset to `0` per frame), `PaneEpochArena` (swap-reclaimed on pane invalidation or `ThreadFirst` <-> `IdeFull` morph, `0` leaked observers), and `AtlasSlab` (fixed-capacity LRU glyph slab).
* **Quantized color, swapchains, and `Go Mono` coverage (`G13`, `G14`):**
  * Pure-Rust `srx-docgen` owns `brand/tokens.toml` math and emits `brand/generated/tokens.sn` only after `G0`/`G2`/`G14` pass (outside `.githooks/pre-commit` during Waves 0–2; `cargo xtask sn check` verifies `tokens.sn` parity in Wave 2 CI).
  * Quantizes 14 `DRM_FORMAT_C8` 256-entry LUTs (`7 polarities × 2 cvd_safe`, `<= 14 KiB`) deterministically via fixed perceptual anchors plus `OKLab` nearest-neighbor mapping. Validates post-quantization `RGB565` and `C8` pairs against `WCAG 2.1` and Machado `CVD` `ΔE_OK >= 0.12`, with opaque `SafetyCapsuleStyle` scrim/halo values (`scrim_min_alpha = 140` / `0.55`).
  * **SBC `1080p` swapchain:** Double-buffered `DRM_FORMAT_C8` (`3.96 MiB`) where KMS supports it (`OQ-2`), or vblank-locked double-buffered `RGB565` (`7.91 MiB`). Full `1080p` `RGB565` copies cost `~124 MB/s` at `30 Hz`; `G14` enforces dirty-rect row coalescing and a scroll-copy / KMS-pan fast path. Targets exclusive VT KMS/DRM on `512 MiB` SBC (desktop Wayland `wl_shm` keeps `wl_buffer.release` safety and `31.64 MiB` 4K staging outside SBC RAM).
  * **KMS glyph cache:** Pre-rasterizes `Go Mono` (`BSD-3-Clause`, Gate 2 audit scheduled at Checkpoint `0D` in [brand.md](https://github.com/SharbhDev/sharbh/blob/main/design/brand.md)) for ASCII, Latin-1, and box-drawing at pinned DPIs; renders a deterministic tofu/replacement glyph for missing CJK/emoji codepoints on `srx-sbc`.
  * **Latency classes:** Desktop `120 Hz` (`p99 <= 16.67 ms`); SBC `0 Hz` dormant, `30 Hz` stream cap, keystroke echo `p99 <= 40 ms`.

### 6. Hybrid `7B`–`14B` LLM Authoring and Patching Protocol (`G15`)

* **Disambiguated terms:** Uses **`edit-CAS`** (Compare-And-Swap) for concurrent function patching and **`content store`** for `BLAKE3` manifests.
* **Context packet (`<= 4,000` tokens):** Supplies target function body, inferred effect rows and `frame_bytes` of same-module private callees, imported public signatures, and the `<= 2,000`-token `sn-base`/`sn-sys` index.
* **Harness-side `edit-CAS` handles:** Regenerable sidecars (`body_hash`, `sig_hash`, `dep_env_hash`, `inferred_effect_hash`, `inferred_frame_bytes`) live under gitignored `target/sn-cache/` (outside protected `.srx/`, atomic temp-file + rename, `<= 50 MiB` cap). The harness maps `(prompt_epoch, "@fn:k")` to the full 5-tuple `(prompt_epoch, "@fn:k", expect_body_hash, expect_sig_hash, file_blake3)`. On cache eviction or miss, the harness rebuilds the affected module sidecar deterministically before applying edits.
* **Compact JSONL diagnostic line (zero raw hashes sent to model; transient stream exception under [AGENTS.md](https://github.com/SharbhDev/sharbh/blob/main/AGENTS.md) §3):**

  ```json
  {"ep":7,"h":"@fn:3","op":"err","code":"EFF_LEAK","loc":"src/ui.sn:42:5","fn":"render_bar","msg":"callee log_warn requires !{Io}","fix_kind":"signature_widening","delta":"- pub fn render_bar(v: View) -> Frame ! {}\n+ pub fn render_bar(v: View) -> Frame ! {Io}","check_ms":14}
  ```

* **Atomic `K <= 4` refactors and `Tier 0` bound:** Signature/effect/frame changes run a signature-only planning slice (`K <= 4` coupled functions), then apply body patches as an **atomic batch** (roll back all edits if any edit fails). When `K > 4`, the harness rejects the batch and asks the operator or larger model to split the refactor. `Tier 0` keeps `p99 <= 100 ms` via SCC (strongly connected component) memoization with bounded invalidation depth.
* **Optional `llguidance`:** Grammar masks stay disabled when `OQ-4` is unresolved or on capable cloud models. When enabled, `llguidance` compiles in `p95 <= 50 ms` and exposes `expand_callers`, `expand_callee`, `request_multi_fn_patch`, and `abort_with_reason`.
* **Unconfounded `G2` control:** `G2` runs **three arms** on identical tasks (`N >= 3`): raw Rust, **harness-matched constrained Rust** (`rustc --message-format=json` adapted to 1-line JSONL, `<= 2,000`-token index, `@fn:k` `edit-CAS`), and minimal `Shulini` (excludes `requires`/`ensures` SMT hooks and custom `llguidance` escalation actions). Reports mean and 95% confidence intervals.

### 7. Runtime `44`-Crate Roadmap Map and `7` Excluded Host Tools

Root [Cargo.toml](https://github.com/SharbhDev/sharbh/blob/main/Cargo.toml) holds **`30` active runtime members + `7` excluded host tool crates = `37` checked-in `srx-*` crates** (plus `3` vendored reference directories: `opencode`, `orca`, `rscode`). The runtime roadmap partition in [roadmap.md](https://github.com/SharbhDev/sharbh/blob/main/design/roadmap.md) and [renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md) is **`30` active checked-in + `14` planned runtime crates = `44` roadmap crates** (`30 + 4 + 2 + 8 = 44`; the `7` host tools sit outside `44`). `Foundation` crates stay permanently behind traits unless a dedicated ADR overrides one crate.

| Wave | Scope & Crates (`30` active + `14` planned = `44` runtime; `7` excluded host tools; `2` Wave 0–2 Track B + deferred `srx-gui`) | Seam / Rule | Exit Gate |
| :--- | :--- | :--- | :--- |
| **Wave 0** | **New Track B (excluded):** `srx-sn` (Rust `Stage 1`, C11 only), throwaway `<= 300 LOC` Pi + `RP2350` probes, `G2` harness | Outside root `Cargo.toml`; planned `adr/0009-shulini.md` amends `ADR-0001`/`0004`/`0006`/`0007` | `G0`, `G1`, `G2`, `G4`, `G5`, `G9`, `G11`, `G14`, `G15` |
| **Wave 1** | **Pure leaves:** `srx-lint` (`G3` canary), `srx-icons` (align separately to `brand.md` zero-dep default), non-crypto `srx-proto` structs. **Retained Rust host tools (all `7` excluded):** `srx-docgen` (pre-commit owner), `srx-xtask` (host runner through Wave 3), `srx-dossier`, `srx-track`, `srx-research`, `srx-site`, `srx-flow`. **Retained Rust leaf:** `srx-proto` crypto/`subtle`/`zeroize` (`CapabilityToken`/`ReconnectSecret` pattern in `crates/srx-proto/src/auth.rs`) | Host tools never run on SBC or `RP2350`; `srx-proto` crypto never enters C11; `G16` additive-only schemas | `G3`, `G9`, `G15`, `G16` |
| **Wave 2** | **New Track B:** `srx-sbc` (KMS/DRM `.sn` client; `srx-gui` reserved for future desktop replacement). **Migrated:** `srx-editor` (`ropey`/`tree-sitter` behind `FoundationBridge`), `srx-kit`, `srx-tui`, `srx-agent`, `srx-mcp`, `srx-llm`, `srx-vcs`, `srx` CLI. **Retained Track A:** `srx-ui` (`gpui`), `srx-drive` (CI harness), `srx-verify`, `srx-oracle`, `srx-index-sys`, `srx-onnx`, `srx-index` (`0F` crates default to Track A Rust unless a later ADR assigns one to Track B) | `SRX_GUI_BACKEND=gpui\|srx-sbc`; `tokens.sn` generated outside pre-commit; `G16` `N-1` decoders | `G4`, `G6`, `G7`, `G12`, `G13`, `G16` |
| **Wave 3** | **App runtime (after pre-`G8` audit):** `srx-kernel`, `srx-pty`, `srx-relay`, `srx-store`, `srx-sandbox`, `srxd`, `srx-mobile`. **Retained `Foundation`:** `srx-policy` (`cedar-policy`), `srx-proto-sys`, `srx-pty-sys`, `srx-sandbox-sys`, `srx-sys`, `rusqlite`, `rustls`, `ring`, `iroh`, `tokio` | `SyscallLeaf` + `FoundationBridge` stay audited Rust/C; [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md) owns `srx-pqc-sys` | `G7`, `G12`, `G16`, `G17.1`–`G17.7` |
| **Wave 4** | **Self-host & optional exits:** `Stage 2a == Stage 2b` `srx-sn` on 3 OSes; optional native emitters (`OQ-5`); optional `srx-policy` / syscall-leaf replacement after external audit | Individual external audit + fuzzing + CVE SLA per TCB (Trusted Computing Base) crate; `Foundation` crypto stays unless ADR overrides | `G5`, `G8`, `G11`, `G17.1`–`G17.7` |
| **Planned `14` Runtime Crates** | **`v0.2.0` (`4`):** `srx-collab`, `srx-design`, `srx-debug`, `srx-bots`. **`v0.3.0` (`2`):** `srx-web`, `srx-webview`. **`v0.4.0` (`8`):** `srx-wasm` (`sn-host` + `G10`), `srx-wit`, `srx-voice`, `srx-dream`, `srx-computer`, `srx-remote`, `srx-cluster`, `srx-telemetry` (per [roadmap.md](https://github.com/SharbhDev/sharbh/blob/main/design/roadmap.md)) | Default to Track A Rust unless an ADR assigns a crate to Track B after Wave 2 | `G10` (for `srx-wasm` at `v0.4.0`) |

### 8. Gate Catalog (`G0`–`G17`)

| Gate | Wave | Pass/Fail Threshold |
| :--- | :---: | :--- |
| **G0** | 0 | `Blood` spike `<= 2 weeks`; AST-hash merge spec, `<= 10%` effect overhead vs. C baseline on ARM64, `<= 256 KiB` static SRAM on Cortex-M33, clean-room IP checklist. |
| **G1** | 0 | Warm `Tier 0` check (`10k LOC`): `p99 <= 100 ms`; zero SMT solver; SCC memoization bound verified. |
| **G2** | 0 | 30–50 tasks, local `7B` and `14B` (`N >= 3`): `Shulini` beats or matches **harness-matched constrained Rust** on `pass@1` and total tokens until checks pass (report 95% CI). |
| **G3** | 1 | `srx-lint` shadow: `100%` byte-identical over `60 days` **and** `>= 100` commits on 3 OSes; `SRX_BACKEND_SRX_LINT=rust` rollback verified. |
| **G4** | 0 / 2 | `512 MiB` ARM SBC: `<= 32 MiB` idle `VmRSS`, `0 Hz` / `< 0.5%` dormant CPU, zero `Lavapipe` link (`ldd`/`dlopen`), active scroll watts recorded. |
| **G5** | 0 / 4 | `RP2350` (`520 KiB` SRAM): zero heap/MMU/`WASI`; post-link static stack + arenas (incl. `CryptoArena`) + ISR `<= 256 KiB` SRAM. |
| **G6** | 2 | `W1`–`W4`, `VER-SURF-26`, `30`, `36` ([renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md#appendix-reference-tables)): `0` leaked observers (`50` morphs), `<= 5 MiB / 1k` frames SW slope, `0` `BufferRev` edits during CJK `preedit`. |
| **G7** | 2 / 3 | Source map / DWARF v5 maps traps to `(file, line, col, fn_path, body_hash)`; `K-INV-12` scrub passes on `.srxcap` and `srx doctor`. |
| **G8** | 4 | Bit-identical `SHA-256(Stage 2a) == SHA-256(Stage 2b)` on 3 OSes. **Pre-`G8` audit** (required before Wave 3 exit): independent threat model, fuzzing corpus, and rollback drill on all Wave 3 seams. |
| **G9** | 0 / 1 | `0` UBSan/ASan/MSan/TSan hits across GCC, Clang, MSVC (`-std=c11 -pedantic-errors -Werror`); `0` GNU extensions or `setjmp`/`longjmp`; `0` erased `zeroize` calls in pre-strip `objdump`; toolchain digests pinned; `cargo deny` passes on `srx-sn`. |
| **G10** | `v0.4` (`srx-wasm`) | `>= 10,000` differential fuzz programs on the shared pure `sn-base` subset match between C11 and `wasm32`/`WASI 0.3` (deterministic trap equivalence). |
| **G11** | 0 / 4 | `0` direct/mutual effect recursion and `0` unannotated indirect calls; Cortex-M33 (`Thumb-2`) and Hazard3 (`RV32IMAC`) `.su`/`.stack_sizes` `<= 256 KiB`; `10^7`-op dual-core `SPSC` (single-producer single-consumer) `0` loss. |
| **G12** | 2 / 3 | `10,000` mid-flight `io_uring`/`IOCP`/`kqueue` cancels under ASan: `0` post-free writes; `SlabExhausted` and stuck-FD escalation verified; `100%` `extern` leaves tagged `cooperative_cancel` or `BlockFfi`; `60 s` dormant: `0` `SQPOLL`, `0` active periodic idle timers, `>= 99.9%` `WFI`/`WFE` on `RP2350`. |
| **G13** | 2 | `srx-docgen check` passes post-`RGB565` and `C8` LUT `WCAG` (`4.5:1`/`7.0:1`/`3.0:1`) and `CVD` `ΔE_OK >= 0.12`; `0` tearing / `wl_buffer` mutation errors across `1,000` frames; `1080p` blitter cap. |
| **G14** | 0 | Throwaway `<= 300 LOC` Pi Zero 2 W probe: `<= 32 MiB` combined `VmRSS` (`<= 24 MiB` target), `<= 5%` CPU at `30 Hz` dirty-rect flood, `<= 40 ms` echo `p99`, `0` periodic idle timers. |
| **G15** | 0 / 1 | `100%` concurrent `@fn:k` conflicts fail closed; atomic `K <= 4` batch rollback verified; `50 MiB` cache eviction rebuild verified; stdlib index `<= 2,000` tokens (prompt `<= 4,000`); if `llguidance` enabled, `p95 <= 50 ms`. |
| **G16** | 1–3 | `0` `cbindgen`; `100%` seams carry `SRX_ABI_VERSION`, tracked `abi/*.h`, `_Static_assert` + Rust `size_of`/`offset_of!`, `catch_unwind`, SPDX manifest (open-source license ID); additive-only `N-1` decoders across `SQLite`, `.srxcap`, `ui-state.v1.json`, `loro`, `srx-proto`; `<= 1` restart rollback. |

#### `G17` First-Class PQC Sub-Gates (External Track A PQC ADR + Waves 3–4)

| Sub-Gate | Wave | Pass/Fail Threshold |
| :--- | :---: | :--- |
| **G17.1** | 3 / 4 | `100%` NIST `ACVP` `KAT` (Known Answer Test) vectors (`FIPS 203`/`204`/`205`, implicit rejection, `RFC 10024`, `MLDSA65-Ed25519`) + `10,000` differential oracle round-trips. |
| **G17.2** | 3 / 4 | `0` secret-dependent branches/loads under `ctgrind`/Binsec; dedicated-runner `dudect` (`10^6` traces, `\|t\| < 4.5`) and `DWT CYCCNT` (ARM cycle counter) parity. |
| **G17.3** | 3 / 4 | External `.a` archive built `-fno-lto`; `0` inlined crypto or erased `zeroize` in **pre-strip** `objdump`; executable sections match stripped artifact byte-for-byte; `0` residual secret bytes after drop, `Draining` cancel, or C11 trap. |
| **G17.4** | 3 / 4 | `RP2350`: mutually exclusive `<= 24 KiB` `CryptoArena` inside `<= 256 KiB` SRAM, `<= 64 KiB` Flash per ISA, `0` `SLH-DSA` sign symbols, latency (ms) and energy (mJ) logged, `100%` fail-closed TRNG fault, `1 h` soak. |
| **G17.5** | 3 / 4 | `100%` reject of stripped/downgraded composite suites, `0` caller nonces, `V1 -> V2` `TOFU` pin blocks downgrade replay to `version: 1`. |
| **G17.6** | 3 / 4 | `SN-INV-01` compile-fail tests pass; static `! {Pqc*}` and host `Cedar`/`WIT` gates fail closed; `cargo deny` passes on `srx-pqc-sys` under [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md). |
| **G17.7** | 3 / 4 | `1,280 B` and `1,500 B` MTU multi-segment / multi-record `ClientHello` tests pass; `0` canary leaks in `OTLP`, `.srxcap`, or `srx doctor`. |

---

## Non-Functional Requirements

* **Security and Privacy:** Zero `unsafe` in normal `.sn` modules. Isolate OS calls in `SyscallLeaf` and multi-module `Foundation` crates in `FoundationBridge`. Keep crypto, `subtle`, and `zeroize` in external non-LTO `.a` archives. Scrub `.srxcap` and `srx doctor` logs through `K-INV-12` before disk write. Enforce [deny.toml](https://github.com/SharbhDev/sharbh/blob/main/deny.toml) allowlists on `srx-sn` (and `srx-pqc-sys` under its Track A ADR) via `cargo xtask`. Never write mutable sidecars inside protected `.srx/`.
* **Performance and Latency:** Desktop targets `120 Hz` (`p99 <= 16.67 ms`). `srx-sbc` targets `0 Hz` dormant, `30 Hz` stream cap, echo `p99 <= 40 ms`, and `<= 32 MiB` combined idle `VmRSS`. `RP2350` enforces `<= 256 KiB` total static SRAM. `Tier 0` check targets `p99 <= 100 ms`.
* **Rollout and Rollback:** Ship every Track B component behind opt-in switches (`SRX_BACKEND_<CRATE>=rust|sn`, `SRX_GUI_BACKEND=gpui|srx-sbc`). Enforce additive-only `N-1` schema decoding across `SQLite`, `.srxcap`, `ui-state.v1.json`, `loro`, and `srx-proto` during Waves 1–3. Rollback restores the prior runtime in `<= 1` restart with zero data loss.

---

## Risks and Mitigations

| Risk / Limit | Impact | Mitigation / Stop-Loss Trigger |
| :--- | :--- | :--- |
| **Wave 0 experiment fails (`G0`)** | `Blood` shows `> 10%` ARM64 overhead, `> 256 KiB` Cortex-M33 SRAM, or IP issue | **Stop-loss:** Do not borrow `Blood` effect lowering or AST merge design; keep Track B paused until a pure-Rust alternative passes review. |
| **Misery probe fails (`G14`)** | `srx-sbc` misses `<= 32 MiB` RSS or `<= 5%` CPU on Pi Zero 2 W | **Stop-loss:** Archive `srx-sbc` work; keep `srx-tui` (`ratatui`) as the sole low-memory client. Do not start Wave 2 UI work. |
| **LLM hypothesis fails (`G2`)** | `Shulini` trails harness-matched Rust on `7B`–`14B` models | **Stop-loss:** Pause `Shulini` syntax expansion; keep the winning JSONL/`edit-CAS`/index harness on Rust (`srx`) only. |
| **Scope & bus-factor cost** | `2–4` person-years GUI + compiler exceeds maintainer capacity | Keep Wave 0 bounded (`<= 2 weeks` `G0` experiment, `<= 300 LOC` `G14` probe, 1 SBC + 1 `RP2350` CI board). Pause Track B automatically if any gate slips two review cycles. |
| **Stage 1 C11 miscompilation or drift** | Silent UB or cross-OS divergence | Strict `-std=c11 -pedantic-errors -Werror`, `-ffp-contract=off`, UBSan/ASan/MSan/TSan (`G9`), pinned digests (`OQ-1`). |
| **Track A/B coupling drift** | Track B delays block releases or pre-commit | Separate Track A PQC ADR, pure-Rust `srx-docgen`/`srx-xtask`, excluded `crates/srx-sn`, CI isolation check (`CUJ 1`). |
| **`Draining` slab exhaustion / `mlock` failure** | Daemon livelock or `ENOMEM` crash on SBCs | Hard quarantine slot cap, `SlabExhausted`, stuck-FD `close()` escalation, explicit `mlock` fail-closed error (`HostOsSlab`, `G17.3`). |
| **PQC side-channel or Flash overflow** | Key leak or `RP2350` > `64 KiB` Flash | External `-fno-lto` `.a` archive, pre-strip `objdump` (`G17.3`), Wave 0 size table, `ADR` ceiling waiver if needed (`G17.4`). |
| **Dual-track schema break** | Rollback loses user data | Additive-only `ext_bytes`/nullable fields and `N-1` decoders through Wave 3 (`G16`); ban destructive `SQLite` migrations. |

---

## Alternatives Considered

### Alternative 1: Keep Rust Permanently as Host Kernel (`WASI` Guest Only)

* **Pros:** Reuses all Rust `Foundation` crates with zero Stage 2 compiler cost.
* **Cons:** Keeps cyclic GUI graph friction, desktop `PSS` overhead, and Rust authoring complexity permanently.
* **Reason for Rejection:** Does not address the hardware floor (`512 MiB` SBC / `RP2350`) or provide a Misery Floor host language option. (If `G2` and `G14` fail, this becomes the stop-loss fallback.)

### Alternative 2: Adopt Blood, Fire, or Rattle Directly

* **Pros:** Avoids designing a new syntax and bootstrap compiler (`Blood` and `Fire` are `MIT`).
* **Cons:** None co-designs a Misery Floor UI, `edit-CAS` protocol, or Sharbh capability seams. `Rattle` has unaudited folder-specific license exceptions.
* **Reason for Rejection:** `Blood` remains bounded to the `<= 2 week` Wave 0 spike (`G0`); none of the three is adopted as the core runtime.

### Alternative 3: Alternative Language Names and Extensions

* **Candidates:** `Vajra .vj`, `Tarka .trk`, `Talon .tln`, `Srx .srx`, `Raktbeej .rk`, `Rudra .rd`, `Kaal .kl`, `Yama .ym`, `Narsimha .nr`, `Kali`, `Bhairav .bv`, `Bhairavi .bv`, `Durga .dg`, `Kalika .ka`, `Tara .ta`, `Rudrani .rn`, `Chamunda`, `Varahi`, `Chandi`.
* **Pros:** Several options offer shorter names.
* **Cons:** `Kali` collides with Kali Linux; `.bv` duplicates across `Bhairav` and `Bhairavi`; `Srx .srx` collides with the product CLI prefix; others lack symmetry with the two wings of Sharabheshwara.
* **Reason for Rejection:** `Shulini` (`.sn`) provides a unique 2-character extension and pairs symmetrically with `Pratyangira`.

### Alternative 4: Alternative GUI Toolkit Names

* **Candidates:** `Tara`, `Drishti`, `Durga`, `Kalika`, `Chitra`, unnamed `srx-gui`.
* **Pros:** Shorter labels or zero new brand term.
* **Cons:** Breaks two-wing naming symmetry with `Shulini`.
* **Reason for Rejection:** `Pratyangira` pairs with `Shulini` as the brand name while `srx-gui` and `srx-sbc` keep the `srx` crate prefix.

### Alternative 5: Full Simultaneous Rewrite or Halt `gpui 0.3.x` Checkpoint `0D`

* **Pros:** Single active codebase with zero seam overhead.
* **Cons:** Stalls Sharbh releases for `2–4` person-years ([renderer.md](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md)).
* **Reason for Rejection:** Violates Track A delivery continuity; replaced by gated parallel tracks behind `StranglerSeam` and `ModuleSeam`.

### Alternative 6: Rust-First `Pratyangira`, Serial Stack, or Dual Prototypes

* **Pros:** Earlier SBC RSS data (Rust-first) or simpler compiler focus (serial).
* **Cons:** Pays for two full GUI implementations or delays layout defect discovery.
* **Reason for Rejection:** Wave 0 `<= 300 LOC` probe (`G14`) proves RSS cheaply before authoring `srx-sbc` once in `.sn`.

### Alternative 7: Direct Native Emitters in Stage 1, Cranelift-Only, or QBE

* **Pros:** Removes the external C11 compiler from Stage 1 builds.
* **Cons:** Four custom emitters delay `srx-sn`; Cranelift adds large build weight and lacks mature `RP2350` support; QBE lacks Windows and `Thumb-2` maturity.
* **Reason for Rejection:** Strict ISO C11 (`sn-emit-core`) gives cross-OS and `RP2350` coverage immediately. Native emitters remain open under `OQ-5`.

### Alternative 8: Explicit Per-Function Annotations, Linear Move Keywords, or SlotMap-Only

* **Pros:** Self-contained function signatures or explicit allocation keywords.
* **Cons:** Raises signature boilerplate and retry cost for `7B`–`14B` models; SlotMap-only drops compile-time effect checks.
* **Reason for Rejection:** Compiler-inferred local arenas/effects with explicit public module seams balance safety and token budget.

### Alternative 9: `720p` RGBA8 Cap, IPC-Only Split, or Bespoke Vector/SDF Font Engine

* **Pros:** Avoids palette quantization (`720p`) or OS font shapers (custom SDF).
* **Cons:** Drops `1080p` SBC clarity, forces remote desktops for pixel UI, or adds multi-year BiDi/CJK engineering.
* **Reason for Rejection:** `DRM_FORMAT_C8` / `1080p` `RGB565` dirty-rect blitting with audited `Go Mono` covers `srx-sbc`, while desktop `srx-ui` keeps OS shapers.

### Alternative 10: Mandatory `llguidance`, Plain-Text Diffs Only, or Raw Hashes in Prompts

* **Pros:** Prevents syntax errors (mandatory masks) or omits sidecar caches (plain diffs).
* **Cons:** Adds latency on capable models, loses compact retries, or causes `7B`–`14B` hash hallucination.
* **Reason for Rejection:** Uses harness-side `edit-CAS` IDs, hash-free JSONL deltas, and optional `llguidance`.

### Alternative 11: Actor Mailboxes, Separate Async/Sync Function Types, or Single-Threaded Loop

* **Pros:** Familiar models (`Erlang`, Rust `async`, JS loop).
* **Cons:** Mailboxes waste `RP2350` RAM; split sync/async APIs double stdlib surface; single loops stall multi-core hosts.
* **Reason for Rejection:** Single-shot effect concurrency with `BufLease`/`Draining` avoids API splitting and fits `RP2350`.

### Alternative 12: Scoped `unsafe` Anywhere, Pure Zero-FFI, or Large Stdlib

* **Pros:** Less wrapper boilerplate or fewer external packages.
* **Cons:** Erodes safety audits, blocks OS/MMIO control, or exceeds the `<= 2,000`-token prompt index.
* **Reason for Rejection:** Zero `unsafe` in normal `.sn` modules, audited `extern` leaves, and a `<= 15`-module stdlib preserve auditability and token limits.

### Alternative 13: UI-First, Agent-First, or MCU-First Migration Ladders

* **Pros:** Demos headline features earlier.
* **Cons:** Hits high-coupling subsystems before `srx-sn`, `ModuleSeam`, `G2`, and `G14` pass.
* **Reason for Rejection:** Dependency-ordered waves (`0` compiler/probe -> `1` leaves -> `2` `srx-sbc`/tools -> `3` runtime) lower failure cost.

### Alternative 14: Pure Binary AST Store Replacing Git Text

* **Pros:** Native structural diffs without formatting noise.
* **Cons:** Breaks `git diff`, `git blame`, three-way merges, and PR review.
* **Reason for Rejection:** Canonical `.sn` plain text stays authoritative in Git; sidecars stay regenerable in `target/sn-cache/`.

### Alternative 15: Multi-Shot Resumable Algebraic Effects

* **Pros:** Expresses backtracking and custom schedulers natively.
* **Cons:** Breaks deterministic replay, complicates ISO C11 lowering, and risks hidden heap growth on `RP2350`.
* **Reason for Rejection:** Restricted to single-shot capability-passing effects in v1.

### Alternative 16: GPU-Mandatory Rendering or Mesa `Lavapipe` Fallback

* **Pros:** Reuses `gpui`/`wgpu` paths without a CPU dirty-rect blitter.
* **Cons:** Violates the `<= 32 MiB` SBC floor on hardware without Vulkan GPUs.
* **Reason for Rejection:** `srx-sbc` uses software-first dirty-rect rendering with zero `Lavapipe` linkage.

### Alternative 17: Single-Tier Hardware Floor (MCU-Only or SBC-Only)

* **Pros:** Simpler compiler test matrix.
* **Cons:** MCU-only drops ADE utility; SBC-only drops `RP2350` static determinism.
* **Reason for Rejection:** Dual floor (`512 MiB` ARM SBC + `RP2350` `520 KiB` SRAM) shares one `sn-emit-core` backend.

### Alternative 18: Compiler PQC Opcodes or `.sn` Crypto Loops in Stage 1 C11

* **Pros:** Removes external crypto archives.
* **Cons:** Locks grammar to current parameters and breaks constant-time guarantees (`G9`, `G17`) under optimizing C11 compilers.
* **Reason for Rejection:** Enforces `SN-INV-01` and `! {Pqc*}` in the language while running lattice math inside external `-fno-lto` `.a` archives.

### Alternative 19: Pure PQC Only, Category 1 Suite, or Category 5 Suite Everywhere

* **Pros:** Simpler code (pure PQC), smaller frames (Category 1), or uniform margin (Category 5).
* **Cons:** Drops classical hedge, lowers long-term margin, or exceeds `RP2350` SRAM/Flash limits.
* **Reason for Rejection:** Standardizes hybrid Category 3 (`X25519MLKEM768` + `MLDSA65-Ed25519`) with verify-only `SLH-DSA` on `RP2350`.

### Alternative 20: `SLH-DSA` Signing on `RP2350` or Wave 1 TLS/Git-Signing Swap

* **Pros:** Uniform signing or earlier PQC rollout.
* **Cons:** `SLH-DSA` signatures (`7.8–49 KiB`) exceed MCU RAM/time budgets; Wave 1 swaps break Track A isolation and `2,600 B` push-box limits.
* **Reason for Rejection:** Keeps `SLH-DSA` verify-only on MCU and isolates runtime PQC rollout in a separate Track A PQC ADR.

---

## Additional Resources

* [Workspace Rules](https://github.com/SharbhDev/sharbh/blob/main/AGENTS.md) and [Canonical Agent Rules](https://github.com/SharbhDev/sharbh/blob/main/.agents/rules/sharbh.md)
* [Cargo Workspace](https://github.com/SharbhDev/sharbh/blob/main/Cargo.toml) and [Supply-Chain Policy](https://github.com/SharbhDev/sharbh/blob/main/deny.toml)
* [Design Index](https://github.com/SharbhDev/sharbh/blob/main/dossiers/README.md) and [Release Roadmap](https://github.com/SharbhDev/sharbh/blob/main/design/roadmap.md)
* [ADR Index](https://github.com/SharbhDev/sharbh/blob/main/adr/README.md), [ADR-0001](https://github.com/SharbhDev/sharbh/blob/main/adr/0001-ui.md), [ADR-0004](https://github.com/SharbhDev/sharbh/blob/main/adr/0004-buffer.md), [ADR-0006](https://github.com/SharbhDev/sharbh/blob/main/adr/0006-transport.md), [ADR-0007](https://github.com/SharbhDev/sharbh/blob/main/adr/0007-sandbox.md), [ADR-0009](https://github.com/SharbhDev/sharbh/blob/main/adr/0009-shulini.md), and [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md)
* [Shulini Compiler Spec](../specs/sn.md)
* [GUI & Web Renderer Design](https://github.com/SharbhDev/sharbh/blob/main/design/renderer.md)
* [Dedicated Design System](https://github.com/SharbhDev/sharbh/blob/main/design/brand.md), [Brand Tokens](https://github.com/SharbhDev/sharbh/blob/main/brand/tokens.toml), and [Iconography Spec](https://github.com/SharbhDev/sharbh/blob/main/brand/ICONOGRAPHY.md)
* [Blood Dossier](https://github.com/SharbhDev/sharbh/blob/main/dossiers/blood/README.md), [Fire Dossier](https://github.com/SharbhDev/sharbh/blob/main/dossiers/fire/README.md), and [Rattle Dossier](https://github.com/SharbhDev/sharbh/blob/main/dossiers/rattle/README.md)

---

## Future Improvements

* **Native emitters evaluation (`OQ-5`):** Decide after Wave 3 whether direct `ARM64`, `x86-64`, `Thumb-2`, and `RV32IMAC` emitters justify maintenance over permanent cross-compiled ISO C11.
* **Document split (post-review follow-up):** Split language grammar (`specs/sn.md`), `Pratyangira`/`srx-sbc` UI RFC, and Track A PQC ADR into standalone documents once `ADR-0009` merges.
* **E-ink 1-bit / 2-bit monochrome mode:** Add a zero-color LUT variant for low-power e-ink terminals if SBC field tests justify it.
* **Reproducible bootstrap attestation:** Add `sigstore`/SLSA provenance around `Stage 2a == Stage 2b` artifacts in Wave 4.

---

## Detailed Implementation Plan

This plan covers **governance alignment, documentation-drift cleanup, and Wave 0 Track B start** in three sequential phases. Each phase leaves the repository buildable and testable. Track A runtime PQC changes live in [ADR-0010](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md). This plan excludes Track A production source code.

### Phase 1: Governance, ADR, Glossary, Rules, and Documentation Drift

*(Completed in `2a974dc`; `OQ-3` closed.)*

#### 1. `adr/0009-shulini.md` (Create)

* **Title and Header:** `# ADR-0009: Two-Track Architecture (Track A Baseline and Track B Shulini)` with `Status: Accepted` (matches `crates/srx-docgen/src/render.rs:110-128`, which counts all `adr/*.md` files as `Accepted Records`), `Version: 0.0.1`, and `Standard: ASD-STE100 Issue 9`.
* **Changes:**
  * Separate Track A (production Rust) and Track B (excluded `Shulini` and `srx-sbc`).
  * Record `30` active runtime plus `14` planned runtime crates (`44` total) and `7` excluded host tool crates (`37` checked-in `srx-*` crates).
  * Define `ModuleSeam` and `StranglerSeam`.
  * Record the Stage 1 ISO C11 exception for excluded `crates/srx-sn`.
  * Register `sn-emit-core`, `sn-base`, and `sn-sys` names.
  * List Gates `G0`–`G17` and sub-gates `G17.1`–`G17.7`.
  * Record `OQ-6` as deferred to the separate Track A PQC ADR (`adr/0010-pqc.md`, TBD; no broken link).
  * Link amended records: `adr/0001-ui.md`, `adr/0004-buffer.md`, `adr/0006-transport.md`, and `adr/0007-sandbox.md`.

#### 2. `adr/0001-ui.md`, `adr/0004-buffer.md`, `adr/0006-transport.md`, `adr/0007-sandbox.md`, and `adr/README.md` (Modify)

* **`adr/0001-ui.md`:** Separate Wave 2 `srx-sbc` (`.sn`) from the conditional `Phase B2` Rust fallback (three crates).
* **`adr/0004-buffer.md`:** Note that the `TextBuffer` trait (line `18`) wraps `ropey` behind `FoundationBridge` in Wave 2.
* **`adr/0006-transport.md`:** Scope `srx-agent` and `srx-llm` migration to Wave 2.
* **`adr/0007-sandbox.md`:** Remove stale `psychoscript` references at lines `8, 14, 31-32, 38, 42, 55, 59, 64`. Update lines `12, 36, 54` to reflect one `WASI 0.3` runtime (`srx-wasm`) and note `srx-ptc` status in Consequences and Exit Trigger. Note that `sn-host` waits for `v0.4.0` `srx-wasm`.
* **`adr/README.md`:** Update manual prose lines `6` and `9` to nine accepted records. Let `cargo xtask docs sync` regenerate lines `11-24`.

#### 3. `.agents/rules/sharbh.md` and Rendered Agent Doors (Modify and Render)

* **Changes in `.agents/rules/sharbh.md` §§1–3:**
  * Keep pure-Rust rules for Track A.
  * Allow excluded Track B `crates/srx-sn` to emit strict ISO C11 under `ADR-0009`.
  * List `srx-sbc` and `srx-gui` under the `srx` crate prefix.
* **Render step:** Run `cargo xtask flow agents render`. Run `cargo xtask flow agents check` to verify all rendered Core 6 agent-door files (including `AGENTS.md` and `GEMINI.md`).

#### 4. `.srx/ste-glossary.toml` (Modify)

* **Changes:** Append `Shulini`, `Pratyangira`, `ModuleSeam`, `sn-emit-core`, `sn-host`, `sn-base`, `sn-sys`, `BufLease`, `BlockFfi`, `SyscallLeaf`, `FoundationBridge`, `FrameArena`, `PaneEpochArena`, `AtlasSlab`, `CryptoArena`, `HostOsSlab`, `McuStaticVault`, `SecretLease`, and `SN-INV-01` to `technical_names`. Keep `design/landscape.md` Section 20 excluded from this edit until automated glossary sync lands.

#### 5. `brand/ICONOGRAPHY.md` (Modify)

* **Changes:** Replace `Shoolini` with `Shulini` at line `33` (`OQ-3`).

#### 6. Existing Documentation-Drift Cleanup (Modify)

* **`design/renderer.md`:** Replace `native-treesitter` with `native-ts` (lines `202, 237, 303, 334`). Align version checks with `VERSION` (`0.0.1`). Replace `./scripts/docs.sh check` with `cargo xtask docs check` (line `32`) and `./scripts/docs.sh sync` with `cargo xtask docs sync` (line `104`). Note stale `scripts/web.sh` and `scripts/tv.sh` at lines `35` and `237`. Distinguish Wave 2 `srx-sbc` (`.sn`) from the conditional `Phase B2` Rust fallback.
* **`design/brand.md`:** Update stale pre-ADE version strings at lines `36, 168, 359, 401`. Document planned Wave 2 `tokens.sn` emission (after `G0`, `G2`, and `G14` pass). *(Leave `crates/srx-icons/Cargo.toml` `default = ["svg-assets"]`, `serde.workspace = true`, `src/glyphs.rs`, and `src/palette.rs` to a separate Track A change.)*
* **`design/architecture.md`:** Replace stale `Z3` in `VerifyLane 1` (line `291`) with `cvc5` per `deny.toml:68`.
* **`dossiers/blood/README.md`:** Update `1.88.0` to `1.92.0+` (lines `29, 46`). Update line `43` to note `psychoscript` removal per `ADR-0007`. Link `adr/0009-shulini.md`.
* **`dossiers/rattle/README.md`:** Update `1.88.0` to `1.92.0+` (line `42`). Link `adr/0009-shulini.md`.
* **`dossiers/README.md`:** Update line `36` from `Eight Frozen` to `Nine Frozen` (`ADR-0001` through `ADR-0009`). Line `31` updates with this review.
* **`features/freeze.md`:** Under the freeze summary after line `10`, list `crates/srx-sn` and future `srx-sbc`/`srx-gui` as excluded Track B packages outside the `44`-crate Track A runtime freeze. Note `srx-pqc-sys` status separately in `adr/0010-pqc.md`.

**Phase 1 Exit Gate:** `SRX_NO_PREBUILT=1 cargo xtask docs sync`, `SRX_NO_PREBUILT=1 cargo xtask docs check`, `SRX_NO_PREBUILT=1 cargo xtask validate`, and `SRX_NO_PREBUILT=1 cargo xtask flow agents check` all exit `0`.

---

### Phase 2: Excluded `crates/srx-sn` Skeleton and `cargo xtask sn`

*(Unblocked: [specs/sn.md](../specs/sn.md) and `OQ-1`–`OQ-4` are closed.)*

#### 7. `Cargo.toml` (Modify)

* **Changes:** Add `"crates/srx-sn"` to `[workspace].exclude` (`Cargo.toml:35-46` currently holds `10` entries: `7` excluded `srx-*` host tools and `3` reference checkouts `opencode`, `orca`, `rscode`). Active members remain `30`.
* **Ignored build outputs:** `.gitignore:4` already ignores `target`, so `target/sn/` and `target/sn-cache/` require no `.gitignore` edit. Committed `.h` seam headers stay in tracked per-crate `<crate>/abi/` directories.

#### 8. `crates/srx-sn/` Skeleton (Create — Excluded Package)

* **Manifest (`crates/srx-sn/Cargo.toml`):** Excluded packages cannot use `.workspace = true`. Set literal `version = "0.0.1"` (`check_crate_versions` in `crates/srx-docgen/src/check.rs` scans every `crates/*/Cargo.toml`), `edition = "2024"`, `rust-version = "1.92.0"`, `license = "MIT"`, and `[lints]` mirroring `crates/srx-xtask/Cargo.toml:13-19`.
* **Exact files:**
  * `crates/srx-sn/src/lib.rs` and `crates/srx-sn/src/main.rs` (CLI defined in `specs/sn.md`).
  * `crates/srx-sn/src/frontend.rs` (lexer, parser, canonical `.sn` formatter).
  * `crates/srx-sn/src/ir.rs` (typed SSA IR, arena and effect inference, public seam checker).
  * `crates/srx-sn/src/c11.rs` (ISO C11 emitter, unsigned modular arithmetic, union-overlapped sub-frames, source maps, `<crate>/abi/*.h` with `_Static_assert`).
  * `crates/srx-sn/src/cas.rs` (harness-side `edit-CAS` leases under `target/sn-cache/`, hash-free JSONL diagnostics).
  * `crates/srx-sn/tests/conformance.rs` (test suite directory for C11 conformance).
* **Deferred:** `wasm` (`sn-host`) waits for `v0.4.0` `srx-wasm`.

#### 9. `crates/srx-xtask/src/sn.rs`, `crates/srx-xtask/src/lib.rs`, and `crates/srx-xtask/src/main.rs` (Create and Modify)

* **Isolation rule:** Do **not** add `srx-sn` to `dispatch::TOOL_CRATES` (`crates/srx-xtask/src/dispatch.rs:7-15`). Adding it would couple Track A `install-tools` to Track B.
* **Module layout:** Add `crates/srx-xtask/src/sn.rs`, export `pub mod sn;` in `crates/srx-xtask/src/lib.rs`, and wire `sn` in `print_usage()` (`main.rs:5-26`) and `match cmd` (`main.rs:41-66`).
* **Subcommands:**
  * `sn check`: runs `cargo check --manifest-path crates/srx-sn/Cargo.toml` (plus `tokens.sn` parity in Wave 2).
  * `sn test`: runs `cargo test --manifest-path crates/srx-sn/Cargo.toml` and per-OS C11 tests.
  * `sn deny`: runs `cargo deny --config deny.toml --manifest-path crates/srx-sn/Cargo.toml check licenses bans sources` (excludes `srx-pqc-sys`).
  * `sn probe` and `sn bench`: call Phase 3 fixtures; skip cleanly with exit `0` and notice when physical SBC/`RP2350`/GPU hardware is absent on CI.
* **Digest reuse:** Reuse `crate::sha256::sha256_file` (`crates/srx-xtask/src/sha256.rs:160`) to verify pinned `OQ-1` C11 compiler digests.

**Phase 2 Exit Gate:** `SRX_NO_PREBUILT=1 cargo xtask sn check`, `sn test`, and `sn deny` exit `0`.

---

### Phase 3: Wave 0 Throwaway Validation Fixtures

*(Wave 0 fixtures under `crates/srx-sn/probes/` and `crates/srx-sn/bench/llm/tasks.yaml` are scaffolded with host ISO C11 and schema checks in `cargo xtask sn probe` and `cargo xtask sn bench`. Physical hardware gates (`G0`, `G14` with Checkpoint `0D` `Go Mono` staging, `G5`/`G11` `RP2350` cross-compilers) and local `7B`–`14B` model runs (`G2`) execute when target hardware is attached.)*

#### 10. Wave 0 Validation Fixtures under `crates/srx-sn/probes/` and `crates/srx-sn/bench/` (Create — Excluded Throwaway)

* `crates/srx-sn/probes/blood/main.sn` (and C baseline): bounded `<= 2 week` `Blood` effect-overhead experiment (`G0`).
* `crates/srx-sn/probes/sbc/main.c` (generated from `.sn`): throwaway `<= 300 LOC` KMS/DRM + `Go Mono` glyph cache + stub `srxd` probe on `512 MiB` Pi Zero 2 W (`G14`). Archive to git history after Gate `G14` closes.
* `crates/srx-sn/probes/rp2350/main.sn`: static cooperative state machine and dual-core `SPSC` channel on Cortex-M33 and Hazard3 (`G5`, `G11`).
* `crates/srx-sn/bench/llm/tasks.yaml`: 30–50 tasks that compare raw Rust, **harness-matched constrained Rust**, and minimal `Shulini` on pinned local `7B` and `14B` models (`N >= 3`, 95% CI, `G2`).

---

### Prerequisite: Separate Track A PQC ADR (Out of Scope)

#### 11. [adr/0010-pqc.md](https://github.com/SharbhDev/sharbh/blob/main/adr/0010-pqc.md) (Accepted — Outside Wave 0–1 Track B Commits)

Authoritative Track A PQC ADR covering:

* `OQ-6` resolution (`ring` + `libcrux-ml-kem` custom `CryptoProvider` or scoped `pq-tls` exception).
* External non-LTO `srx-pqc-sys` archive (`.a`, `-fno-lto`, `embed-bitcode=no`), its `cargo deny` check, and its `features/freeze.md` entry.
* `crates/srx-policy/Cargo.toml` (`zeroize`) and `crates/srx-policy/schema/srx.cedarschema` runtime IPC actions (`PqcKem`, `PqcSign`, `Entropy`).
* `crates/srx-relay/src/sni.rs` (`1,216 B` tests and multi-record `0x16` reassembly).
* `crates/srx-sandbox/src/proxy_server.rs` outbound `ClientConfig` (`--features proxy`).
* `crates/srx-sandbox/src/scrub.rs` `OVERLAP_BYTES = 256` scrubber window (separate from `< 32 B` armor headers on exported PQC keys).
* `G17.1`–`G17.7` execution and CI verification matrix.

---

### Verification Plan

* **Track A Isolation (all phases):**
  * `cargo test --workspace` exits `0` with zero Track B dependency.
  * `cargo deny --config deny.toml check licenses bans sources` exits `0` on root `Cargo.toml`.
* **Documentation, Rules, and Hooks (Phase 1):**
  * `SRX_NO_PREBUILT=1 cargo xtask docs sync` and `SRX_NO_PREBUILT=1 cargo xtask docs check` exit `0`. These commands validate `brand/generated/tokens.rs` byte parity, doc headers, links, Mermaid blocks, arXiv links, `CRATE_VERSION_DRIFT`, and ASD-STE100 forbidden-style rules on `STYLE_STRICT_DOCS` (note: `design/shulini.md` and `adr/0009-shulini.md` are outside `STYLE_STRICT_DOCS` unless added).
  * `SRX_NO_PREBUILT=1 cargo xtask validate` and `SRX_NO_PREBUILT=1 cargo xtask flow agents check` exit `0`.
  * `cargo xtask hook pre-commit` exits `0` on the Phase 1 commit.
* **Phase 2 Compiler Checks (`G1`, `G9`, `G15`):**
  * `SRX_NO_PREBUILT=1 cargo xtask sn deny` exits `0` (`0` `cbindgen`, `0` `z3-sys`).
  * `SRX_NO_PREBUILT=1 cargo xtask sn test` passes per-OS C11 matrix: GCC/Clang Linux and macOS use `-std=c11 -pedantic-errors -Werror` (UBSan/ASan/TSan; MSan on Linux Clang only); Windows MSVC uses `/std:c11 /W4 /WX /permissive-` (no MSan/TSan).
  * Confirms `0` GNU extensions, `0` `setjmp`/`longjmp`, and `0` erased `zeroize` calls in pre-strip `objdump`/`llvm-objdump` on the linked test binary.
  * Confirms `Tier 0` `p99 <= 100 ms` on `10k LOC`, fail-closed `@fn:k` conflicts, atomic `K <= 4` batch rollback, and `50 MiB` cache-eviction rebuild.
* **Phase 3 Hardware and LLM Checks (`G0`, `G2`, `G5`, `G11`, `G14`):**
  * `G0`: `SRX_NO_PREBUILT=1 cargo xtask sn probe` verifies `<= 10%` ARM64 overhead against the C baseline.
  * `G14`: verifies Pi Zero 2 W `<= 32 MiB` idle `VmRSS`, `<= 5%` CPU at `30 Hz` dirty-rect flood, `<= 40 ms` echo `p99`, `0` periodic idle timers, and zero `Lavapipe` linkage.
  * `G5`/`G11`: verifies `RP2350` `<= 256 KiB` static SRAM on Thumb-2 and RV32IMAC with `0` loss across `10^7` dual-core `SPSC` ops.
  * `G2`: `SRX_NO_PREBUILT=1 cargo xtask sn bench` runs the 3-arm benchmark (`N >= 3`, 95% CI). It also verifies stdlib index `<= 2,000` tokens (`<= 4,000` per turn prompt) and optional `llguidance` `p95 <= 50 ms`.
* **Rollback Procedure (Phases 1–2):**
  * Revert Phase 2 by removing `"crates/srx-sn"` from `Cargo.toml` `[workspace].exclude`, deleting `crates/srx-sn/` and `crates/srx-xtask/src/sn.rs`, and reverting `lib.rs`/`main.rs`.
  * Revert Phase 1 via `git revert` on the atomic governance commits; Track A runtime code remains untouched.
* **Downstream Wave 1–4 Gates (Reference Only — Outside Kickoff):**
  * `G3` (`srx-lint`): byte-identical output over `60 days` and `>= 100` commits on 3 OSes; `SRX_BACKEND_SRX_LINT=rust` rollback verified.
  * `G16` (seams): tests verify `SRX_ABI_VERSION`, tracked `<crate>/abi/*.h` with `_Static_assert` and Rust `size_of`/`offset_of!`, `catch_unwind`, SPDX manifest, and `N-1` decoders.
  * `G17.1`–`G17.7` (under `adr/0010-pqc.md` and Waves 3–4): `ACVP` `KAT`s, `ctgrind`/Binsec/`dudect` (`10^6` traces), pre-strip `objdump` and stripped executable hash parity, `RP2350` `<= 24 KiB` SRAM (`CryptoArena`) and `<= 64 KiB` Flash per ISA with TRNG soak, `V1 -> V2` `TOFU` pin, `SN-INV-01` compile-fail tests, and `1,280 B`/`1,500 B` MTU tests.

---

<!-- Provenance: Indicates initial structural drafting via EGM. -->

*Drafted with EGM*
