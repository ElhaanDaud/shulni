//! Pure `#![no_std]`, zero-alloc `SN-INV-01` PQC trait surface (`sn-base::crypto`).
//!
//! Secret bytes never live in `sn-base`; opaque `Secret<T>` handles forward into
//! external `-fno-lto` archives (`HostOsSlab` or `McuStaticVault`).

use core::fmt;
use core::marker::PhantomData;
use core::mem::size_of;

pub const MLKEM768_EK_BYTES: usize = 1184;
pub const MLKEM768_CT_BYTES: usize = 1088;
pub const MLKEM768_SS_BYTES: usize = 32;
pub const MLDSA65_VK_BYTES: usize = 1952;
pub const MLDSA65_SIG_BYTES: usize = 3309;
pub const XWING_PK_BYTES: usize = 1216;
pub const XWING_CT_BYTES: usize = 1120;
pub const COMPSIG_VK_BYTES: usize = 1984;
pub const COMPSIG_SIG_BYTES: usize = 3405;
pub const XCHACHA20_NONCE_BYTES: usize = 24;
pub const XCHACHA20_TAG_BYTES: usize = 16;
pub const MCU_CRYPTO_ARENA_MAX_BYTES: usize = 24 * 1024;
pub const SRX_PQC_ABI_VERSION: u32 = 1;
pub const OID_MLDSA65_ED25519_SHA512: &str = "1.3.6.1.5.5.7.6.48";
pub const COMPSIG_MLDSA65_ED25519_LABEL: &str = "COMPSIG-MLDSA65-Ed25519-SHA512";
pub const COMPOSITE_PREFIX: [u8; 32] = *b"CompositeAlgorithmSignatures2025";
pub const XWING_LABEL: [u8; 6] = [0x5c, 0x2e, 0x2f, 0x2f, 0x5e, 0x5c];
pub const X25519MLKEM768_CLIENT_SHARE_BYTES: usize = 1216;
pub const X25519MLKEM768_SERVER_SHARE_BYTES: usize = 1120;
pub const MLDSA65_MAX_CTX_BYTES: usize = 255;
pub const COMPSIG_RAND_BYTES: usize = 32;
pub const COMPSIG_PH_SHA512_BYTES: usize = 64;
pub const COMPSIG_M_PRIME_FIXED_BYTES: usize = COMPOSITE_PREFIX.len()
    + COMPSIG_MLDSA65_ED25519_LABEL.len()
    + 1
    + COMPSIG_RAND_BYTES
    + COMPSIG_PH_SHA512_BYTES;

/// C-ABI suite metadata descriptor matching `srx_pqc_suite_meta_t` in `srx-pqc-sys`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PqcSuiteMeta {
    pub abi_version: u32,
    pub client_share_bytes: u32,
    pub server_share_bytes: u32,
    pub xwing_label_len: u32,
    pub xwing_label: [u8; 6],
    pub reserved: [u8; 2],
}

const _: () = {
    assert!(size_of::<PqcSuiteMeta>() == 24);
    assert!(core::mem::offset_of!(PqcSuiteMeta, xwing_label) == 16);
    assert!(COMPSIG_M_PRIME_FIXED_BYTES == 159);
};

/// Returns pinned `ADR-0010` suite metadata matching `srx_pqc_suite_metadata`.
#[must_use]
pub const fn suite_metadata() -> PqcSuiteMeta {
    PqcSuiteMeta {
        abi_version: SRX_PQC_ABI_VERSION,
        client_share_bytes: X25519MLKEM768_CLIENT_SHARE_BYTES as u32,
        server_share_bytes: X25519MLKEM768_SERVER_SHARE_BYTES as u32,
        xwing_label_len: XWING_LABEL.len() as u32,
        xwing_label: XWING_LABEL,
        reserved: [0; 2],
    }
}

const fn const_bytes_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0usize;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Validates exact composite signature OID matching `ADR-0010`.
pub const fn validate_compsig_oid(oid: &str) -> Result<(), CryptoError> {
    if const_bytes_eq(oid.as_bytes(), OID_MLDSA65_ED25519_SHA512.as_bytes()) {
        Ok(())
    } else {
        Err(CryptoError::DowngradeRejected)
    }
}

/// Validates exact 6-byte `X-Wing` combiner label `\.//^\`.
pub const fn validate_xwing_label(label: &[u8]) -> Result<(), CryptoError> {
    if const_bytes_eq(label, &XWING_LABEL) {
        Ok(())
    } else {
        Err(CryptoError::DowngradeRejected)
    }
}

/// Validates pinned `RFC 10024` `X25519MLKEM768` share lengths (`1216`, `1120`).
pub const fn validate_x25519_mlkem768_shares(
    client_len: usize,
    server_len: usize,
) -> Result<(), CryptoError> {
    if client_len == X25519MLKEM768_CLIENT_SHARE_BYTES
        && server_len == X25519MLKEM768_SERVER_SHARE_BYTES
    {
        Ok(())
    } else {
        Err(CryptoError::DowngradeRejected)
    }
}

