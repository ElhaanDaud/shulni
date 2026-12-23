//! Contract tests for pure `#![no_std]`, zero-alloc `sn-base`.

use core::mem::{offset_of, size_of};

use sn_base::{
    Aad, AeadKey, ArenaSlice, BufLease, CAP_FLAG_PQC_ENVELOPE_V2, CAP_FLAG_PQC_ENVELOPE_V2_BIT,
    COMPOSITE_PREFIX, COMPSIG_M_PRIME_FIXED_BYTES, COMPSIG_MLDSA65_ED25519_LABEL,
    COMPSIG_PH_SHA512_BYTES, COMPSIG_RAND_BYTES, COMPSIG_SIG_BYTES, COMPSIG_VK_BYTES, CryptoError,
    CryptoSuite, DomainTag, FrameArena, KemDecapKey, KeyHandle, KeyMeta, LeaseError, LeaseState,
    MCU_CRYPTO_ARENA_MAX_BYTES, MLDSA65_MAX_CTX_BYTES, MLDSA65_SIG_BYTES, MLDSA65_VK_BYTES,
    MLKEM768_CT_BYTES, MLKEM768_EK_BYTES, MLKEM768_SS_BYTES, OID_MLDSA65_ED25519_SHA512,
    PQC_ENVELOPE_HEADER_BYTES, PQC_ENVELOPE_MAGIC, PQC_ENVELOPE_VERSION_V1,
    PQC_ENVELOPE_VERSION_V2, PqcEngine, PqcEnvelopeHeader, PqcSuiteMeta, PqcVersionFloor,
    SRX_ABI_VERSION, SRX_PQC_ABI_VERSION, Secret, Seed32, SharedSecret, SignKey, SlabPool,
    SliceError, TargetProfile, TrapKind, X25519MLKEM768_CLIENT_SHARE_BYTES,
    X25519MLKEM768_SERVER_SHARE_BYTES, X25519MLKEM768_SS_BYTES, XCHACHA20_NONCE_BYTES,
    XCHACHA20_TAG_BYTES, XWING_COMBINER_INPUT_BYTES, XWING_CT_BYTES, XWING_CT_X_BYTES, XWING_LABEL,
    XWING_PK_BYTES, XWING_PK_X_BYTES, XWING_SS_M_BYTES, XWING_SS_X_BYTES, ct_eq_bytes,
    encode_compsig_m_prime, encode_xwing_combiner_input, suite_metadata, trap_add_i64,
    trap_add_u64, trap_div_i64, trap_div_u64, trap_mul_i64, trap_mul_u64, trap_rem_i64,
    trap_rem_u64, trap_shl_u64, trap_shr_u64, trap_sub_i64, trap_sub_u64, validate_compsig_oid,
    validate_sign_suite, validate_suite_for_profile, validate_x25519_mlkem768_shares,
    validate_xwing_label, wrap_add_u64, wrap_mul_u64, wrap_sub_u64,
};

#[test]
fn arena_slice_layout_matches_c11_and_frame_arena_resets() -> Result<(), SliceError> {
    assert_eq!(size_of::<ArenaSlice>(), 16);
    assert_eq!(offset_of!(ArenaSlice, offset), 4);
    assert_eq!(SRX_ABI_VERSION, 1);

    let mut arena = FrameArena::<64>::new(7);
    assert_eq!(arena.arena_id(), 7);
    assert_eq!(arena.capacity(), 64);
    assert_eq!(arena.used(), 0);
    assert_eq!(arena.remaining(), 64);

    let s1 = arena.alloc_bytes(b"shulni")?;
    assert_eq!(arena.resolve(s1)?, b"shulni");
    assert_eq!(arena.used(), 6);
    assert_eq!(arena.remaining(), 58);

    // Wrong arena_id fails closed.
    let foreign = ArenaSlice {
        arena_id: 99,
        offset: s1.offset,
        len: s1.len,
        reserved: 0,
    };
    assert_eq!(arena.resolve(foreign), Err(SliceError::WrongArena));

    // Zeroed allocation clears bytes and rejects past capacity.
    let s2 = arena.alloc_zeroed(10)?;
    assert_eq!(arena.resolve(s2)?, &[0u8; 10]);
    assert_eq!(arena.alloc_zeroed(50), Err(SliceError::OutOfMemory));

    // Reset invalidates previous slice bounds (cursor back to 0).
    arena.reset();
    assert_eq!(arena.used(), 0);
    assert_eq!(arena.resolve(s1), Err(SliceError::OutOfBounds));
    Ok(())
}

