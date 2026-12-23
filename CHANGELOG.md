# Changelog

All notable changes to Shulni are documented in this file. This project follows SemVer.

## [Unreleased]

### Changed

* Closed `SN-DEF-004` (`t-v01-ebnf-sync`): synced `guide.rs` `LLGUIDANCE_EBNF` and `specs/sn.md` §2 1:1 with `frontend.rs` (`const`, `@crypto_leaf`, `loop`, `break`, `continue`, optional `;`, method calls, `?`, all `11` assignment ops, and precedence), removed unsupported `FLOAT`, added RHS rule-reference validation, and added conformance parity tests (`::` paths and enum payload patterns remain staged for `t-v01-real-types` and `t-v02-modules`).

### Added

* Added zero-dependency `crates/sn-bridge` (`SN-FF-029`): canonical schema registry and granularity linter for all five coarse-grained `FoundationBridge` seams (`ropey`, `tree-sitter`, `cedar-policy`, `rusqlite`/`loro`, `rustls`/`iroh`), deterministic 3-target zero-`cbindgen` codegen (`.sn`, ISO C11 `abi/<seam>.h` with `_Static_assert` layout guards, Rust `catch_unwind` host stubs), `SlabPool`-backed host dispatch runtime with `Draining` quarantine and secret denial, `SRX_BACKEND_<CRATE>=rust|sn` rollback router, `N-1` additive schema decoder, and contract tests.
* Closed `SN-DEF-006` (`t-v03-wasm-backend`): implemented zero-dependency `Backend Tier 2` (`crates/srx-sn/src/wasm.rs`, linear-memory `wasm32` MVP with zero `WasmGC`, `WASI 0.3` `WIT` capability imports, `WASM_NO_CRYPTO` exclusion, `emit-wasm` and `pkg-emit-wasm` CLI subcommands), extended `sn-base::TrapKind` with `ShiftRange`/`Bounds` plus `trap_shl_u64`/`trap_shr_u64`, and verified `10,000`-program `G10` differential parity against `Backend Tier 1` ISO C11 (including `DivByZero`, `DivOverflow`, `ShiftRange`, `Bounds`, and contract traps).
* Added zero-dependency pure-Rust `crates/sn-lsp` (`SN-FF-031` progress): RFC 8259 JSON parser/serializer, `Content-Length` stdio transport (`8 MiB` cap), incremental `srx-sn` analyzer with `K-INV-12`-scrubbed diagnostics, hover (signatures, effects, `frame_bytes`, struct layouts), document symbols, go-to-definition, canonical formatting, `fix-plan` quickfix code actions (with `SN_IR_01` `WorkspaceEdit`), completion excluding forbidden keywords, `--profile host|rp2350`, and end-to-end stdio contract tests.
* Closed `t-v01-compiler-hardening` and implemented `design/rfc-contracts-verify.md` (`3077106`, `6e9f979`): hardened `Check Tier 0` `requires`/`ensures` validation (`contract_expr`, `result` binding, `CONTRACT_MUTATED_PARAM`, `SN-INV-01` opacity, contract-free `body_hash`), added `FixKind::ContractChange`, `cas-patch --lock-contracts` / `--emit-candidate`, opt-in host-only `emit-c11 --contracts=trap` (default `erase`), and stateless `cargo xtask sn-diff` host C11 + UBSan differential equivalence testing.
* Closed `SN-DEF-005` (`t-v02-sn-stdlib`): ported core `sn-base` and `sn-sys` surfaces into native `.sn` packages under `stdlib/sn-base/` and `stdlib/sn-sys/` (`sn.toml`, `sn.lock`, zero `! {Alloc}`, `McuStaticVault` and strict ISO C11 UBSan parity), added struct-field array index assignment (`s.arr[i] = v`) with zero lexer changes (`G8`), added `Handle::new` exemption in `pkg.rs`, fixed `c11.rs` `match` arm binding type inference, and synced `guide.rs`/`specs/sn.md` (`stdlib-index <= 2,000` tokens).
* Closed `SN-DEF-002` (`t-v02-borrows-handles`): added second-class `&T`/`&mut T` borrow syntax and strict ISO C11 lowering, built-in ABA-safe `Handle<T>` packing/unpacking (`Handle::new`, `.index()`, `.generation()`, `.is_valid()`), `TargetProfile` (`--profile host|mcu`), all four compile-time checks (`SN_MEM_01`–`SN_MEM_04`), `guide.rs`/`specs/sn.md`/`specs/memory.md` sync, and UBSan conformance tests.
* Closed `SN-DEF-001` (`t-v02-generics`): added parametric generics (`struct<T>`, `enum<T>`, `fn<T: Bound>`, turbofish `::<T>` plus call/expected-type inference), closed static interfaces (`interface`/`impl` lowered to zero-vtable tagged-enum dispatch with per-interface mangled variants), `crates/srx-sn/src/mono.rs` wired into `ir::lower_and_check` (zero `uint64_t` erasure), `pkg.rs`/`guide.rs`/`specs/sn.md` updates, and strict ISO C11 UBSan conformance tests.
* Implemented `t-v02-modules`: `sn.toml` package manifests, `use`/`pub use`/`as` imports and `::`-qualified paths (zero lexer token changes for `G8` Stage 2 parity), deterministic topological module loading with cycle detection (`MOD_CYCLE`), visibility enforcement (`MOD_PRIVATE`, `MOD_UNRESOLVED`, `MOD_NOT_FOUND`), hygienic cross-module AST merging, `SHA-256` `sn.lock` lockfiles, `pkg-check`/`pkg-lock`/`pkg-emit-c11` CLI subcommands, and `guide.rs`/`specs/sn.md` EBNF sync.
* Closed `SN-DEF-003` (`t-v01-yield-hoisting`): implemented multi-block `Yield` state-machine hoisting in `crates/srx-sn/src/{ir,c11}.rs` with hoisted pointer-free live slots (including offset-only `srx_slice_t`), topological subframe union sizing, ISO C11 §5.2.4.1 `<= 1023`-case dispatch chunking, `_Static_assert` frame-size verification, and UBSan conformance tests.
* Implemented `t-v01-real-types`: real zero-erasure ISO C11 lowering for `Option<T>`, `Result<T, E>`, tagged enums with payloads (rejecting `Secret<T>` payloads under `SN-INV-01`), fixed arrays `[T; N]` (array/repeat literals, bounds-checked indexing, and element assignment), `match` payload bindings, and `?` propagation (`SN-DEF-001` narrowed to user-defined parametric generics in `t-v02-generics`).
* Added `rust-toolchain.toml`, `rustfmt.toml`, `about.toml`, `.srx/allowed_signers`, and `.srx/ste-glossary.toml`.
* Added `CHANGELOG.d/README.md`, `scripts/README.md`, and out-of-workspace `fuzz/` crate with five `libfuzzer-sys` targets (`lexer`, `parser`, `ir_check`, `cas_patch`, `c11_emit`).
* Added `.github/workflows/{docs,miri,soak,release}.yml` for fast canon validation, nightly Miri, release soaking, and SSH-signed tag releases.
* Added `cargo xtask changelog {check,fold}`, mandatory `6/6` dossier framework checks, zero-shell checks, and `crates/sn-xtask/tests/xtask.rs`.
* Expanded `.agents/` to `13` canonical doors and `3` hand-authored skills (`worktree-commit`, `research`, `design-refresh`) projected across Core 6 runtimes (`76` files).
* Added `5` deep `design/` docs (`journeys`, `portal`, `settings`, `brand`, `principles`) and `4` role-based `learn/` guides (`intern`, `developer`, `architect`, `manager`).
* Added full `features/` subsystem suite (`matrix`, `wishlist`, `plan`, `memory`, `effects`, `agentic`, `pqc`, `interop`, `tooling`).
* Added `research/references.bib`, `research/receipts.jsonl`, and `5` domain research briefs (`memory`, `effects`, `verification`, `agents`, `security`).
* Upgraded all `15` peer-language dossiers to `6/6` analytical frameworks (`Go-to-Market (GTM) Strategy` plus `Toolchain and Agent Workflow Contract`) and synced `design/landscape.md` and `plan/`.
* Wired `9` additional canon docs into `crates/sn-site` within all existing size and zero-JS budgets.

