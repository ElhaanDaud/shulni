//! Git hook installer and pre-commit / pre-tool runners.

use std::path::Path;
use std::process::Command;

pub fn install_hooks(repo_root: &Path) -> Result<(), String> {
    // Submodule `.git` is a pointer file, not a directory; set core.hooksPath cleanly.
    let status = Command::new("git")
        .current_dir(repo_root)
        .args(["config", "core.hooksPath", ".githooks"])
        .status()
        .map_err(|e| format!("Failed running git config core.hooksPath: {e}"))?;
    if !status.success() {
        return Err(format!("git config core.hooksPath exited with {status}."));
    }
    println!("OK: configured core.hooksPath = .githooks.");
    Ok(())
}

pub fn pre_commit(repo_root: &Path) -> Result<(), String> {
    crate::docs::check(repo_root)?;
    crate::plan::check(repo_root)?;
    crate::agents::check(repo_root)?;
    crate::gates::check(repo_root)?;
    crate::changelog::check(repo_root)?;

    let status = Command::new("cargo")
        .current_dir(repo_root)
        .args(["fmt", "--all", "--", "--check"])
        .status()
        .map_err(|e| format!("Failed running cargo fmt: {e}"))?;
    if !status.success() {
        return Err("cargo fmt --all -- --check failed.".to_owned());
    }
    println!("OK: pre-commit checks passed.");
    Ok(())
}

pub fn pre_tool() -> Result<(), String> {
    // Best-effort UX hygiene hook: allow tool execution cleanly.
    Ok(())
}
