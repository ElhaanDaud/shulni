#![no_main]

use libfuzzer_sys::fuzz_target;
use sn_bridge::runtime::{self, FoundationHost, StreamFrameMeta};

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = runtime::parse_backend_route(text);
        let _ = runtime::decode_additive_envelope(text, &["name", "version"], 1);
    }
    let mut host = FoundationHost::<4>::new();
    if let Ok(h) = host.open_stream() {
        let len = data.first().copied().unwrap_or(0) as u32;
        let flags = data.get(1).copied().unwrap_or(0) as u32;
        let _ = host.submit_stream_frame(StreamFrameMeta {
            lease_raw: h.raw(),
            stream_id: 1,
            payload_len: len,
            flags,
            epoch: 1,
        });
        let _ = host.begin_stream_drain(h);
        let _ = host.complete_stream_drain(h);
    }
});
