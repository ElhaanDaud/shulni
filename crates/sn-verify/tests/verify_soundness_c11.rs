//! Differential soundness tests invoking [`sn_verify::run_differential_soundness`].

use sn_verify::{SoundnessConfig, run_differential_soundness};
use std::process::Command;

#[test]
fn differential_soundness_500_programs_against_c11_ubsan() -> Result<(), String> {
    let rep = run_differential_soundness(&SoundnessConfig::default())?;
    assert_eq!(rep.total_programs, 500);
    assert!(
        rep.proved_programs >= 370,
        "expected >= 370 proved cases, got {}",
        rep.proved_programs
    );
    assert!(rep.buggy_programs > 0);
    assert_eq!(rep.disagreements, 0);
    if rep.c11_batches > 0 {
        assert_eq!(rep.c11_executed_fns, rep.proved_programs);
    }
    Ok(())
}

#[test]
fn cli_soundness_subcommand_json_and_summary() -> Result<(), String> {
    let bin = env!("CARGO_BIN_EXE_sn-verify");
    let out_json = Command::new(bin)
        .args(["soundness", "--count", "64", "--no-solver", "--json"])
        .output()
        .map_err(|e| format!("failed spawning sn-verify soundness --json: {e}"))?;
    assert_eq!(
        out_json.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out_json.stderr)
    );
    let stdout_json = String::from_utf8_lossy(&out_json.stdout);
    assert!(
        stdout_json.contains("\"total_programs\":64"),
        "got: {stdout_json}"
    );
    assert!(
        stdout_json.contains("\"disagreements\":0"),
        "got: {stdout_json}"
    );

    let out_text = Command::new(bin)
        .args(["soundness", "--count", "32", "--no-solver"])
        .output()
        .map_err(|e| format!("failed spawning sn-verify soundness: {e}"))?;
    assert_eq!(
        out_text.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out_text.stderr)
    );
    let stdout_text = String::from_utf8_lossy(&out_text.stdout);
    assert!(
        stdout_text.contains("soundness: total_programs=32"),
        "got: {stdout_text}"
    );
    assert!(
        stdout_text.contains("disagreements=0"),
        "got: {stdout_text}"
    );
    Ok(())
}
