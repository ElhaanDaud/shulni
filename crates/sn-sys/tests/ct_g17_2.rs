#![forbid(unsafe_code)]

//! Pure-Rust `G17.2` constant-time Welch's t-test (`dudect`-style) verification harness
//! for `sn-sys` (`ADR-0010`).

use core::hint::black_box;
use std::time::Instant;

use sn_base::{CryptoError, XCHACHA20_NONCE_BYTES, XCHACHA20_TAG_BYTES, ct_eq_bytes};
use sn_sys::{
    CHACHA20_KEY_BYTES, MLKEM768_ENCAP_SEED_BYTES, MLKEM768_SEED_BYTES, X25519_BASEPOINT,
    X25519_KEY_BYTES, mlkem768_decapsulate, mlkem768_encapsulate_deterministic,
    mlkem768_keygen_deterministic, x25519, xchacha20_poly1305_open, xchacha20_poly1305_seal,
};

const DEFAULT_SAMPLES_PER_CLASS: usize = 4_000;
const WARMUP_ITERS: usize = 256;
const TRIAL_COUNT: usize = 3;
const T_THRESHOLD: f64 = 4.5;

fn samples_per_class() -> usize {
    std::env::var("SRX_PQC_CT_SAMPLES")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|&n| n >= 200)
        .unwrap_or(DEFAULT_SAMPLES_PER_CLASS)
}

#[derive(Clone, Copy)]
struct XorShift64(u64);

impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_bool(&mut self) -> bool {
        (self.next_u64() & 1) == 1
    }
}

/// Welford online mean and variance accumulator (`f64` nanoseconds).
#[derive(Default)]
struct Welford {
    count: u64,
    mean: f64,
    m2: f64,
}

impl Welford {
    fn push(&mut self, value: f64) {
        self.count += 1;
        let n = self.count as f64;
        let delta = value - self.mean;
        self.mean += delta / n;
        let delta2 = value - self.mean;
        self.m2 += delta * delta2;
    }

    fn variance(&self) -> f64 {
        if self.count < 2 {
            0.0
        } else {
            self.m2 / ((self.count - 1) as f64)
        }
    }
}

/// Trims symmetric top/bottom 5% outliers from each class and computes Welch's `t`-statistic.
fn trimmed_welch_t(samples_a: &mut [u64], samples_b: &mut [u64]) -> f64 {
    samples_a.sort_unstable();
    samples_b.sort_unstable();

    let trim_a = samples_a.len() / 20;
    let trim_b = samples_b.len() / 20;
    let slice_a = &samples_a[trim_a..samples_a.len().saturating_sub(trim_a)];
    let slice_b = &samples_b[trim_b..samples_b.len().saturating_sub(trim_b)];

    let mut wa = Welford::default();
    for &x in slice_a {
        wa.push(x as f64);
    }
    let mut wb = Welford::default();
    for &x in slice_b {
        wb.push(x as f64);
    }

    let se2 = wa.variance() / (wa.count.max(1) as f64) + wb.variance() / (wb.count.max(1) as f64);
    if se2 <= 0.0 {
        let diff = wa.mean - wb.mean;
        if diff == 0.0 {
            0.0
        } else {
            diff.signum() * f64::INFINITY
        }
    } else {
        (wa.mean - wb.mean) / se2.sqrt()
    }
}

fn measure_trial_t<FA, FB>(seed: u64, samples: usize, batch: usize, mut fa: FA, mut fb: FB) -> f64
where
    FA: FnMut(),
    FB: FnMut(),
{
    for i in 0..WARMUP_ITERS {
        if (i & 1) == 0 {
            fa();
        } else {
            fb();
        }
    }

    let mut rng = XorShift64(seed);
    let mut class_a = Vec::with_capacity(samples);
    let mut class_b = Vec::with_capacity(samples);
    let mut rem_a = samples;
    let mut rem_b = samples;

    while rem_a > 0 || rem_b > 0 {
        let choose_a = if rem_a == 0 {
            false
        } else if rem_b == 0 {
            true
        } else {
            rng.next_bool()
        };

        let start = Instant::now();
        if choose_a {
            for _ in 0..batch {
                fa();
            }
            let ns = start.elapsed().as_nanos() as u64;
            class_a.push(ns);
            rem_a -= 1;
        } else {
            for _ in 0..batch {
                fb();
            }
            let ns = start.elapsed().as_nanos() as u64;
            class_b.push(ns);
            rem_b -= 1;
        }
    }

    trimmed_welch_t(&mut class_a, &mut class_b)
}

