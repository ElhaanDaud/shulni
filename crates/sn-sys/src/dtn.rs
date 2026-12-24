//! Pure `#![no_std]`, zero-alloc hybrid `X-Wing` (`ML-KEM-768` + `X25519`) +
//! RFC 8439 `ChaCha20-Poly1305` proximity DTN envelope sealing and telemetry contract.

use core::hint::black_box;
use sn_base::CryptoError;

use crate::aead::{
    CHACHA20_KEY_BYTES, CHACHA20_NONCE_BYTES, POLY1305_TAG_BYTES, chacha20_poly1305_open_parts,
    chacha20_poly1305_seal_parts,
};
use crate::digest::{hkdf_sha256_expand, hkdf_sha256_extract};
use crate::mlkem768::{
    XWING_CT_BYTES, XWING_ENCAP_SEED_BYTES, XWING_PK_BYTES, XWING_SEED_BYTES, XWING_SS_BYTES,
    xwing_decapsulate, xwing_encapsulate_deterministic,
};

/// Wire format version for `#![no_std]` `X-Wing` DTN envelopes.
pub const DTN_XWING_ENVELOPE_VERSION: u8 = 1;
/// Header length: `version(1) + envelope_id(16) + nonce(12) + xwing_ct(1120)`.
pub const DTN_XWING_HEADER_BYTES: usize = 1 + 16 + CHACHA20_NONCE_BYTES + XWING_CT_BYTES;
/// Total envelope overhead: `DTN_XWING_HEADER_BYTES + POLY1305_TAG_BYTES`.
pub const DTN_XWING_OVERHEAD_BYTES: usize = DTN_XWING_HEADER_BYTES + POLY1305_TAG_BYTES;
/// Disabled proximity transport mode (`AirgapLocal` or radio off).
pub const DTN_TRANSPORT_DISABLED: u8 = 0;
/// BLE GATT fallback transport mode (`<= 256 KiB`).
pub const DTN_TRANSPORT_GATT: u8 = 1;
/// BLE L2CAP CoC fast-path transport mode (`<= 1 MiB`).
pub const DTN_TRANSPORT_L2CAP_COC: u8 = 2;

const DTN_HKDF_INFO_PREFIX: &[u8] = b"srx.sn.dtn.xwing.chacha20poly1305.v1";

fn zeroize(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        *b = 0;
    }
    let _ = black_box(buf);
}

fn derive_dtn_aead_key(
    xwing_ss: &[u8; XWING_SS_BYTES],
    envelope_id: &[u8; 16],
    nonce: &[u8; CHACHA20_NONCE_BYTES],
) -> Result<[u8; CHACHA20_KEY_BYTES], CryptoError> {
    let mut prk = hkdf_sha256_extract(nonce, xwing_ss);
    let mut info = [0u8; DTN_HKDF_INFO_PREFIX.len() + 16];
    info[..DTN_HKDF_INFO_PREFIX.len()].copy_from_slice(DTN_HKDF_INFO_PREFIX);
    info[DTN_HKDF_INFO_PREFIX.len()..].copy_from_slice(envelope_id);

    let mut key = [0u8; CHACHA20_KEY_BYTES];
    let res = hkdf_sha256_expand(&prk, &info, &mut key);
    zeroize(&mut prk);
    res?;
    Ok(key)
}

/// Fail-closed DTN carrier spool telemetry contract for `#![no_std]` and host shells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnDtnSpoolTelemetry {
    pub transport_mode: u8,
    pub queued_bundles: u32,
    pub control_bundles: u32,
    pub bulk_bundles: u32,
    pub tombstones: u32,
}

impl SnDtnSpoolTelemetry {
    /// Returns a zeroed disabled telemetry snapshot.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            transport_mode: DTN_TRANSPORT_DISABLED,
            queued_bundles: 0,
            control_bundles: 0,
            bulk_bundles: 0,
            tombstones: 0,
        }
    }

    /// Validates fail-closed transport mode and bundle counter invariants.
    pub fn validate(&self) -> Result<(), CryptoError> {
        if self.transport_mode > DTN_TRANSPORT_L2CAP_COC {
            return Err(CryptoError::InvalidDomainTag);
        }
        if self.transport_mode == DTN_TRANSPORT_DISABLED {
            if self.queued_bundles != 0
                || self.control_bundles != 0
                || self.bulk_bundles != 0
                || self.tombstones != 0
            {
                return Err(CryptoError::VerificationFailed);
            }
            return Ok(());
        }
        let Some(sum) = self.control_bundles.checked_add(self.bulk_bundles) else {
            return Err(CryptoError::VerificationFailed);
        };
        if self.queued_bundles < sum {
            return Err(CryptoError::VerificationFailed);
        }
        Ok(())
    }
}