/// Encodes composite `id-MLDSA65-Ed25519-SHA512` `M'` pre-hash framing without allocation.
pub fn encode_compsig_m_prime(
    ctx: &[u8],
    r: &[u8; COMPSIG_RAND_BYTES],
    ph_sha512: &[u8; COMPSIG_PH_SHA512_BYTES],
    out: &mut [u8],
) -> Result<usize, CryptoError> {
    if ctx.len() > MLDSA65_MAX_CTX_BYTES {
        return Err(CryptoError::InvalidDomainTag);
    }
    let total = COMPSIG_M_PRIME_FIXED_BYTES + ctx.len();
    if out.len() < total {
        return Err(CryptoError::BufferTooSmall);
    }
    let label = COMPSIG_MLDSA65_ED25519_LABEL.as_bytes();
    let mut pos = 0usize;
    out[pos..pos + COMPOSITE_PREFIX.len()].copy_from_slice(&COMPOSITE_PREFIX);
    pos += COMPOSITE_PREFIX.len();
    out[pos..pos + label.len()].copy_from_slice(label);
    pos += label.len();
    out[pos] = u8::try_from(ctx.len()).map_err(|_| CryptoError::InvalidDomainTag)?;
    pos += 1;
    out[pos..pos + ctx.len()].copy_from_slice(ctx);
    pos += ctx.len();
    out[pos..pos + COMPSIG_RAND_BYTES].copy_from_slice(r);
    pos += COMPSIG_RAND_BYTES;
    out[pos..pos + COMPSIG_PH_SHA512_BYTES].copy_from_slice(ph_sha512);
    pos += COMPSIG_PH_SHA512_BYTES;
    Ok(pos)
}

/// Zero-sized key class marker for KEM decapsulation keys.
pub struct KemDecapKey;

/// Zero-sized key class marker for signing keys.
pub struct SignKey;

/// Zero-sized key class marker for shared secrets.
pub struct SharedSecret;

/// Zero-sized key class marker for AEAD symmetric keys.
pub struct AeadKey;

/// Zero-sized key class marker for `32`-byte wrapped seeds.
pub struct Seed32;

/// Affine opaque `u64` `(index, generation)` handle enforcing `SN-INV-01`.
///
/// Deliberately omits `Clone`, `Copy`, `Debug`, `Display`, `PartialEq`, `Eq`,
/// `Hash`, `Default`, `Deref`, and `Index`.
pub struct Secret<T> {
    handle: u64,
    _marker: PhantomData<T>,
}

const _: () = {
    assert!(size_of::<Secret<SharedSecret>>() == 8);
};

impl<T> Secret<T> {
    /// Builds an affine handle from `index` and non-zero `generation`.
    #[must_use]
    pub const fn from_slab_handle(index: u32, generation: u32) -> Option<Self> {
        if generation == 0 {
            return None;
        }
        let handle = ((generation as u64) << 32) | (index as u64);
        Some(Self {
            handle,
            _marker: PhantomData,
        })
    }

    /// Consumes the affine handle and returns its packed `u64` descriptor for FFI forwarding.
    #[must_use]
    pub const fn into_raw_handle(self) -> u64 {
        self.handle
    }

    /// Returns the slab slot index in the low 32 bits.
    #[must_use]
    pub const fn index(&self) -> u32 {
        (self.handle & 0xFFFF_FFFF) as u32
    }

    /// Returns the non-zero generation counter in the high 32 bits.
    #[must_use]
    pub const fn generation(&self) -> u32 {
        (self.handle >> 32) as u32
    }
}

/// Supported hybrid and PQC cryptographic suites (`ADR-0010`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoSuite {
    X25519MlKem768,
    XWing,
    MlDsa65Ed25519Sha512,
    SlhDsaVerifyOnly,
    XChaCha20Poly1305,
    Aes256GcmSivHostOnly,
}

/// Execution target profile controlling suite eligibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetProfile {
    Host,
    McuRp2350,
}

/// Public, non-secret metadata safe for logs and `.srxcap` records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyMeta {
    pub suite: CryptoSuite,
    pub key_id: u64,
    pub epoch: u32,
    pub digest_prefix: [u8; 8],
}

/// Public handle pairing an opaque slot reference with loggable metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyHandle {
    pub raw: u64,
    pub meta: KeyMeta,
}

/// Validated ASCII domain-separation tag (`1..=64` printable ASCII bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomainTag<'a>(&'a str);

impl<'a> DomainTag<'a> {
    /// Validates and wraps a printable ASCII domain tag (`1..=64` bytes).
    pub const fn new(tag: &'a str) -> Result<Self, CryptoError> {
        let bytes = tag.as_bytes();
        if bytes.is_empty() || bytes.len() > 64 {
            return Err(CryptoError::InvalidDomainTag);
        }
        let mut i = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if b < 0x20 || b > 0x7E {
                return Err(CryptoError::InvalidDomainTag);
            }
            i += 1;
        }
        Ok(Self(tag))
    }

    /// Returns the validated domain tag slice.
    #[must_use]
    pub const fn as_str(&self) -> &'a str {
        self.0
    }
}