fn median_abs_t<FA, FB>(label: &str, samples: usize, batch: usize, mut fa: FA, mut fb: FB) -> f64
where
    FA: FnMut(),
    FB: FnMut(),
{
    let mut abs_ts = Vec::with_capacity(TRIAL_COUNT);
    for trial in 0..TRIAL_COUNT {
        let seed = 0x5A17_0000_0001_u64.wrapping_add((trial as u64).wrapping_mul(0x9E37_79B9));
        let t = measure_trial_t(seed, samples, batch, &mut fa, &mut fb);
        abs_ts.push(t.abs());
    }
    abs_ts.sort_by(|a, b| a.total_cmp(b));
    let med = abs_ts[TRIAL_COUNT / 2];
    eprintln!(
        "G17.2 {label}: samples={samples} batch={batch} trials={abs_ts:?} median_|t|={med:.3}"
    );
    med
}

#[inline(never)]
fn leaky_early_exit_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0usize;
    while i < a.len() {
        if black_box(a[i]) != black_box(b[i]) {
            return false;
        }
        i += 1;
    }
    true
}

#[test]
fn welch_t_math_identical_and_shifted_distributions() {
    let mut same_a = vec![100u64; 100];
    let mut same_b = vec![100u64; 100];
    assert_eq!(trimmed_welch_t(&mut same_a, &mut same_b), 0.0);

    let mut shift_a: Vec<u64> = (0..200).map(|i| 100 + (i % 5)).collect();
    let mut shift_b: Vec<u64> = (0..200).map(|i| 150 + (i % 5)).collect();
    assert!(trimmed_welch_t(&mut shift_a, &mut shift_b).abs() > T_THRESHOLD);

    // Extreme single-burst outliers inside the outer 5% tails must not trigger false positives.
    let mut noisy_a: Vec<u64> = (0..100).map(|i| 100 + (i % 3)).collect();
    let mut noisy_b: Vec<u64> = (0..100).map(|i| 100 + (i % 3)).collect();
    noisy_a[0] = 1_000_000_000;
    noisy_b[99] = 1;
    assert!(trimmed_welch_t(&mut noisy_a, &mut noisy_b).abs() < 1.0);
}

#[test]
#[ignore = "G17.2 release constant-time Welch t-test; run via cargo test --release -p sn-sys --test ct_g17_2 -- --ignored --nocapture"]
fn g17_2_positive_control_detects_early_exit_leak() {
    let samples = samples_per_class();
    let a = [0x5Au8; 4096];
    let b_same = a;
    let mut b_diff0 = a;
    b_diff0[0] ^= 0x01;

    let med = median_abs_t(
        "positive_control_early_exit",
        samples,
        32,
        || {
            let _ = black_box(leaky_early_exit_eq(black_box(&a), black_box(&b_same)));
        },
        || {
            let _ = black_box(leaky_early_exit_eq(black_box(&a), black_box(&b_diff0)));
        },
    );
    assert!(
        med > T_THRESHOLD,
        "G17.2 positive control failed to detect early-exit timing leak (median |t|={med:.3})"
    );
}

#[test]
#[ignore = "G17.2 release constant-time Welch t-test; run via cargo test --release -p sn-sys --test ct_g17_2 -- --ignored --nocapture"]
fn g17_2_ct_eq_bytes_constant_time() {
    let samples = samples_per_class();
    let a = [0x5Au8; 4096];
    let b_same = a;
    let mut b_diff0 = a;
    b_diff0[0] ^= 0x01;

    let med = median_abs_t(
        "ct_eq_bytes_4096b",
        samples,
        32,
        || {
            let _ = black_box(ct_eq_bytes(black_box(&a), black_box(&b_same)));
        },
        || {
            let _ = black_box(ct_eq_bytes(black_box(&a), black_box(&b_diff0)));
        },
    );
    assert!(
        med < T_THRESHOLD,
        "G17.2 ct_eq_bytes exceeded constant-time threshold |t| < {T_THRESHOLD} (median |t|={med:.3})"
    );
}

