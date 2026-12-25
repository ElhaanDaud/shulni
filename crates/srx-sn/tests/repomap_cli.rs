//! CLI integration test for `srx-sn repo-map` on `stdlib/sharbh-core`.

use std::path::PathBuf;
use std::process::Command;

fn srx_sn_bin() -> &'static str {
    env!("CARGO_BIN_EXE_srx-sn")
}

#[test]
fn repo_map_cli_maps_sharbh_core_deterministically() -> Result<(), String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let sharbh_core = manifest_dir.join("../../stdlib/sharbh-core");

    let run1 = Command::new(srx_sn_bin())
        .args(["repo-map", "--max-tokens", "600"])
        .arg(&sharbh_core)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        run1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run1.stderr)
    );
    let run2 = Command::new(srx_sn_bin())
        .args(["repo-map", "--max-tokens", "600"])
        .arg(&sharbh_core)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(run2.status.success());
    assert_eq!(run1.stdout, run2.stdout);

    let text = String::from_utf8_lossy(&run1.stdout);
    assert!(text.contains("# shulni repo-map"));
    assert!(srx_sn::guide::estimate_token_count(&text) <= 600);

    let json_out = Command::new(srx_sn_bin())
        .args(["repo-map", "--json", "--max-tokens", "0"])
        .arg(&sharbh_core)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(json_out.status.success());
    let json = String::from_utf8_lossy(&json_out.stdout);
    assert!(json.contains("\"schema_version\":1"));
    assert!(json.contains("agent_new"));
    Ok(())
}
