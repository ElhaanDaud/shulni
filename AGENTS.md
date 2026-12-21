# Shulni Workspace Rules

* **Author:** Sarvex ☠ Jatasra
* **Version:** `0.0.1`
* **Status:** Active
* **Standard:** ASD-STE100 Issue 9

## 1. Product Posture

* Build **Shulni (`sn` / `.sn`)** in pure stable Rust (`Edition 2024`, Cargo resolver `3`) as the Right Wing (*Dakshinacara*) of the Sharbh Trinity.
* Keep core code under the `MIT` license (`LICENSE`).
* Allow only permissive Cargo dependencies (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Unlicense`, `CC0-1.0`, `Apache-2.0 WITH LLVM-exception`).
* Do not copy copyleft, proprietary, or source-available code, prompts, templates, or verbatim schemas.

## 2. Writing Standard

* Write all docs, specs, ADRs, help text, and error messages in ASD-STE100 Issue 9 style.
* Use active voice and simple tenses only.
* Keep procedural sentences to 20 words and descriptive sentences to 25 words.
* Avoid contractions, filler verbs (`utilize`, `leverage`, `ensure`), and promotional adjectives.

## 3. Git Rules

* Follow SemVer starting from `0.0.1` in `VERSION`.
* Use repo-local identity `Sarvex ☠ Jatasra <sarvex.jatasra@gmail.com>`.
* Keep SSH commit and tag signing enabled (`gpg.format=ssh`, `commit.gpgsign=true`).
* Make atomic commits right after checks pass. Do not force-push `main`.
