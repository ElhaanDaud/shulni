#![forbid(unsafe_code)]

//! Integration tests for `Shulni ADR-0006` offline `.srx-depot/` verification rules.

use srx_sn::depot::{
    DepotArtifactKind, DepotPolicyError, QuarantineLane, RP2350_MAX_FLASH_BYTES,
    RP2350_MAX_PQC_SRAM_BYTES, RP2350_MAX_STATIC_SRAM_BYTES, SN_PROXIMITY_HARD_BYTES,
    SN_PROXIMITY_LEN_PREFIX_BYTES, SN_PROXIMITY_PAD_BUCKETS, SnBleGattContract,
    UNPINNED_DIGEST_SENTINEL, classify_offline_artifact, is_valid_pinned_sha256,
    parse_c11_toolchain_pins, sanitize_lane_b_diff, select_padding_bucket,
    validate_rp2350_offline_image, verify_g8_reproducible_pair, verify_shulni_depot_manifest_pins,
    verify_tier1_c11_crypto_exclusion,
};
use srx_sn::sha256::sha256_hex;

#[test]
fn parses_c11_toolchain_manifest_and_rejects_unpinned_sentinel() {
    let manifest = include_str!("../../../.srx/c11-toolchains.yaml");
    let pins = parse_c11_toolchain_pins(manifest);
    assert_eq!(pins.len(), 6);
    for (target, sha) in &pins {
        assert!(!target.is_empty());
        assert_eq!(sha, UNPINNED_DIGEST_SENTINEL);
        assert!(!is_valid_pinned_sha256(sha));
        assert_eq!(
            classify_offline_artifact(DepotArtifactKind::C11Toolchain, b"cc-bin", Some(sha)),
            QuarantineLane::Hardened
        );
    }
    assert!(!is_valid_pinned_sha256(&"0".repeat(64)));
    assert!(!is_valid_pinned_sha256("abcd"));
}

#[test]
fn classifies_pinned_g8_oq1_lane_b_and_unpinned_c11() {
    let oq1 = b"pinned-clang-19";
    let oq1_sha = sha256_hex(oq1);
    assert!(is_valid_pinned_sha256(&oq1_sha));
    assert_eq!(
        classify_offline_artifact(
            DepotArtifactKind::C11Toolchain,
            oq1,
            Some(&oq1_sha.to_ascii_uppercase())
        ),
        QuarantineLane::AutoPinned
    );
    assert_eq!(
        classify_offline_artifact(
            DepotArtifactKind::C11Toolchain,
            b"pinned-clang-20",
            Some(&oq1_sha)
        ),
        QuarantineLane::Hardened
    );

    let g8 = b"stage2-repro-bin";
    let g8_sha = sha256_hex(g8);
    assert_eq!(
        classify_offline_artifact(DepotArtifactKind::G8Bootstrap, g8, Some(&g8_sha)),
        QuarantineLane::AutoPinned
    );
    assert_eq!(
        classify_offline_artifact(DepotArtifactKind::G8Bootstrap, g8, None),
        QuarantineLane::Hardened
    );
    assert_eq!(
        classify_offline_artifact(DepotArtifactKind::SourceDiff, b"diff", None),
        QuarantineLane::HumanReview
    );
    assert_eq!(
        classify_offline_artifact(DepotArtifactKind::EditCas, b"cas", None),
        QuarantineLane::HumanReview
    );
    assert_eq!(
        classify_offline_artifact(DepotArtifactKind::UnpinnedC11Emit, g8, Some(&g8_sha)),
        QuarantineLane::Hardened
    );
}

#[test]
fn verifies_g8_reproducible_pair_and_rejects_drift() {
    let a = b"deterministic-shulni-stage2";
    let b = b"deterministic-shulni-stage2";
    let c = b"deterministic-shulni-stage3";
    assert_eq!(verify_g8_reproducible_pair(a, b), Ok(sha256_hex(a)));
    assert!(matches!(
        verify_g8_reproducible_pair(a, c),
        Err(DepotPolicyError::Stage2ReproducibilityMismatch { .. })
    ));
}

#[test]
fn enforces_tier1_c11_crypto_exclusion_wall() {
    let clean = "int add_i32(int a, int b) { return a + b; }\n";
    assert_eq!(verify_tier1_c11_crypto_exclusion(clean), Ok(()));

    for forbidden in [
        "@crypto_leaf fn k() {}",
        "struct HostOsSlab s;",
        "McuStaticVault v;",
        "srx_pqc_compsig_sign()",
        "mlkem768_encapsulate()",
        "xwing_decapsulate()",
        "chacha20_poly1305_seal()",
        "ed25519_sign()",
    ] {
        assert!(matches!(
            verify_tier1_c11_crypto_exclusion(forbidden),
            Err(DepotPolicyError::CryptoExclusionViolation(_))
        ));
    }
}