#[test]
fn slab_pool_enforces_draining_cap_aba_generation_and_10000_cycles() -> Result<(), LeaseError> {
    assert_eq!(BufLease::from_parts(0, 0), None);
    assert_eq!(BufLease::from_raw(0), None);

    let mut pool = SlabPool::<4>::new(2);
    assert_eq!(pool.draining_cap(), 2);

    let l0 = pool.acquire()?;
    let l1 = pool.acquire()?;
    let l2 = pool.acquire()?;
    let l3 = pool.acquire()?;
    assert_eq!(pool.acquire(), Err(LeaseError::SlabExhausted));
    assert_eq!(pool.live_count(), 4);

    pool.begin_drain(l0)?;
    pool.begin_drain(l1)?;
    assert_eq!(pool.draining_count(), 2);
    assert_eq!(pool.state_of(l0)?, LeaseState::Draining);
    assert_eq!(pool.begin_drain(l2), Err(LeaseError::SlabExhausted));

    // Completing drain advances generation so old handle is stale (ABA-safe).
    pool.complete_drain(l0)?;
    assert_eq!(pool.state_of(l0), Err(LeaseError::StaleGeneration));
    assert_eq!(pool.release_live(l0), Err(LeaseError::StaleGeneration));

    let l0_next = pool.acquire()?;
    assert_eq!(l0_next.index(), l0.index());
    assert_ne!(l0_next.generation(), l0.generation());

    // Drain remaining and run 10,000 live/drain/complete cycles.
    pool.complete_drain(l1)?;
    pool.release_live(l2)?;
    pool.release_live(l3)?;
    pool.release_live(l0_next)?;

    for _ in 0..10_000u32 {
        let lease = pool.acquire()?;
        pool.begin_drain(lease)?;
        pool.complete_drain(lease)?;
        assert_eq!(pool.state_of(lease), Err(LeaseError::StaleGeneration));
    }
    assert_eq!(pool.live_count(), 0);
    assert_eq!(pool.draining_count(), 0);
    Ok(())
}

#[test]
fn checked_math_traps_on_overflow_underflow_and_div_errors() {
    assert_eq!(trap_add_u64(10, 20), Ok(30));
    assert_eq!(trap_add_u64(u64::MAX, 1), Err(TrapKind::AddOverflow));
    assert_eq!(trap_sub_u64(20, 10), Ok(10));
    assert_eq!(trap_sub_u64(0, 1), Err(TrapKind::SubUnderflow));
    assert_eq!(trap_mul_u64(6, 7), Ok(42));
    assert_eq!(trap_mul_u64(u64::MAX, 2), Err(TrapKind::MulOverflow));
    assert_eq!(trap_div_u64(10, 0), Err(TrapKind::DivByZero));
    assert_eq!(trap_rem_u64(10, 0), Err(TrapKind::DivByZero));

    assert_eq!(trap_add_i64(i64::MAX, 1), Err(TrapKind::AddOverflow));
    assert_eq!(trap_sub_i64(i64::MIN, 1), Err(TrapKind::SubUnderflow));
    assert_eq!(trap_mul_i64(i64::MIN, -1), Err(TrapKind::MulOverflow));
    assert_eq!(trap_div_i64(10, 0), Err(TrapKind::DivByZero));
    assert_eq!(trap_div_i64(i64::MIN, -1), Err(TrapKind::DivOverflow));
    assert_eq!(trap_rem_i64(10, 0), Err(TrapKind::DivByZero));
    assert_eq!(trap_rem_i64(i64::MIN, -1), Err(TrapKind::DivOverflow));

    assert_eq!(wrap_add_u64(u64::MAX, 1), 0);
    assert_eq!(wrap_sub_u64(0, 1), u64::MAX);
    assert_eq!(wrap_mul_u64(u64::MAX, 2), u64::MAX - 1);

    assert_eq!(trap_shl_u64(1, 3), Ok(8));
    assert_eq!(trap_shl_u64(1, 64), Err(TrapKind::ShiftRange));
    assert_eq!(trap_shr_u64(16, 2), Ok(4));
    assert_eq!(trap_shr_u64(16, 64), Err(TrapKind::ShiftRange));
    assert_eq!(TrapKind::ShiftRange.to_string(), "shift width out of range");
    assert_eq!(TrapKind::Bounds.to_string(), "index out of bounds");
}

