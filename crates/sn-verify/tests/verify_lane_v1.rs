//! Integration tests for `Verify Lane V1` (`crates/sn-verify`).

use sn_verify::{VerifyConfig, VerifyVerdict, verify_package, verify_source};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Result<Self, String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "shulni-sn-verify-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn stdlib_sn_base_proves_math_arena_and_slab_obligations() -> Result<(), String> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/sn-base/sn.toml");
    let report = verify_package(&manifest, &VerifyConfig::default())
        .map_err(|diags| format!("pkg check failed: {diags:?}"))?;

    assert!(
        !report.has_refuted(),
        "unexpected refuted function in stdlib/sn-base: {:#?}",
        report
            .functions
            .iter()
            .filter(|f| f.verdict == VerifyVerdict::Refuted)
            .collect::<Vec<_>>()
    );

    for name in [
        "trap_mul_u64",
        "trap_div_u64",
        "trap_rem_u64",
        "arena_alloc_zeroed",
        "slab_acquire",
        "check_slot_gen",
        "slab_state_of",
        "slab_begin_drain",
        "slab_complete_drain",
        "slab_release_live",
    ] {
        let fn_rep = report
            .find_fn(name)
            .ok_or_else(|| format!("missing function '{name}' in stdlib/sn-base report"))?;
        assert_eq!(
            fn_rep.verdict,
            VerifyVerdict::Proved,
            "expected '{name}' to be proved, got {fn_rep:#?}"
        );
        assert!(
            fn_rep.proved > 0,
            "expected at least one proved obligation in '{name}', got {fn_rep:#?}"
        );
    }

    for needle in [
        "inline_buf_push",
        "inline_str_push_ascii",
        "inline_str_push_utf8",
    ] {
        let matches: Vec<_> = report
            .functions
            .iter()
            .filter(|f| f.name.contains(needle))
            .collect();
        for fn_rep in matches {
            assert_eq!(
                fn_rep.verdict,
                VerifyVerdict::Proved,
                "expected monomorphized '{}' to be proved, got {fn_rep:#?}",
                fn_rep.name
            );
            assert!(
                fn_rep.proved > 0,
                "expected at least one proved obligation in '{}', got {fn_rep:#?}",
                fn_rep.name
            );
        }
    }
    Ok(())
}

#[test]
fn all_four_stdlib_packages_verify_with_zero_false_refutations() -> Result<(), String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "../../stdlib/sn-base/sn.toml",
        "../../stdlib/sn-sys/sn.toml",
        "../../stdlib/prangri-core/sn.toml",
        "../../stdlib/sharbh-core/sn.toml",
    ] {
        let manifest = manifest_dir.join(rel);
        let report = verify_package(&manifest, &VerifyConfig::default())
            .map_err(|diags| format!("pkg check failed for {rel}: {diags:?}"))?;
        let refuted: Vec<_> = report
            .functions
            .iter()
            .filter(|f| f.verdict == VerifyVerdict::Refuted)
            .collect();
        assert!(
            refuted.is_empty(),
            "unexpected refuted functions in {rel}: {refuted:#?}"
        );
        if rel.contains("sn-sys") {
            let sweep = report
                .find_fn("reactor_sweep_stuck_drains")
                .ok_or("missing reactor_sweep_stuck_drains in stdlib/sn-sys")?;
            assert_eq!(
                sweep.verdict,
                VerifyVerdict::Proved,
                "expected reactor_sweep_stuck_drains proved, got {sweep:#?}"
            );
            assert!(
                sweep.proved > 0,
                "expected proved obligations in reactor_sweep_stuck_drains, got {sweep:#?}"
            );
        }
    }
    Ok(())
}

#[test]
fn contracts_requires_ensures_div_shift_and_arena_bounds() -> Result<(), String> {
    let src = "\
pub struct MiniArena {
    cursor: U32,
    buf: [U8; 256],
}

pub fn doubled(x: U32) -> U32 ! {} requires x >= 1 && x <= 100 ensures result >= 2 && result <= 200 {
    x + x
}

pub fn safe_div_shift(a: U64, b: U64, s: U64) -> U64 ! {} requires b != 0 && s < 64 {
    (a / b) >> s
}

pub fn arena_peek(a: &MiniArena, idx: U32) -> U8 ! {} requires a.cursor <= 256 && idx < a.cursor {
    a.buf[idx]
}
";
    let report = verify_source("contracts.sn", src, &VerifyConfig::default())
        .map_err(|diags| format!("check failed: {diags:?}"))?;
    for name in ["doubled", "safe_div_shift", "arena_peek"] {
        let fn_rep = report
            .find_fn(name)
            .ok_or_else(|| format!("missing '{name}'"))?;
        assert_eq!(
            fn_rep.verdict,
            VerifyVerdict::Proved,
            "expected '{name}' proved, got {fn_rep:#?}"
        );
    }
    Ok(())
}