#[test]
fn enforces_rp2350_offline_memory_budgets() {
    assert_eq!(
        validate_rp2350_offline_image(
            RP2350_MAX_STATIC_SRAM_BYTES,
            RP2350_MAX_PQC_SRAM_BYTES,
            RP2350_MAX_FLASH_BYTES
        ),
        Ok(())
    );
    assert!(matches!(
        validate_rp2350_offline_image(
            RP2350_MAX_STATIC_SRAM_BYTES + 1,
            RP2350_MAX_PQC_SRAM_BYTES,
            RP2350_MAX_FLASH_BYTES
        ),
        Err(DepotPolicyError::Rp2350BudgetExceeded {
            metric: "static_sram_bytes",
            ..
        })
    ));
    assert!(matches!(
        validate_rp2350_offline_image(
            RP2350_MAX_STATIC_SRAM_BYTES,
            RP2350_MAX_PQC_SRAM_BYTES + 1,
            RP2350_MAX_FLASH_BYTES
        ),
        Err(DepotPolicyError::Rp2350BudgetExceeded {
            metric: "pqc_sram_bytes",
            ..
        })
    ));
    assert!(matches!(
        validate_rp2350_offline_image(
            RP2350_MAX_STATIC_SRAM_BYTES,
            RP2350_MAX_PQC_SRAM_BYTES,
            RP2350_MAX_FLASH_BYTES + 1
        ),
        Err(DepotPolicyError::Rp2350BudgetExceeded {
            metric: "flash_bytes",
            ..
        })
    ));
}

#[test]
fn sanitizes_lane_b_sn_diffs() {
    let raw = "\x1b[31m+fn main()\x1b[0m\t{}\n\x1b]0;spoof\x07\x1b]8;;https://evil\x1b\\ok\u{202E}rlo\u{200B}zw\x00\u{0085}sn";
    assert_eq!(sanitize_lane_b_diff(raw), "+fn main()\t{}\nokrlozwsn");
}

#[test]
fn validates_sn_ble_gatt_contract_and_padding_buckets() {
    assert_eq!(SnBleGattContract::default().validate(), Ok(()));
    assert!(matches!(
        SnBleGattContract {
            service_uuid: "00000000-0000-0000-0000-000000000000".to_owned(),
            ..SnBleGattContract::default()
        }
        .validate(),
        Err(DepotPolicyError::InvalidGattContract(_))
    ));
    assert!(matches!(
        SnBleGattContract {
            max_att_bytes: 1024,
            ..SnBleGattContract::default()
        }
        .validate(),
        Err(DepotPolicyError::InvalidGattContract(_))
    ));
    assert!(matches!(
        SnBleGattContract {
            require_foreground_manual: false,
            ..SnBleGattContract::default()
        }
        .validate(),
        Err(DepotPolicyError::InvalidGattContract(_))
    ));
    assert!(matches!(
        SnBleGattContract {
            min_leaf_bytes: 512,
            ..SnBleGattContract::default()
        }
        .validate(),
        Err(DepotPolicyError::InvalidGattContract(_))
    ));

    assert_eq!(select_padding_bucket(1), Ok(SN_PROXIMITY_PAD_BUCKETS[0]));
    assert_eq!(select_padding_bucket(508), Ok(512));
    assert_eq!(select_padding_bucket(509), Ok(1_024));
    assert_eq!(
        select_padding_bucket(SN_PROXIMITY_HARD_BYTES - SN_PROXIMITY_LEN_PREFIX_BYTES),
        Ok(262_144)
    );
    assert!(matches!(
        select_padding_bucket(0),
        Err(DepotPolicyError::InvalidPayloadSize(0))
    ));
    assert!(matches!(
        select_padding_bucket(SN_PROXIMITY_HARD_BYTES - SN_PROXIMITY_LEN_PREFIX_BYTES + 1),
        Err(DepotPolicyError::InvalidPayloadSize(_))
    ));
}

#[test]
fn verifies_shulni_depot_manifest_pins_and_rejects_drift() {
    let oq1 = sha256_hex(b"clang-19-oq1");
    let g8 = sha256_hex(b"shulni-stage2");
    let unknown = sha256_hex(b"untrusted-slice");

    let valid_toml = format!(
        "[[slices]]\nname = \"part-0001.bin\"\nsha256_hex = \"{oq1}\"\n\n[[slices]]\nname = \"part-0002.bin\"\nsha256_hex = \"{g8}\"\n"
    );
    assert_eq!(
        verify_shulni_depot_manifest_pins(&valid_toml, std::slice::from_ref(&oq1), &g8, &g8),
        Ok(vec![oq1.clone(), g8.clone()])
    );

    // Mismatched G8 pair fails closed.
    assert!(matches!(
        verify_shulni_depot_manifest_pins(&valid_toml, std::slice::from_ref(&oq1), &g8, &unknown),
        Err(DepotPolicyError::Stage2ReproducibilityMismatch { .. })
    ));

    // Unpinned sentinel rejected.
    let unpinned_toml = format!("sha256_hex = \"{UNPINNED_DIGEST_SENTINEL}\"\n");
    assert!(matches!(
        verify_shulni_depot_manifest_pins(&unpinned_toml, std::slice::from_ref(&oq1), &g8, &g8),
        Err(DepotPolicyError::UnpinnedOrUnknownDigest(_))
    ));

    // Unknown slice digest rejected.
    let unknown_toml = format!("sha256_hex = \"{unknown}\"\n");
    assert!(matches!(
        verify_shulni_depot_manifest_pins(&unknown_toml, std::slice::from_ref(&oq1), &g8, &g8),
        Err(DepotPolicyError::UnpinnedOrUnknownDigest(_))
    ));

    // Empty manifest rejected.
    assert!(matches!(
        verify_shulni_depot_manifest_pins("format_version = 1\n", &[oq1], &g8, &g8),
        Err(DepotPolicyError::UnpinnedOrUnknownDigest(_))
    ));
}
