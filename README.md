<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./brand/assets/lockup-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="./brand/assets/lockup-light.svg" />
    <img src="./brand/assets/lockup-dark.svg" width="460" alt="Shulni horizontal wordmark lockup: geometric crest with SHOOL-nee language wordmark" />
  </picture>
</p>

<p align="center"><sub>Author: Sarvex ☠ Jatasra · Version: `0.0.1` · Status: Active Canon · Standard: ASD-STE100 Issue 9</sub></p>

<!-- srx:sync:start:one_liner -->
<p align="center">
  <strong>Explicit systems code with zero hidden state.</strong><br />
  Shulni (.sn) replaces lifetimes and macros with lexical arenas and explicit effects. The compiler emits strict ISO C11 and WASI 0.3 with opaque secrets, contracts, and atomic function patches.
</p>
<!-- srx:sync:end:one_liner -->

<p align="center"><sub>Pronounced <strong><code>SHOOL-nee</code></strong> (<code>/ˈʃuːlniː/</code>) · <a href="./brand/VOICE.md">Verbal Identity Kit</a></sub></p>

<!-- srx:sync:start:badges -->
<p align="center">
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-059669?style=flat-square" alt="License: Apache-2.0" /></a>
  <a href="./specs/wasm.md"><img src="https://img.shields.io/badge/Backends-ISO_C11_%C2%B7_WASI_0.3-120A16?style=flat-square" alt="Backends: ISO C11 · WASI 0.3" /></a>
  <a href="./design/roadmap.md"><img src="https://img.shields.io/badge/Status-v0.0.1_%C2%B7_Language_Preview-065F46?style=flat-square" alt="Status: v0.0.1 Language Preview" /></a>
  <a href="./Cargo.toml"><img src="https://img.shields.io/badge/Safety-forbid(unsafe__code)_%C2%B7_SN--INV--01-0F766E?style=flat-square" alt="Safety: forbid unsafe_code and SN-INV-01" /></a>
  <a href="https://github.com/SharbhDev/shulni/actions/workflows/ci.yml"><img src="https://github.com/SharbhDev/shulni/actions/workflows/ci.yml/badge.svg" alt="CI status" /></a>
</p>
<!-- srx:sync:end:badges -->

<p align="center">
  <a href="https://shulni.dev/"><strong>Website</strong></a> &nbsp;·&nbsp;
  <a href="https://shulni.dev/learn/studio/"><strong>Live Studio</strong></a> &nbsp;·&nbsp;
  <a href="https://shulni.dev/showcase/">Morph Showcase</a> &nbsp;·&nbsp;
  <a href="#why-shulni">Why Shulni</a> &nbsp;·&nbsp;
  <a href="#pipeline">Pipeline</a> &nbsp;·&nbsp;
  <a href="#language-preview">Language</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick Start</a> &nbsp;·&nbsp;
  <a href="#workspace-crates">Crates</a> &nbsp;·&nbsp;
  <a href="#sharbh-trika">Trika</a> &nbsp;·&nbsp;
  <a href="#documentation">Docs</a>
</p>

<p align="center">
  <img src="./brand/assets/demo.gif" alt="Animated srx-sn compiler demo checking probes/rp2350/main.sn, verifying the 112-byte RP2350 SRAM budget, and emitting strict ISO C11" width="100%" />
</p>
<p align="center"><sub>Live <code>srx-sn</code> session on <code>probes/rp2350/main.sn</code> — static check, RP2350 SRAM budget, and strict ISO C11 output.</sub></p>

