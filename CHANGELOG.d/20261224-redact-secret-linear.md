### Fixed

* Scan text once in `redact_secret_spans`, so `sn-lsp` hover and diagnostics no longer take quadratic time on text with many secret-like tokens.
