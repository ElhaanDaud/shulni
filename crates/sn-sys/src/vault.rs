//! Bounded `#![no_std]`, zero-alloc `McuStaticVault` enforcing `SN-INV-01`.
//!
//! Secret key bytes live strictly inside fixed vault slots and never cross the API
//! boundary except sealed under `XChaCha20-Poly1305` with internal conditioned nonces.

use core::hint::black_box;

use sn_base::{
    Aad, AeadKey, CryptoError, CryptoSuite, PQC_ENVELOPE_HEADER_BYTES, PqcEnvelopeHeader, Secret,
    Seed32, SharedSecret, TargetProfile, XCHACHA20_NONCE_BYTES, XCHACHA20_TAG_BYTES, ct_eq_bytes,
    validate_suite_for_profile,
};

use crate::aead::{xchacha20_poly1305_open_parts, xchacha20_poly1305_seal_parts};
use crate::entropy::{ConditionedEntropy, SiliconStepping};

const SLOT_SECRET_BYTES: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotKind {
    Empty,
    AeadKey,
    Seed32,
    SharedSecret,
}

#[derive(Clone, Copy)]
struct VaultSlot {
    bytes: [u8; SLOT_SECRET_BYTES],
    generation: u32,
    kind: SlotKind,
    active: bool,
}

impl VaultSlot {
    const EMPTY: Self = Self {
        bytes: [0u8; SLOT_SECRET_BYTES],
        generation: 1,
        kind: SlotKind::Empty,
        active: false,
    };
}

fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        *b = 0;
    }
    let _ = black_box(buf);
}

fn next_generation(current: u32) -> u32 {
    let next = current.wrapping_add(1);
    if next == 0 { 1 } else { next }
}

/// Fixed-capacity static secret vault for `RP2350` MCU and host testing (`ADR-0010`).
pub struct McuStaticVault<const SLOTS: usize> {
    slots: [VaultSlot; SLOTS],
    entropy: ConditionedEntropy,
    profile: TargetProfile,
}

impl<const SLOTS: usize> McuStaticVault<SLOTS> {
    /// Creates an empty vault with an unseeded [`ConditionedEntropy`] source (fail-closed).
    #[must_use]
    pub const fn new(profile: TargetProfile, stepping: SiliconStepping) -> Self {
        Self {
            slots: [VaultSlot::EMPTY; SLOTS],
            entropy: ConditionedEntropy::new(stepping),
            profile,
        }
    }

    /// Mutable access to the vault entropy monitor for TRNG seeding and power-loss resets.
    pub fn entropy_mut(&mut self) -> &mut ConditionedEntropy {
        &mut self.entropy
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        SLOTS
    }

    #[must_use]
    pub const fn profile(&self) -> TargetProfile {
        self.profile
    }

    #[must_use]
    pub fn active_slots(&self) -> usize {
        let mut count = 0usize;
        for slot in &self.slots {
            if slot.active {
                count += 1;
            }
        }
        count
    }

