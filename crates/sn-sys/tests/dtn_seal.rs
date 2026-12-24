#![forbid(unsafe_code)]

//! Integration tests for `#![no_std]` zero-alloc `X-Wing` DTN sealing and telemetry validation.

use sn_base::CryptoError;
use sn_sys::{
    CHACHA20_NONCE_BYTES, DTN_TRANSPORT_DISABLED, DTN_TRANSPORT_GATT, DTN_TRANSPORT_L2CAP_COC,
    DTN_XWING_ENVELOPE_VERSION, DTN_XWING_HEADER_BYTES, DTN_XWING_OVERHEAD_BYTES,
    SnDtnSpoolTelemetry, XWING_ENCAP_SEED_BYTES, XWING_SEED_BYTES, dtn_xwing_open_into,
    dtn_xwing_seal_into, xwing_keygen_deterministic,
};

#[test]
fn dtn_xwing_envelope_roundtrips_and_rejects_tampering() {
    let seed = [0x17u8; XWING_SEED_BYTES];
    let other_seed = [0x29u8; XWING_SEED_BYTES];
    let encap_seed = [0x42u8; XWING_ENCAP_SEED_BYTES];
    let pk = xwing_keygen_deterministic(&seed);
    let envelope_id = [0xA5u8; 16];
    let nonce = [0x33u8; CHACHA20_NONCE_BYTES];
    let aad = b"srx-dtn-epoch-1";
    let plaintext = b"offline-proximity-delta-payload";

    let mut packet = [0u8; 2_048];
    let sealed_len = dtn_xwing_seal_into(
        &pk,
        &encap_seed,
        &envelope_id,
        &nonce,
        aad,
        plaintext,
        &mut packet,
    );
    assert_eq!(sealed_len, Ok(plaintext.len() + DTN_XWING_OVERHEAD_BYTES));
    let total = sealed_len.unwrap_or(0);
    assert_eq!(packet[0], DTN_XWING_ENVELOPE_VERSION);

    // Valid open recovers exact envelope ID and plaintext.
    let mut out = [0u8; 128];
    let opened = dtn_xwing_open_into(&seed, aad, &packet[..total], &mut out);
    assert_eq!(opened, Ok((envelope_id, plaintext.len())));
    assert_eq!(&out[..plaintext.len()], plaintext);

    // Wrong recipient seed fails closed.
    assert!(matches!(
        dtn_xwing_open_into(&other_seed, aad, &packet[..total], &mut out),
        Err(CryptoError::VerificationFailed)
    ));

    // Wrong AAD fails closed.
    assert!(matches!(
        dtn_xwing_open_into(&seed, b"wrong-aad", &packet[..total], &mut out),
        Err(CryptoError::VerificationFailed)
    ));

    // Empty plaintext and short output buffer fail closed.
    let mut tiny = [0u8; 8];
    assert!(
        dtn_xwing_seal_into(
            &pk,
            &encap_seed,
            &envelope_id,
            &nonce,
            aad,
            b"",
            &mut packet
        )
        .is_err()
    );
    assert!(matches!(
        dtn_xwing_seal_into(
            &pk,
            &encap_seed,
            &envelope_id,
            &nonce,
            aad,
            plaintext,
            &mut tiny
        ),
        Err(CryptoError::BufferTooSmall)
    ));
    assert!(matches!(
        dtn_xwing_open_into(&seed, aad, &packet[..total], &mut tiny),
        Err(CryptoError::BufferTooSmall)
    ));

    // Flip 1 byte in version, envelope_id, nonce, X-Wing ciphertext, body, and tag.
    for (idx, expect_ver_err) in [
        (0usize, true),
        (5, false),
        (20, false),
        (40, false),
        (DTN_XWING_HEADER_BYTES + 1, false),
        (total - 1, false),
    ] {
        let mut tampered = packet;
        tampered[idx] ^= 0x01;
        let res = dtn_xwing_open_into(&seed, aad, &tampered[..total], &mut out);
        if expect_ver_err {
            assert_eq!(res, Err(CryptoError::InvalidEnvelopeVersion));
        } else {
            assert_eq!(res, Err(CryptoError::VerificationFailed));
        }
    }
}

