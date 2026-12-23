---
name: fix
description: Diagnose and fix Shulni compiler, stdlib, xtask, or sn-site bugs with minimal root-cause patches.
---

Reproduce the failure inside a dedicated worktree under `~/Knowledge/worktrees/shulni-<slug>`.
Isolate the root cause in `sn-base`, `sn-sys`, `srx-sn`, `sn-xtask`, or `sn-site`.
Add a minimal regression test before completing the patch.
Keep `#[forbid(unsafe_code)]`, `SN-INV-01`, and zero external deps in `sn-xtask` intact.
Run `cargo test --workspace`, `cargo xtask docs check`, and `cargo xtask hook pre-commit`.
