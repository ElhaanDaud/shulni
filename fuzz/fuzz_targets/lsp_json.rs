#![no_main]

use libfuzzer_sys::fuzz_target;
use sn_lsp::{LspServer, json, transport};
use srx_sn::ir::TargetProfile;
use std::io::{BufReader, Cursor};

fuzz_target!(|data: &[u8]| {
    let mut reader = BufReader::new(Cursor::new(data));
    let _ = transport::read_message(&mut reader);
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = json::parse_json(text);
        let mut server = LspServer::new(TargetProfile::HostOsSlab);
        let _ = server.handle_message(text);
    }
});
