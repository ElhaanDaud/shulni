<p align="center">
  <img src="./brand/assets/mark.svg" width="84" height="84" alt="Shulni geometric mark: left emerald wing blades, right-biased Trishula, and upright crescent moon" />
</p>

<h1 align="center">Shulni</h1>

<p align="center"><sub>Author: Sarvex ☠ Jatasra · Version: `0.0.1` · Status: Active Canon · Standard: ASD-STE100 Issue 9</sub></p>

<p align="center">
  <strong>Systems and AI-native programming language for constrained hardware.</strong><br />
  Explicit single-shot effects, lexical arenas, and strict ISO C11 lowering — zero lifetimes, zero macros, zero heap on <code>RP2350</code>.<br />
  Built in pure Rust as the <strong>Right Wing (<code>sn</code> / <code>.sn</code>)</strong> of the Sharbh Trinity.
</p>

<p align="center">
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-059669?style=flat-square" alt="License: Apache-2.0" /></a>
  <a href="./adr/0001-stage1-c11.md"><img src="https://img.shields.io/badge/Backend-Strict_ISO_C11-120A16?style=flat-square" alt="Backend: Strict ISO C11" /></a>
  <a href="./.srx/gates.yaml"><img src="https://img.shields.io/badge/Floor-512_MiB_SBC_%C2%B7_256_KiB_RP2350-24172A?style=flat-square" alt="Misery Floor: 512 MiB SBC and 256 KiB RP2350" /></a>
  <a href="./Cargo.toml"><img src="https://img.shields.io/badge/Safety-forbid(unsafe__code)_%C2%B7_SN--INV--01-0F766E?style=flat-square" alt="Safety: forbid unsafe_code and SN-INV-01" /></a>
  <a href="https://github.com/SharbhDev/shulni/actions/workflows/ci.yml"><img src="https://github.com/SharbhDev/shulni/actions/workflows/ci.yml/badge.svg" alt="CI status" /></a>
</p>

<p align="center">
  <a href="https://shulni.sharbh.dev/"><strong>Website</strong></a> &nbsp;·&nbsp;
  <a href="#architecture">Pipeline</a> &nbsp;·&nbsp;
  <a href="#problem-statement">Problem</a> &nbsp;·&nbsp;
  <a href="#language-preview">Language</a> &nbsp;·&nbsp;
  <a href="#misery-floor-budgets-and-gates">Budgets &amp; Gates</a> &nbsp;·&nbsp;
  <a href="#security-model">Security</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick Start</a> &nbsp;·&nbsp;
  <a href="#roadmap">Roadmap</a>
</p>

<p align="center">
  <img src="./brand/assets/demo.gif" alt="Animated srx-sn compiler demo checking probes/rp2350/main.sn, verifying the 112-byte RP2350 SRAM budget, and emitting strict ISO C11" width="100%" />
</p>
<p align="center"><sub>Live <code>srx-sn</code> compiler session on <code>probes/rp2350/main.sn</code> — Tier 0 check, RP2350 SRAM budget, and strict ISO C11 lowering.</sub></p>

> **In one line:** One clean-room, pure-Rust compiler that turns explicit-effect `.sn` modules into strict ISO C11 for `512 MiB` SBCs, `520 KiB` SRAM MCUs, and local `7B`–`14B` coding agents.