#[test]
fn bounded_falsifier_refutes_bounds_div_and_ensures_with_scrubbed_cex() -> Result<(), String> {
    let src = "\
pub fn bad_index(a: [U64; 4], i: U64) -> U64 ! {} requires i <= 4 {
    a[i]
}

pub fn bad_div(a: U64, b: U64) -> U64 ! {} {
    a / b
}

pub fn bad_ensures(x: U64) -> U64 ! {} requires x <= 10 ensures result > 10 {
    x
}
";
    let report = verify_source("bad.sn", src, &VerifyConfig::default())
        .map_err(|diags| format!("check failed: {diags:?}"))?;

    let bi = report.find_fn("bad_index").ok_or("missing bad_index")?;
    assert_eq!(bi.verdict, VerifyVerdict::Refuted, "got {bi:#?}");
    assert!(bi.cex.contains("index=4"), "expected index=4 in {}", bi.cex);

    let bd = report.find_fn("bad_div").ok_or("missing bad_div")?;
    assert_eq!(bd.verdict, VerifyVerdict::Refuted, "got {bd:#?}");
    assert!(bd.cex.contains("b=0"), "expected b=0 in {}", bd.cex);

    let be = report.find_fn("bad_ensures").ok_or("missing bad_ensures")?;
    assert_eq!(be.verdict, VerifyVerdict::Refuted, "got {be:#?}");
    assert!(
        !be.cex.is_empty() && !be.cex.contains("/Users/"),
        "unexpected cex: {}",
        be.cex
    );
    Ok(())
}

#[test]
fn sn_inv_01_marks_crypto_leaf_and_secret_unsupported() -> Result<(), String> {
    let src = "\
@crypto_leaf
pub fn leaf_op(x: U64) -> U64 ! {} {
    x
}

pub fn touch_secret(k: Secret<Bytes>) -> U64 ! {} {
    0
}
";
    let report = verify_source("sec.sn", src, &VerifyConfig::default())
        .map_err(|diags| format!("check failed: {diags:?}"))?;
    let leaf = report.find_fn("leaf_op").ok_or("missing leaf_op")?;
    assert_eq!(leaf.verdict, VerifyVerdict::Unsupported);
    let sec = report
        .find_fn("touch_secret")
        .ok_or("missing touch_secret")?;
    assert_eq!(sec.verdict, VerifyVerdict::Unsupported);
    Ok(())
}

#[test]
fn opaque_callee_reports_unknown_not_proved() -> Result<(), String> {
    let src = "\
fn mystery(x: U64) -> U64 {
    x + 1
}

pub fn uses_mystery(x: U64) -> U64 ! {} ensures result > 0 {
    mystery(x)
}
";
    let report = verify_source("unknown.sn", src, &VerifyConfig::default())
        .map_err(|diags| format!("check failed: {diags:?}"))?;
    let fn_rep = report
        .find_fn("uses_mystery")
        .ok_or("missing uses_mystery")?;
    assert_eq!(fn_rep.verdict, VerifyVerdict::Unknown, "got {fn_rep:#?}");
    Ok(())
}

#[test]
fn provenance_cache_hits_and_invalidates_on_body_change() -> Result<(), String> {
    let tmp = TempDir::new("cache")?;
    let cfg = VerifyConfig {
        cache_dir: Some(tmp.path.clone()),
        ..VerifyConfig::default()
    };
    let src_v1 =
        "pub fn safe_id(x: U32) -> U32 ! {} requires x <= 10 ensures result <= 10 {\n    x\n}\n";
    let src_v2 = "pub fn safe_id(x: U32) -> U32 ! {} requires x <= 10 ensures result <= 10 {\n    x + 1\n}\n";

    let r1 = verify_source("c.sn", src_v1, &cfg).map_err(|d| format!("{d:?}"))?;
    assert!(!r1.functions[0].cache_hit);
    assert_eq!(r1.functions[0].verdict, VerifyVerdict::Proved);

    let r2 = verify_source("c.sn", src_v1, &cfg).map_err(|d| format!("{d:?}"))?;
    assert!(r2.functions[0].cache_hit);
    assert_eq!(r2.functions[0].verdict, VerifyVerdict::Proved);

    let r3 = verify_source("c.sn", src_v2, &cfg).map_err(|d| format!("{d:?}"))?;
    assert!(!r3.functions[0].cache_hit);
    assert_eq!(r3.functions[0].verdict, VerifyVerdict::Refuted);
    Ok(())
}

