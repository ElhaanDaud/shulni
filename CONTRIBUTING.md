# Contributing to Shulni

* **Author:** Sarvex ☠ Jatasra
* **Version:** `0.0.1`
* **Status:** Active
* **Standard:** ASD-STE100 Issue 9

## Getting Started

Read these files before you open a pull request:

* [README.md](./README.md) for the project overview and Trinity role.
* [AGENTS.md](./AGENTS.md) for license boundaries, writing rules, and Git policy.
* [CONDUCT.md](./CONDUCT.md) for community expectations.

## Commit Rules

* Make one atomic commit per logical change.
* Sign all commits with SSH (`commit.gpgsign=true`).
* Write documentation and messages in ASD-STE100 Issue 9 style.
* Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` once crates land.
