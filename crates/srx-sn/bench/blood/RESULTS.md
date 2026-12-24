# Phase 1 `G0` and `G1` Measurement Receipt (`cargo xtask bench g0`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active
* **Standard:** ASD-STE100 Issue 9
* **References:** [Harness README](./README.md) | [Eval Manifest](./eval.yaml) | [RFC Blood Matrix](../../../../design/rfc-blood-matrix.md)

This receipt records the live ARM64 `G0` and `G1` run from `cargo xtask bench g0` after direct constant-safe `div`/`rem`/`shl`/`shr` lowering in `c11.rs`.

## 1. Environment Metadata

| Field | Value |
| :--- | :--- |
| CPU | `Apple M5 Max` (`arm64`) |
| OS | `macOS-27.3-arm64-64bit-Mach-O` |
| C11 compiler | `Apple clang version 21.0.0 (clang-2100.5.3.3)` |
| Rust compiler | `rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew)` |
| Shulni commit | `314bb16` |
| Pinned `anomalyco/blood` commit | `5b22354522fbf5e11ea254f064f26bdf06eeab5a` (`MIT`) |

## 2. Measured Results

| Check | Workload / Flags | Result | Gate Status |
| :--- | :--- | :--- | :---: |
| `G0` parity checksum | `100,000` rounds, `10,000` warm iters, `-std=c11 -O2` | `0x22940573bdb2c518` (all 3 bit-identical) | **PASS** |
| `G0` C11 `fnptr` table | `srx_blood_baseline_run` (`-O2`) | `p50 = 99,000 ns`, `p95 = 168,000 ns`, `p99 = 249,000 ns` | Baseline (`fnptr`) |
| `G0` C11 `switch` | `srx_blood_switch_run` (`-O2`) | `p50 = 174,000 ns`, `p95 = 295,000 ns`, `p99 = 396,000 ns` | Baseline (`switch`) |
| `G0` Shulni lowered | `sn_dispatch_batch` (`-O2`) | `p50 = 195,000 ns`, `p95 = 305,000 ns`, `p99 = 405,000 ns` | `+12.07%` vs `switch`, `+96.97%` vs `fnptr` |
| `G1` `10k LOC` cold CLI | `10` warmup, `100` measured `srx-sn check` processes | `p50 = 33.264 ms`, `p95 = 46.314 ms`, `p99 = 55.478 ms` | **PASS** (`<= 100 ms`) |
| `G2` verifier coverage | `cargo xtask bench verify --self-test --check-tasks crates/srx-sn/bench/llm/tasks.yaml` | `20 / 20` labels covered | **PASS** |
| `G2` `7B` live eval and BPE | `cargo xtask g2 --model qwen2.5-coder:7b` | `stdlib-index = 829 / 2000`; `360` trials in [G2_RESULTS.md](./G2_RESULTS.md) | **PASS** (BPE) / **MEASURED** |
| `anomalyco/blood` `-O3` | `blood` binary | Absent on host | `Unmeasured` |
| `RP2350` SRAM (`G5`) | `arm-none-eabi-gcc 16.2.0`, `cargo xtask bench sram` | `36,904 / 262,144 B` (`14.1%`); `core0=16`, `core1=16`, `spsc=8,200`, `data+bss=0`, `isr=4,096`, `crypto=24,576`; zero heap symbols | **PASS** |
| `G2` `14B` tier | `cargo xtask g2 --model qwen2.5-coder:14b` | `stdlib-index = 971 / 2000`; `270` trials in [G2_RESULTS.md](./G2_RESULTS.md) | **PASS** (BPE) / **MEASURED** |

## 3. Root-Cause Diagnosis

* **Direct constant lowering effect:** Constant-safe `div`/`rem`/`shl`/`shr` lowering reduced Shulni `p50` from `233,000 ns` to `195,000 ns` and `p99` from `941,000 ns` to `405,000 ns`.
* **Why `switch` and `match` trail `fnptr`:** ARM64 assembly inspection shows Clang `-O2` already promotes `Frame_dispatch_batch_t` fields to registers (`x21`, `w8`, `w20`). Apple Clang 21 `EarlyIfConversion` converts both hand-written C11 `switch` and Shulni `match` into branchless `csel` chains that execute all 3 handlers every iteration. The indirect `blr x8` table executes one predicted handler per iteration.
* **Shulni vs C11 `switch` gap (`+12.07%` `p50`, `+2.27%` `p99`):** Minor tail difference remains within `p95` (`305,000 ns` vs `295,000 ns`) and `p99` (`405,000 ns` vs `396,000 ns`).
* **`G1` `10k LOC` cold CLI:** Unloaded run passes `<= 100 ms` with `p99 = 55.478 ms` (`p50 = 33.264 ms`). The earlier `174.954 ms` spike reflected host scheduling contention.

## 4. Follow-Up Actions

* Run `anomalyco/blood -O3` when that binary is built.
* Evaluate non-if-converted dispatch (or unrolled 3-way loop lowering) if `G0` requires beating indirect `blr x8` on Apple Clang 21.
