#![no_main]

use libfuzzer_sys::fuzz_target;
use srx_sn::wasm::{self, WasmOptions};

fuzz_target!(|data: &[u8]| {
    if let Ok(src) = std::str::from_utf8(data) {
        if let Ok(ir) = srx_sn::check_source("fuzz.sn", src) {
            let opts = WasmOptions {
                emit_debug: true,
                ..WasmOptions::default()
            };
            let _ = wasm::emit_wasm_with_options(&ir, "fuzz_wasm", opts);
        }
    }
});
