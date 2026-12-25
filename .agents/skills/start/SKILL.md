---
name: start
description: "Start a dedicated Shulni worktree and verify identity and baseline checks."
disable-model-invocation: true
---

Create a worktree at `~/Knowledge/worktrees/shulni-<slug>` from `origin/main`.
Verify `git config user.name`, `user.email`, `commit.gpgsign=true`, and `gpg.format=ssh`.
Run `cargo xtask gates check` before making edits.

<!-- srx:door:generated -->
