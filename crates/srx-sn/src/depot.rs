//! Offline `.srx-depot/` artifact mapping, `OQ-1`/`G8` pin checks, `Backend Tier 1`
//! crypto-exclusion wall, and `RP2350` offline image budgets (`Shulni ADR-0006`).

use core::fmt;

/// Sentinel stored in `.srx/c11-toolchains.yaml` before CI pins a binary SHA-256.
pub const UNPINNED_DIGEST_SENTINEL: &str = "unpinned-host-dev";
/// Maximum `RP2350` static SRAM budget (`256 KiB`, `G5`).
pub const RP2350_MAX_STATIC_SRAM_BYTES: usize = 256 * 1024;
/// Maximum `RP2350` PQC SRAM budget (`24 KiB`, `G17`).
pub const RP2350_MAX_PQC_SRAM_BYTES: usize = 24 * 1024;
/// Maximum `RP2350` Flash budget (`64 KiB`, `G5`/`G17`).
pub const RP2350_MAX_FLASH_BYTES: usize = 64 * 1024;
/// Sharbh proximity BLE GATT service UUID mirrored for future `sn-sys` bindings (`Shulni ADR-0006`).
pub const SN_PROXIMITY_SERVICE_UUID: &str = "6E400001-B5A3-F393-E0A9-E50E24DCCA9E";
/// Maximum BLE GATT ATT payload length in bytes (`ADR-0018`).
pub const SN_PROXIMITY_MAX_ATT_BYTES: usize = 512;
/// Soft payload cap for proximity sync before falling back to `.srx-depot/` (`64 KiB`).
pub const SN_PROXIMITY_SOFT_BYTES: usize = 64 * 1024;
/// Hard payload cap for proximity sync (`256 KiB`).
pub const SN_PROXIMITY_HARD_BYTES: usize = 256 * 1024;
/// Minimum `bao-tree` leaf size in bytes (`1 KiB`).
pub const SN_PROXIMITY_MIN_LEAF_BYTES: usize = 1_024;
/// Maximum `bao-tree` leaf size in bytes (`4 KiB`).
pub const SN_PROXIMITY_MAX_LEAF_BYTES: usize = 4_096;
/// Fixed traffic-analysis-resistant envelope padding buckets (`ADR-0018`).
pub const SN_PROXIMITY_PAD_BUCKETS: &[usize] = &[512, 1_024, 2_048, 4_096, 16_384, 65_536, 262_144];
/// Length prefix inside padded proximity envelopes (`u32` LE byte count).
pub const SN_PROXIMITY_LEN_PREFIX_BYTES: usize = 4;

const TIER1_CRYPTO_WALL_MARKERS: &[&str] = &[
    "@crypto_leaf",
    "HostOsSlab",
    "McuStaticVault",
    "srx_pqc_",
    "mlkem768",
    "xwing_",
    "chacha20_poly1305",
    "ed25519_sign",
];

/// Classification of an offline artifact delivered inside `.srx-depot/` (`Shulni ADR-0006`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepotArtifactKind {
    C11Toolchain,
    G8Bootstrap,
    StdlibSnapshot,
    G17PqcArchive,
    SourceDiff,
    EditCas,
    UnpinnedC11Emit,
}

/// Three-lane quarantine destination mirrored from Sharbh `ADR-0017`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum QuarantineLane {
    AutoPinned = 1,
    HumanReview = 2,
    Hardened = 3,
}

/// Typed policy error returned by Shulni offline depot checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DepotPolicyError {
    Stage2ReproducibilityMismatch {
        stage2a: String,
        stage2b: String,
    },
    CryptoExclusionViolation(String),
    Rp2350BudgetExceeded {
        metric: &'static str,
        actual: usize,
        limit: usize,
    },
    InvalidGattContract(String),
    InvalidPayloadSize(usize),
    UnpinnedOrUnknownDigest(String),
}