## [0.0.1] - 2026-12-21

### Added

* Initialized private repository scaffold for Shulni (`sn` / `.sn`), the systems and AI-native programming language of the Sharbh Trinity.
* Added `brand/assets/` artwork, `brand/themes/shulni.toml` OKLCH theme definitions, and archived `brand/drafts/`.
* Added `README.md`, `AGENTS.md`, `LICENSE`, `NOTICE`, community policies, and index docs (`design/`, `specs/`, `adr/`).
* Added excluded standalone static site generator `crates/sn-site/` (`0 B JS`, `0 B WASM`), `.srx/gates.yaml`, and integrated CI deployment jobs in `.github/workflows/ci.yml` for Cloudflare Pages (`shulni.sharbh.dev`) and GitHub Pages mirror (`sharbhdev.github.io/shulni`).
* Added standalone zero-dependency `crates/sn-xtask/` (`docs`, `plan`, `agents`, `gates`, `site`, `hook`), `.cargo/config.toml`, `.githooks/pre-commit`, and canonical `.agents/` rules and `8` compiler doors projected across Core 6 runtimes.
* Added `principles/` (`SN-P01` to `SN-P12`), `research/` (`25` verified `T1`–`T5` records), `design/` (`vision.md`, refactored standalone `shulni.md`, dual-gate `roadmap.md`, 4-phase `gtm.md`, `landscape.md`, `workflows.md`), `brand/` (`DESIGN.md`, `ICONOGRAPHY.md`, `tokens.toml`), `features/`, `DEFERRED.md`, `plan/` (`6` epics, `18` tasks), `adr/0002`–`0005`, `specs/` (`memory.md`, `abi.md`, `wasm.md`), and `15` live-verified Tier-1 language dossiers under `dossiers/`.
* Wired `13` core canon docs into `crates/sn-site` while keeping `llms-full.txt` normative-only and preserving all `verify.rs` budgets.