#[test]
fn cli_binary_check_and_pkg_check_jsonl_roundtrip() -> Result<(), String> {
    let bin = env!("CARGO_BIN_EXE_sn-verify");
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/sn-base/sn.toml");
    let out = Command::new(bin)
        .args(["pkg-check"])
        .arg(&manifest)
        .arg("--json")
        .output()
        .map_err(|e| format!("failed running sn-verify: {e}"))?;
    assert!(
        out.status.success(),
        "expected exit 0 for stdlib/sn-base: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"verdict\":\"proved\""), "got: {stdout}");
    assert!(stdout.contains("\"fn\""), "got: {stdout}");
    assert!(
        !stdout.contains("/Users/"),
        "host path leaked in JSONL: {stdout}"
    );

    let tmp = TempDir::new("cli")?;
    let bad = tmp.path.join("bad.sn");
    fs::write(
        &bad,
        "pub fn boom(a: U64, b: U64) -> U64 ! {} {\n    a / b\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let out_bad = Command::new(bin)
        .args(["check"])
        .arg(&bad)
        .arg("--json")
        .output()
        .map_err(|e| format!("failed running sn-verify check: {e}"))?;
    assert_eq!(out_bad.status.code(), Some(1));
    let bad_stdout = String::from_utf8_lossy(&out_bad.stdout);
    assert!(
        bad_stdout.contains("\"verdict\":\"refuted\""),
        "got: {bad_stdout}"
    );
    Ok(())
}

#[test]
fn seam_requires_else_early_return_proves_body_skips_ensures_and_refutes_bad_fallback()
-> Result<(), String> {
    let src = "\
pub fn safe_div(a: U64, b: U64) -> Option<U64> ! {} requires b != 0 else None {
    Some(a / b)
}

pub fn guard_skips_ensures(x: U32) -> U32 ! {} requires x > 0 else 0 ensures result >= 1 {
    x
}

pub fn bad_fallback_bounds(a: [U64; 4], i: U64) -> U64 ! {} requires i < 4 else a[i] {
    a[i]
}
";
    let report = verify_source("seam_guards.sn", src, &VerifyConfig::default())
        .map_err(|diags| format!("check failed: {diags:?}"))?;

    let sd = report.find_fn("safe_div").ok_or("missing safe_div")?;
    assert_eq!(sd.verdict, VerifyVerdict::Proved, "got {sd:#?}");
    assert!(sd.proved > 0, "expected proved division in {sd:#?}");

    let gse = report
        .find_fn("guard_skips_ensures")
        .ok_or("missing guard_skips_ensures")?;
    assert_eq!(gse.verdict, VerifyVerdict::Proved, "got {gse:#?}");

    let bfb = report
        .find_fn("bad_fallback_bounds")
        .ok_or("missing bad_fallback_bounds")?;
    assert_eq!(bfb.verdict, VerifyVerdict::Refuted, "got {bfb:#?}");
    assert!(
        bfb.cex.contains("index=4"),
        "expected index=4 in {}",
        bfb.cex
    );
    Ok(())
}

#[test]
fn interprocedural_ensures_and_ok_return_summaries() -> Result<(), String> {
    let src = "\
fn clamp_idx(i: U32) -> U32 ! {} ensures result < 4 {
    if i >= 4 {
        return 3
    }
    i
}

pub fn read_clamped(a: [U64; 4], i: U32) -> U64 ! {} {
    let k = clamp_idx(i)
    a[k]
}

fn guarded_helper(x: U32) -> U32 ! {} requires x < 4 ensures result < 4 {
    x
}

pub fn call_guarded_unproved(a: [U64; 4], i: U32) -> U64 ! {} {
    let k = guarded_helper(i)
    a[k]
}
";
    let report = verify_source("interproc.sn", src, &VerifyConfig::default())
        .map_err(|diags| format!("check failed: {diags:?}"))?;

    for name in ["clamp_idx", "read_clamped"] {
        let rep = report
            .find_fn(name)
            .ok_or_else(|| format!("missing {name}"))?;
        assert_eq!(rep.verdict, VerifyVerdict::Proved, "got {rep:#?}");
        assert!(rep.proved > 0, "expected proved obligations in {rep:#?}");
    }

    let cgu = report
        .find_fn("call_guarded_unproved")
        .ok_or("missing call_guarded_unproved")?;
    assert_eq!(
        cgu.verdict,
        VerifyVerdict::Unknown,
        "must not trust callee ensures without proving plain requires; got {cgu:#?}"
    );
    Ok(())
}
