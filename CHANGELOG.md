# Changelog

All notable changes to Shulni are documented in this file. This project follows SemVer.

## [0.0.1] - 2026-12-21

### Added

* Initialized private repository scaffold for Shulni (`sn` / `.sn`), the systems and AI-native programming language of the Sharbh Trinity.
* Added `brand/assets/` artwork, `brand/themes/shulni.toml` OKLCH theme definitions, and archived `brand/drafts/`.
* Added `README.md`, `AGENTS.md`, `LICENSE`, `NOTICE`, community policies, and index docs (`design/`, `specs/`, `adr/`).
* Added excluded standalone static site generator `crates/sn-site/` (`0 B JS`, `0 B WASM`), `.srx/gates.yaml`, and integrated CI deployment jobs in `.github/workflows/ci.yml` for Cloudflare Pages (`shulni.sharbh.dev`) and GitHub Pages mirror (`sharbhdev.github.io/shulni`).
* Added standalone zero-dependency `crates/sn-xtask/` (`docs`, `plan`, `agents`, `gates`, `site`, `hook`), `.cargo/config.toml`, `.githooks/pre-commit`, and canonical `.agents/` rules and `8` compiler doors projected across Core 6 runtimes.
* Added `principles/` (`SN-P01` to `SN-P12`), `research/` (`25` verified `T1`–`T5` records), `design/` (`vision.md`, refactored standalone `shulni.md`, dual-gate `roadmap.md`, 4-phase `gtm.md`, `landscape.md`, `workflows.md`), `brand/` (`DESIGN.md`, `ICONOGRAPHY.md`, `tokens.toml`), `features/`, `DEFERRED.md`, `plan/` (`6` epics, `18` tasks), `adr/0002`–`0005`, `specs/` (`memory.md`, `abi.md`, `wasm.md`), and `15` live-verified Tier-1 language dossiers under `dossiers/`.
* Wired `13` core canon docs into `crates/sn-site` while keeping `llms-full.txt` normative-only and preserving all `verify.rs` budgets.