#[test]
#[ignore = "G17.2 release constant-time Welch t-test; run via cargo test --release -p sn-sys --test ct_g17_2 -- --ignored --nocapture"]
fn g17_2_mlkem768_implicit_reject_constant_time() {
    let samples = samples_per_class();
    let seed64 = [0x11u8; MLKEM768_SEED_BYTES];
    let seed32 = [0x22u8; MLKEM768_ENCAP_SEED_BYTES];
    let (ek, dk_a) = mlkem768_keygen_deterministic(&seed64);
    let dk_b = dk_a;
    let (valid_ct, _) = match mlkem768_encapsulate_deterministic(&ek, &seed32) {
        Ok(pair) => pair,
        Err(err) => panic!("mlkem768_encapsulate_deterministic failed: {err:?}"),
    };
    let mut tampered_ct = valid_ct;
    tampered_ct[0] ^= 0x01;

    let med = median_abs_t(
        "mlkem768_decapsulate_implicit_reject",
        samples,
        4,
        || {
            let _ = black_box(mlkem768_decapsulate(black_box(&dk_a), black_box(&valid_ct)));
        },
        || {
            let _ = black_box(mlkem768_decapsulate(
                black_box(&dk_b),
                black_box(&tampered_ct),
            ));
        },
    );
    assert!(
        med < T_THRESHOLD,
        "G17.2 mlkem768_decapsulate exceeded constant-time threshold |t| < {T_THRESHOLD} (median |t|={med:.3})"
    );
}

#[test]
#[ignore = "G17.2 release constant-time Welch t-test; run via cargo test --release -p sn-sys --test ct_g17_2 -- --ignored --nocapture"]
fn g17_2_x25519_montgomery_ladder_constant_time() {
    let samples = samples_per_class();
    let scalar_low = [0x00u8; X25519_KEY_BYTES];
    let scalar_high = [0xFFu8; X25519_KEY_BYTES];
    let u_a = X25519_BASEPOINT;
    let u_b = X25519_BASEPOINT;

    let med = median_abs_t(
        "x25519_montgomery_ladder",
        samples,
        2,
        || {
            let _ = black_box(x25519(black_box(&scalar_low), black_box(&u_a)));
        },
        || {
            let _ = black_box(x25519(black_box(&scalar_high), black_box(&u_b)));
        },
    );
    assert!(
        med < T_THRESHOLD,
        "G17.2 x25519 exceeded constant-time threshold |t| < {T_THRESHOLD} (median |t|={med:.3})"
    );
}

#[test]
#[ignore = "G17.2 release constant-time Welch t-test; run via cargo test --release -p sn-sys --test ct_g17_2 -- --ignored --nocapture"]
fn g17_2_xchacha20_poly1305_tag_reject_constant_time() {
    const PT_LEN: usize = 1024;
    const CT_TAG_LEN: usize = PT_LEN + XCHACHA20_TAG_BYTES;

    let samples = samples_per_class();
    let key_a = [0x42u8; CHACHA20_KEY_BYTES];
    let key_b = key_a;
    let nonce_a = [0x24u8; XCHACHA20_NONCE_BYTES];
    let nonce_b = nonce_a;
    let aad_a = [0xA5u8; 32];
    let aad_b = aad_a;
    let plaintext = [0x3Cu8; PT_LEN];

    let mut sealed = [0u8; CT_TAG_LEN];
    let written = match xchacha20_poly1305_seal(&key_a, &nonce_a, &aad_a, &plaintext, &mut sealed) {
        Ok(n) => n,
        Err(err) => panic!("xchacha20_poly1305_seal failed: {err:?}"),
    };
    assert_eq!(written, CT_TAG_LEN);

    let mut ct_bad_first = sealed;
    ct_bad_first[PT_LEN] ^= 0x01;
    let mut ct_bad_last = sealed;
    ct_bad_last[CT_TAG_LEN - 1] ^= 0x01;

    let mut out_a = [0u8; PT_LEN];
    let mut out_b = [0u8; PT_LEN];
    assert_eq!(
        xchacha20_poly1305_open(&key_a, &nonce_a, &aad_a, &ct_bad_first, &mut out_a),
        Err(CryptoError::VerificationFailed)
    );
    assert_eq!(
        xchacha20_poly1305_open(&key_b, &nonce_b, &aad_b, &ct_bad_last, &mut out_b),
        Err(CryptoError::VerificationFailed)
    );

    let med = median_abs_t(
        "xchacha20_poly1305_open_tag_reject_1024b",
        samples,
        8,
        || {
            let _ = black_box(xchacha20_poly1305_open(
                black_box(&key_a),
                black_box(&nonce_a),
                black_box(&aad_a),
                black_box(&ct_bad_first),
                black_box(&mut out_a),
            ));
        },
        || {
            let _ = black_box(xchacha20_poly1305_open(
                black_box(&key_b),
                black_box(&nonce_b),
                black_box(&aad_b),
                black_box(&ct_bad_last),
                black_box(&mut out_b),
            ));
        },
    );
    assert!(
        med < T_THRESHOLD,
        "G17.2 xchacha20_poly1305_open tag reject exceeded constant-time threshold |t| < {T_THRESHOLD} (median |t|={med:.3})"
    );
}
