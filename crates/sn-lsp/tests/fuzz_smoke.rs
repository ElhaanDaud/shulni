//! Deterministic pure-Rust fuzz-smoke harness for `sn-lsp` JSON, transport, and RPC dispatch.

use sn_lsp::{LspServer, json, transport};
use srx_sn::ir::TargetProfile;
use std::io::{BufReader, Cursor};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

const FRAGS: &[&str] = &[
    "{",
    "}",
    "[",
    "]",
    ":",
    ",",
    "\"a\"",
    "\"\\n\"",
    "\"\\u0041\"",
    "true",
    "false",
    "null",
    "0",
    "-123",
    "1e9",
    "\"jsonrpc\":\"2.0\"",
    "\"method\":\"hover\"",
    "\"id\":1",
    "\"params\":{}",
    "\"\\\"",
    " ",
    "\n",
];

#[test]
fn sn_lsp_deterministic_fuzz_smoke_500_inputs() {
    let mut rng = Rng(0x1590_2026_CAFE_BABE);
    let mut server = LspServer::new(TargetProfile::HostOsSlab);

    // Deep nesting beyond cap (128) must fail cleanly without stack overflow.
    let deep_arr = format!("{}{}", "[".repeat(300), "]".repeat(300));
    assert!(json::parse_json(&deep_arr).is_err());
    let deep_obj = format!(
        "{}{}",
        "{\"a\":".repeat(200),
        "0".to_owned() + &"}".repeat(200)
    );
    assert!(json::parse_json(&deep_obj).is_err());

    // Oversized Content-Length must reject cleanly.
    let huge = b"Content-Length: 999999999\r\n\r\n{}";
    let mut huge_reader = BufReader::new(Cursor::new(huge.as_slice()));
    assert!(transport::read_message(&mut huge_reader).is_err());

    for i in 0..500usize {
        let n = usize::try_from(rng.next() % 24).unwrap_or(1);
        let mut payload = String::new();
        for _ in 0..n {
            let frag = FRAGS[usize::try_from(rng.next()).unwrap_or(0) % FRAGS.len()];
            payload.push_str(frag);
        }
        let _ = json::parse_json(&payload);
        let _ = server.handle_message(&payload);

        let framed = if i % 3 == 0 {
            format!("Content-Length: {}\r\n\r\n{payload}", payload.len())
        } else {
            payload
        };
        let mut reader = BufReader::new(Cursor::new(framed.as_bytes()));
        let _ = transport::read_message(&mut reader);
    }
}
