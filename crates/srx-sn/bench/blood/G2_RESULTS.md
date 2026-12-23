# Phase 1 Live `G2` Evaluation Receipt (`cargo xtask g2`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active
* **Standard:** ASD-STE100 Issue 9
* **References:** [Harness README](./README.md) | [G0/G1 Receipt](./RESULTS.md) | [Eval Manifest](./eval.yaml) | [RFC Blood Matrix](../../../../design/rfc-blood-matrix.md)

This receipt records the live `G2` evaluation run by the pure-Rust `cargo xtask g2` harness (`crates/sn-xtask/src/g2.rs`).

## 1. Environment Metadata

| Field | Value |
| :--- | :--- |
| CPU / GPU | `Apple M5 Max` (`arm64`, `100% GPU` via `llamacpp`) |
| OS | `macOS 27.3` (`arm64`) |
| Ollama version | `0.40.23` (client `0.40.25`) |
| Model | `qwen2.5-coder:7b` (`dae161e27b0e`, `7.6B`, `Q4_K_M`, `Apache-2.0`) |
| Context / Wall time | `32768` context, `2,748,978 ms` (`45.8 min`), `360` trials |
| Base Shulni commit | `6dc3f71` |
| Pinned `anomalyco/blood` commit | `5b22354522fbf5e11ea254f064f26bdf06eeab5a` (`MIT`) |

## 2. Exact `Qwen2.5-Coder` BPE Token Budgets

Measured with Ollama `POST /api/generate` (`"raw": true`, `"num_predict": 1`) against live `srx-sn` outputs.

| Artifact | Exact BPE Tokens | Budget | Status |
| :--- | :---: | :---: | :---: |
| `stdlib-index` | `829` | `<= 2,000` | **PASS** (`41.5%`) |
| `crypto-index-slice` | `174` | `<= 260` | **PASS** (`66.9%`) |
| `guide:base` | `147` | `<= 400` | **PASS** |
| `guide:slice` | `143` | `<= 400` | **PASS** |
| `guide:lease` | `147` | `<= 400` | **PASS** |
| `guide:math` | `170` | `<= 400` | **PASS** |
| `guide:crypto` | `268` | `<= 400` | **PASS** |
| `guide:sys` | `118` | `<= 400` | **PASS** |
| `guide:entropy` | `159` | `<= 400` | **PASS** |
| `guide:reactor` | `174` | `<= 400` | **PASS** |
| `guide:spsc` | `174` | `<= 400` | **PASS** |
| `blood-guide-card` | `217` | `<= 400` | **PASS** |

All `12` artifacts fit inside their `G15` BPE token ceilings. Zero evaluation turns exceeded `4,000` prompt tokens.

## 3. Aggregate Results (`30` Tasks, `3` Seeds, `1` Repair Turn)

| Arm | Trials | Verifier `pass@1` | Compiler `pass@1` (`srx-sn check`) | Combined `pass@1` (95% CI) | Combined `pass@repair` (95% CI) | Avg Turn-1 Tokens | Max Tokens |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `constrained_rust` | `90` | `61.11%` | `N/A` | `61.11%` `[44.44%, 76.67%]` | `77.78%` `[63.33%, 91.11%]` | `84.8` | `98` |
| `blood_with_guide` | `90` | `55.56%` | `N/A` | `55.56%` `[37.78%, 72.22%]` | `66.67%` `[50.00%, 82.22%]` | `290.3` | `304` |
| `shulni_minimal` | `90` | `77.78%` | `2.56%` | `8.89%` `[0.00%, 18.89%]` | `8.89%` `[0.00%, 18.89%]` | `928.9` | `1,260` |
| `shulni_with_guide_pull` | `90` | `80.00%` | `20.51%` | `23.33%` `[10.00%, 37.78%]` | `26.67%` `[13.33%, 41.11%]` | `1,103.7` | `1,435` |

Confidence intervals use `2,000` deterministic task-clustered bootstrap resamples over `30` tasks.

## 4. `pqc_opacity` Slice (`T-21` to `T-25`, Reported Separately)

| Arm | Trials | Combined `pass@1` | Combined `pass@repair` |
| :--- | :---: | :---: | :---: |
| `constrained_rust` | `15` | `46.67%` | `80.00%` |
| `blood_with_guide` | `15` | `20.00%` | `33.33%` |
| `shulni_minimal` | `15` | `13.33%` | `13.33%` |
| `shulni_with_guide_pull` | `15` | `40.00%` | `60.00%` |

Pull-only `guide:crypto` increased Shulni `pqc_opacity` `pass@repair` from `13.33%` to `60.00%` (`4.5x`).

## 5. Analysis and Revision-Trigger Caveat

* **Apples-to-apples verifier comparison:** On `verifier_pass_1`, `shulni_with_guide_pull` (`80.00%`) beats `blood_with_guide` (`55.56%`) by `+24.44 pp` and `constrained_rust` (`61.11%`) by `+18.89 pp`.
* **Pull-card compiler lift:** Adding one `<= 400`-token pull card lifted Shulni `compiler_pass_1` from `2.56%` to `20.51%` (`8.0x`).
* **Revision trigger caveat (`+40.00 pp` raw delta):** The raw harness flag fired because `srx-sn check` graded Shulni arms while `rustc` and `blood` compilers did not run on the other arms. Do not treat this asymmetric delta as a Blood compiler win.
* **Top Shulni `7B` compile failures (unconstrained, no `llguidance` mask):** `64` `[SYN_EFFECT]`, `38` `[SYN_IDENT]`, `29` `[SYN_EXPECTED]`, `2` `[CONTRACT_IMPURE]`, `1` `[SYN_FORBIDDEN_KW]`, `1` `[SN_IR_01]`, and `1` `[CONTRACT_UNSUPPORTED_EXPR]`.

## 6. Follow-Up Actions

* Run `qwen2.5-coder:14b` when downloaded.
* Add real `rustc` and pinned `blood` compiler grading for symmetric `G2` comparisons.
* Re-run `shulni_with_guide_pull` with `llguidance` EBNF masking to measure `[SYN_EFFECT]` and `[SYN_IDENT]` elimination.