/// Seals `plaintext` into `out` using hybrid `X-Wing` + `ChaCha20-Poly1305` with zero heap allocation.
///
/// The full `DTN_XWING_HEADER_BYTES` prefix and caller `aad` are authenticated by Poly1305.
pub fn dtn_xwing_seal_into(
    recipient_pk: &[u8; XWING_PK_BYTES],
    encap_seed: &[u8; XWING_ENCAP_SEED_BYTES],
    envelope_id: &[u8; 16],
    nonce: &[u8; CHACHA20_NONCE_BYTES],
    aad: &[u8],
    plaintext: &[u8],
    out: &mut [u8],
) -> Result<usize, CryptoError> {
    if plaintext.is_empty() {
        return Err(CryptoError::VerificationFailed);
    }
    let need = plaintext
        .len()
        .checked_add(DTN_XWING_OVERHEAD_BYTES)
        .ok_or(CryptoError::BufferTooSmall)?;
    if out.len() < need {
        return Err(CryptoError::BufferTooSmall);
    }

    let (ct, mut ss) = xwing_encapsulate_deterministic(recipient_pk, encap_seed)?;
    let key_res = derive_dtn_aead_key(&ss, envelope_id, nonce);
    zeroize(&mut ss);
    let mut key = key_res?;

    let (header, body) = out.split_at_mut(DTN_XWING_HEADER_BYTES);
    header[0] = DTN_XWING_ENVELOPE_VERSION;
    header[1..17].copy_from_slice(envelope_id);
    header[17..29].copy_from_slice(nonce);
    header[29..DTN_XWING_HEADER_BYTES].copy_from_slice(&ct);

    let seal_res = chacha20_poly1305_seal_parts(&key, nonce, header, aad, plaintext, body);
    zeroize(&mut key);
    let sealed_len = seal_res?;
    Ok(DTN_XWING_HEADER_BYTES + sealed_len)
}

/// Opens an `X-Wing` DTN envelope from `packet` into `out`, returning `(envelope_id, plaintext_len)`.
pub fn dtn_xwing_open_into(
    recipient_seed: &[u8; XWING_SEED_BYTES],
    aad: &[u8],
    packet: &[u8],
    out: &mut [u8],
) -> Result<([u8; 16], usize), CryptoError> {
    if packet.len() <= DTN_XWING_OVERHEAD_BYTES {
        return Err(CryptoError::BufferTooSmall);
    }
    let (header, ct_and_tag) = packet.split_at(DTN_XWING_HEADER_BYTES);
    if header[0] != DTN_XWING_ENVELOPE_VERSION {
        return Err(CryptoError::InvalidEnvelopeVersion);
    }
    let pt_need = ct_and_tag.len() - POLY1305_TAG_BYTES;
    if out.len() < pt_need {
        return Err(CryptoError::BufferTooSmall);
    }

    let mut envelope_id = [0u8; 16];
    envelope_id.copy_from_slice(&header[1..17]);
    let mut nonce = [0u8; CHACHA20_NONCE_BYTES];
    nonce.copy_from_slice(&header[17..29]);
    let mut ct = [0u8; XWING_CT_BYTES];
    ct.copy_from_slice(&header[29..DTN_XWING_HEADER_BYTES]);

    let mut ss = xwing_decapsulate(recipient_seed, &ct);
    let key_res = derive_dtn_aead_key(&ss, &envelope_id, &nonce);
    zeroize(&mut ss);
    let mut key = key_res?;

    let open_res = chacha20_poly1305_open_parts(&key, &nonce, header, aad, ct_and_tag, out);
    zeroize(&mut key);
    let pt_len = open_res?;
    Ok((envelope_id, pt_len))
}
