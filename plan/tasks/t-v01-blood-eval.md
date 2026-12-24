<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v01-blood-eval"
kind = "task"
title = "Run Phase 1 G0 hardware and supplemental G2 Blood evaluation"
status = "done"
priority = "p1"
epic = "e-v01-bootstrap"
depends_on = ["t-v01-compiler-hardening"]

[ext]
milestone = "v0.1.0"
satisfies_gates = ["G0", "G2", "G5"]
```

# Run Phase 1 G0 hardware and supplemental G2 Blood evaluation

Tracks the supplemental `G0` hardware check and `G2` local-LLM evaluation under `crates/srx-sn/bench/blood/` pinned to `anomalyco/blood` commit `5b22354522fbf5e11ea254f064f26bdf06eeab5a` (`MIT`).

* **Completed receipts:** ARM64 `G0`/`G1` baseline (`+0.00%` vs C11 `switch`, `0x22940573bdb2c518`), `RP2350` `G5` SRAM (`36,904 / 262,144 B`, `arm-none-eabi-gcc 16.2.0`, zero heap symbols), and pinned `anomalyco/blood` `-O3` (`152,607 ns` median, `0` allocs) in `crates/srx-sn/bench/blood/RESULTS.md`; live `qwen2.5-coder:7b` and `qwen2.5-coder:14b` `G2` Runs 1–4 including symmetric `blood check` grading (`revision_trigger: null`; `14B` `shulni_with_guide_pull` `pqc_opacity` `100.00%` `pass@repair`) via `cargo xtask g2` in `crates/srx-sn/bench/blood/G2_RESULTS.md`.
* **Remaining external runs:** None.
