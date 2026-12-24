### Fixed

* Lower composite array repeats in the wasm32 backend with a runtime loop for `16` or more elements.
* Use `WASM_ARRAY_TOO_LARGE` for an array repeat larger than `2147483647` bytes in the wasm32 backend.
