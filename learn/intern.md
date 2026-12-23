# Shulni Intern Onboarding Guide

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Canon
* **Standard:** ASD-STE100 Issue 9
* **References:** [Learn Index](./README.md) | [Developer Handbook](./developer.md) | [CONTRIBUTING](../CONTRIBUTING.md)

Welcome to **Shulni (`sn` / `.sn`)**. This guide takes you from a fresh clone to your first verified SSH-signed commit.

## 1. Repository Layout

| Directory | Purpose |
| :--- | :--- |
| `crates/sn-base/` | `#![no_std]` zero-alloc core library (`FrameArena`, `SlabPool`, `Secret<T>`). |
| `crates/sn-sys/` | `#![no_std]` system primitives (`SpscRing`, `CoreReactor`, SP 800-90B entropy). |
| `crates/srx-sn/` | Zero-dependency Stage 1 bootstrap compiler (`frontend`, `ir`, `c11`, `cas`). |
| `crates/sn-xtask/` | Zero-dependency pure-Rust repo automation (`cargo xtask`). |
| `crates/sn-site/` | Static portal builder for `shulni.sharbh.dev`. |
| `plan/` | Git-native epics, tasks, and Mermaid DAG. |

## 2. First Local Check Loop

Run these commands inside a dedicated worktree under `~/Knowledge/worktrees/shulni-<slug>`:

```sh
cargo xtask install-hooks
cargo test --workspace
cargo xtask docs check
cargo xtask plan check
cargo xtask agents check
cargo xtask gates check
cargo xtask changelog check
```

## 3. Your First Change Workflow

```mermaid
flowchart LR
    WT["Create ~/Knowledge/worktrees/shulni-<slug>"] --> Edit["Make one small logical edit"]
    Edit --> Check["Run cargo xtask hook pre-commit"]
    Check --> Commit["Commit with SSH signing enabled"]
    Commit --> Push["Rebase onto origin/main and push"]
```

* Never pass `--no-verify` or `--no-gpg-sign`.
* Never edit projected files (`AGENTS.md`, `GEMINI.md`, `.claude/`, `.cursor/`, `.gemini/`, `.opencode/`) by hand; edit `.agents/` and run `cargo xtask agents render`.
* Read [developer.md](./developer.md) next before modifying compiler code.