/// Associated authenticated data slice bound into AEAD and wrap operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aad<'a>(&'a [u8]);

impl<'a> Aad<'a> {
    /// Wraps an associated-data byte slice.
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    /// Returns the underlying associated-data bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &'a [u8] {
        self.0
    }
}

/// Errors returned by `sn-base::crypto` validators and [`PqcEngine`] implementations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoError {
    InvalidDomainTag,
    BufferTooSmall,
    VerificationFailed,
    EntropyFault,
    VaultExhausted,
    McuSuiteForbidden,
    DowngradeRejected,
    InvalidHandle,
    InvalidEnvelopeVersion,
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDomainTag => f.write_str("invalid domain separation tag"),
            Self::BufferTooSmall => f.write_str("output buffer is too small"),
            Self::VerificationFailed => f.write_str("cryptographic verification failed"),
            Self::EntropyFault => f.write_str("entropy health test failed"),
            Self::VaultExhausted => f.write_str("secret vault has no free slots"),
            Self::McuSuiteForbidden => f.write_str("suite is forbidden on RP2350 MCU"),
            Self::DowngradeRejected => f.write_str("protocol or suite downgrade rejected"),
            Self::InvalidHandle => f.write_str("secret handle is invalid or revoked"),
            Self::InvalidEnvelopeVersion => f.write_str("unsupported PQC envelope version"),
        }
    }
}

impl core::error::Error for CryptoError {}

/// Rejects host-only suites (such as `AES-256-GCM-SIV`) on `RP2350`.
pub const fn validate_suite_for_profile(
    suite: CryptoSuite,
    profile: TargetProfile,
) -> Result<(), CryptoError> {
    if matches!(profile, TargetProfile::McuRp2350)
        && matches!(suite, CryptoSuite::Aes256GcmSivHostOnly)
    {
        return Err(CryptoError::McuSuiteForbidden);
    }
    Ok(())
}

/// Rejects signing attempts with verify-only suites (`SLH-DSA`).
pub const fn validate_sign_suite(
    suite: CryptoSuite,
    profile: TargetProfile,
) -> Result<(), CryptoError> {
    if let Err(err) = validate_suite_for_profile(suite, profile) {
        return Err(err);
    }
    if matches!(suite, CryptoSuite::SlhDsaVerifyOnly) {
        return Err(CryptoError::McuSuiteForbidden);
    }
    Ok(())
}

/// Nine-verb PQC engine seam plus constant-time handle equality (`ct_eq`).
///
/// `seal` omits caller-supplied nonces so engines generate nonces internally.
pub trait PqcEngine {
    fn keygen(
        &mut self,
        suite: CryptoSuite,
        profile: TargetProfile,
    ) -> Result<(KeyHandle, Secret<SignKey>), CryptoError>;

    fn kem_encap(
        &mut self,
        suite: CryptoSuite,
        peer_pk: &[u8],
        ct_out: &mut [u8],
    ) -> Result<(usize, Secret<SharedSecret>), CryptoError>;

    fn kem_decap(
        &mut self,
        suite: CryptoSuite,
        sk: &Secret<KemDecapKey>,
        ct: &[u8],
    ) -> Result<Secret<SharedSecret>, CryptoError>;

    fn sign(
        &mut self,
        suite: CryptoSuite,
        sk: &Secret<SignKey>,
        domain: DomainTag<'_>,
        msg: &[u8],
        sig_out: &mut [u8],
    ) -> Result<usize, CryptoError>;

    fn verify(
        &self,
        suite: CryptoSuite,
        vk: &[u8],
        domain: DomainTag<'_>,
        msg: &[u8],
        sig: &[u8],
    ) -> Result<(), CryptoError>;

    fn seal(
        &mut self,
        suite: CryptoSuite,
        key: &Secret<AeadKey>,
        aad: Aad<'_>,
        plaintext: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CryptoError>;

    fn open(
        &self,
        suite: CryptoSuite,
        key: &Secret<AeadKey>,
        aad: Aad<'_>,
        ciphertext: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CryptoError>;

    fn wrap(
        &mut self,
        suite: CryptoSuite,
        kek: &Secret<AeadKey>,
        aad: Aad<'_>,
        target: &Secret<Seed32>,
        out: &mut [u8],
    ) -> Result<usize, CryptoError>;

    fn unwrap(
        &mut self,
        suite: CryptoSuite,
        kek: &Secret<AeadKey>,
        aad: Aad<'_>,
        wrapped: &[u8],
    ) -> Result<Secret<Seed32>, CryptoError>;

    fn ct_eq(
        &self,
        a: &Secret<SharedSecret>,
        b: &Secret<SharedSecret>,
    ) -> Result<bool, CryptoError>;
}
