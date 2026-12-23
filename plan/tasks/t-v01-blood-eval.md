<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v01-blood-eval"
kind = "task"
title = "Run Phase 1 G0 hardware and supplemental G2 Blood evaluation"
status = "in_progress"
priority = "p1"
epic = "e-v01-bootstrap"
depends_on = ["t-v01-compiler-hardening"]

[ext]
milestone = "v0.1.0"
satisfies_gates = ["G0", "G2", "G5"]
```

# Run Phase 1 G0 hardware and supplemental G2 Blood evaluation

Tracks the supplemental `G0` hardware check and `G2` local-LLM evaluation under `crates/srx-sn/bench/blood/` pinned to `anomalyco/blood` commit `5b22354522fbf5e11ea254f064f26bdf06eeab5a` (`MIT`).

* **Completed receipts:** ARM64 `G0`/`G1` baseline in `crates/srx-sn/bench/blood/RESULTS.md`; live `qwen2.5-coder:7b` `G2` Run 1 (`360` trials) and symmetric Run 2 (`270` trials, `stdlib-index = 954 / 2,000` BPE); live `qwen2.5-coder:14b` `G2` Run 3 (`270` trials, `stdlib-index = 971 / 2,000` BPE, `pqc_opacity` `93.33%` `pass@repair`) via `cargo xtask g2` in `crates/srx-sn/bench/blood/G2_RESULTS.md`.
* **Remaining external runs:** Pinned `anomalyco/blood` compiler grading and `-O3` reference timing, and `arm-none-eabi-gcc` `RP2350` SRAM link check.
