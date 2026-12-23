# Pure-Rust Automation and Packaging (`scripts/`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Canon
* **Standard:** ASD-STE100 Issue 9

Shulni runs all repository automation, documentation checks, gate checks, and static portal builds in pure Rust via `crates/sn-xtask` (`cargo xtask`). Shell and PowerShell scripts (`.sh`, `.bash`, `.ps1`) are forbidden under `scripts/` and `benches/`.

```mermaid
flowchart LR
    Src["Repository Sources and VERSION"] --> Xtask["crates/sn-xtask (cargo xtask)"]
    Xtask --> Docs["docs, plan, agents, gates, changelog checks"]
    Xtask --> Site["sn-site dual-target portal builds"]
    Src --> Rel["GitHub Release workflow (.github/workflows/release.yml)"]
    Rel --> Bins["srx-sn, sn-lsp (v0.2+), sn-base/sn-sys headers"]
    Rel --> Sig["SHA256SUMS + SHA256SUMS.sig (.srx/allowed_signers)"]
```

## Policy Rules

* Do not commit `.sh`, `.bash`, or `.ps1` files inside `scripts/` or `benches/`.
* Keep `.githooks/*` as minimal POSIX trampolines that call `cargo xtask hook`.
* Verify release checksums with `ssh-keygen -Y verify -f .srx/allowed_signers -I sarvex@shulni -n file -s SHA256SUMS.sig < SHA256SUMS`.
* Use `crates/sn-xtask` (zero external dependencies) for all local and CI verification steps.

## Planned Release Artifacts

| Artifact | Milestone | Purpose |
| :--- | :--- | :--- |
| `srx-sn` binary | `v0.1.0` | Stage 1 bootstrap compiler and `edit-CAS` CLI. |
| `sn-base` / `sn-sys` C11 headers | `v0.1.0` | Audited `#![no_std]` runtime contract headers. |
| `sn-lsp` binary | `v0.2.0` | Language Server Protocol daemon for `.sn` editors. |
| `SHA256SUMS` and `SHA256SUMS.sig` | `v0.1.0` | SHA-256 inventory and SSH signature verified against `.srx/allowed_signers`. |