struct StubPqcEngine {
    next_id: u32,
}

impl StubPqcEngine {
    fn next_secret<T>(&mut self) -> Result<Secret<T>, CryptoError> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        Secret::from_slab_handle(id, 1).ok_or(CryptoError::VaultExhausted)
    }
}

impl PqcEngine for StubPqcEngine {
    fn keygen(
        &mut self,
        suite: CryptoSuite,
        profile: TargetProfile,
    ) -> Result<(KeyHandle, Secret<SignKey>), CryptoError> {
        validate_sign_suite(suite, profile)?;
        let sk = self.next_secret::<SignKey>()?;
        let raw = u64::from(sk.index());
        Ok((
            KeyHandle {
                raw,
                meta: KeyMeta {
                    suite,
                    key_id: raw,
                    epoch: 1,
                    digest_prefix: [0xA5; 8],
                },
            },
            sk,
        ))
    }

    fn kem_encap(
        &mut self,
        _suite: CryptoSuite,
        _peer_pk: &[u8],
        ct_out: &mut [u8],
    ) -> Result<(usize, Secret<SharedSecret>), CryptoError> {
        if ct_out.len() < MLKEM768_CT_BYTES {
            return Err(CryptoError::BufferTooSmall);
        }
        Ok((MLKEM768_CT_BYTES, self.next_secret::<SharedSecret>()?))
    }

    fn kem_decap(
        &mut self,
        _suite: CryptoSuite,
        _sk: &Secret<KemDecapKey>,
        _ct: &[u8],
    ) -> Result<Secret<SharedSecret>, CryptoError> {
        self.next_secret::<SharedSecret>()
    }

    fn sign(
        &mut self,
        suite: CryptoSuite,
        _sk: &Secret<SignKey>,
        _domain: DomainTag<'_>,
        _msg: &[u8],
        sig_out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        validate_sign_suite(suite, TargetProfile::Host)?;
        if sig_out.len() < COMPSIG_SIG_BYTES {
            return Err(CryptoError::BufferTooSmall);
        }
        Ok(COMPSIG_SIG_BYTES)
    }

    fn verify(
        &self,
        _suite: CryptoSuite,
        _vk: &[u8],
        _domain: DomainTag<'_>,
        _msg: &[u8],
        sig: &[u8],
    ) -> Result<(), CryptoError> {
        if sig.is_empty() {
            return Err(CryptoError::VerificationFailed);
        }
        Ok(())
    }

    fn seal(
        &mut self,
        suite: CryptoSuite,
        _key: &Secret<AeadKey>,
        _aad: Aad<'_>,
        plaintext: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        validate_suite_for_profile(suite, TargetProfile::McuRp2350)?;
        let need = plaintext.len() + XCHACHA20_NONCE_BYTES + XCHACHA20_TAG_BYTES;
        if out.len() < need {
            return Err(CryptoError::BufferTooSmall);
        }
        Ok(need)
    }

    fn open(
        &self,
        _suite: CryptoSuite,
        _key: &Secret<AeadKey>,
        _aad: Aad<'_>,
        ciphertext: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        let overhead = XCHACHA20_NONCE_BYTES + XCHACHA20_TAG_BYTES;
        if ciphertext.len() < overhead {
            return Err(CryptoError::VerificationFailed);
        }
        let plain_len = ciphertext.len() - overhead;
        if out.len() < plain_len {
            return Err(CryptoError::BufferTooSmall);
        }
        Ok(plain_len)
    }

