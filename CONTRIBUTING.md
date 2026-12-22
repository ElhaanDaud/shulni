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

## Commit and Worktree Rules

* Create one dedicated worktree under `~/Knowledge/worktrees/shulni-<slug>` from `origin/main`.
* Run `cargo xtask install-hooks` to configure `git config core.hooksPath .githooks`.
* Make one atomic commit per logical change and sign with SSH (`commit.gpgsign=true`).
* Write documentation and messages in ASD-STE100 Issue 9 style.
* Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo xtask docs check`, `cargo xtask plan check`, `cargo xtask agents check`, `cargo xtask gates check`, and `cargo xtask site check`.