> [!NOTE]
> **Runtime note (`VERSION 0.0.1`):** Documentation and core routes on [shulni.dev](https://shulni.dev/) ship `0 B` JS and `0 B` WASM under `script-src 'none'`. The sandboxed in-browser [Compiler Studio](https://shulni.dev/learn/studio/) (`sn-island`) runs locally under `connect-src 'self'` with `SHA-256` SRI, and six interactive labs under `/learn/` load SRI-pinned WebGL2 WASM. The mirror at [sharbhdev.github.io/shulni](https://sharbhdev.github.io/shulni) ships `0 B` JS and `0 B` WASM on every route.

---

## Why Shulni

Zero hidden state makes `.sn` code statically bounded for small hardware and predictable for small local models:

1. **Arenas, Explicit Effects, and `@no_trap` Proofs:** Lexical arenas, `Handle<T>` slots, and `4/4` `@no_trap` and `requires-else` stdlib seam guards (`sn-base`, `sn-sys`, `sharbh-core`, `prangri-core`). Test rules directly in the browser [Compiler Studio](https://shulni.dev/learn/studio/).
2. **ISO C11, WASI 0.3, and Blood `-O3` Parity:** The compiler emits strict ISO C11 (native `uint32` loop/switch lowering, tracked `abi/*.h`, `G2 Run 4` Blood `-O3` receipts) and `WASI 0.3` with C11 differential soundness checks.
3. **SMT Formal Verification and `SARIF 2.1.0`:** Built-in pure-Rust verifier (`cargo xtask verify stdlib --summary`) runs with zero external tools. Optional `Verify Lane V2` invokes out-of-process `cvc5` with an incremental `.v2` cache and zero-dependency `SARIF 2.1.0` output.
4. **Air-Gapped Depots, `PQC_ENVELOPE_V2`, and Local AI Patches:** Offline `--depot sn.depot.yaml` resolution, `SN-BUNDLE-V1` verified bundles, `DTN` preemption pools, `BLE GATT` contracts, `SN-INV-01` `PQC_ENVELOPE_V2` secret opacity, and `@fn:k` edit-CAS leases with `sn-lsp`.

---

## Pipeline

One typed SSA IR (`ir.rs`) drives static checks, `edit-CAS` sidecars, ISO C11 output (`sn-emit-core`), and `WASI 0.3` output (`sn-emit-wasm`). Cryptographic primitives link as external `-fno-lto` archives and never pass through ISO C11:

```mermaid
flowchart LR
    Src["Canonical .sn Source"] --> FE["frontend.rs (Lex, Parse, Fmt)"]
    FE --> IR["ir.rs (Typed SSA IR, Arenas, Effects)"]
    IR --> C11["Backend Tier 1: Strict ISO C11 + abi/*.h"]
    IR --> WASM["Backend Tier 2: wasm32 / WASI 0.3"]
    IR --> CAS["cas.rs (edit-CAS @fn:k + JSONL)"]
    C11 --> Tgt["Prangri UI, 512 MiB SBC, RP2350 MCU"]
    WASM --> Web["Web and WASI Sandboxes"]
    CAS --> Agent["Local 7B-14B Code Models"]
    PQC["External Non-LTO PQC Archive (SN-INV-01)"] --> Tgt
```

---

## Language Preview

Shulni omits lifetime annotations, macros, and implicit coercions. Public functions declare parameter types, return types, and explicit `! { ... }` effect rows:

```text
pub fn format_badge(label: Str, width: U16) -> Result<Badge, FitErr> ! {} {
    let clipped = slice_fit(label, width)?
    Ok(Badge { text: clipped, tone: Token::SafetyWarn })
}
```

Wave 0 defines eight explicit effect identifiers: `Io`, `Timer`, `Task`, `Alloc`, `BlockFfi`, `PqcKem`, `PqcSign`, and `Entropy`.

---

## Quick Start

Run the workspace checks, compiler CLI, and static site generator with stable Rust (no Node or npm):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Check and emit strict ISO C11 for a probe (Built Today · Zero External Tools)
cargo run -p srx-sn -- check crates/srx-sn/probes/blood/main.sn
cargo run -p srx-sn -- emit-c11 --out-dir target/sn/blood --abi-dir target/sn/blood/abi crates/srx-sn/probes/blood/main.sn

# Run formal verification on all 4 stdlib/ packages (Built Today · Zero External Tools)
cargo xtask verify stdlib --summary
# Optional interop (requires cvc5 on PATH):
# cargo xtask verify stdlib --lane=v2 --cvc5 cvc5 --sarif

# Verify docs, plan DAG, .agents projections, gates, and static site
cargo xtask docs check
cargo xtask plan check
cargo xtask agents check
cargo xtask gates check
cargo xtask site check
```

---

## Workspace Crates

<!-- srx:sync:start:workspace_crates -->
| Crate | Environment | License | Purpose |
| :--- | :--- | :--- | :--- |
| [`sn-base`](./crates/sn-base) | `#![no_std]`, zero-alloc | `Apache-2.0 WITH LLVM-exception` | Pure no_std zero-alloc core stdlib for Shulni (slices, arenas, leases, checked math, and SN-INV-01 PQC surface). |
| [`sn-sys`](./crates/sn-sys) | `#![no_std]`, zero-alloc | `Apache-2.0` | Pure no_std zero-alloc Shulni system runtime primitives: SP 800-90B entropy monitor, tickless G12 reactor, BlockFfi pools, and bounded SPSC ring. |
| [`srx-sn`](./crates/srx-sn) | Pure Rust `std` | `Apache-2.0` | Bootstrap compiler for Shulni (.sn), strict ISO C11 emitter, and edit-CAS harness. |
| [`sn-lsp`](./crates/sn-lsp) | Pure Rust `std` | `Apache-2.0` | Zero-dependency pure-Rust Language Server Protocol (LSP) server for Shulni (.sn). |
| [`sn-bridge`](./crates/sn-bridge) | Pure Rust `std` | `Apache-2.0` | Coarse-grained FoundationBridge codegen, ModuleSeam ABI checks, and host dispatch seams for Shulni. |
| [`sn-reg`](./crates/sn-reg) | Pure Rust `std` | `Apache-2.0` | Zero-dependency pure-Rust SHA-256 content-addressed package registry for Shulni (.sn). |
<!-- srx:sync:end:workspace_crates -->

Excluded tooling crates live outside the default workspace: `crates/sn-xtask`, `crates/sn-site`, `crates/sn-verify`, `crates/sn-arcade`, `crates/sn-arcade-sys`, `crates/sn-island`, and `crates/sn-island-sys`.

---

## Sharbh Trika

<!-- srx:sync:start:trinity_matrix -->
| Pillar | Prefix | Role |
| :--- | :--- | :--- |
| [**Sharbh**](https://sharbh.dev/) | `sr` / `srx` | Sharbh runs local code agents across six native surfaces with Cedar policies and OS sandboxes. Track A stays permanently in stable Rust per ADR-0009. |
| [**Shulni**](https://shulni.dev) | `sn` / `.sn` | Shulni compiles explicit effects and lexical arenas to strict ISO C11 and WASI 0.3. It powers Prangri UIs, constrained boards, MCUs, and local AI workflows. |
| [**Prangri**](https://prangri.dev/) | `pn` | Prangri builds security-hardened Apache-2.0 UI in Shulni (.sn) for 512 MiB boards, mobile, tablet, desktop, web, and TV. It ships Safety Capsules behind StranglerSeam per ADR-0003. |
<!-- srx:sync:end:trinity_matrix -->

<p align="center">
  <img src="./brand/assets/foundry-hero.jpg" alt="Shulni Register A precision foundry 3D render in emerald obsidian glass and machined titanium" width="100%" />
</p>

<p align="center">
  <img src="./brand/assets/hero.jpg" alt="Shulni: Eight-armed luminous fair-emerald winged guardian soaring upward with emerald eagle wings, viewer-left silver crescent moon, hooded cobra, short ivory Mundamala, and four uniform crowned companions" width="100%" />
</p>

<p align="center">
  <img src="./brand/assets/trinity-banner.jpg" alt="Sharbh Trika banner showing luminous fair-emerald Shulni rising inward from the left, harmonized Sharbh atop Mount Mandara (Mandar Parvat) with bipedal winged lion-minotaurs at the center apex, and cosmic sapphire-blue Prangri descending inward from the right" width="100%" />
</p>

<p align="center">
  <img src="./brand/assets/social-preview.png" alt="Shulni (.sn) social preview card: Declare every effect. Compile to strict ISO C11. Circular winged emerald Trishula emblem on deep emerald grid canvas." width="100%" />
</p>

In classical Indian iconography, **Shulini** carries the trident and represents focused discipline. **Shulni** (`SHOOL-nee`) applies that discipline to systems programming: strict order, static verification, and clear invariants before execution. See [brand/ICONOGRAPHY.md](./brand/ICONOGRAPHY.md) for artwork and token rules.

---

## Documentation

| Doc | Contents |
| :--- | :--- |
| [specs/README.md](./specs/README.md) | Normative `.sn`, memory, ABI, and `WASI 0.3` specifications. |
| [design/README.md](./design/README.md) | Architecture, vision, GTM, landscape, portal, and roadmap index. |
| [plan/README.md](./plan/README.md) | Git-native SemVer backlog, epics, tasks, and Mermaid DAG. |
| [.srx/gates.yaml](./.srx/gates.yaml) | Canonical `G0`-`G17` adoption gates and PQC sub-gates (`shulni.dev/gates/`). |
| [DEFERRED.md](./DEFERRED.md) | Shrink-only register of open `v0.0.1` spec-to-compiler gaps. |
| [CONTRIBUTING.md](./CONTRIBUTING.md) | Worktree workflow, DCO 1.1 sign-off, commit signatures, and review rules. |

---

## License and Author

<!-- srx:sync:start:license_footer -->
`Apache-2.0` (`sn-base`: `Apache-2.0 WITH LLVM-exception`) — Copyright 2026 Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`). Zero CLA required. Permissive Cargo dependencies only ([LICENSE](./LICENSE)).
<!-- srx:sync:end:license_footer -->

* **Community:** [SECURITY.md](./SECURITY.md) · [CONDUCT.md](./CONDUCT.md) · [SUPPORT.md](./SUPPORT.md) · [GOVERNANCE.md](./GOVERNANCE.md) · [MAINTAINERS.md](./MAINTAINERS.md) · [CHANGELOG.md](./CHANGELOG.md).
* **Brand and rules:** [AGENTS.md](./AGENTS.md) · [principles/README.md](./principles/README.md) · [adr/README.md](./adr/README.md) · [brand/DESIGN.md](./brand/DESIGN.md) · [brand/VOICE.md](./brand/VOICE.md).
* **Presentation video, audio, and thesis deck (informational only):** Pre-revenue and pre-incorporation at `0.0.1`. Signed release [`pitch-v0.0.1-r5`](https://github.com/SharbhDev/sharbh/releases/tag/pitch-v0.0.1-r5) · Audio provenance: Kokoro-82M INT8 (Apache-2.0) local neural narration.

https://github.com/user-attachments/assets/2a4a2815-9c7b-4dc9-84e3-d514aa394561

<p align="center">
  <a href="https://sharbh.dev/assets/pitch/media/e6c770862c7c1d597bf72bff3560aee0c7462ed892a448ab8686f4f2d5f50e5d-sharbh-pitch.mp4"><strong>Watch 1080p Video (.mp4)</strong></a> &middot;
  <a href="https://sharbh.dev/assets/pitch/media/e0dff8329416279f8a1897751463cd28f692e37aa78b7cb9ad51c85080869ce1-sharbh-pitch.m4a">Listen Audio (.m4a)</a> &middot;
  <a href="https://sharbh.dev/assets/pitch/media/5b2476879917d1fc8ca918a0b954556b4528fdc51aea4d663723eb21867bcaa9-sharbh-pitch.opus">Listen Audio (.opus)</a> &middot;
  <a href="https://sharbh.dev/assets/pitch/media/a9dce047d506b00d11a0448f23cffbc004b9811a41da9e558de4e7d791436054-captions.vtt">Captions (.vtt)</a> &middot;
  <a href="https://github.com/SharbhDev/sharbh/releases/download/pitch-v0.0.1-r5/sharbh-pitch-0.0.1.pptx">PowerPoint (.pptx)</a> &middot;
  <a href="https://github.com/SharbhDev/sharbh/releases/download/pitch-v0.0.1-r5/sharbh-pitch-0.0.1.pdf">Tagged PDF (.pdf)</a> &middot;
  <a href="https://github.com/SharbhDev/sharbh/releases/download/pitch-v0.0.1-r5/SHA256SUMS">SHA256SUMS</a> &middot;
  <a href="https://sharbh.dev/investors/#labs">Interactive Web Deck</a>
</p>

<details>
<summary><strong>Preview all 10 slides (Register A SVGs)</strong></summary>

<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-01-light.svg" /><img alt="Slide 01 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-01.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-02-light.svg" /><img alt="Slide 02 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-02.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-03-light.svg" /><img alt="Slide 03 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-03.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-04-light.svg" /><img alt="Slide 04 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-04.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-05-light.svg" /><img alt="Slide 05 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-05.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-06-light.svg" /><img alt="Slide 06 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-06.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-07-light.svg" /><img alt="Slide 07 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-07.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-08-light.svg" /><img alt="Slide 08 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-08.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-09-light.svg" /><img alt="Slide 09 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-09.svg" width="720" /></picture></p>
<p align="center"><picture><source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-10-light.svg" /><img alt="Slide 10 of 10" src="https://raw.githubusercontent.com/SharbhDev/sharbh/main/pitch/assets/slide-10.svg" width="720" /></picture></p>

</details>
