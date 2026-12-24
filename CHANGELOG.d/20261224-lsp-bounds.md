### Fixed

* Keep `sn-lsp` running when a response is larger than the 8 MiB message limit. A request gets a `-32603` error and a notification is dropped.
* Publish at most 1000 diagnostics for each document in `sn-lsp`, and add one `LSP_DIAGNOSTICS_TRUNCATED` warning with the count of hidden diagnostics.
* Return at most 10000 locations for `textDocument/references` and `textDocument/documentHighlight`, and refuse a rename with more than 10000 edits.
* Convert diagnostic and symbol spans, semantic token columns, and highlight write checks in linear time, so large `.sn` documents no longer stop `sn-lsp`.