impl fmt::Display for DepotPolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stage2ReproducibilityMismatch { stage2a, stage2b } => {
                write!(f, "G8 Stage 2 mismatch: 2a={stage2a} 2b={stage2b}")
            }
            Self::CryptoExclusionViolation(marker) => {
                write!(f, "Backend Tier 1 crypto exclusion violated by `{marker}`")
            }
            Self::Rp2350BudgetExceeded {
                metric,
                actual,
                limit,
            } => {
                write!(f, "RP2350 budget exceeded for {metric}: {actual} > {limit}")
            }
            Self::InvalidGattContract(reason) => {
                write!(f, "invalid sn-sys BLE GATT contract: {reason}")
            }
            Self::InvalidPayloadSize(bytes) => {
                write!(
                    f,
                    "proximity payload size {bytes} outside 1..={}",
                    SN_PROXIMITY_HARD_BYTES - SN_PROXIMITY_LEN_PREFIX_BYTES
                )
            }
            Self::UnpinnedOrUnknownDigest(digest) => {
                write!(f, "unpinned or unknown depot sha256_hex: `{digest}`")
            }
        }
    }
}

impl std::error::Error for DepotPolicyError {}

/// Returns `true` only for a 64-char non-zero ASCII hex SHA-256 pin.
pub fn is_valid_pinned_sha256(raw: &str) -> bool {
    if raw == UNPINNED_DIGEST_SENTINEL || raw.len() != 64 {
        return false;
    }
    raw.bytes().all(|b| b.is_ascii_hexdigit()) && raw.bytes().any(|b| b != b'0')
}

/// Routes an offline `.srx-depot/` artifact into the fail-closed Sharbh quarantine lane.
pub fn classify_offline_artifact(
    kind: DepotArtifactKind,
    artifact_bytes: &[u8],
    local_pinned_sha256: Option<&str>,
) -> QuarantineLane {
    match kind {
        DepotArtifactKind::C11Toolchain
        | DepotArtifactKind::G8Bootstrap
        | DepotArtifactKind::StdlibSnapshot
        | DepotArtifactKind::G17PqcArchive => {
            let Some(pin) = local_pinned_sha256 else {
                return QuarantineLane::Hardened;
            };
            if !is_valid_pinned_sha256(pin) {
                return QuarantineLane::Hardened;
            }
            let actual = crate::sha256::sha256_hex(artifact_bytes);
            if actual.eq_ignore_ascii_case(pin) {
                QuarantineLane::AutoPinned
            } else {
                QuarantineLane::Hardened
            }
        }
        DepotArtifactKind::SourceDiff | DepotArtifactKind::EditCas => QuarantineLane::HumanReview,
        DepotArtifactKind::UnpinnedC11Emit => QuarantineLane::Hardened,
    }
}

/// Verifies `G8` bit-identical reproducibility (`Stage 2a == Stage 2b`) via SHA-256.
pub fn verify_g8_reproducible_pair(
    stage2a_bytes: &[u8],
    stage2b_bytes: &[u8],
) -> Result<String, DepotPolicyError> {
    let stage2a = crate::sha256::sha256_hex(stage2a_bytes);
    let stage2b = crate::sha256::sha256_hex(stage2b_bytes);
    if stage2a == stage2b {
        Ok(stage2a)
    } else {
        Err(DepotPolicyError::Stage2ReproducibilityMismatch { stage2a, stage2b })
    }
}

fn parse_quoted_yaml_value(line: &str, prefix: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(prefix)?.trim();
    let inner = rest.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.to_owned())
}

/// Parses `(target, sha256)` pin entries from `.srx/c11-toolchains.yaml` without external crates.
pub fn parse_c11_toolchain_pins(yaml_text: &str) -> Vec<(String, String)> {
    let mut pins = Vec::new();
    let mut current_target: Option<String> = None;
    for line in yaml_text.lines() {
        let trimmed = line.trim();
        if let Some(target) = parse_quoted_yaml_value(trimmed, "- target:") {
            current_target = Some(target);
        } else if let Some(target) = parse_quoted_yaml_value(trimmed, "target:") {
            current_target = Some(target);
        } else if let Some(sha) = parse_quoted_yaml_value(trimmed, "sha256:")
            && let Some(target) = current_target.take()
        {
            pins.push((target, sha));
        }
    }
    pins
}

