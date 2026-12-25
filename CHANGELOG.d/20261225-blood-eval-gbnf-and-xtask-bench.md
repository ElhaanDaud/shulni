### Added

* Add pure-Rust `cargo xtask bench` (`verify`, `bpe`, `fixtures`, `sram`, `g0`) and `cargo xtask g2` harnesses for `G0`, `G1`, `G2`, and `RP2350` `G5` verification.
* Add `srx-sn grammar-ebnf --gbnf` (`LLAMA_GBNF` v5) and `llama-server` constrained decoding support in `cargo xtask g2` with `sn-base`/`sn-sys` `pkg-check` linking.
* Add pull-only `srx-sn guide <topic>` YAML cards (`<= 400` tokens) with compact arity signatures, enum variants, and compiler-checked examples.
* Record live `G0` ARM64 (`+0.00%` vs C11 `switch`), `RP2350` `G5` SRAM (`36,904 / 262,144 B`), pinned Blood `-O3` (`152,607 ns`), and `G2` Runs 1–10 in `RESULTS.md`, `G2_RESULTS.md`, `dossiers/blood/README.md`, and `design/rfc-blood-matrix.md`.

### Fixed

* Fix grouped-import examples across pull-only guide cards and enforce `cp5_guide_card_examples_parse_and_check` in `conformance.rs`.
* Fix Turn-2 repair prompts in `cargo xtask g2` to include the previous attempt and task fence language (`c`, `yaml`, or arm default).

### Removed

* Remove legacy Python benchmark and SRAM helper scripts after migrating all checks to pure-Rust `crates/sn-xtask`.
