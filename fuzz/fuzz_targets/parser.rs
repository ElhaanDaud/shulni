#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(src) = std::str::from_utf8(data) {
        if let Ok(module) = srx_sn::frontend::parse_module("fuzz.sn", src) {
            let _ = srx_sn::frontend::format_module(&module);
        }
    }
});
