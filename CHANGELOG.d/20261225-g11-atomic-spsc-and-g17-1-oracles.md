### Added

* Add lock-free `#![no_std]` `AtomicSpscRing<const CAP: usize>` (`AtomicU32` + `AtomicUsize`, Cortex-M33 safe) in `crates/sn-sys/src/spsc.rs` and re-export it from `crates/sn-sys/src/lib.rs`.
* Add `g11_atomic_spsc_ten_million_dual_thread_zero_loss` in `crates/sn-sys/tests/sys_contract.rs` verifying `10^7` concurrent dual-thread push/pop operations with zero loss, duplication, or reordering.
* Add `crates/sn-sys/tests/pqc_g17_1_roundtrips.rs` with `10,000` seeded PQC/hybrid/AEAD round-trips and bidirectional OpenSSL differential oracle checks (`X25519`, `Ed25519`, `ML-KEM-768`, `ML-DSA-65`).
