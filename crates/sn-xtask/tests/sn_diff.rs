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
            "shulni-sn-diff-test-{tag}-{}-{nanos}",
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

fn run_sn_diff(
    baseline: &PathBuf,
    candidate: &PathBuf,
    target: &str,
    extra: &[&str],
) -> Result<(bool, String), String> {
    let bin = env!("CARGO_BIN_EXE_sn-xtask");
    let mut cmd = Command::new(bin);
    cmd.args(["sn-diff", "--baseline"])
        .arg(baseline)
        .arg("--candidate")
        .arg(candidate)
        .args(["--fn", target, "--json"]);
    for a in extra {
        cmd.arg(a);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("failed spawning sn-xtask sn-diff: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok((out.status.success(), stdout))
}

#[test]
fn sn_diff_equiv_sampled_scalar_array_and_struct() -> Result<(), String> {
    let tmp = TempDir::new("equiv")?;

    // 1. Scalar optimization.
    let base_s = tmp.path.join("base_s.sn");
    let cand_s = tmp.path.join("cand_s.sn");
    fs::write(&base_s, "pub fn dbl(x: U8) -> U16 ! {} {\n    x + x\n}\n")
        .map_err(|e| e.to_string())?;
    fs::write(&cand_s, "pub fn dbl(x: U8) -> U16 ! {} {\n    x * 2\n}\n")
        .map_err(|e| e.to_string())?;
    let (ok, json) = run_sn_diff(&base_s, &cand_s, "@fn:0", &["--samples", "500"])?;
    assert!(ok, "expected equiv_sampled for scalar: {json}");
    assert!(
        json.contains("\"verdict\":\"equiv_sampled\""),
        "got: {json}"
    );

    // 2. Fixed array `[U64; 4]`.
    let base_a = tmp.path.join("base_a.sn");
    let cand_a = tmp.path.join("cand_a.sn");
    fs::write(
        &base_a,
        "pub fn sum4(a: [U64; 4]) -> U64 ! {} {\n    (a[0] + a[1]) + (a[2] + a[3])\n}\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        &cand_a,
        "pub fn sum4(a: [U64; 4]) -> U64 ! {} {\n    ((a[0] + a[2]) + a[1]) + a[3]\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let (ok, json) = run_sn_diff(&base_a, &cand_a, "@fn:0", &["--samples", "200"])?;
    assert!(ok, "expected equiv_sampled for array: {json}");
    assert!(
        json.contains("\"verdict\":\"equiv_sampled\""),
        "got: {json}"
    );

    // 3. Plain struct value type (field-by-field comparison, no memcmp).
    let base_st = tmp.path.join("base_st.sn");
    let cand_st = tmp.path.join("cand_st.sn");
    let s_base = "\
pub struct Pair {
    hi: U32,
    lo: U8,
}
pub fn swap_lo(p: Pair) -> Pair ! {} {
    Pair { hi: p.hi, lo: p.lo ^ 0 }
}
";
    let s_cand = "\
pub struct Pair {
    hi: U32,
    lo: U8,
}
pub fn swap_lo(p: Pair) -> Pair ! {} {
    p
}
";
    fs::write(&base_st, s_base).map_err(|e| e.to_string())?;
    fs::write(&cand_st, s_cand).map_err(|e| e.to_string())?;
    let (ok, json) = run_sn_diff(&base_st, &cand_st, "swap_lo", &["--samples", "200"])?;
    assert!(ok, "expected equiv_sampled for struct: {json}");
    assert!(
        json.contains("\"verdict\":\"equiv_sampled\""),
        "got: {json}"
    );
    Ok(())
}

#[test]
fn sn_diff_refuted_on_spec_gaming_and_ensures_trap() -> Result<(), String> {
    let tmp = TempDir::new("refuted")?;

    // 1. Spec gaming (`return 0`).
    let base = tmp.path.join("base.sn");
    let cand = tmp.path.join("cand.sn");
    fs::write(&base, "pub fn inc(x: U8) -> U16 ! {} {\n    x + 1\n}\n")
        .map_err(|e| e.to_string())?;
    fs::write(&cand, "pub fn inc(x: U8) -> U16 ! {} {\n    0\n}\n").map_err(|e| e.to_string())?;
    let (ok, json) = run_sn_diff(&base, &cand, "@fn:0", &["--samples", "200"])?;
    assert!(!ok, "expected refuted exit code: {json}");
    assert!(json.contains("\"verdict\":\"refuted\""), "got: {json}");
    assert!(json.contains("inputs=("), "got: {json}");
    assert!(!json.contains('\n'), "expected single-line JSONL: {json}");
    assert!(
        !json.contains(&tmp.path.display().to_string()),
        "host path leaked in JSONL: {json}"
    );

    // 2. Candidate `ensures` trap under `--contracts=trap`.
    let base_t = tmp.path.join("base_t.sn");
    let cand_t = tmp.path.join("cand_t.sn");
    fs::write(
        &base_t,
        "pub fn grow(x: U8) -> U16 ! {} ensures result > x {\n    x + 1\n}\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        &cand_t,
        "pub fn grow(x: U8) -> U16 ! {} ensures result > x {\n    x\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let (ok, json) = run_sn_diff(&base_t, &cand_t, "@fn:0", &["--samples", "200"])?;
    assert!(!ok, "expected refuted on ensures trap: {json}");
    assert!(json.contains("\"verdict\":\"refuted\""), "got: {json}");
    assert!(json.contains("trap="), "got: {json}");
    Ok(())
}

#[test]
fn sn_diff_requires_filtering_and_inconclusive_on_narrow_domain() -> Result<(), String> {
    let tmp = TempDir::new("requires")?;

    // Boundary vectors (0, 1, 2, 254, 255) fall outside `x > 10 && x < 200` and must skip cleanly.
    let base = tmp.path.join("base_req.sn");
    let cand = tmp.path.join("cand_req.sn");
    fs::write(
        &base,
        "pub fn half_up(x: U8) -> U8 ! {} requires x > 10 && x < 200 {\n    (x + 1) / 2\n}\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        &cand,
        "pub fn half_up(x: U8) -> U8 ! {} requires x > 10 && x < 200 {\n    (x + 1) >> 1\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let (ok, json) = run_sn_diff(&base, &cand, "@fn:0", &["--samples", "500"])?;
    assert!(ok, "expected equiv_sampled with filtered requires: {json}");
    assert!(
        json.contains("\"verdict\":\"equiv_sampled\""),
        "got: {json}"
    );

    // Impossible precondition produces 0 valid samples -> `inconclusive`.
    let base_i = tmp.path.join("base_imp.sn");
    let cand_i = tmp.path.join("cand_imp.sn");
    fs::write(
        &base_i,
        "pub fn dead(x: U8) -> U8 ! {} requires x == 42 && x == 43 {\n    x\n}\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        &cand_i,
        "pub fn dead(x: U8) -> U8 ! {} requires x == 42 && x == 43 {\n    x\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let (ok, json) = run_sn_diff(&base_i, &cand_i, "@fn:0", &["--samples", "200"])?;
    assert!(!ok);
    assert!(json.contains("\"verdict\":\"inconclusive\""), "got: {json}");
    Ok(())
}

#[test]
fn sn_diff_unsupported_private_effectful_and_secret() -> Result<(), String> {
    let tmp = TempDir::new("unsupported")?;
    let cases = [
        ("priv.sn", "fn helper(x: U64) -> U64 ! {} {\n    x\n}\n"),
        (
            "eff.sn",
            "extern fn ping() -> U64 ! {Io}\npub fn call_io(x: U64) -> U64 ! {Io} {\n    ping() + x\n}\n",
        ),
        (
            "sec.sn",
            "pub fn touch_secret(k: Secret<Bytes>) -> U64 ! {} {\n    0\n}\n",
        ),
    ];
    for (name, src) in cases {
        let p = tmp.path.join(name);
        fs::write(&p, src).map_err(|e| e.to_string())?;
        let (ok, json) = run_sn_diff(&p, &p, "@fn:0", &["--samples", "100"])?;
        assert!(!ok, "{name}: expected unsupported exit");
        assert!(
            json.contains("\"verdict\":\"unsupported\""),
            "{name}: got {json}"
        );
    }
    Ok(())
}

#[test]
fn sn_diff_timeout_returns_inconclusive() -> Result<(), String> {
    let tmp = TempDir::new("timeout")?;
    let base = tmp.path.join("base_loop.sn");
    let cand = tmp.path.join("cand_loop.sn");
    fs::write(&base, "pub fn spin(x: U8) -> U8 ! {} {\n    x\n}\n").map_err(|e| e.to_string())?;
    fs::write(
        &cand,
        "pub fn spin(x: U8) -> U8 ! {} {\n    while x >= 0 {\n        let y = x\n    }\n    x\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let (ok, json) = run_sn_diff(
        &base,
        &cand,
        "@fn:0",
        &["--samples", "200", "--timeout-ms", "300"],
    )?;
    assert!(!ok, "expected inconclusive on timeout: {json}");
    assert!(json.contains("\"verdict\":\"inconclusive\""), "got: {json}");
    assert!(json.contains("timeout"), "got: {json}");
    Ok(())
}
