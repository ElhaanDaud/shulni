#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(src) = std::str::from_utf8(data) {
        if let Ok(ir) = srx_sn::check_source("fuzz.sn", src) {
            let _ = srx_sn::c11::emit_c11(&ir, "fuzz_crate");
        }
    }
});