    fn alloc_slot<T>(
        &mut self,
        kind: SlotKind,
        secret_bytes: &[u8; SLOT_SECRET_BYTES],
    ) -> Result<Secret<T>, CryptoError> {
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if !slot.active {
                let idx_u32 = u32::try_from(idx).map_err(|_| CryptoError::VaultExhausted)?;
                let handle = Secret::from_slab_handle(idx_u32, slot.generation)
                    .ok_or(CryptoError::InvalidHandle)?;
                slot.bytes.copy_from_slice(secret_bytes);
                slot.kind = kind;
                slot.active = true;
                return Ok(handle);
            }
        }
        Err(CryptoError::VaultExhausted)
    }

    fn get_slot_bytes(
        &self,
        index: u32,
        generation: u32,
        expected_kind: SlotKind,
    ) -> Result<&[u8; SLOT_SECRET_BYTES], CryptoError> {
        let idx = usize::try_from(index).map_err(|_| CryptoError::InvalidHandle)?;
        let slot = self.slots.get(idx).ok_or(CryptoError::InvalidHandle)?;
        if !slot.active || slot.generation != generation || slot.kind != expected_kind {
            return Err(CryptoError::InvalidHandle);
        }
        Ok(&slot.bytes)
    }

    fn revoke_slot(
        &mut self,
        index: u32,
        generation: u32,
        expected_kind: SlotKind,
    ) -> Result<(), CryptoError> {
        let idx = usize::try_from(index).map_err(|_| CryptoError::InvalidHandle)?;
        let slot = self.slots.get_mut(idx).ok_or(CryptoError::InvalidHandle)?;
        if !slot.active || slot.generation != generation || slot.kind != expected_kind {
            return Err(CryptoError::InvalidHandle);
        }
        zeroize_bytes(&mut slot.bytes);
        slot.active = false;
        slot.kind = SlotKind::Empty;
        slot.generation = next_generation(slot.generation);
        Ok(())
    }

    fn check_aead_suite(&self, suite: CryptoSuite) -> Result<(), CryptoError> {
        validate_suite_for_profile(suite, self.profile)?;
        if !matches!(suite, CryptoSuite::XChaCha20Poly1305) {
            return Err(CryptoError::DowngradeRejected);
        }
        Ok(())
    }

    /// Generates a fresh 32-byte AEAD key inside the vault.
    pub fn generate_aead_key(&mut self) -> Result<Secret<AeadKey>, CryptoError> {
        let mut raw = [0u8; SLOT_SECRET_BYTES];
        self.entropy.fill_conditioned_bytes(&mut raw)?;
        let res = self.alloc_slot(SlotKind::AeadKey, &raw);
        zeroize_bytes(&mut raw);
        res
    }

    /// Generates a fresh 32-byte wrapped seed inside the vault.
    pub fn generate_seed32(&mut self) -> Result<Secret<Seed32>, CryptoError> {
        let mut raw = [0u8; SLOT_SECRET_BYTES];
        self.entropy.fill_conditioned_bytes(&mut raw)?;
        let res = self.alloc_slot(SlotKind::Seed32, &raw);
        zeroize_bytes(&mut raw);
        res
    }

    /// Stores a combined shared secret (for example from `xwing_combine`) behind an opaque handle.
    pub fn import_shared_secret(
        &mut self,
        bytes: &[u8; SLOT_SECRET_BYTES],
    ) -> Result<Secret<SharedSecret>, CryptoError> {
        self.alloc_slot(SlotKind::SharedSecret, bytes)
    }

    /// Seals `plaintext` with an internal conditioned 24-byte nonce (`out = nonce || ct || tag`).
    pub fn seal(
        &mut self,
        suite: CryptoSuite,
        key: &Secret<AeadKey>,
        aad: Aad<'_>,
        plaintext: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        self.check_aead_suite(suite)?;
        let need = XCHACHA20_NONCE_BYTES
            .checked_add(plaintext.len())
            .and_then(|n| n.checked_add(XCHACHA20_TAG_BYTES))
            .ok_or(CryptoError::BufferTooSmall)?;
        if out.len() < need {
            return Err(CryptoError::BufferTooSmall);
        }
        let key_bytes = *self.get_slot_bytes(key.index(), key.generation(), SlotKind::AeadKey)?;
        let mut nonce = [0u8; XCHACHA20_NONCE_BYTES];
        let nonce_res = self.entropy.fill_conditioned_bytes(&mut nonce);
        let res = match nonce_res {
            Ok(()) => {
                out[..XCHACHA20_NONCE_BYTES].copy_from_slice(&nonce);
                xchacha20_poly1305_seal_parts(
                    &key_bytes,
                    &nonce,
                    b"",
                    aad.as_bytes(),
                    plaintext,
                    &mut out[XCHACHA20_NONCE_BYTES..],
                )
                .map(|n| n + XCHACHA20_NONCE_BYTES)
            }
            Err(e) => Err(e),
        };
        let mut kb = key_bytes;
        zeroize_bytes(&mut kb);
        zeroize_bytes(&mut nonce);
        res
    }

    /// Opens `ciphertext = nonce || ct || tag` under `key`, verifying tag before decrypting.
    pub fn open(
        &self,
        suite: CryptoSuite,
        key: &Secret<AeadKey>,
        aad: Aad<'_>,
        ciphertext: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        self.check_aead_suite(suite)?;
        if ciphertext.len() < XCHACHA20_NONCE_BYTES + XCHACHA20_TAG_BYTES {
            return Err(CryptoError::VerificationFailed);
        }
        let key_bytes = self.get_slot_bytes(key.index(), key.generation(), SlotKind::AeadKey)?;
        let mut nonce = [0u8; XCHACHA20_NONCE_BYTES];
        nonce.copy_from_slice(&ciphertext[..XCHACHA20_NONCE_BYTES]);
        xchacha20_poly1305_open_parts(
            key_bytes,
            &nonce,
            b"",
            aad.as_bytes(),
            &ciphertext[XCHACHA20_NONCE_BYTES..],
            out,
        )
    }

    /// Seals `plaintext` into a framed `ADR-0010` envelope v1 (`header || nonce || ct || tag`).
    pub fn seal_envelope(
        &mut self,
        suite: CryptoSuite,
        key_id: u64,
        key: &Secret<AeadKey>,
        aad: Aad<'_>,
        plaintext: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        self.check_aead_suite(suite)?;
        let ct_total = XCHACHA20_NONCE_BYTES
            .checked_add(plaintext.len())
            .and_then(|n| n.checked_add(XCHACHA20_TAG_BYTES))
            .ok_or(CryptoError::BufferTooSmall)?;
        let total = PQC_ENVELOPE_HEADER_BYTES
            .checked_add(ct_total)
            .ok_or(CryptoError::BufferTooSmall)?;
        if out.len() < total {
            return Err(CryptoError::BufferTooSmall);
        }
        let aad_len_u32 =
            u32::try_from(aad.as_bytes().len()).map_err(|_| CryptoError::BufferTooSmall)?;
        let ct_len_u32 = u32::try_from(ct_total).map_err(|_| CryptoError::BufferTooSmall)?;
        let hdr = PqcEnvelopeHeader::new(suite, key_id, aad_len_u32, ct_len_u32);
        let mut hdr_wire = [0u8; PQC_ENVELOPE_HEADER_BYTES];
        hdr.encode(&mut hdr_wire)?;

        let key_bytes = *self.get_slot_bytes(key.index(), key.generation(), SlotKind::AeadKey)?;
        let mut nonce = [0u8; XCHACHA20_NONCE_BYTES];
        let nonce_res = self.entropy.fill_conditioned_bytes(&mut nonce);
        let res = match nonce_res {
            Ok(()) => {
                out[..PQC_ENVELOPE_HEADER_BYTES].copy_from_slice(&hdr_wire);
                let body_start = PQC_ENVELOPE_HEADER_BYTES;
                out[body_start..body_start + XCHACHA20_NONCE_BYTES].copy_from_slice(&nonce);
                xchacha20_poly1305_seal_parts(
                    &key_bytes,
                    &nonce,
                    &hdr_wire,
                    aad.as_bytes(),
                    plaintext,
                    &mut out[body_start + XCHACHA20_NONCE_BYTES..],
                )
                .map(|n| PQC_ENVELOPE_HEADER_BYTES + XCHACHA20_NONCE_BYTES + n)
            }
            Err(e) => Err(e),
        };
        let mut kb = key_bytes;
        zeroize_bytes(&mut kb);
        zeroize_bytes(&mut nonce);
        res
    }

    /// Validates and opens an `ADR-0010` envelope v1 authenticating `header || aad`.
    pub fn open_envelope(
        &self,
        key: &Secret<AeadKey>,
        aad: Aad<'_>,
        envelope: &[u8],
        out: &mut [u8],
    ) -> Result<(PqcEnvelopeHeader, usize), CryptoError> {
        let hdr = PqcEnvelopeHeader::decode(envelope, self.profile)?;
        let suite = CryptoSuite::from_wire_id(hdr.suite_id)?;
        self.check_aead_suite(suite)?;
        let ct_len = usize::try_from(hdr.ct_len).map_err(|_| CryptoError::VerificationFailed)?;
        let aad_len = usize::try_from(hdr.aad_len).map_err(|_| CryptoError::VerificationFailed)?;
        if envelope.len() != PQC_ENVELOPE_HEADER_BYTES.saturating_add(ct_len)
            || aad.as_bytes().len() != aad_len
            || ct_len < XCHACHA20_NONCE_BYTES + XCHACHA20_TAG_BYTES
        {
            return Err(CryptoError::VerificationFailed);
        }
        let key_bytes = self.get_slot_bytes(key.index(), key.generation(), SlotKind::AeadKey)?;
        let hdr_wire = &envelope[..PQC_ENVELOPE_HEADER_BYTES];
        let body = &envelope[PQC_ENVELOPE_HEADER_BYTES..];
        let mut nonce = [0u8; XCHACHA20_NONCE_BYTES];
        nonce.copy_from_slice(&body[..XCHACHA20_NONCE_BYTES]);
        let plain_len = xchacha20_poly1305_open_parts(
            key_bytes,
            &nonce,
            hdr_wire,
            aad.as_bytes(),
            &body[XCHACHA20_NONCE_BYTES..],
            out,
        )?;
        Ok((hdr, plain_len))
    }

    /// Wraps a vault `Seed32` under `kek` with an internal nonce (`72 B`).
    pub fn wrap_seed(
        &mut self,
        suite: CryptoSuite,
        kek: &Secret<AeadKey>,
        aad: Aad<'_>,
        target: &Secret<Seed32>,
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        let mut seed_copy =
            *self.get_slot_bytes(target.index(), target.generation(), SlotKind::Seed32)?;
        let res = self.seal(suite, kek, aad, &seed_copy, out);
        zeroize_bytes(&mut seed_copy);
        res
    }

    /// Unwraps a 72-byte wrapped seed directly into a fresh vault slot.
    pub fn unwrap_seed(
        &mut self,
        suite: CryptoSuite,
        kek: &Secret<AeadKey>,
        aad: Aad<'_>,
        wrapped: &[u8],
    ) -> Result<Secret<Seed32>, CryptoError> {
        if wrapped.len() != XCHACHA20_NONCE_BYTES + SLOT_SECRET_BYTES + XCHACHA20_TAG_BYTES {
            return Err(CryptoError::VerificationFailed);
        }
        let mut raw = [0u8; SLOT_SECRET_BYTES];
        let opened = self.open(suite, kek, aad, wrapped, &mut raw)?;
        if opened != SLOT_SECRET_BYTES {
            zeroize_bytes(&mut raw);
            return Err(CryptoError::VerificationFailed);
        }
        let res = self.alloc_slot(SlotKind::Seed32, &raw);
        zeroize_bytes(&mut raw);
        res
    }

    /// Constant-time equality over two opaque `SharedSecret` handles.
    pub fn ct_eq_shared(
        &self,
        a: &Secret<SharedSecret>,
        b: &Secret<SharedSecret>,
    ) -> Result<bool, CryptoError> {
        let ab = self.get_slot_bytes(a.index(), a.generation(), SlotKind::SharedSecret)?;
        let bb = self.get_slot_bytes(b.index(), b.generation(), SlotKind::SharedSecret)?;
        Ok(ct_eq_bytes(ab, bb))
    }

    /// Revokes and zeroizes an `AeadKey` handle, advancing the slot generation.
    pub fn revoke_aead_key(&mut self, handle: Secret<AeadKey>) -> Result<(), CryptoError> {
        self.revoke_slot(handle.index(), handle.generation(), SlotKind::AeadKey)
    }

    /// Revokes and zeroizes a `Seed32` handle, advancing the slot generation.
    pub fn revoke_seed32(&mut self, handle: Secret<Seed32>) -> Result<(), CryptoError> {
        self.revoke_slot(handle.index(), handle.generation(), SlotKind::Seed32)
    }

    /// Revokes and zeroizes a `SharedSecret` handle, advancing the slot generation.
    pub fn revoke_shared_secret(
        &mut self,
        handle: Secret<SharedSecret>,
    ) -> Result<(), CryptoError> {
        self.revoke_slot(handle.index(), handle.generation(), SlotKind::SharedSecret)
    }
}
