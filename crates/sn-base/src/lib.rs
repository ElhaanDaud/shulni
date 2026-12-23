//! Pure `#![no_std]`, zero-alloc core stdlib for **Shulni (`.sn`)**.

#![no_std]
#![forbid(unsafe_code)]

pub mod crypto;
pub mod lease;
pub mod math;
pub mod slice;

pub use crypto::{
    Aad, AeadKey, CAP_FLAG_PQC_ENVELOPE_V2, CAP_FLAG_PQC_ENVELOPE_V2_BIT, COMPOSITE_PREFIX,
    COMPSIG_M_PRIME_FIXED_BYTES, COMPSIG_MLDSA65_ED25519_LABEL, COMPSIG_PH_SHA512_BYTES,
    COMPSIG_RAND_BYTES, COMPSIG_SIG_BYTES, COMPSIG_VK_BYTES, CryptoError, CryptoSuite, DomainTag,
    KemDecapKey, KeyHandle, KeyMeta, MCU_CRYPTO_ARENA_MAX_BYTES, MLDSA65_MAX_CTX_BYTES,
    MLDSA65_SIG_BYTES, MLDSA65_VK_BYTES, MLKEM768_CT_BYTES, MLKEM768_EK_BYTES, MLKEM768_SS_BYTES,
    OID_MLDSA65_ED25519_SHA512, PQC_ENVELOPE_HEADER_BYTES, PQC_ENVELOPE_MAGIC,
    PQC_ENVELOPE_VERSION_V1, PQC_ENVELOPE_VERSION_V2, PqcEngine, PqcEnvelopeHeader, PqcSuiteMeta,
    PqcVersionFloor, SRX_PQC_ABI_VERSION, Secret, Seed32, SharedSecret, SignKey, TargetProfile,
    X25519MLKEM768_CLIENT_SHARE_BYTES, X25519MLKEM768_SERVER_SHARE_BYTES, X25519MLKEM768_SS_BYTES,
    XCHACHA20_NONCE_BYTES, XCHACHA20_TAG_BYTES, XWING_COMBINER_INPUT_BYTES, XWING_CT_BYTES,
    XWING_CT_X_BYTES, XWING_LABEL, XWING_PK_BYTES, XWING_PK_X_BYTES, XWING_SS_M_BYTES,
    XWING_SS_X_BYTES, ct_eq_bytes, encode_compsig_m_prime, encode_xwing_combiner_input,
    suite_metadata, validate_compsig_oid, validate_sign_suite, validate_suite_for_profile,
    validate_x25519_mlkem768_shares, validate_xwing_label,
};
pub use lease::{BufLease, LeaseError, LeaseState, SlabPool};
pub use math::{
    SRX_ABI_VERSION, TrapKind, trap_add_i64, trap_add_u64, trap_div_i64, trap_div_u64,
    trap_mul_i64, trap_mul_u64, trap_rem_i64, trap_rem_u64, trap_shl_u64, trap_shr_u64,
    trap_sub_i64, trap_sub_u64, wrap_add_u64, wrap_mul_u64, wrap_sub_u64,
};
pub use slice::{ArenaSlice, FrameArena, SliceError};