    fn wrap(
        &mut self,
        _suite: CryptoSuite,
        _kek: &Secret<AeadKey>,
        _aad: Aad<'_>,
        _target: &Secret<Seed32>,
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        if out.len() < 32 + XCHACHA20_NONCE_BYTES + XCHACHA20_TAG_BYTES {
            return Err(CryptoError::BufferTooSmall);
        }
        Ok(32 + XCHACHA20_NONCE_BYTES + XCHACHA20_TAG_BYTES)
    }

    fn unwrap(
        &mut self,
        _suite: CryptoSuite,
        _kek: &Secret<AeadKey>,
        _aad: Aad<'_>,
        wrapped: &[u8],
    ) -> Result<Secret<Seed32>, CryptoError> {
        if wrapped.is_empty() {
            return Err(CryptoError::VerificationFailed);
        }
        self.next_secret::<Seed32>()
    }

    fn ct_eq(
        &self,
        a: &Secret<SharedSecret>,
        b: &Secret<SharedSecret>,
    ) -> Result<bool, CryptoError> {
        Ok(a.index() == b.index() && a.generation() == b.generation())
    }
}

#[test]
fn crypto_secret_opacity_profile_guards_and_nine_verb_engine() -> Result<(), CryptoError> {
    assert_eq!(size_of::<Secret<SharedSecret>>(), 8);
    assert!(Secret::<SharedSecret>::from_slab_handle(0, 0).is_none());

    assert_eq!(MLKEM768_EK_BYTES, 1184);
    assert_eq!(MLKEM768_CT_BYTES, 1088);
    assert_eq!(MLKEM768_SS_BYTES, 32);
    assert_eq!(MLDSA65_VK_BYTES, 1952);
    assert_eq!(MLDSA65_SIG_BYTES, 3309);
    assert_eq!(XWING_PK_BYTES, 1216);
    assert_eq!(XWING_CT_BYTES, 1120);
    assert_eq!(COMPSIG_VK_BYTES, 1984);
    assert_eq!(COMPSIG_SIG_BYTES, 3405);
    assert_eq!(MCU_CRYPTO_ARENA_MAX_BYTES, 24 * 1024);

    assert_eq!(DomainTag::new(""), Err(CryptoError::InvalidDomainTag));
    assert_eq!(
        DomainTag::new("bad\nnewline"),
        Err(CryptoError::InvalidDomainTag)
    );
    let tag = DomainTag::new("COMPSIG-MLDSA65-Ed25519-SHA512")?;
    assert_eq!(tag.as_str(), "COMPSIG-MLDSA65-Ed25519-SHA512");

    assert_eq!(
        validate_suite_for_profile(CryptoSuite::Aes256GcmSivHostOnly, TargetProfile::McuRp2350),
        Err(CryptoError::McuSuiteForbidden)
    );
    assert!(
        validate_suite_for_profile(CryptoSuite::XChaCha20Poly1305, TargetProfile::McuRp2350)
            .is_ok()
    );
    assert_eq!(
        validate_sign_suite(CryptoSuite::SlhDsaVerifyOnly, TargetProfile::McuRp2350),
        Err(CryptoError::McuSuiteForbidden)
    );

    let mut engine = StubPqcEngine { next_id: 1 };
    let (handle, sk) = engine.keygen(CryptoSuite::MlDsa65Ed25519Sha512, TargetProfile::Host)?;
    assert_eq!(handle.meta.suite, CryptoSuite::MlDsa65Ed25519Sha512);

    let mut sig = vec![0u8; COMPSIG_SIG_BYTES];
    let sig_len = engine.sign(
        CryptoSuite::MlDsa65Ed25519Sha512,
        &sk,
        tag,
        b"manifest",
        &mut sig,
    )?;
    assert_eq!(sig_len, COMPSIG_SIG_BYTES);
    engine.verify(
        CryptoSuite::MlDsa65Ed25519Sha512,
        &[1u8; 8],
        tag,
        b"manifest",
        &sig,
    )?;

    let mut ct = vec![0u8; MLKEM768_CT_BYTES];
    let (_, ss1) = engine.kem_encap(CryptoSuite::X25519MlKem768, &[2u8; 8], &mut ct)?;
    let kem_sk =
        Secret::<KemDecapKey>::from_slab_handle(10, 1).ok_or(CryptoError::InvalidHandle)?;
    let ss2 = engine.kem_decap(CryptoSuite::X25519MlKem768, &kem_sk, &ct)?;
    assert!(!engine.ct_eq(&ss1, &ss2)?);
    assert!(engine.ct_eq(&ss1, &ss1)?);

    let aead_key = Secret::<AeadKey>::from_slab_handle(20, 1).ok_or(CryptoError::InvalidHandle)?;
    let aad = Aad::new(b"v2-envelope");
    let mut sealed = vec![0u8; 64];
    let sealed_len = engine.seal(
        CryptoSuite::XChaCha20Poly1305,
        &aead_key,
        aad,
        b"hello",
        &mut sealed,
    )?;
    let mut opened = vec![0u8; 16];
    let opened_len = engine.open(
        CryptoSuite::XChaCha20Poly1305,
        &aead_key,
        aad,
        &sealed[..sealed_len],
        &mut opened,
    )?;
    assert_eq!(opened_len, 5);

    let seed = Secret::<Seed32>::from_slab_handle(30, 1).ok_or(CryptoError::InvalidHandle)?;
    let mut wrapped = vec![0u8; 96];
    let wrapped_len = engine.wrap(
        CryptoSuite::XChaCha20Poly1305,
        &aead_key,
        aad,
        &seed,
        &mut wrapped,
    )?;
    let unwrapped = engine.unwrap(
        CryptoSuite::XChaCha20Poly1305,
        &aead_key,
        aad,
        &wrapped[..wrapped_len],
    )?;
    assert_eq!(unwrapped.generation(), 1);
    let _raw_seed = unwrapped.into_raw_handle();

    Ok(())
}

