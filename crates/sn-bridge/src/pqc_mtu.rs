//! Multi-segment `1,280 B` / `1,500 B` MTU `X25519MLKEM768` `ClientHello` framing and
//! `K-INV-12` telemetry canary redaction helpers (`G17.7`).

use crate::runtime::{BridgeStatus, FoundationHost, MAX_BATCH_OPS, StreamFrameMeta};
use sn_base::crypto::{
    X25519MLKEM768_CLIENT_SHARE_BYTES, X25519MLKEM768_SERVER_SHARE_BYTES,
    validate_x25519_mlkem768_shares,
};

/// Minimum IPv6 link MTU (`RFC 8200`).
pub const IPV6_MIN_MTU: usize = 1280;

/// Standard Ethernet link MTU.
pub const ETH_STD_MTU: usize = 1500;

/// IPv6 (`40 B`) + TCP (`20 B`) transport header overhead per segment.
pub const TRANSPORT_HEADER_OVERHEAD: usize = 60;

/// IANA TLS `NamedGroup` codepoint for hybrid `X25519MLKEM768`.
pub const TLS_GROUP_X25519_MLKEM768: u16 = 0x11ec;

/// Replacement token emitted when a telemetry canary is redacted (`K-INV-12`).
pub const TELEMETRY_REDACTED_TAG: &str = "[REDACTED:K-INV-12]";

/// Secret canary prefixes forbidden in OTLP spans, `.srxcap`, and `srx doctor` output (`G17.7`).
pub const SECRET_CANARY_PREFIXES: &[&str] = &[
    "SRX-PQC-SK1:",
    "SRX-PQC-WRAP1:",
    "SRX-SECRET:",
    "AKIA",
    "ASIA",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "ghr_",
    "github_pat_",
    "sk-ant-",
    "sk-proj-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxs-",
    "sk_live_",
    "rk_live_",
    "-----BEGIN ",
];