#[test]
fn dtn_spool_telemetry_contract_fails_closed() {
    assert_eq!(SnDtnSpoolTelemetry::disabled().validate(), Ok(()));
    assert_eq!(
        SnDtnSpoolTelemetry {
            transport_mode: DTN_TRANSPORT_GATT,
            queued_bundles: 5,
            control_bundles: 2,
            bulk_bundles: 3,
            tombstones: 1,
        }
        .validate(),
        Ok(())
    );
    assert_eq!(
        SnDtnSpoolTelemetry {
            transport_mode: DTN_TRANSPORT_L2CAP_COC,
            queued_bundles: 4,
            control_bundles: 1,
            bulk_bundles: 2,
            tombstones: 7,
        }
        .validate(),
        Ok(())
    );

    assert_eq!(
        SnDtnSpoolTelemetry {
            transport_mode: 3,
            ..SnDtnSpoolTelemetry::disabled()
        }
        .validate(),
        Err(CryptoError::InvalidDomainTag)
    );
    assert_eq!(
        SnDtnSpoolTelemetry {
            transport_mode: DTN_TRANSPORT_DISABLED,
            queued_bundles: 1,
            control_bundles: 1,
            bulk_bundles: 0,
            tombstones: 0,
        }
        .validate(),
        Err(CryptoError::VerificationFailed)
    );
    assert_eq!(
        SnDtnSpoolTelemetry {
            transport_mode: DTN_TRANSPORT_L2CAP_COC,
            queued_bundles: 2,
            control_bundles: 2,
            bulk_bundles: 1,
            tombstones: 0,
        }
        .validate(),
        Err(CryptoError::VerificationFailed)
    );
}

#[test]
fn dtn_spool_ring_preempts_control_protects_local_and_enforces_tombstones() {
    use sn_sys::{SN_DTN_CONTROL_MAX_BYTES, SN_DTN_MAX_HOPS, SnDtnSpoolRing, SnDtnSpoolSlot};

    let now = 1_000i64;
    let mut ring: SnDtnSpoolRing<2> = SnDtnSpoolRing::new();
    let bulk_id = [0x11u8; 32];
    let ctrl_id = [0x22u8; 32];
    let relay_id = [0x33u8; 32];

    let bulk = SnDtnSpoolSlot {
        bundle_id: bulk_id,
        payload_len: SN_DTN_CONTROL_MAX_BYTES + 1,
        hop_count: 0,
        max_hops: SN_DTN_MAX_HOPS,
        expires_ns: now + 100,
        local_origin: true,
    };
    let ctrl = SnDtnSpoolSlot {
        bundle_id: ctrl_id,
        payload_len: 512,
        hop_count: 0,
        max_hops: SN_DTN_MAX_HOPS,
        expires_ns: now + 500,
        local_origin: true,
    };
    assert_eq!(ring.insert(bulk, now), Ok(true));
    assert_eq!(ring.insert(ctrl, now), Ok(true));
    // Replay rejected.
    assert_eq!(ring.insert(ctrl, now), Ok(false));

    // Control preempts bulk even though bulk expires earlier.
    let next = ring.next_prioritized_for_forward(now);
    assert_eq!(next.map(|s| s.bundle_id), Some(ctrl_id));
    assert_eq!(next.map(|s| s.hop_count), Some(1));
    assert_eq!(next.map(|s| s.local_origin), Some(false));

    // Relayed bundle cannot evict local-origin slots when ring is full.
    let relay = SnDtnSpoolSlot {
        bundle_id: relay_id,
        payload_len: 256,
        hop_count: 1,
        max_hops: SN_DTN_MAX_HOPS,
        expires_ns: now + 1_000,
        local_origin: false,
    };
    assert_eq!(ring.insert(relay, now), Ok(false));
    assert_eq!(ring.len(), 2);

    // Tombstone purges ctrl and suppresses re-insert.
    assert!(!ring.mark_tombstoned([0u8; 32]));
    assert!(ring.mark_tombstoned(ctrl_id));
    assert_eq!(ring.len(), 1);
    assert!(ring.is_tombstoned(&ctrl_id));
    assert_eq!(ring.insert(ctrl, now), Ok(false));

    // Telemetry disabled is zeroed; active reports exact counts and validates cleanly.
    assert_eq!(
        ring.telemetry(DTN_TRANSPORT_DISABLED),
        SnDtnSpoolTelemetry::disabled()
    );
    let active_tel = ring.telemetry(DTN_TRANSPORT_L2CAP_COC);
    assert_eq!(active_tel.queued_bundles, 1);
    assert_eq!(active_tel.control_bundles, 0);
    assert_eq!(active_tel.bulk_bundles, 1);
    assert_eq!(active_tel.tombstones, 1);
    assert_eq!(active_tel.validate(), Ok(()));

    // Relayed bundle now fits into freed slot; expiry clears both.
    assert_eq!(ring.insert(relay, now), Ok(true));
    assert_eq!(ring.evict_expired(now + 200), 1);
    assert_eq!(ring.len(), 1);
    assert_eq!(ring.evict_expired(now + 1_000), 1);
    assert!(ring.is_empty());
}