#[test]
fn pqc_suite_metadata_oid_label_and_m_prime_framing_match_adr_0010() -> Result<(), CryptoError> {
    assert_eq!(size_of::<PqcSuiteMeta>(), 24);
    assert_eq!(offset_of!(PqcSuiteMeta, xwing_label), 16);
    assert_eq!(SRX_PQC_ABI_VERSION, 1);

    let meta = suite_metadata();
    assert_eq!(meta.abi_version, 1);
    assert_eq!(
        meta.client_share_bytes,
        X25519MLKEM768_CLIENT_SHARE_BYTES as u32
    );
    assert_eq!(
        meta.server_share_bytes,
        X25519MLKEM768_SERVER_SHARE_BYTES as u32
    );
    assert_eq!(meta.xwing_label_len, 6);
    assert_eq!(meta.xwing_label, XWING_LABEL);
    assert_eq!(meta.reserved, [0, 0]);

    validate_compsig_oid(OID_MLDSA65_ED25519_SHA512)?;
    assert_eq!(
        validate_compsig_oid("1.3.6.1.5.5.7.6.47"),
        Err(CryptoError::DowngradeRejected)
    );
    validate_xwing_label(&XWING_LABEL)?;
    assert_eq!(
        validate_xwing_label(b"WRONG!"),
        Err(CryptoError::DowngradeRejected)
    );
    validate_x25519_mlkem768_shares(1216, 1120)?;
    assert_eq!(
        validate_x25519_mlkem768_shares(1184, 1088),
        Err(CryptoError::DowngradeRejected)
    );

    let ctx = b"srx-test-ctx";
    let r = [0x42u8; COMPSIG_RAND_BYTES];
    let ph = [0xABu8; COMPSIG_PH_SHA512_BYTES];
    let mut out = [0u8; 256];
    let written = encode_compsig_m_prime(ctx, &r, &ph, &mut out)?;
    assert_eq!(written, COMPSIG_M_PRIME_FIXED_BYTES + ctx.len());
    assert_eq!(&out[..32], &COMPOSITE_PREFIX);
    assert_eq!(&out[32..62], COMPSIG_MLDSA65_ED25519_LABEL.as_bytes());
    assert_eq!(out[62], 12);
    assert_eq!(&out[63..75], ctx);
    assert_eq!(&out[75..107], &r);
    assert_eq!(&out[107..171], &ph);

    let too_long_ctx = [0x11u8; MLDSA65_MAX_CTX_BYTES + 1];
    assert_eq!(
        encode_compsig_m_prime(&too_long_ctx, &r, &ph, &mut [0u8; 512]),
        Err(CryptoError::InvalidDomainTag)
    );
    let mut short = [0u8; 170];
    assert_eq!(
        encode_compsig_m_prime(ctx, &r, &ph, &mut short),
        Err(CryptoError::BufferTooSmall)
    );
    Ok(())
}

