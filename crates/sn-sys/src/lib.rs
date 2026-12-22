//! Pure `#![no_std]`, zero-alloc system runtime primitives for **Shulni (`.sn`)**.

#![no_std]
#![forbid(unsafe_code)]

pub mod digest;
pub mod entropy;
pub mod reactor;
pub mod spsc;

pub use digest::{
    HKDF_SHA256_MAX_OUTPUT_BYTES, SHA512_BLOCK_BYTES, SHA512_DIGEST_BYTES, Sha512,
    compsig_prehash_m_prime, hkdf_sha256_expand, hkdf_sha256_extract, hmac_sha256, sha512_digest,
};
pub use entropy::{
    APT_WINDOW_SIZE, AdaptiveProportionTest, ConditionedEntropy, DEFAULT_APT_CUTOFF,
    DEFAULT_RCT_CUTOFF, ENTROPY_COMPLIANCE_LABEL, MAX_BYTES_PER_RESEED, RepetitionCountTest,
    STARTUP_HEALTH_SAMPLES, Sha256, SiliconStepping, sha256_digest,
};
pub use reactor::{
    BlockFfiPools, BlockPoolKind, CoreReactor, IdleWaitMode, PERIODIC_IDLE_TIMERS, ReactorError,
    SQPOLL_ENABLED,
};
pub use spsc::{RingFull, SpscRing};
