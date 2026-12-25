//! Opt-in SHA-256 content-addressed provenance cache for `sn-verify`.

use srx_sn::inspect::scrub_secret_text;
use srx_sn::sha256::sha256_hex;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const VERIFIER_VERSION: &str = "sn-verify-v1.14";
pub const VERIFIER_VERSION_V2: &str = "sn-verify-v2.11";

/// Multi-input provenance record stored per cached function verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedVerdict {
    pub is_no_trap: bool,
    pub verdict: String,
    pub proved: usize,
    pub refuted: usize,
    pub unknown: usize,
    pub cex: String,
}

/// Computes the deterministic SHA-256 provenance cache key for `Verify Lane V1`.
pub fn provenance_key(
    source_hash: &str,
    sig_hash: &str,
    contract_hash: &str,
    body_hash: &str,
    dep_env_hash: &str,
    is_no_trap: bool,
) -> String {
    let payload = format!(
        "{VERIFIER_VERSION}\n{source_hash}\n{sig_hash}\n{contract_hash}\n{body_hash}\n{dep_env_hash}\nno_trap={is_no_trap}"
    );
    sha256_hex(payload.as_bytes())
}

/// Computes the deterministic SHA-256 provenance cache key for `Verify Lane V2`.
#[allow(clippy::too_many_arguments)]
pub fn provenance_key_v2(
    cvc5_version: &str,
    rlimit: u64,
    source_hash: &str,
    sig_hash: &str,
    contract_hash: &str,
    body_hash: &str,
    dep_env_hash: &str,
    is_no_trap: bool,
) -> String {
    let payload = format!(
        "{VERIFIER_VERSION_V2}\n{cvc5_version}\nrlimit={rlimit}\n{source_hash}\n{sig_hash}\n{contract_hash}\n{body_hash}\n{dep_env_hash}\nno_trap={is_no_trap}"
    );
    sha256_hex(payload.as_bytes())
}

pub fn load(cache_dir: &Path, key: &str) -> Option<CachedVerdict> {
    load_ext(cache_dir, key, "v1")
}

pub fn store(cache_dir: &Path, key: &str, entry: &CachedVerdict) -> Result<(), String> {
    store_ext(cache_dir, key, "v1", entry)
}

pub fn load_v2(cache_dir: &Path, key: &str) -> Option<CachedVerdict> {
    load_ext(cache_dir, key, "v2")
}

pub fn store_v2(cache_dir: &Path, key: &str, entry: &CachedVerdict) -> Result<(), String> {
    store_ext(cache_dir, key, "v2", entry)
}

fn load_ext(cache_dir: &Path, key: &str, ext: &str) -> Option<CachedVerdict> {
    let path = cache_dir.join(format!("{key}.{ext}"));
    let text = fs::read_to_string(path).ok()?;
    let mut is_no_trap: Option<bool> = None;
    let mut verdict: Option<String> = None;
    let mut proved = 0usize;
    let mut refuted = 0usize;
    let mut unknown = 0usize;
    let mut cex = String::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("no_trap=") {
            is_no_trap = match v {
                "true" => Some(true),
                "false" => Some(false),
                _ => return None,
            };
        } else if let Some(v) = line.strip_prefix("verdict=") {
            verdict = Some(v.to_owned());
        } else if let Some(v) = line.strip_prefix("proved=") {
            proved = v.parse::<usize>().ok()?;
        } else if let Some(v) = line.strip_prefix("refuted=") {
            refuted = v.parse::<usize>().ok()?;
        } else if let Some(v) = line.strip_prefix("unknown=") {
            unknown = v.parse::<usize>().ok()?;
        } else if let Some(v) = line.strip_prefix("cex=") {
            cex = v.to_owned();
        }
    }
    Some(CachedVerdict {
        is_no_trap: is_no_trap?,
        verdict: verdict?,
        proved,
        refuted,
        unknown,
        cex,
    })
}

fn store_ext(cache_dir: &Path, key: &str, ext: &str, entry: &CachedVerdict) -> Result<(), String> {
    fs::create_dir_all(cache_dir)
        .map_err(|e| format!("failed creating cache dir '{}': {e}", cache_dir.display()))?;
    let safe_cex = scrub_secret_text(&entry.cex).replace(['\n', '\r'], " ");
    let body = format!(
        "no_trap={}\nverdict={}\nproved={}\nrefuted={}\nunknown={}\ncex={safe_cex}\n",
        entry.is_no_trap, entry.verdict, entry.proved, entry.refuted, entry.unknown
    );
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = cache_dir.join(format!("{key}.{ext}.{}.{nanos}.tmp", std::process::id()));
    let dst = cache_dir.join(format!("{key}.{ext}"));
    fs::write(&tmp, body).map_err(|e| format!("failed writing cache temp file: {e}"))?;
    fs::rename(&tmp, &dst).map_err(|e| format!("failed renaming cache file: {e}"))?;
    Ok(())
}