#[test]
fn xwing_framing_envelope_v1_header_and_ct_eq_bytes() -> Result<(), CryptoError> {
    assert_eq!(size_of::<PqcEnvelopeHeader>(), PQC_ENVELOPE_HEADER_BYTES);
    assert_eq!(size_of::<PqcEnvelopeHeader>(), 24);
    assert_eq!(offset_of!(PqcEnvelopeHeader, key_id), 8);
    assert_eq!(XWING_COMBINER_INPUT_BYTES, 134);

    let ss_m = [0x11u8; XWING_SS_M_BYTES];
    let ss_x = [0x22u8; XWING_SS_X_BYTES];
    let ct_x = [0x33u8; XWING_CT_X_BYTES];
    let pk_x = [0x44u8; XWING_PK_X_BYTES];
    let mut xbuf = [0u8; XWING_COMBINER_INPUT_BYTES];
    let xlen = encode_xwing_combiner_input(&ss_m, &ss_x, &ct_x, &pk_x, &mut xbuf)?;
    assert_eq!(xlen, 134);
    assert_eq!(&xbuf[0..32], &ss_m);
    assert_eq!(&xbuf[32..64], &ss_x);
    assert_eq!(&xbuf[64..96], &ct_x);
    assert_eq!(&xbuf[96..128], &pk_x);
    assert_eq!(&xbuf[128..134], &XWING_LABEL);
    assert_eq!(
        encode_xwing_combiner_input(&ss_m, &ss_x, &ct_x, &pk_x, &mut [0u8; 133]),
        Err(CryptoError::BufferTooSmall)
    );

    let hdr = PqcEnvelopeHeader::new(
        CryptoSuite::XChaCha20Poly1305,
        0x0102_0304_0506_0708,
        12,
        64,
    );
    assert_eq!(hdr.magic, PQC_ENVELOPE_MAGIC);
    assert_eq!(hdr.version, PQC_ENVELOPE_VERSION_V1);
    let mut wire = [0u8; PQC_ENVELOPE_HEADER_BYTES];
    assert_eq!(hdr.encode(&mut wire)?, 24);
    assert_eq!(PqcEnvelopeHeader::decode(&wire, TargetProfile::Host)?, hdr);
    assert_eq!(
        PqcEnvelopeHeader::decode(&wire, TargetProfile::McuRp2350)?,
        hdr
    );
    assert_eq!(hdr.encode(&mut [0u8; 23]), Err(CryptoError::BufferTooSmall));
    assert_eq!(
        PqcEnvelopeHeader::decode(&wire[..23], TargetProfile::Host),
        Err(CryptoError::BufferTooSmall)
    );

    let host_only = PqcEnvelopeHeader::new(CryptoSuite::Aes256GcmSivHostOnly, 9, 0, 32);
    let mut host_wire = [0u8; PQC_ENVELOPE_HEADER_BYTES];
    host_only.encode(&mut host_wire)?;
    assert_eq!(
        PqcEnvelopeHeader::decode(&host_wire, TargetProfile::Host)?,
        host_only
    );
    assert_eq!(
        PqcEnvelopeHeader::decode(&host_wire, TargetProfile::McuRp2350),
        Err(CryptoError::McuSuiteForbidden)
    );

    let mut bad_magic = wire;
    bad_magic[0] = b'X';
    assert_eq!(
        PqcEnvelopeHeader::decode(&bad_magic, TargetProfile::Host),
        Err(CryptoError::InvalidEnvelopeVersion)
    );
    let mut bad_ver = wire;
    bad_ver[4] = 2;
    assert_eq!(
        PqcEnvelopeHeader::decode(&bad_ver, TargetProfile::Host),
        Err(CryptoError::InvalidEnvelopeVersion)
    );
    let mut bad_suite = wire;
    bad_suite[6] = 99;
    assert_eq!(
        PqcEnvelopeHeader::decode(&bad_suite, TargetProfile::Host),
        Err(CryptoError::DowngradeRejected)
    );

    assert!(ct_eq_bytes(b"", b""));
    assert!(ct_eq_bytes(b"shulni-pqc", b"shulni-pqc"));
    assert!(!ct_eq_bytes(b"Xhulni-pqc", b"shulni-pqc"));
    assert!(!ct_eq_bytes(b"shulXi-pqc", b"shulni-pqc"));
    assert!(!ct_eq_bytes(b"shulni-pqX", b"shulni-pqc"));
    assert!(!ct_eq_bytes(b"short", b"longer"));
    Ok(())
}