/// Enforces the `Backend Tier 1` ISO C11 crypto-exclusion wall (`Shulni ADR-0006`).
pub fn verify_tier1_c11_crypto_exclusion(source: &str) -> Result<(), DepotPolicyError> {
    for marker in TIER1_CRYPTO_WALL_MARKERS {
        if source.contains(marker) {
            return Err(DepotPolicyError::CryptoExclusionViolation(
                (*marker).to_owned(),
            ));
        }
    }
    Ok(())
}

/// Enforces `RP2350` offline firmware image memory budgets (`G5`/`G17`).
pub fn validate_rp2350_offline_image(
    static_sram_bytes: usize,
    pqc_sram_bytes: usize,
    flash_bytes: usize,
) -> Result<(), DepotPolicyError> {
    if static_sram_bytes > RP2350_MAX_STATIC_SRAM_BYTES {
        return Err(DepotPolicyError::Rp2350BudgetExceeded {
            metric: "static_sram_bytes",
            actual: static_sram_bytes,
            limit: RP2350_MAX_STATIC_SRAM_BYTES,
        });
    }
    if pqc_sram_bytes > RP2350_MAX_PQC_SRAM_BYTES {
        return Err(DepotPolicyError::Rp2350BudgetExceeded {
            metric: "pqc_sram_bytes",
            actual: pqc_sram_bytes,
            limit: RP2350_MAX_PQC_SRAM_BYTES,
        });
    }
    if flash_bytes > RP2350_MAX_FLASH_BYTES {
        return Err(DepotPolicyError::Rp2350BudgetExceeded {
            metric: "flash_bytes",
            actual: flash_bytes,
            limit: RP2350_MAX_FLASH_BYTES,
        });
    }
    Ok(())
}

const fn is_bidi_or_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Strips ANSI CSI/OSC escapes, C0/C1 control chars (except `\n` and `\t`), and BiDi/invisible chars.
pub fn sanitize_lane_b_diff(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    let _ = chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    let _ = chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek().copied() == Some('\\') {
                            let _ = chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        let code = ch as u32;
        if (code <= 0x1F && ch != '\n' && ch != '\t') || (0x7F..=0x9F).contains(&code) {
            continue;
        }
        if is_bidi_or_invisible(ch) {
            continue;
        }
        out.push(ch);
    }
    out
}

/// Future `sn-sys` BLE GATT transport contract mirrored from Sharbh `ADR-0018`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnBleGattContract {
    pub service_uuid: String,
    pub max_att_bytes: usize,
    pub soft_payload_bytes: usize,
    pub hard_payload_bytes: usize,
    pub min_leaf_bytes: usize,
    pub max_leaf_bytes: usize,
    pub require_foreground_manual: bool,
}

impl Default for SnBleGattContract {
    fn default() -> Self {
        Self {
            service_uuid: SN_PROXIMITY_SERVICE_UUID.to_owned(),
            max_att_bytes: SN_PROXIMITY_MAX_ATT_BYTES,
            soft_payload_bytes: SN_PROXIMITY_SOFT_BYTES,
            hard_payload_bytes: SN_PROXIMITY_HARD_BYTES,
            min_leaf_bytes: SN_PROXIMITY_MIN_LEAF_BYTES,
            max_leaf_bytes: SN_PROXIMITY_MAX_LEAF_BYTES,
            require_foreground_manual: true,
        }
    }
}

