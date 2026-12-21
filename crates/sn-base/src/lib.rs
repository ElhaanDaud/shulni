//! Pure `#![no_std]`, zero-alloc core stdlib for **Shulni (`.sn`)**.

#![no_std]
#![forbid(unsafe_code)]

pub mod crypto;
pub mod lease;
pub mod math;
pub mod slice;

pub use crypto::{
    Aad, AeadKey, COMPSIG_SIG_BYTES, COMPSIG_VK_BYTES, CryptoError, CryptoSuite, DomainTag,
    KemDecapKey, KeyHandle, KeyMeta, MCU_CRYPTO_ARENA_MAX_BYTES, MLDSA65_SIG_BYTES,
    MLDSA65_VK_BYTES, MLKEM768_CT_BYTES, MLKEM768_EK_BYTES, MLKEM768_SS_BYTES, PqcEngine, Secret,
    Seed32, SharedSecret, SignKey, TargetProfile, XCHACHA20_NONCE_BYTES, XCHACHA20_TAG_BYTES,
    XWING_CT_BYTES, XWING_PK_BYTES, validate_sign_suite, validate_suite_for_profile,
};
pub use lease::{BufLease, LeaseError, LeaseState, SlabPool};
pub use math::{
    SRX_ABI_VERSION, TrapKind, trap_add_i64, trap_add_u64, trap_div_i64, trap_div_u64,
    trap_mul_i64, trap_mul_u64, trap_rem_i64, trap_rem_u64, trap_sub_i64, trap_sub_u64,
    wrap_add_u64, wrap_mul_u64, wrap_sub_u64,
};
pub use slice::{ArenaSlice, FrameArena, SliceError};
