### Added

* Add in-memory source overlay APIs `load_package_with_overlays` and `check_package_with_overlays` in `crates/srx-sn/src/pkg.rs`.
* Add `DocumentState.content_hash` and `analyze_document_with_overlays` in `crates/sn-lsp/src/analysis.rs` so dirty package buffers resolve dependencies without disk equality.
* Advertise LSP 3.17 incremental `textDocumentSync` (`openClose: true`, `change: 2`, `save.includeText: true`) and track `analysis_runs` in `crates/sn-lsp/src/server.rs`.
* Skip redundant re-analysis on no-op `didChange` and `didSave` events when SHA-256 content hashes match.
* Refresh open sibling package diagnostics on `didOpen`, `didChange`, `didSave`, and `didClose`.
* Add contract tests for incremental UTF-16/CRLF edits, content-hash cache skips, dirty `srxd.sn` overlays, and cross-file invalidation in `crates/sn-lsp/tests/lsp_contract.rs`.