#[test]
fn pqc_envelope_v2_and_monotonic_version_floor_rejects_v1_downgrade() -> Result<(), CryptoError> {
    assert_eq!(CAP_FLAG_PQC_ENVELOPE_V2_BIT, 17);
    assert_eq!(CAP_FLAG_PQC_ENVELOPE_V2, 1u64 << 17);
    assert_eq!(X25519MLKEM768_SS_BYTES, 64);

    let mut floor = PqcVersionFloor::new_v1();
    assert_eq!(floor.min_envelope_version(), PQC_ENVELOPE_VERSION_V1);
    assert_eq!(
        PqcVersionFloor::from_persisted(1)?.min_envelope_version(),
        1
    );
    assert_eq!(
        PqcVersionFloor::from_persisted(2)?.min_envelope_version(),
        2
    );
    assert_eq!(
        PqcVersionFloor::from_persisted(0),
        Err(CryptoError::InvalidEnvelopeVersion)
    );
    assert_eq!(
        PqcVersionFloor::from_persisted(3),
        Err(CryptoError::InvalidEnvelopeVersion)
    );

    // Other capability bits do not ratchet the floor.
    floor.observe_cap_flags(CAP_FLAG_PQC_ENVELOPE_V2 - 1);
    assert_eq!(floor.min_envelope_version(), 1);

    let h1 = PqcEnvelopeHeader::new(CryptoSuite::XChaCha20Poly1305, 7, 4, 48);
    let h2 = PqcEnvelopeHeader::new_v2(CryptoSuite::XChaCha20Poly1305, 7, 4, 48);
    assert_eq!(h2.version, PQC_ENVELOPE_VERSION_V2);
    let mut w1 = [0u8; PQC_ENVELOPE_HEADER_BYTES];
    let mut w2 = [0u8; PQC_ENVELOPE_HEADER_BYTES];
    h1.encode(&mut w1)?;
    h2.encode(&mut w2)?;

    assert_eq!(
        PqcEnvelopeHeader::decode_with_floor(&w1, TargetProfile::McuRp2350, floor)?,
        h1
    );
    assert_eq!(
        PqcEnvelopeHeader::decode_with_floor(&w2, TargetProfile::McuRp2350, floor)?,
        h2
    );

    // Latching bit 17 rejects v1 downgrade while allowing v2 and rejecting unknown versions.
    floor.observe_cap_flags(CAP_FLAG_PQC_ENVELOPE_V2);
    assert_eq!(floor.min_envelope_version(), 2);
    assert_eq!(
        PqcEnvelopeHeader::decode_with_floor(&w1, TargetProfile::McuRp2350, floor),
        Err(CryptoError::DowngradeRejected)
    );
    assert_eq!(
        PqcEnvelopeHeader::decode_with_floor(&w2, TargetProfile::McuRp2350, floor)?,
        h2
    );
    let mut w0 = w2;
    w0[4] = 0;
    assert_eq!(
        PqcEnvelopeHeader::decode_with_floor(&w0, TargetProfile::McuRp2350, floor),
        Err(CryptoError::InvalidEnvelopeVersion)
    );
    let mut w3 = w2;
    w3[4] = 3;
    assert_eq!(
        PqcEnvelopeHeader::decode_with_floor(&w3, TargetProfile::McuRp2350, floor),
        Err(CryptoError::InvalidEnvelopeVersion)
    );
    Ok(())
}
