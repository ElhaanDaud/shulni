//! Contract tests for pure `#![no_std]`, zero-alloc `sn-sys`.

use sn_base::{CryptoError, LeaseError};
use sn_sys::{
    APT_WINDOW_SIZE, AdaptiveProportionTest, BlockFfiPools, BlockPoolKind, ConditionedEntropy,
    CoreReactor, ENTROPY_COMPLIANCE_LABEL, IdleWaitMode, MAX_BYTES_PER_RESEED,
    PERIODIC_IDLE_TIMERS, ReactorError, RepetitionCountTest, RingFull, SQPOLL_ENABLED,
    STARTUP_HEALTH_SAMPLES, SiliconStepping, SpscRing, sha256_digest,
};

#[test]
fn sha256_matches_nist_abc_vector() {
    let expected: [u8; 32] = [
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22,
        0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00,
        0x15, 0xad,
    ];
    assert_eq!(sha256_digest(b"abc"), expected);
}

#[test]
fn entropy_rct_apt_pcn28_power_loss_and_forward_secrecy() -> Result<(), CryptoError> {
    assert_eq!(RepetitionCountTest::new(1), Err(CryptoError::EntropyFault));
    let mut rct = RepetitionCountTest::new(4)?;
    rct.observe(0x55)?;
    rct.observe(0x55)?;
    rct.observe(0x55)?;
    assert_eq!(rct.observe(0x55), Err(CryptoError::EntropyFault));

    assert_eq!(
        AdaptiveProportionTest::new(1),
        Err(CryptoError::EntropyFault)
    );
    assert_eq!(
        AdaptiveProportionTest::new((APT_WINDOW_SIZE as u32) + 1),
        Err(CryptoError::EntropyFault)
    );
    let mut apt = AdaptiveProportionTest::new(3)?;
    apt.observe(0xAA)?;
    apt.observe(0x01)?;
    apt.observe(0xAA)?;
    assert_eq!(apt.observe(0xAA), Err(CryptoError::EntropyFault));

    // PCN 28 stepping: A2 requires 2x warm-up vs A4.
    let mut a2 = ConditionedEntropy::new(SiliconStepping::Rp2350A2);
    let mut a4 = ConditionedEntropy::new(SiliconStepping::Rp2350A4);
    assert_eq!(a2.compliance_label(), ENTROPY_COMPLIANCE_LABEL);
    assert!(!a2.is_ready());
    assert!(a2.power_loss_reseed_required());

    let mut samples = [0u8; STARTUP_HEALTH_SAMPLES];
    for (i, slot) in samples.iter_mut().enumerate() {
        *slot = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    a2.feed_raw_slice(&samples)?;
    a4.feed_raw_slice(&samples)?;
    assert!(!a2.is_ready());
    assert!(a4.is_ready());

    a2.feed_raw_slice(&samples)?;
    assert!(a2.is_ready());

    // Forward-secret output ratcheting yields distinct blocks.
    let mut out1 = [0u8; 32];
    let mut out2 = [0u8; 32];
    a4.fill_conditioned_bytes(&mut out1)?;
    a4.fill_conditioned_bytes(&mut out2)?;
    assert_ne!(out1, out2);

    // Reseed cap enforces fail-closed EntropyFault.
    let mut huge = [0u8; 16];
    let mut drain = ConditionedEntropy::new(SiliconStepping::HostOs);
    drain.feed_raw_slice(&samples)?;
    for _ in 0..(MAX_BYTES_PER_RESEED / 16) {
        drain.fill_conditioned_bytes(&mut huge)?;
    }
    assert_eq!(
        drain.fill_conditioned_bytes(&mut huge),
        Err(CryptoError::EntropyFault)
    );

    // Power loss requires full startup reseed before emitting bytes.
    a4.notify_power_loss();
    assert!(!a4.is_ready());
    assert!(a4.power_loss_reseed_required());
    assert_eq!(
        a4.fill_conditioned_bytes(&mut out1),
        Err(CryptoError::EntropyFault)
    );

    // Stuck sample latches fault permanently until explicit reset_and_reseed.
    let mut stuck = ConditionedEntropy::with_cutoffs(SiliconStepping::HostOs, 3, 10)?;
    stuck.feed_raw_sample(0x77)?;
    stuck.feed_raw_sample(0x77)?;
    assert_eq!(stuck.feed_raw_sample(0x77), Err(CryptoError::EntropyFault));
    assert!(stuck.is_faulted());
    assert_eq!(stuck.feed_raw_sample(0x12), Err(CryptoError::EntropyFault));
    stuck.reset_and_reseed();
    assert!(!stuck.is_faulted());
    stuck.feed_raw_slice(&samples)?;
    assert!(stuck.is_ready());

    Ok(())
}

#[test]
fn reactor_10000_cancels_draining_backpressure_and_stuck_fd_escalation() -> Result<(), ReactorError>
{
    let mut reactor = CoreReactor::<4>::new(2, IdleWaitMode::WfiWfeTickless);
    assert_eq!(reactor.periodic_idle_timers(), PERIODIC_IDLE_TIMERS);
    assert_eq!(reactor.periodic_idle_timers(), 0);
    assert_eq!(reactor.sqpoll_enabled(), SQPOLL_ENABLED);
    assert!(!reactor.sqpoll_enabled());
    assert_eq!(reactor.idle_wait_mode(), IdleWaitMode::WfiWfeTickless);
    assert_eq!(reactor.post_free_writes(), 0);

    // 10,000 submit -> cancel -> complete cycles with zero leaks.
    for round in 0u32..10_000 {
        let lease = reactor.submit_io(round)?;
        reactor.cancel_io(lease, 100, 50)?;
        reactor.complete_io(lease)?;
        assert_eq!(
            reactor.complete_io(lease),
            Err(ReactorError::Lease(LeaseError::StaleGeneration))
        );
    }
    assert_eq!(reactor.live_count(), 0);
    assert_eq!(reactor.draining_count(), 0);

    // Draining cap exhaustion records SlabExhausted backpressure.
    let l0 = reactor.submit_io(10)?;
    let l1 = reactor.submit_io(20)?;
    let l2 = reactor.submit_io(30)?;
    reactor.cancel_io(l0, 1_000, 100)?;
    reactor.cancel_io(l1, 1_000, 200)?;
    assert_eq!(
        reactor.cancel_io(l2, 1_000, 100),
        Err(ReactorError::Lease(LeaseError::SlabExhausted))
    );
    assert_eq!(reactor.slab_exhausted_events(), 1);

    // Sweep escalates only expired draining slots and advances their generations.
    let mut escalated = [0u32; 4];
    let count1 = reactor.sweep_stuck_drains(1_100, &mut escalated);
    assert_eq!(count1, 1);
    assert_eq!(escalated[0], 10);
    assert_eq!(reactor.stuck_fd_escalations(), 1);
    assert_eq!(
        reactor.complete_io(l0),
        Err(ReactorError::Lease(LeaseError::StaleGeneration))
    );

    let count2 = reactor.sweep_stuck_drains(1_250, &mut escalated);
    assert_eq!(count2, 1);
    assert_eq!(escalated[0], 20);
    assert_eq!(reactor.stuck_fd_escalations(), 2);

    reactor.complete_io(l2)?;
    assert_eq!(reactor.live_count(), 0);
    assert_eq!(reactor.draining_count(), 0);
    Ok(())
}

#[test]
fn block_ffi_pools_isolate_slow_dns_from_db_and_fs() -> Result<(), ReactorError> {
    let mut pools = BlockFfiPools::new(2, 2, 1);
    pools.acquire(BlockPoolKind::Net)?;
    pools.acquire(BlockPoolKind::Net)?;
    assert_eq!(
        pools.acquire(BlockPoolKind::Net),
        Err(ReactorError::PoolExhausted(BlockPoolKind::Net))
    );

    // Saturated Net pool never blocks Fs or Db slots.
    pools.acquire(BlockPoolKind::Fs)?;
    pools.acquire(BlockPoolKind::Db)?;
    assert_eq!(pools.active(BlockPoolKind::Net), 2);
    assert_eq!(pools.capacity(BlockPoolKind::Db), 1);
    assert_eq!(
        pools.acquire(BlockPoolKind::Db),
        Err(ReactorError::PoolExhausted(BlockPoolKind::Db))
    );

    pools.release(BlockPoolKind::Db)?;
    assert_eq!(
        pools.release(BlockPoolKind::Db),
        Err(ReactorError::PoolUnderflow(BlockPoolKind::Db))
    );
    Ok(())
}

#[test]
fn spsc_ring_bounded_fifo_and_backpressure() -> Result<(), RingFull> {
    let mut ring = SpscRing::<u32, 3>::new();
    assert_eq!(ring.capacity(), 3);
    assert!(ring.is_empty());
    assert_eq!(ring.pop(), None);

    ring.push(11)?;
    ring.push(22)?;
    ring.push(33)?;
    assert!(ring.is_full());
    assert_eq!(ring.push(44), Err(RingFull));

    assert_eq!(ring.pop(), Some(11));
    ring.push(44)?;
    assert_eq!(ring.pop(), Some(22));
    assert_eq!(ring.pop(), Some(33));
    assert_eq!(ring.pop(), Some(44));
    assert!(ring.is_empty());
    assert_eq!(ring.pop(), None);

    let mut zero = SpscRing::<u8, 0>::new();
    assert_eq!(zero.push(1), Err(RingFull));
    assert_eq!(zero.pop(), None);
    Ok(())
}
