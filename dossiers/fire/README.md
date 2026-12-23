# Fire (`justrach/firelang`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Tier-1 Dossier
* **Standard:** ASD-STE100 Issue 9
* **Category:** Contemporary Agentic & AI-Native Systems Languages
* **Source:** [justrach/firelang](https://github.com/justrach/firelang)
* **License:** `MIT`
* **Shulni Verdict:** **`Supersede`** (optional `WASM` `Interop`)
* **Verified Snapshot:** `justrach/firelang` | `v0.0.3.12` | `114` stars | pushed `2026-12-21` | verified `2026-12-21`

## Surface Audit

| Surface | Support | Notes |
| :--- | :--- | :--- |
| **CLI** | Full | `fire build`, `check`, `pkg`, and `add` (`SHA-256` digest check). |
| **TUI / Desktop GUI** | None | Stdout diagnostics only. |
| **IDE** | Partial | Early syntax support only. |
| **Web** | Full | Browser playground (`firelang.si`). |
| **Mobile / Tablet / TV** | None | No native client. |

## Core Concepts and Technical Mechanisms

* Pairs `requires`/`ensures` contracts with optional external `Z3` or `Lean 4` proof verification.
* Emits native binaries via `Zig` linker and `WASM` modules with `.d.ts`/JS wrappers.
* Verifies small packages (`fire add`) locally using `SHA-256` digests.

```mermaid
flowchart LR
    Src["Fire Source (requires and ensures)"] --> Comp["fire Compiler + SHA-256 pkg"]
    Comp --> Prover["External Z3 / Lean 4"]
    Comp --> Zig["Native (via Zig)"]
    Comp --> Wasm["WASM + .d.ts"]
```

## Release Evolution & Empirical Metrics

* Very early experimental release `v0.0.3.12` (`114` stars).
* **Head-to-head benchmark vs. Shulni:** `Unmeasured`.

## Toolchain and Agent Workflow Contract

* **Build / Manifest:** `fire` CLI with `SHA-256` digest-locked `fire pkg` / `fire add` package workflow.
* **Agent Ergonomics:** Contract-locked optimization loops (`requires`/`ensures`) and browser playground (`firelang.si`).
* **Interop Contract:** Emits `WASM` modules with `.d.ts` wrappers and native binaries via external `Zig`.

## Six Analytical Frameworks

### SWOT Analysis
| Quadrant | Assessment |
| :--- | :--- |
| **Strengths** | Clean `MIT` license; `SHA-256` package verification; contract-locked optimization loop. |
| **Weaknesses** | Pre-`1.0` grammar churn; tiny community (`114` stars); hard external `Zig`/`Z3`/`Lean 4` toolchain weight. |
| **Opportunities** | Well suited for tiny verified kernel utilities compiled to `WASM`. |
| **Threats** | High maintenance risk from external solver latency and small contributor base. |

### STRIDE Threat Model
| Threat | Assessment |
| :--- | :--- |
| **Spoofing / Tampering** | Good `SHA-256` package hygiene; solver trust relies on external binaries. |
| **Repudiation / Disclosure** | No built-in `Secret<T>` opacity or PQC archive boundary. |
| **DoS / EoP** | Unmetered `WASM` guests can loop or OOM without host `fuel` caps. |

### Competitive Positioning and TCO
* Low initial friction for toy kernels; high TCO for ADE/GUI apps needing OS seams, reactors, and mature packages.

### Jobs-to-be-Done, Personas, and Switching Costs
* Targets experimenters optimizing small contract-bound algorithms. Cannot host `Prangri` or `Sharbh` directly.

### Failure-Mode and Effects Analysis (FMEA)
| Failure Mode | S | L | RPN | Mitigation |
| :--- | :---: | :---: | :---: | :--- |
| Solver spikes stall edit loops | 7 | 7 | 49 | Shulni isolates SMT strictly outside `Tier 0` (`G1`). |
| Grammar breaks pre-`1.0` | 6 | 8 | 48 | Shulni tracks freeze items in `features/freeze.md`. |

### Go-to-Market (GTM) Strategy
* **Adoption Wedge:** Frictionless web playground plus verifiable tiny `WASM` algorithm kernels for JS/TS apps.
* **Distribution and Governance:** Permissive `MIT` solo/small-team GitHub releases (`114` stars) with minimal institutional overhead.
* **Shulni Lesson:** Adopt `SHA-256` digest locking for packages; avoid relying on heavy external `Zig`/`Z3`/`Lean 4` binaries in core builds.

## How Shulni Surpasses or Uses This

1. **What makes it effective today:** Cleanly combines `MIT` licensing, `SHA-256` package digests, and contract-locked agent optimization.
2. **How Shulni outperforms or replaces it in pure Rust / `.sn`:** Shulni removes `Zig`/`Z3`/`Lean 4` from core builds, delivers a 3-Stratum memory model for full GUI/ADE hosting (`Prangri` + `Sharbh`), enforces `edit-CAS` `@fn:k`, and protects `RP2350` static SRAM.
3. **Structural weaknesses Shulni refuses to inherit:** Heavy mandatory external solver/linker dependencies and narrow kernel-only scope.
