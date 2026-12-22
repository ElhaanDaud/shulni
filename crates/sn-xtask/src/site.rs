//! Delegates static website verification to standalone `crates/sn-site`.

use std::path::Path;
use std::process::Command;

pub fn check(repo_root: &Path) -> Result<(), String> {
    let status = Command::new("cargo")
        .current_dir(repo_root)
        .args([
            "run",
            "--release",
            "--manifest-path",
            "crates/sn-site/Cargo.toml",
            "--",
            "check",
            "--repo",
            ".",
            "--verify-target",
            "website",
            "--verify-target",
            "gh-pages",
        ])
        .status()
        .map_err(|e| format!("Failed invoking sn-site: {e}"))?;
    if !status.success() {
        return Err(format!("sn-site check exited with {status}."));
    }
    Ok(())
}
