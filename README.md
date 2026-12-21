<p align="left">
  <img src="./brand/assets/mark.svg" alt="Shulni geometric mark: left vermilion flame wing blades, right-biased Trishula, and upright crescent moon" width="76" />
</p>

# Shulni

* **Author:** Sarvex ☠ Jatasra
* **Version:** `0.0.1`
* **Status:** Active Scaffold
* **Standard:** ASD-STE100 Issue 9

> [!NOTE]
> **Release status (`VERSION 0.0.1`):** This repository holds the `srx-sn` bootstrap compiler, Wave 0-4 language artifacts, specifications, brand assets, theme tokens, and static website (`https://shulni.sharbh.dev`, mirror at `https://sharbhdev.github.io/shulni`) for **Shulni (`.sn`)**. GUI toolkit artifacts live in [SharbhDev/prangri](https://github.com/SharbhDev/prangri).

**Shulni (`.sn`)** is the systems and AI-native programming language in the **Sharbh Trinity**. It forms the **Right Wing (*Dakshinacara*)** paired with **Sharbh (`sr` / `srx`)** and **Prangri (`pg`)**.

---

## Core Design Pillars

* **Explicit types and effects:** Declare state, I/O, memory ownership, and capability boundaries in source code before compilation.
* **Pure-Rust toolchain:** Build the lexer, parser, type checker, proof bridge, and formatter in memory-safe pure Rust under `MIT`.
* **Deterministic semantics:** Keep builds reproducible and fail-closed with zero hidden runtime reflection.
* **Clean-room license boundary:** Allow only permissive Cargo dependencies. Do not copy copyleft or proprietary compiler code.

## Repository Structure

| Path | Purpose |
| :--- | :--- |
| `brand/assets/` | Official Shulni hero, face card, emblem, app icon, vector marks, and Trinity banners. |
| `brand/social/` | Platform-sized social media kits for X, YouTube, Instagram, Threads, and LinkedIn. |
| `brand/themes/shulni.toml` | Canonical `shulni-dark` and `shulni-light` OKLCH theme definitions. |
| `brand/drafts/` | Archived visual drafts and exploration renders for Shulni. |
| `design/` | Language design briefs, syntax notes, and competitive audits. |
| `specs/` | Normative compiler, type system, IR, and `.sn` grammar specifications. |
| `adr/` | Architecture Decision Records (`NNNN-<slug>.md`). |
| `crates/sn-base/` | Pure `#![no_std]`, zero-alloc core stdlib (`ArenaSlice`, `FrameArena`, `BufLease`, `SlabPool`, checked math, and `SN-INV-01` PQC trait surface). |
| `crates/sn-sys/` | Pure `#![no_std]`, zero-alloc system runtime primitives (`RCT`/`APT` entropy monitor, tickless `G12` reactor, `BlockFfi` pools, and bounded `SPSC` ring). |
| `crates/srx-sn/` | Pure-Rust bootstrap compiler, Wave 0 probes (`blood`, `rp2350`), `bench/llm/tasks.yaml`, and Waves 1/3/4 artifacts. |
| `crates/sn-site/` | Excluded standalone pure-Rust static site generator (`0 B JS`, `0 B WASM`) for `shulni.sharbh.dev` and GitHub Pages mirror. |
| `.srx/gates.yaml` | Canonical `G0`-`G17` and `G17.1`-`G17.7` gate ledger. |
| `.srx/c11-toolchains.yaml` | Stage 1 ISO C11 toolchain manifest (dev placeholders until CI pins digests). |

## Website Build and Check

Run the zero-JS static site generator locally without Node or npm:

```sh
cargo run --release --manifest-path crates/sn-site/Cargo.toml -- check --repo .
```

## Why the Name Shulni?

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

## Documentation, Community, and License

| Document | Contents |
| :--- | :--- |
| [AGENTS.md](./AGENTS.md) | Clean-room rules, license allowlist, naming, and ASD-STE100 standard. |
| [design/README.md](./design/README.md) | Design documents and language architecture index. |
| [specs/README.md](./specs/README.md) | Normative `.sn` language specification index. |
| [adr/README.md](./adr/README.md) | Architecture Decision Records index. |
| [CONTRIBUTING.md](./CONTRIBUTING.md) | Contribution workflow, commit signing, and review rules. |
| [SECURITY.md](./SECURITY.md) | Vulnerability reporting process and security scope. |
| [CONDUCT.md](./CONDUCT.md) | Community code of conduct. |
| [SUPPORT.md](./SUPPORT.md) | Help channels and maintainer contact details. |
| [GOVERNANCE.md](./GOVERNANCE.md) | Project governance and maintainer model. |
| [MAINTAINERS.md](./MAINTAINERS.md) | Current maintainers and contact addresses. |
| [CHANGELOG.md](./CHANGELOG.md) | SemVer release and scaffold history. |
| [LICENSE](./LICENSE) | MIT License (`Copyright (c) 2026 Sarvex ☠ Jatasra`). |
