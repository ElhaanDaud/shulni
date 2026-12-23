# Supplemental `anomalyco/blood` `G0` and `G2` Evaluation Harness

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active
* **Standard:** ASD-STE100 Issue 9
* **References:** [RFC Blood Matrix](../../../../design/rfc-blood-matrix.md) | [Blood Dossier](../../../../dossiers/blood/README.md) | [Protected `G2` Manifest](../llm/tasks.yaml)

This directory holds the supplemental `G0` hardware and `G2` local-LLM evaluation harness against [anomalyco/blood](https://github.com/anomalyco/blood). It does not modify protected files `.srx/gates.yaml`, `.srx/c11-toolchains.yaml`, `crates/srx-sn/bench/llm/tasks.yaml`, or `brand/themes/shulni.toml`.

## 1. Pinned Upstream Reference (`Q4`)

* **Repository:** `https://github.com/anomalyco/blood`
* **Default branch:** `dev`
* **Pinned commit SHA:** `5b22354522fbf5e11ea254f064f26bdf06eeab5a`
* **Commit date:** `2026-12-23T10:59:35Z`
* **Commit subject:** `fix(bsqlite): reuse the WAL after complete PASSIVE and FULL checkpoints (#1984)`
* **License receipt:** `MIT` (zero Blood source code is vendored in this repository)

## 2. Files

* `eval.yaml`: References `T-01`–`T-30` by ID from `../llm/tasks.yaml`, maps legacy key `shulini_minimal`, and defines `5` evaluation arms.
* `main.blood`: Implements the `100,000`-round 3-handler wrapping `u64` workload matching `probes/blood/baseline.c` and `probes/blood/main.sn`.
* `verify.py`: Runs executable checks for all `20` verifier labels from `../llm/tasks.yaml`.
* `tokenize_bpe.py`: Counts exact `Qwen/Qwen2.5-Coder-7B-Instruct` BPE tokens out-of-process with zero network access.
* `gen_fixtures.py`: Generates deterministic seeded `.sn` corpora (`10k LOC` for `G1`, `100k LOC` for cache-cap tests).
* `run_g0.py`: Runs `G0` ARM64 `-O2` parity timing and `G1` `10k LOC` check timing, and reports absent tools as `unmeasured`.
* `RESULTS.md`: Records the live Apple M5 Max `G0`/`G1` receipt and threshold diagnoses.
* `G2_RESULTS.md`: Records the live `qwen2.5-coder:7b` `G2` receipt and exact BPE counts from `cargo xtask g2` (`crates/sn-xtask/src/g2.rs`).

## 3. Skip Rule and GPU Budget

* Missing Blood binaries, ARM64 hardware, `arm-none-eabi-gcc`, or local `tokenizers` assets exit `0` with `status: "unmeasured"`.
* Cap local GPU runs at `<= 12` GPU-hours per model on a `24 GB` GPU.
* Log exact compiler SHAs, flags, SoC/OS details, and toolchain digests with every complete run.
* Report `T-21`–`T-25` (`pqc_opacity`) separately from aggregate `pass@1`.

## 4. Commands

```bash
cargo xtask g2 --self-test
cargo xtask g2 --count-bpe-only --model qwen2.5-coder:7b --srx-sn target/release/srx-sn
python3 crates/srx-sn/bench/blood/verify.py --self-test --check-tasks crates/srx-sn/bench/llm/tasks.yaml
python3 crates/srx-sn/bench/blood/tokenize_bpe.py --self-test
python3 crates/srx-sn/bench/blood/gen_fixtures.py --self-test
python3 crates/srx-sn/bench/blood/run_g0.py --self-test
python3 crates/srx-sn/bench/blood/gen_fixtures.py --loc 10000 --seed 42 --out target/sn/bench10k.sn
python3 crates/srx-sn/probes/rp2350/check_sram.py --self-test
```

For `G0` ARM64 timing, compile `probes/blood/baseline.c`, lowered `probes/blood/main.sn`, and `probes/blood/bench_driver.c` with `-std=c11 -O2`. Record Blood `-O3` (and `--lto=thin` separately) as reference timing only.