impl SnBleGattContract {
    /// Validates fail-closed `sn-sys` BLE GATT invariants (`Shulni ADR-0006`).
    pub fn validate(&self) -> Result<(), DepotPolicyError> {
        if self.service_uuid != SN_PROXIMITY_SERVICE_UUID {
            return Err(DepotPolicyError::InvalidGattContract(format!(
                "service_uuid `{}` != {SN_PROXIMITY_SERVICE_UUID}",
                self.service_uuid
            )));
        }
        if self.max_att_bytes != SN_PROXIMITY_MAX_ATT_BYTES {
            return Err(DepotPolicyError::InvalidGattContract(format!(
                "max_att_bytes {} != {SN_PROXIMITY_MAX_ATT_BYTES}",
                self.max_att_bytes
            )));
        }
        if self.soft_payload_bytes == 0 || self.soft_payload_bytes > self.hard_payload_bytes {
            return Err(DepotPolicyError::InvalidGattContract(
                "soft_payload_bytes must be within 1..=hard_payload_bytes".to_owned(),
            ));
        }
        if self.hard_payload_bytes > SN_PROXIMITY_HARD_BYTES {
            return Err(DepotPolicyError::InvalidGattContract(format!(
                "hard_payload_bytes {} > {SN_PROXIMITY_HARD_BYTES}",
                self.hard_payload_bytes
            )));
        }
        if self.min_leaf_bytes < SN_PROXIMITY_MIN_LEAF_BYTES
            || self.max_leaf_bytes > SN_PROXIMITY_MAX_LEAF_BYTES
            || self.min_leaf_bytes > self.max_leaf_bytes
        {
            return Err(DepotPolicyError::InvalidGattContract(
                "leaf size bounds must lie within 1024..=4096".to_owned(),
            ));
        }
        if !self.require_foreground_manual {
            return Err(DepotPolicyError::InvalidGattContract(
                "require_foreground_manual must remain true".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Selects the smallest fixed padding bucket fitting `4 + payload_len` bytes.
pub fn select_padding_bucket(payload_len: usize) -> Result<usize, DepotPolicyError> {
    if payload_len == 0 {
        return Err(DepotPolicyError::InvalidPayloadSize(0));
    }
    let framed = payload_len
        .checked_add(SN_PROXIMITY_LEN_PREFIX_BYTES)
        .ok_or(DepotPolicyError::InvalidPayloadSize(payload_len))?;
    if framed > SN_PROXIMITY_HARD_BYTES {
        return Err(DepotPolicyError::InvalidPayloadSize(payload_len));
    }
    for &bucket in SN_PROXIMITY_PAD_BUCKETS {
        if framed <= bucket {
            return Ok(bucket);
        }
    }
    Err(DepotPolicyError::InvalidPayloadSize(payload_len))
}

/// Verifies every `sha256_hex` entry in an offline `.srx-depot/manifest.toml` against
/// pinned `OQ-1` C11 digests and a verified `G8` `Stage 2a == Stage 2b` bootstrap digest.
pub fn verify_shulni_depot_manifest_pins(
    manifest_toml: &str,
    pinned_c11_digests: &[String],
    g8_stage2a_sha256: &str,
    g8_stage2b_sha256: &str,
) -> Result<Vec<String>, DepotPolicyError> {
    if !is_valid_pinned_sha256(g8_stage2a_sha256) || !is_valid_pinned_sha256(g8_stage2b_sha256) {
        return Err(DepotPolicyError::UnpinnedOrUnknownDigest(
            g8_stage2a_sha256.to_owned(),
        ));
    }
    if !g8_stage2a_sha256.eq_ignore_ascii_case(g8_stage2b_sha256) {
        return Err(DepotPolicyError::Stage2ReproducibilityMismatch {
            stage2a: g8_stage2a_sha256.to_owned(),
            stage2b: g8_stage2b_sha256.to_owned(),
        });
    }
    for pin in pinned_c11_digests {
        if !is_valid_pinned_sha256(pin) {
            return Err(DepotPolicyError::UnpinnedOrUnknownDigest(pin.clone()));
        }
    }

    let mut verified = Vec::new();
    for line in manifest_toml.lines() {
        let Some(hex) = parse_quoted_yaml_value(line, "sha256_hex =") else {
            continue;
        };
        if !is_valid_pinned_sha256(&hex) {
            return Err(DepotPolicyError::UnpinnedOrUnknownDigest(hex));
        }
        let matches_g8 = hex.eq_ignore_ascii_case(g8_stage2a_sha256);
        let matches_c11 = pinned_c11_digests
            .iter()
            .any(|p| hex.eq_ignore_ascii_case(p));
        if !matches_g8 && !matches_c11 {
            return Err(DepotPolicyError::UnpinnedOrUnknownDigest(hex));
        }
        verified.push(hex.to_ascii_lowercase());
    }
    if verified.is_empty() {
        return Err(DepotPolicyError::UnpinnedOrUnknownDigest(
            "manifest contains no sha256_hex entries".to_owned(),
        ));
    }
    Ok(verified)
}
