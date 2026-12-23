//! Deterministic pure-Rust fuzz-smoke harness for `sn-bridge` schema decoding and host handles.

use sn_bridge::runtime::{self, BufferEditOp, FoundationHost, StreamFrameMeta};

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

#[test]
fn sn_bridge_deterministic_fuzz_smoke_500_iterations() {
    let mut rng = Rng(0xB21D_6E00_AB10_0042);
    let mut host = FoundationHost::<4>::new();
    let mut live_bufs = Vec::new();
    let mut live_streams = Vec::new();

    for i in 0..500usize {
        let env = match i % 5 {
            0 => format!("schema_version = {}\nname = x{i}\n", i % 4),
            1 => format!("name = no_version_{i}\nextra = 1\n"),
            2 => format!("schema_version = 1\nfuture_{i} = ok\n"),
            3 => "=\n=\n=\n".to_owned(),
            _ => String::new(),
        };
        let _ = runtime::decode_additive_envelope(&env, &["name"], 1);
        let _ = runtime::parse_backend_route(match i % 4 {
            0 => "rust",
            1 => "sn",
            2 => "invalid",
            _ => "",
        });

        match rng.next() % 6 {
            0 => {
                if let Ok(h) = host.open_buffer() {
                    live_bufs.push(h);
                }
            }
            1 => {
                if let Some(&h) = live_bufs.last() {
                    let _ = host.apply_edit_batch(
                        h,
                        &[BufferEditOp {
                            start_byte: u32::try_from(rng.next() % 32).unwrap_or(0),
                            end_byte: u32::try_from(rng.next() % 32).unwrap_or(0),
                            text_offset: 0,
                            text_len: u32::try_from(rng.next() % 64).unwrap_or(0),
                        }],
                    );
                }
            }
            2 => {
                if let Some(h) = live_bufs.pop() {
                    let _ = host.close_buffer(h);
                    // Stale handle access must fail closed.
                    assert!(host.apply_edit_batch(h, &[]).is_err());
                }
            }
            3 => {
                if let Ok(h) = host.open_stream() {
                    live_streams.push(h);
                }
            }
            4 => {
                if let Some(&h) = live_streams.last() {
                    let _ = host.submit_stream_frame(StreamFrameMeta {
                        lease_raw: h.raw(),
                        stream_id: u32::try_from(rng.next() % 8).unwrap_or(0),
                        payload_len: u32::try_from(rng.next() % 128).unwrap_or(0),
                        flags: u32::try_from(rng.next() % 4).unwrap_or(0),
                        epoch: u32::try_from(rng.next() % 3).unwrap_or(0),
                    });
                }
            }
            _ => {
                if let Some(h) = live_streams.pop() {
                    let _ = host.begin_stream_drain(h);
                    let _ = host.complete_stream_drain(h);
                }
            }
        }
    }
}
