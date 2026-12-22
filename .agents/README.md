# Canonical Shulni Agent Instructions (`.agents/`)

This directory holds the single source of truth for Shulni agent rules, command doors, and hook configs.
Do not edit projected files (`AGENTS.md`, `GEMINI.md`, `.claude/`, `.gemini/`, `.cursor/`, `.codex/`, `.opencode/`) by hand.

## Canonical Sources

| Path | Role |
| :--- | :--- |
| [rules/shulni.md](./rules/shulni.md) | Workspace rules, invariants, license allowlist, ASD-STE100 standard, and Git policy. |
| [doors/](./doors/) | Eight compiler-focused front-door command templates. |
| [hooks.yaml](./hooks.yaml) | Best-effort UX hygiene hook config for Antigravity. |

## Commands

Run `cargo xtask agents render` after changing `.agents/`.
Run `cargo xtask agents check` to verify zero drift and zero orphan files.
