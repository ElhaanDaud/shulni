# Blood (`anomalyco/blood`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Tier-1 Dossier
* **Standard:** ASD-STE100 Issue 9
* **Category:** Contemporary Agentic & AI-Native Systems Languages
* **Source:** [anomalyco/blood](https://github.com/anomalyco/blood)
* **License:** `MIT`
* **Shulni Verdict:** **`Interop`** / **`Supersede`** (bounded `G0` wave study)
* **Verified Snapshot:** `anomalyco/blood` | `2,748` stars | pushed `2026-12-13` | verified `2026-12-21`

## Surface Audit

| Surface | Support | Notes |
| :--- | :--- | :--- |
| **CLI** | Full | Self-hosting compiler targeting `LLVM 18` native and `WASM`/`WASI`. |
| **TUI / Desktop GUI** | None | Compiler stdout only. |
| **IDE** | Partial | Emerging LSP far smaller than `rust-analyzer`. |
| **Web** | Partial | Emits `WASM` modules; no hosted web IDE. |
| **Mobile / Tablet / TV** | None | No mobile or TV client. |

## Core Concepts and Technical Mechanisms

* Zero-`unsafe`, zero-GC self-hosting language using value semantics and generational memory references.
* Declares algebraic effects, refinement types, multiple dispatch, and content-addressed AST definitions.
* Compiles to `LLVM 18` native machine code and `WASM`/`WASI`.

```mermaid
flowchart LR
    Src["Blood Source"] --> Hash["Content-Addressed Hash"]
    Hash --> Check["Effect and Refinement Check"]
    Check --> LLVM["LLVM 18 Native"]
    Check --> WASI["WASM / WASI Guest"]
```

## Release Evolution & Empirical Metrics

* Active `MIT` repo (`2,748` stars), informing Shulni's `G0` spike (`crates/srx-sn/probes/blood/main.sn`).
* **Head-to-head benchmark vs. Shulni:** `Unmeasured` (physical ARM64 `G0` run pending under `SN-DEF-007`).

## Toolchain and Agent Workflow Contract

* **Build / Manifest:** Self-hosting compiler CLI targeting `LLVM 18` native executables and `WASM`/`WASI` modules.
* **Agent Ergonomics:** Content-addressed AST definitions reduce ambiguous symbol references during refactors.
* **Interop Contract:** Standard `WASI` guest compatibility; heavy `LLVM 18` host requirement for native builds.

## Six Analytical Frameworks

### SWOT Analysis
| Quadrant | Assessment |
| :--- | :--- |
| **Strengths** | Clean `MIT` license; algebraic effects + refinements + zero `unsafe`; content-addressed AST hashing. |
| **Weaknesses** | Heavy `LLVM 18` target dependency; runtime generational check cost on every reference; immature ecosystem. |
| **Opportunities** | Strong `WASI` guest target inside `srx-wasm` and hash-key inspiration for `srx-oracle.db`. |
| **Threats** | ABI churn and lack of `RP2350` bare-metal/C11 portability. |

### STRIDE Threat Model
| Threat | Assessment |
| :--- | :--- |
| **Spoofing / Tampering** | Experimental self-host bootstrap lacks `G8`/`G17` supply-chain hardening. |
| **Repudiation / Disclosure** | No affine `Secret<T>` opacity or external `-fno-lto` crypto seam. |
| **DoS / EoP** | Safe guest code still requires `wasmtime` `fuel` and linear-memory caps. |

### Competitive Positioning and TCO
* `LLVM 18` increases build times and binary distribution weight compared to Shulni's `Backend Tier 1` ISO C11 emitter.

### Jobs-to-be-Done, Personas, and Switching Costs
* Appeals to PL researchers seeking effects and content hashing without Rust lifetimes. High switching cost for existing C/Rust embedded teams.

### Failure-Mode and Effects Analysis (FMEA)
| Failure Mode | S | L | RPN | Mitigation |
| :--- | :---: | :---: | :---: | :--- |
| Generational checks slow hot loops | 6 | 7 | 42 | Shulni restricts `Handle<T>` to Stratum 3; Stratum 1/2 stay zero-check. |
| `LLVM 18` blocks `RP2350` target | 8 | 6 | 48 | Shulni uses strict ISO C11 (`Backend Tier 1`). |

### Go-to-Market (GTM) Strategy
* **Adoption Wedge:** Open-source systems developer appeal via algebraic effects, refinement types, and zero `unsafe`.
* **Distribution and Governance:** Permissive `MIT` GitHub repository (`2,748` stars) with community issue-driven evolution.
* **Shulni Lesson:** Adopt `WASI` guest interoperability and hash-based caching; keep `Backend Tier 1` free of `LLVM 18`.

## How Shulni Surpasses or Uses This

1. **What makes it effective today:** Combines `MIT` licensing, zero `unsafe`, algebraic effects, content-addressed hashing, and dual native/`WASI` targets.
2. **How Shulni outperforms or replaces it in pure Rust / `.sn`:** Shulni keeps canonical plain-text `.sn` in Git (with sidecar `edit-CAS` `@fn:k`), restricts generational checks strictly to Stratum 3 `Handle<T>`, drops `LLVM 18` from `Backend Tier 1`, and enforces `RP2350` `<= 256 KiB` SRAM plus `SN-INV-01` PQC opacity.
3. **Structural weaknesses Shulni refuses to inherit:** Mandatory `LLVM 18` build weight, blanket runtime generational checks on arena hot paths, and un-gated multiple dispatch across effect boundaries.