fn push_u16_be(out: &mut Vec<u8>, val: usize) {
    let v = u16::try_from(val).unwrap_or(u16::MAX);
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_u24_be(out: &mut Vec<u8>, val: usize) {
    let v = u32::try_from(val).unwrap_or(0x00FF_FFFF);
    let bytes = v.to_be_bytes();
    out.extend_from_slice(&bytes[1..4]);
}

fn read_u16_be(buf: &[u8], offset: usize) -> Option<usize> {
    let end = offset.checked_add(2)?;
    let slice = buf.get(offset..end)?;
    Some(usize::from(u16::from_be_bytes([slice[0], slice[1]])))
}

fn read_u24_be(buf: &[u8], offset: usize) -> Option<usize> {
    let end = offset.checked_add(3)?;
    let slice = buf.get(offset..end)?;
    usize::try_from(u32::from_be_bytes([0, slice[0], slice[1], slice[2]])).ok()
}

/// Builds a TLS 1.3 `ClientHello` record carrying an `X25519MLKEM768` (`1,216 B`) key share.
pub fn build_x25519_mlkem768_client_hello(
    sni: &str,
    client_share: &[u8; X25519MLKEM768_CLIENT_SHARE_BYTES],
    padding_bytes: usize,
) -> Vec<u8> {
    let sni_bytes = &sni.as_bytes()[..sni.len().min(255)];
    let pad_len = padding_bytes.min(16_384);

    let mut exts = Vec::with_capacity(sni_bytes.len() + client_share.len() + pad_len + 32);

    // Extension 0x0000: server_name (SNI).
    push_u16_be(&mut exts, 0x0000);
    push_u16_be(&mut exts, sni_bytes.len() + 5);
    push_u16_be(&mut exts, sni_bytes.len() + 3);
    exts.push(0x00); // host_name
    push_u16_be(&mut exts, sni_bytes.len());
    exts.extend_from_slice(sni_bytes);

    // Extension 0x0033: key_share (X25519MLKEM768).
    let entry_len = 2 + 2 + client_share.len();
    push_u16_be(&mut exts, 0x0033);
    push_u16_be(&mut exts, 2 + entry_len);
    push_u16_be(&mut exts, entry_len);
    push_u16_be(&mut exts, usize::from(TLS_GROUP_X25519_MLKEM768));
    push_u16_be(&mut exts, client_share.len());
    exts.extend_from_slice(client_share);

    // Optional Extension 0x0015: padding.
    if pad_len > 0 {
        push_u16_be(&mut exts, 0x0015);
        push_u16_be(&mut exts, pad_len);
        exts.resize(exts.len() + pad_len, 0u8);
    }

    let mut body = Vec::with_capacity(2 + 32 + 1 + 4 + 2 + 2 + exts.len());
    body.extend_from_slice(&[0x03, 0x03]); // legacy_version TLS 1.2
    for i in 0u8..32 {
        body.push(i.wrapping_mul(7).wrapping_add(0x41)); // deterministic random
    }
    body.push(0x00); // legacy_session_id len = 0
    push_u16_be(&mut body, 2); // cipher_suites len = 2
    body.extend_from_slice(&[0x13, 0x01]); // TLS_AES_128_GCM_SHA256
    body.extend_from_slice(&[0x01, 0x00]); // legacy_compression_methods
    push_u16_be(&mut body, exts.len());
    body.extend_from_slice(&exts);

    let hs_len = body.len();
    let rec_len = 4 + hs_len;
    let mut record = Vec::with_capacity(5 + rec_len);
    record.extend_from_slice(&[0x16, 0x03, 0x01]); // handshake record, TLS 1.0 legacy
    push_u16_be(&mut record, rec_len);
    record.push(0x01); // HandshakeType::client_hello
    push_u24_be(&mut record, hs_len);
    record.extend_from_slice(&body);
    record
}

/// Parses and validates the `X25519MLKEM768` (`1,216 B`) `key_share` from a `ClientHello` record.
pub fn parse_x25519_mlkem768_key_share(record: &[u8]) -> Result<&[u8], BridgeStatus> {
    if record.len() < 9 || record[0] != 0x16 || record[1] != 0x03 || record[2] != 0x01 {
        return Err(BridgeStatus::SchemaUnsupported);
    }
    let rec_len = read_u16_be(record, 3).ok_or(BridgeStatus::SchemaUnsupported)?;
    if record.len() != 5usize.saturating_add(rec_len) {
        return Err(BridgeStatus::SchemaUnsupported);
    }
    if record[5] != 0x01 {
        return Err(BridgeStatus::SchemaUnsupported);
    }
    let hs_len = read_u24_be(record, 6).ok_or(BridgeStatus::SchemaUnsupported)?;
    if hs_len.saturating_add(4) != rec_len {
        return Err(BridgeStatus::SchemaUnsupported);
    }

    let body_end = 9usize.saturating_add(hs_len);
    let mut pos = 9usize;

    // legacy_version (2) + random (32)
    pos = pos.checked_add(34).ok_or(BridgeStatus::SchemaUnsupported)?;
    let sid_len = usize::from(*record.get(pos).ok_or(BridgeStatus::SchemaUnsupported)?);
    pos = pos
        .checked_add(1 + sid_len)
        .ok_or(BridgeStatus::SchemaUnsupported)?;

    let cs_len = read_u16_be(record, pos).ok_or(BridgeStatus::SchemaUnsupported)?;
    if cs_len < 2 || cs_len % 2 != 0 {
        return Err(BridgeStatus::SchemaUnsupported);
    }
    pos = pos
        .checked_add(2 + cs_len)
        .ok_or(BridgeStatus::SchemaUnsupported)?;

    let cm_len = usize::from(*record.get(pos).ok_or(BridgeStatus::SchemaUnsupported)?);
    pos = pos
        .checked_add(1 + cm_len)
        .ok_or(BridgeStatus::SchemaUnsupported)?;

    let ext_total = read_u16_be(record, pos).ok_or(BridgeStatus::SchemaUnsupported)?;
    pos = pos.checked_add(2).ok_or(BridgeStatus::SchemaUnsupported)?;
    let ext_end = pos
        .checked_add(ext_total)
        .ok_or(BridgeStatus::SchemaUnsupported)?;
    if ext_end != body_end {
        return Err(BridgeStatus::SchemaUnsupported);
    }

    while pos < ext_end {
        let ext_type = read_u16_be(record, pos).ok_or(BridgeStatus::SchemaUnsupported)?;
        let ext_len = read_u16_be(record, pos + 2).ok_or(BridgeStatus::SchemaUnsupported)?;
        pos = pos.checked_add(4).ok_or(BridgeStatus::SchemaUnsupported)?;
        let data_end = pos
            .checked_add(ext_len)
            .ok_or(BridgeStatus::SchemaUnsupported)?;
        if data_end > ext_end {
            return Err(BridgeStatus::SchemaUnsupported);
        }

        if ext_type == 0x0033 {
            if ext_len < 2 {
                return Err(BridgeStatus::SchemaUnsupported);
            }
            let list_len = read_u16_be(record, pos).ok_or(BridgeStatus::SchemaUnsupported)?;
            if list_len.saturating_add(2) != ext_len {
                return Err(BridgeStatus::SchemaUnsupported);
            }
            let mut spos = pos + 2;
            let send = spos
                .checked_add(list_len)
                .ok_or(BridgeStatus::SchemaUnsupported)?;
            while spos < send {
                let group = read_u16_be(record, spos).ok_or(BridgeStatus::SchemaUnsupported)?;
                let key_len =
                    read_u16_be(record, spos + 2).ok_or(BridgeStatus::SchemaUnsupported)?;
                spos = spos.checked_add(4).ok_or(BridgeStatus::SchemaUnsupported)?;
                let key_end = spos
                    .checked_add(key_len)
                    .ok_or(BridgeStatus::SchemaUnsupported)?;
                if key_end > send {
                    return Err(BridgeStatus::SchemaUnsupported);
                }
                if group == usize::from(TLS_GROUP_X25519_MLKEM768) {
                    let share = record
                        .get(spos..key_end)
                        .ok_or(BridgeStatus::SchemaUnsupported)?;
                    validate_x25519_mlkem768_shares(share.len(), X25519MLKEM768_SERVER_SHARE_BYTES)
                        .map_err(|_| BridgeStatus::SchemaUnsupported)?;
                    return Ok(share);
                }
                spos = key_end;
            }
        }
        pos = data_end;
    }

    Err(BridgeStatus::SchemaUnsupported)
}

/// Splits a `ClientHello` payload into MTU-sized segments respecting transport overhead.
pub fn segment_client_hello(payload: &[u8], mtu: usize) -> Result<Vec<Vec<u8>>, BridgeStatus> {
    if payload.is_empty() || mtu < IPV6_MIN_MTU {
        return Err(BridgeStatus::SchemaUnsupported);
    }
    let max_seg = mtu - TRANSPORT_HEADER_OVERHEAD;
    let segments: Vec<Vec<u8>> = payload.chunks(max_seg).map(|c| c.to_vec()).collect();
    if segments.len() > MAX_BATCH_OPS {
        return Err(BridgeStatus::BatchTooLarge);
    }
    Ok(segments)
}

/// Transfers a multi-segment `ClientHello` through [`FoundationHost`] and validates reassembly.
pub fn transfer_client_hello_over_host<const SLOTS: usize>(
    host: &mut FoundationHost<SLOTS>,
    payload: &[u8],
    mtu: usize,
    flags: u32,
) -> Result<(usize, Vec<u8>), BridgeStatus> {
    let segments = segment_client_hello(payload, mtu)?;
    let lease = host.open_stream()?;
    let mut reassembled = Vec::with_capacity(payload.len());

    for (idx, seg) in segments.iter().enumerate() {
        let len_u32 = u32::try_from(seg.len()).map_err(|_| BridgeStatus::BatchTooLarge)?;
        let epoch = u32::try_from(idx).unwrap_or(u32::MAX);
        if let Err(err) = host.submit_stream_frame(StreamFrameMeta {
            lease_raw: lease.raw(),
            stream_id: 1,
            payload_len: len_u32,
            flags,
            epoch,
        }) {
            let _ = host.begin_stream_drain(lease);
            let _ = host.complete_stream_drain(lease);
            return Err(err);
        }
        reassembled.extend_from_slice(seg);
    }

    host.begin_stream_drain(lease)?;
    host.complete_stream_drain(lease)?;
    let _share = parse_x25519_mlkem768_key_share(&reassembled)?;
    Ok((segments.len(), reassembled))
}

/// Returns `true` when `text` contains any unredacted `K-INV-12` canary prefix.
pub fn contains_secret_canary(text: &str) -> bool {
    SECRET_CANARY_PREFIXES.iter().any(|p| text.contains(p))
}

/// Scrubs `K-INV-12` canary prefixes and PEM blocks from telemetry strings.
pub fn scrub_telemetry_record(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    while cursor < raw.len() {
        let rest = &raw[cursor..];
        let mut matched: Option<&str> = None;
        for prefix in SECRET_CANARY_PREFIXES {
            if rest.starts_with(prefix) {
                matched = Some(prefix);
                break;
            }
        }
        if let Some(prefix) = matched {
            let after_prefix = &rest[prefix.len()..];
            let skip = if prefix == "-----BEGIN " {
                if let Some(end_idx) = after_prefix.find("-----END ") {
                    let tail = &after_prefix[end_idx + "-----END ".len()..];
                    if let Some(close_dashes) = tail.find("-----") {
                        prefix.len() + end_idx + "-----END ".len() + close_dashes + 5
                    } else {
                        rest.len()
                    }
                } else {
                    rest.len()
                }
            } else {
                let end_rel = after_prefix
                    .find(|c: char| {
                        c.is_whitespace()
                            || matches!(
                                c,
                                ',' | ';' | ')' | ']' | '}' | '\'' | '"' | '\n' | '\r' | '\t'
                            )
                    })
                    .unwrap_or(after_prefix.len());
                prefix.len() + end_rel
            };
            out.push_str(TELEMETRY_REDACTED_TAG);
            cursor += skip;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            cursor += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}
