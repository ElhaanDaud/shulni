# Phase 1 `G0` and `G1` Measurement Receipt (`run_g0.py`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active
* **Standard:** ASD-STE100 Issue 9
* **References:** [Harness README](./README.md) | [Eval Manifest](./eval.yaml) | [RFC Blood Matrix](../../../../design/rfc-blood-matrix.md)

This receipt records the initial live ARM64 `G0` and `G1` baseline from `crates/srx-sn/bench/blood/run_g0.py`. It reports exact measured numbers, including two threshold misses.

## 1. Environment Metadata

| Field | Value |
| :--- | :--- |
| CPU | `Apple M5 Max` (`arm64`) |
| OS | `macOS-27.3-arm64-64bit-Mach-O` |
| C11 compiler | `Apple clang version 21.0.0 (clang-2100.5.3.3)` |
| Rust compiler | `rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew)` |
| Shulni commit | `c73ee98` |
| Pinned `anomalyco/blood` commit | `5b22354522fbf5e11ea254f064f26bdf06eeab5a` (`MIT`) |

## 2. Measured Results

| Check | Workload / Flags | Result | Gate Status |
| :--- | :--- | :--- | :---: |
| `G0` parity checksum | `100,000` rounds, `10,000` warm iters, `-std=c11 -O2` | `0x22940573bdb2c518` (bit-identical) | **PASS** |
| `G0` C11 baseline | `srx_blood_baseline_run` (`-O2`) | `p50 = 110,000 ns`, `p95 = 182,000 ns`, `p99 = 278,000 ns` | Baseline |
| `G0` Shulni lowered | `sn_dispatch_batch` (`-O2`) | `p50 = 233,000 ns`, `p95 = 427,000 ns`, `p99 = 941,000 ns` (`+111.82%`) | **FAIL** (`<= 10%`) |
| `G1` `10k LOC` cold CLI | `10` warmup, `100` measured `srx-sn check` processes | `p50 = 45.154 ms`, `p95 = 114.215 ms`, `p99 = 174.954 ms` | **FAIL** (`<= 100 ms`) |
| `G1` `10k LOC` in-process | `cargo test --release` `v_sn_03_ten_thousand_loc_check_runs_without_smt` | `0.14 s` total across warmup + measured runs | **PASS** |
| `G2` verifier coverage | `verify.py --self-test --check-tasks ../llm/tasks.yaml` | `20 / 20` labels covered | **PASS** |
| `anomalyco/blood` `-O3` | `blood` binary | Absent on host | `Unmeasured` |
| `RP2350` SRAM (`G5`) | `arm-none-eabi-gcc` | Absent on host | `Unmeasured` |
| `G2` BPE / local GPU | `tokenizers` + `Qwen2.5-Coder` `tokenizer.json` | Absent on host | `Unmeasured` |

## 3. Root-Cause Diagnosis

* **`G0` ARM64 overhead (`+111.82%`):** `c11.rs` hoists loop variables (`acc`, `i`, `step`) into `Frame_dispatch_batch_t` struct fields inside `case 1u:`. It also lowers `i % 3` through 64-bit `sn_rem_u64` instead of native 32-bit remainder. Those patterns prevent Clang `-O2` register promotion and loop unrolling.
* **`G1` cold-CLI tail (`174.954 ms` `p99`):** `run_g0.py` spawns a fresh OS process per iteration. `srx-sn` also spawns an `8 MiB` worker thread on startup (`main.rs`). Process startup and thread creation add tail jitter beyond warm in-process checking.

## 4. Follow-Up Actions

* Keep non-yielding loop locals in C stack registers inside `c11.rs`, and re-run `run_g0.py` to close the `G0` `<= 10%` target.
* Measure warm in-process `Check Tier 0` separately from cold CLI startup when checking `G1`.
* Run `anomalyco/blood -O3`, `arm-none-eabi-gcc` `check_sram.py`, and local-GPU `G2` arms when those tools are installed.
