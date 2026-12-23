# Agentic Compiler Ergonomics Specification

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Canon
* **Standard:** ASD-STE100 Issue 9
* **References:** [Shulni Spec](../specs/sn.md) | [Agents Research](../research/agents.md) | [Journeys](../design/journeys.md)

Shulni treats local `7B`–`14B` coding models as first-class compiler clients without sacrificing plain-text Git readability for humans.

```mermaid
flowchart LR
    Idx["G15 Stdlib Index (<= 2,000 tok)"] --> Gen["LLGuidance EBNF Decoding (G2)"]
    Gen --> Patch["edit-CAS Atomic Patch (K <= 4)"]
    Patch --> Check["Tier 0 Check (p99 <= 100 ms)"]
    Check --> Jsonl["Hash-Free JSONL Diagnostics (FixKind)"]
```

## 1. Compact Context (`G15`) and Constrained Decoding (`G2`)

* `srx-sn` exports a validated YAML stdlib index capped at `2,000` target tokens (`4,000` hard ceiling).
* `srx-sn` exports a Lark EBNF grammar matching `frontend.rs` directly for `LLGuidance` constrained decoding.
* Both artifacts publish live via `sn-site` at `/spec/stdlib-index.yaml` and `/spec/grammar.lark`.

## 2. `edit-CAS` Sidecar Protocol

* Plain-text `.sn` files stay clean in Git; metadata lives in regenerable `target/sn-cache/<hash16>.yaml` (`50 MiB` cap).
* Each function receives an `@fn:k` handle bound to a 5-tuple hash (`body_hash`, `sig_hash`, `dep_env_hash`, `inferred_effect_hash`, `file_hash`).
* `apply_batch_patch` limits atomic multi-function edits to `K <= 4` and rejects stale leases cleanly (`CasError::StaleHandle`) with zero partial writes.

## 3. Diagnostic Remediation Classes (`FixKind`)

| `FixKind` | `auto_fixable` | `requires_human_approval` |
| :--- | :---: | :---: |
| `Mechanical` | `true` | `false` |
| `StaleHandle` | `false` | `false` (re-read lease) |
| `SplitRequired` | `false` | `false` (split patch `K <= 4`) |
| `SignatureWidening` | `false` | `true` |
| `CapabilityChange` | `false` | `true` |
| `PqcUnsafe` | `false` | `true` |