**Shulni (`sn` / `.sn`)** forms the **Right Wing (*Dakshinacara*)** of the **Sharbh Trinity**, paired with [**Sharbh**](https://sharbh.dev/) (`sr` / `srx`) and [**Prangri**](https://prangri.sharbh.dev/) (`pn`). Zero `setjmp`/`longjmp`, zero GNU extensions, zero hidden runtime reflection.

* **Predictable memory and effects:** Lexical arenas replace explicit lifetime graphs; public functions declare exact `! { ... }` effect rows.
* **Strict ISO C11 lowering (`sn-emit-core`):** Emits portable C11 (`-std=c11 -pedantic-errors -Werror`), tracked `abi/*.h` headers, and deterministic source maps across GCC, Clang, and MSVC.
* **Agent-friendly `edit-CAS` protocol (`G15`):** Local `7B`–`14B` models patch functions via `@fn:k` sidecar leases and compact JSONL errors with zero raw hashes.

> [!NOTE]
> **Release status (`VERSION 0.0.1`):** This repository holds the `srx-sn` bootstrap compiler, Wave 0-4 language artifacts, specifications, brand assets, theme tokens, and static website ([shulni.sharbh.dev](https://shulni.sharbh.dev), mirror at [sharbhdev.github.io/shulni](https://sharbhdev.github.io/shulni)) for **Shulni (`sn` / `.sn`)**. GUI toolkit artifacts live in [SharbhDev/prangri](https://github.com/SharbhDev/prangri). The host ADE lives in [SharbhDev/sharbh](https://github.com/SharbhDev/sharbh).

---

## Architecture

One typed SSA IR (`ir.rs`) drives Tier 0 static checks, sidecar `edit-CAS` patching, and strict ISO C11 lowering (`sn-emit-core`). Cryptographic code never compiles through Stage 1 ISO C11:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./brand/assets/pipeline-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="./brand/assets/pipeline-light.svg" />
    <img alt="Shulni compiler and Misery Floor pipeline diagram showing .sn source, frontend and typed SSA IR, strict ISO C11 lowering, edit-CAS agent harness, and external non-LTO PQC archive" src="./brand/assets/pipeline-dark.svg" width="100%" />
  </picture>
</p>

```mermaid
flowchart LR
    Src["Canonical .sn Source"] --> FE["frontend.rs (Lex, Parse, Fmt)"]
    FE --> IR["ir.rs (Typed SSA IR, Regions, Effects, SCC Memo)"]
    IR --> C11["c11.rs (sn-emit-core: Strict ISO C11, abi/*.h, Source Maps)"]
    IR --> CAS["cas.rs (edit-CAS: @fn:k Leases, JSONL Diagnostics)"]
    C11 --> Tgt["Misery Floor Targets (512 MiB ARM SBC, RP2350 MCU)"]
    CAS --> Agent["Local 7B-14B Agents (Hash-Free Edits)"]
    PQC["External Non-LTO PQC Archive (SN-INV-01)"] --> Tgt
```

### Workspace Crates

| Crate | Environment | Purpose |
| :--- | :--- | :--- |
| `crates/sn-base` | `#![no_std]`, zero-alloc | Core stdlib (`ArenaSlice`, `FrameArena`, `BufLease`, `SlabPool`), checked math, and `SN-INV-01` PQC trait surface. |
| `crates/sn-sys` | `#![no_std]`, zero-alloc | System runtime primitives (`RCT`/`APT` entropy monitor, tickless `G12` reactor, `BlockFfi` pools, and bounded `SPSC` ring). |
| `crates/srx-sn` | Pure Rust `std` | Stage 1 bootstrap compiler (`fmt`, `check`, `emit-c11`, `cas-index`, `cas-patch`, `map-trap`, `stdlib-index`, `grammar-ebnf`, `graph`, `budget`, `fix-plan`) and Wave 0-4 artifacts. |
| `crates/sn-site` | Excluded standalone | Pure-Rust static site generator (`0 B JS`, `0 B WASM`) for `shulni.sharbh.dev` and the GitHub Pages mirror. |

### Key Boundaries

* **Two-Track isolation:** Track B delays never block Track A releases, CI merges, or `.githooks/pre-commit` in [SharbhDev/sharbh](https://github.com/SharbhDev/sharbh).
* **Single-shot effects in C11:** `sn-emit-core` lowers nested `Io`, `Timer`, and `Task` effects into hoisted C11 state machines with offset-only live slices.
* **No-LTO cryptographic seam:** Hybrid NIST primitives (`X25519MLKEM768`, `MLDSA65-Ed25519`, `XChaCha20-Poly1305`, `BLAKE3` / `SHA-384`) link as external `-fno-lto` archives.

---

## Language Preview

Shulni omits lifetime annotations, macros, and implicit coercions. Public functions declare parameter types, return types, and explicit `! { ... }` effect rows.

Illustrative `.sn` function (design example):

```text
pub fn format_badge(label: Str, width: U16) -> Result<Badge, FitErr> ! {} {
    let clipped = slice_fit(label, width)?
    Ok(Badge { text: clipped, tone: Token::SafetyWarn })
}
```

Wave 0 defines eight explicit effect identifiers: `Io`, `Timer`, `Task`, `Alloc`, `BlockFfi`, `PqcKem`, `PqcSign`, and `Entropy`.

---

## Problem Statement

Modern systems toolchains create five bottlenecks for local-first Agentic Development Environments (`ADE`) and constrained hardware:

1. **GUI lifetime and observer friction in Rust:** Cyclic widget trees push Rust UIs toward `Rc<RefCell<...>>` or `Entity<T>` graphs and observer leaks. Slow incremental UI rebuilds delay agent edit cycles.
2. **Hardware and power floor mismatch:** Desktop GPU stacks require Metal, Vulkan, DirectX, or Mesa `Lavapipe`. That footprint fails on a `512 MiB` Linux ARM SBC (`<= 32 MiB` idle `VmRSS`) and cannot emit static no-MMU binaries for `RP2350` (`520 KiB` SRAM).
3. **Local `7B`-`14B` model friction on Rust:** Small local models spend extra tokens and retries on explicit lifetimes, macros, split sync/async functions, and long compiler errors. Gate `G2` tests this hypothesis against harness-matched constrained Rust.
4. **Divergent external research languages:** Experimental languages explore effects, AST hashing, and contracts, but none pairs syntax, capability seams, and Misery Floor targets under a clean-room `Apache-2.0` license (`sn-base` `LLVM-exception`).
5. **Full-rewrite stall risk:** Halting Track A (`Sharbh` on stable Rust and `gpui`) to build a new compiler stops product delivery. Shulni runs in an isolated Track B repository behind pass/fail gates.

### How Shulni Compares

| Dimension | Shulni (`sn` / `.sn`) | Rust | ISO C11 | Experimental Effect Languages |
| :--- | :--- | :--- | :--- | :--- |
| **Memory and lifetime ergonomics** | Lexical arenas; inferred local lifetimes | Explicit lifetimes and borrow graphs | Manual `malloc`/`free`; UB risk | Varies; often GC or heap-first |
| **Constrained hardware floor** | `<= 32 MiB` SBC; `<= 256 KiB` `RP2350` SRAM | Needs careful `#![no_std]` subset | Strong floor; weak safety | Rare bare-metal or no-MMU support |
| **Algebraic effects** | Explicit single-shot `! { ... }` rows | Separate sync/async and trait stacks | None | Often multi-shot or runtime-heavy |
| **`7B`-`14B` local LLM edits** | Sidecar `edit-CAS` `@fn:k` handles (`G15`) | Macros and long lifetime errors | Unsafe footguns without proofs | Unproven on local agent loops |
| **Clean-room `Apache-2.0` + PQC opacity** | `Apache-2.0` core (`sn-base` `LLVM-exception`); `SN-INV-01` affine `Secret<T>` | Library-level secrecy conventions | No compiler-enforced opacity | Unaudited or incompatible licenses |

---

## Misery Floor Budgets and Gates

Every migration wave obeys quantitative pass/fail gates tracked in [.srx/gates.yaml](./.srx/gates.yaml):

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./brand/assets/budgets-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="./brand/assets/budgets-light.svg" />
    <img alt="Shulni Misery Floor budgets chart comparing 512 MiB SBC, RP2350 SRAM, Tier 0 check latency, and LLM index budgets" src="./brand/assets/budgets-dark.svg" width="100%" />
  </picture>
</p>

| Gate | Wave | Target Threshold |
| :--- | :--- | :--- |
| **`G0`** | `0` | Blood spike: AST-hash merge spec, `<= 10%` effect overhead vs. C baseline on ARM64, `<= 256 KiB` SRAM on Cortex-M33. |
| **`G1`** | `0` | Warm Tier 0 check (`10k LOC`): `p99 <= 100 ms`; zero SMT solver; SCC memoization bound verified. |
| **`G2`** | `0` | Local `7B` and `14B` benchmark (`30-50` tasks, `N >= 3`): match or beat constrained Rust on `pass@1` and tokens. |
| **`G3`** | `1` | `srx-lint` shadow canary: byte-identical output over `60 days` and `>= 100` commits on 3 OSes. |
| **`G4` / `G14`** | `0 / 2` | `512 MiB` ARM SBC: `<= 32 MiB` idle `VmRSS` (`<= 24 MiB` probe), `0 Hz` / `< 0.5%` dormant CPU, zero `Lavapipe`. |
| **`G5` / `G11`** | `0 / 4` | `RP2350` (`520 KiB` SRAM): zero heap/MMU/WASI, `<= 256 KiB` static SRAM, zero effect recursion, `10^7`-op `SPSC` zero loss. |
| **`G8`** | `4` | Self-host bootstrap: bit-identical `SHA-256(Stage 2a) == SHA-256(Stage 2b)` on 3 OSes. |
| **`G9`** | `0 / 1` | Zero UBSan/ASan/MSan/TSan hits across GCC, Clang, and MSVC with `-std=c11 -pedantic-errors -Werror`. |
| **`G12`** | `2 / 3` | `10,000` mid-flight reactor cancels under ASan with zero post-free writes and tickless `WFI`/`WFE` on `RP2350`. |
| **`G15`** | `0 / 1` | `edit-CAS` `@fn:k` lease conflicts fail closed, atomic `K <= 4` rollback, stdlib index `<= 2,000` tokens. |
| **`G16`** | `1-3` | Zero `cbindgen`; `SRX_ABI_VERSION`, tracked `abi/*.h`, `_Static_assert`, and Rust `size_of`/`offset_of!` parity. |
| **`G17.1`–`G17.7`** | `3 / 4` | Hybrid PQC suite: NIST ACVP KATs, constant-time checks, non-LTO `.a` boundary, `<= 24 KiB` `CryptoArena`, `SN-INV-01` tests. |

---

## Security Model

Shulni isolates cryptographic secrets, hardware entropy, and compiler safety boundaries at compile time:

1. **Compile-time secret opacity (`SN-INV-01`):** Affine `Secret<T>` handles stay confined inside `HostOsSlab` or `McuStaticVault` and reject copies, logs, or raw-byte leaks.
2. **External non-LTO PQC archive boundary:** Hybrid NIST primitives (`X25519MLKEM768`, `MLDSA65-Ed25519`, `XChaCha20-Poly1305`, `BLAKE3` / `SHA-384`) never compile through Stage 1 ISO C11.
3. **Fail-closed entropy supervision:** `sn-sys` runs continuous `RCT`/`APT` health checks and blocks cryptographic use on entropy faults.
4. **3-OS sanitizer conformance (`G9`):** Generated C11 passes UBSan, ASan, MSan, and TSan across GCC, Clang, and MSVC with `-std=c11 -pedantic-errors -Werror`.
5. **Memory-safe pure-Rust compiler:** All workspace crates enforce `#![forbid(unsafe_code)]`, `unwrap_used = "deny"`, and `expect_used = "deny"`.

---

## Quick Start

Run the workspace checks, bootstrap compiler, and zero-JS static site generator locally without Node or npm:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Check and lower a Wave 0 probe to strict ISO C11
cargo run -p srx-sn -- check crates/srx-sn/probes/blood/main.sn
cargo run -p srx-sn -- emit-c11 --out-dir target/sn/blood --abi-dir target/sn/blood/abi crates/srx-sn/probes/blood/main.sn

# Check docs, plan DAG, .agents projections, gates, and static site
cargo xtask docs check
cargo xtask plan check
cargo xtask agents check
cargo xtask gates check
cargo xtask site check
```

---

## Roadmap

Shulni uses a dual-gate roadmap: [design/roadmap.md](./design/roadmap.md) and [plan/README.md](./plan/README.md) track Shulni SemVer releases (`v0.0.1` to `v1.0.0`), while [.srx/gates.yaml](./.srx/gates.yaml) tracks Sharbh `ADR-0009` adoption gates (`G0`–`G17`).

| Milestone / Wave | Scope | Exit Gate |
| :--- | :--- | :--- |
| **`v0.0.1` / Wave 0** | Standalone canon, `srx-sn` POD bootstrap, `blood` and `RP2350` probes, `G2` harness, `sn-xtask`, `sn-site`. | `G1`, `G9`, `G15`, `G16` |
| **`v0.1.0` / Wave 0** | `guide.rs` EBNF sync, real tagged enums/arrays, multi-block `Yield` hoisting, physical `G0`/`G2`/`G5`/`G14` runs. | `G0`, `G1`, `G2`, `G5`, `G9`, `G11`, `G14`, `G15` |
| **`v0.2.0` / Wave 2** | `sn.toml` modules, monomorphized generics, 3-Stratum borrows/`Handle<T>`, `.sn`-native stdlib, all `10` `Prangri` `pn-*` crates. | `G4`, `G6`, `G13`, `G14`, `G16` |
| **`v0.3.0` / Waves 1–3** | `Backend Tier 2` (`sn-emit-wasm` for `WASI 0.3`), `FoundationBridge`, opt-in Sharbh leaf seams (`srx-lint`, `srx-proto` non-crypto, `srx-sbc`; Track A host security crates stay permanently in stable Rust per Sharbh `ADR-0009`). | `G3`, `G7`, `G10`, `G12`, `G16`, `G17` |
| **`v0.4.0` / Wave 4** | Full self-hosted `srx-sn` (`Stage 2a == Stage 2b`), incremental `sn-lsp`, DWARF v5, `OQ-5` `Backend Tier 3` evaluation. | `G8`, `G11` |
| **`v1.0.0`** | Public GA freeze, `SHA-256` package registry, `72 h` soak, `10M` fuzz runs, SBOM/attestations, GTM launch. | All `G0`–`G17` |

---

## Repository Structure

| Path | Purpose |
| :--- | :--- |
| `principles/` | 12-principle normative constitution (`SN-P01` to `SN-P12`) across 4 precedence ranks. |
| `design/` | Vision/SWOT, standalone architecture, roadmap, GTM, 16-language landscape, workflows, and `arcade.md`. |
| `plan/` | Git-native SemVer backlog (`epics/`, `tasks/`, generated `README.md` Mermaid DAG). |
| `features/` | Feature freeze (`SN-FF-*`), refused anti-features (`SN-AF-*`), and sensible defaults. |
| `dossiers/` | `15` live-verified Tier-1 agentic and systems/effect peer-language dossiers plus source ledger. |
| `research/` | Verified `T1`–`T5` academic literature protocol, `catalog.yaml`, and summary index. |
| `brand/` | Dual-Register `DESIGN.md`, `ICONOGRAPHY.md`, `tokens.toml`, byte-identical `themes/shulni.toml`, pipeline/budget SVGs, assets, and social kit. |
| `specs/` | Normative compiler (`sn.md`), 3-Stratum memory (`memory.md`), ABI (`abi.md`), and `WASI 0.3` (`wasm.md`) specs. |
| `adr/` | Sequential Architecture Decision Records (`ADR-0001` to `ADR-0005`). |
| `.agents/` | Canonical rules, compiler-focused command doors, and hooks projected via `cargo xtask agents render`. |
| `crates/sn-base/` | Pure `#![no_std]`, zero-alloc core stdlib (`ArenaSlice`, `FrameArena`, `BufLease`, `SlabPool`, checked math, `SN-INV-01`). |
| `crates/sn-sys/` | Pure `#![no_std]`, zero-alloc system runtime primitives (`RCT`/`APT` entropy, `G12` reactor, `BlockFfi`, `SPSC` ring). |
| `crates/srx-sn/` | Pure-Rust `Stage 1` bootstrap compiler, Wave 0 probes, `bench/llm/tasks.yaml`, and Waves 1/3/4 artifacts. |
| `crates/sn-xtask/` | Excluded zero-dependency pure-Rust CLI (`docs`, `plan`, `agents`, `gates`, `site`, `hook`). |
| `crates/sn-site/` | Excluded standalone pure-Rust static site generator for `shulni.sharbh.dev`. |
| `crates/sn-arcade/` | Excluded procedural 3D WebGL2 arcade (`sn-arcade` and `sn-arcade-sys`). |
| `DEFERRED.md` | Shrink-only register of live `v0.0.1` spec-to-compiler gaps (`SN-DEF-001` to `SN-DEF-008`). |
| `.srx/gates.yaml` | Canonical `G0`–`G17` and `G17.1`–`G17.7` Sharbh adoption gate ledger (`18 + 7`). |
| `.srx/c11-toolchains.yaml` | `Backend Tier 1` ISO C11 toolchain manifest (`6` targets). |

---

## Why the Name Shulni

<p align="center">
  <img src="./brand/assets/hero.jpg" alt="Shulni: Eight-armed emerald-green winged living-human goddess with emerald eagle wings, viewer-left silver crescent moon, hooded cobra, single Rudraksha garland, and four winged companions above a fiery sandstone temple canyon" width="100%" />
</p>

<p align="center">
  <img src="./brand/assets/face.jpg" alt="Shulni close-up dark-oil face card portrait in emerald-green living-human realism with viewer-left silver crescent moon and hooded cobra" width="360" />
</p>

In classical Indian iconography, **Shulini** (*Ugra-Shulini*) wields the trident (*Trishula*) and forms one wing of Sharabheshwara. In the Sharbh Trinity, Shulni stands for the Right-Hand Path (*Dakshinacara*): strict order, static verification, and clear invariants before execution.

<p align="center">
  <img src="./brand/assets/trinity-banner.jpg" alt="Sharbh Trinity banner showing emerald-green winged Shulni on the viewer-left, marbled emerald-sapphire Sharbh at the center apex, and cosmic sapphire-blue winged Prangri on the viewer-right" width="100%" />
</p>

Explore the full Trinity: [**Sharbh**](https://sharbh.dev/) (`sr` / `srx`, center ADE kernel), [**Shulni**](https://shulni.sharbh.dev/) (`sn` / `.sn`, Right Wing language), and [**Prangri**](https://prangri.sharbh.dev/) (`pn`, Left Wing GPU GUI toolkit).

---

## Documentation

| Doc | Contents |
| :--- | :--- |
| [AGENTS.md](./AGENTS.md) | Clean-room rules, license allowlist, naming, and ASD-STE100 standard. |
| [principles/README.md](./principles/README.md) | 12-principle normative constitution (`SN-P01` to `SN-P12`). |
| [design/README.md](./design/README.md) | Vision, architecture, roadmap, GTM, landscape, and workflow index. |
| [plan/README.md](./plan/README.md) | Git-native SemVer backlog, epics, tasks, and Mermaid DAG. |
| [features/README.md](./features/README.md) | Feature freeze (`SN-FF-*`), refused anti-features, and defaults. |
| [dossiers/README.md](./dossiers/README.md) | `15` live-verified Tier-1 peer-language dossiers. |
| [research/README.md](./research/README.md) | Verified `T1`–`T5` academic literature corpus. |
| [brand/DESIGN.md](./brand/DESIGN.md) | Dual-Register Brand Grammar, `SyntaxTokens`, and `CVD` floors. |
| [brand/ICONOGRAPHY.md](./brand/ICONOGRAPHY.md) | Canonical *Ugra-Shulini* visual canon and asset suite. |
| [specs/README.md](./specs/README.md) | Normative `.sn`, memory, ABI, and `WASI 0.3` spec index. |
| [adr/README.md](./adr/README.md) | Architecture Decision Records (`ADR-0001` to `ADR-0005`). |
| [DEFERRED.md](./DEFERRED.md) | Shrink-only `v0.0.1` spec-to-compiler gap register. |
| [CONTRIBUTING.md](./CONTRIBUTING.md) | Contribution workflow, commit signing, and review rules. |
| [SECURITY.md](./SECURITY.md) | Vulnerability reporting process and security scope. |

---

## License and Author

Apache-2.0 License (`sn-base` `Apache-2.0 WITH LLVM-exception`) — Copyright 2026 Sarvex Jatasra (`sarvex.jatasra@gmail.com`). Zero CLA required. Permissive Cargo dependencies only ([LICENSE](./LICENSE)).

* **Community:** [CONDUCT.md](./CONDUCT.md) · [SUPPORT.md](./SUPPORT.md) · [GOVERNANCE.md](./GOVERNANCE.md) · [MAINTAINERS.md](./MAINTAINERS.md) · [CHANGELOG.md](./CHANGELOG.md).
* **Writing standard:** Version `0.0.1` · Active Scaffold · Simplified Technical English (`ASD-STE100 Issue 9`).
