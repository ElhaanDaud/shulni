# Shulni Fuzz and Miri Harnesses (`fuzz/`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Canon
* **Standard:** ASD-STE100 Issue 9

This excluded standalone package holds five `cargo-fuzz` targets for `srx-sn`.
Normal `cargo test --workspace` excludes this package so offline builds never fetch `libfuzzer-sys`.

## Targets

| Target | Entry Point | Purpose |
| :--- | :--- | :--- |
| `lexer` | `fuzz_targets/lexer.rs` | Fuzzes `srx_sn::frontend::lex_token_count` for panics and hangs. |
| `parser` | `fuzz_targets/parser.rs` | Fuzzes `srx_sn::frontend::parse_module` and canonical formatter round-trips. |
| `ir_check` | `fuzz_targets/ir_check.rs` | Fuzzes `srx_sn::check_source` typed SSA IR lowering and static checks. |
| `cas_patch` | `fuzz_targets/cas_patch.rs` | Fuzzes `edit-CAS` sidecar YAML rendering, source-map parsing, and secret scrubbing. |
| `c11_emit` | `fuzz_targets/c11_emit.rs` | Fuzzes `srx_sn::c11::emit_c11` strict ISO C11 emission. |

## Run Commands

Run each target on nightly Rust with `cargo-fuzz`:

```sh
cargo +nightly fuzz run --fuzz-dir fuzz lexer -- -runs=10000000
cargo +nightly fuzz run --fuzz-dir fuzz parser -- -runs=10000000
cargo +nightly fuzz run --fuzz-dir fuzz ir_check -- -runs=10000000
cargo +nightly fuzz run --fuzz-dir fuzz cas_patch -- -runs=10000000
cargo +nightly fuzz run --fuzz-dir fuzz c11_emit -- -runs=10000000
```

Run offline deterministic tests on stable Rust:

```sh
cargo test --workspace
```

Run Miri checks on nightly Rust (matching `.github/workflows/miri.yml`):

```sh
MIRIFLAGS="-Zmiri-disable-isolation" cargo +nightly miri test -p sn-base --lib
MIRIFLAGS="-Zmiri-disable-isolation" cargo +nightly miri test -p sn-sys --lib
MIRIFLAGS="-Zmiri-disable-isolation" cargo +nightly miri test -p srx-sn --lib
```
