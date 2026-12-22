---
name: land
description: Verify changes, commit atomically with SSH signing, rebase, push, and clean worktree.
---

Run `cargo xtask hook pre-commit` and `cargo xtask site check`.
Stage only task-scoped files and create an SSH-signed atomic commit.
Rebase onto `origin/main`, push without force-push, and remove the worktree.
