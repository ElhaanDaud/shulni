//! Validates `.srx/gates.yaml`, `.srx/c11-toolchains.yaml`, and `bench/llm/tasks.yaml`.

use std::fs;
use std::path::Path;

const EXPECTED_PRIMARY_GATES: usize = 18;
const EXPECTED_PQC_SUBGATES: usize = 7;
const EXPECTED_TOOLCHAINS: usize = 6;
const EXPECTED_G2_TASKS: usize = 30;
const VALID_STATUSES: &[&str] = &["planned", "scaffold", "harness_ready", "pass", "blocked"];

pub fn check(repo_root: &Path) -> Result<(), String> {
    let gates_raw = fs::read_to_string(repo_root.join(".srx/gates.yaml"))
        .map_err(|e| format!("Failed reading .srx/gates.yaml: {e}"))?;
    let (primary, pqc, bad_statuses, missing_evidence) = inspect_gates(&gates_raw, repo_root);
    if primary != EXPECTED_PRIMARY_GATES || pqc != EXPECTED_PQC_SUBGATES {
        return Err(format!(
            ".srx/gates.yaml expected {EXPECTED_PRIMARY_GATES} primary + {EXPECTED_PQC_SUBGATES} PQC sub-gates, got {primary} + {pqc}."
        ));
    }
    if !bad_statuses.is_empty() {
        return Err(format!(
            ".srx/gates.yaml has invalid status value(s): {}",
            bad_statuses.join(", ")
        ));
    }
    if !missing_evidence.is_empty() {
        return Err(format!(
            ".srx/gates.yaml references missing local evidence path(s): {}",
            missing_evidence.join(", ")
        ));
    }

    let tc_raw = fs::read_to_string(repo_root.join(".srx/c11-toolchains.yaml"))
        .map_err(|e| format!("Failed reading .srx/c11-toolchains.yaml: {e}"))?;
    let tc_count = tc_raw
        .lines()
        .filter(|l| l.trim_start().starts_with("- target:"))
        .count();
    if tc_count != EXPECTED_TOOLCHAINS {
        return Err(format!(
            ".srx/c11-toolchains.yaml expected {EXPECTED_TOOLCHAINS} targets, got {tc_count}."
        ));
    }

    let tasks_raw = fs::read_to_string(repo_root.join("crates/srx-sn/bench/llm/tasks.yaml"))
        .map_err(|e| format!("Failed reading crates/srx-sn/bench/llm/tasks.yaml: {e}"))?;
    let task_count = tasks_raw
        .lines()
        .filter(|l| {
            l.trim_start().starts_with("- id: \"T") || l.trim_start().starts_with("- id: T")
        })
        .count();
    if task_count != EXPECTED_G2_TASKS {
        return Err(format!(
            "crates/srx-sn/bench/llm/tasks.yaml expected {EXPECTED_G2_TASKS} G2 tasks, got {task_count}."
        ));
    }

    check_zero_entitlement_boundary(repo_root)?;

    println!(
        "OK: gates check passed ({primary} primary + {pqc} PQC gates, {tc_count} toolchains, {task_count} G2 tasks, zero-entitlement boundary)."
    );
    Ok(())
}

const MAX_WALK_DEPTH: usize = 64;

const PROHIBITED_ENTITLEMENT_TOKENS: &[&str] = &[
    "sharbh-enterprise",
    "check_entitlement",
    "license_expiry",
    "license_key_expired",
    "LicenseEnforcer",
    "MeterUsage",
    "RegisterUsage",
];

pub fn check_zero_entitlement_boundary(repo_root: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    let root_manifest = repo_root.join("Cargo.toml");
    if root_manifest.is_file()
        && let Ok(text) = fs::read_to_string(&root_manifest)
        && text.contains("sharbh-enterprise")
    {
        errors.push("Prohibited reference to 'sharbh-enterprise' in Cargo.toml.".to_owned());
    }

    let crates_dir = repo_root.join("crates");
    if crates_dir.is_dir() {
        for manifest in read_crate_manifests(&crates_dir) {
            if let Ok(text) = fs::read_to_string(&manifest)
                && text.contains("sharbh-enterprise")
            {
                let rel = manifest
                    .strip_prefix(repo_root)
                    .unwrap_or(&manifest)
                    .display();
                errors.push(format!(
                    "Prohibited reference to 'sharbh-enterprise' in {rel}."
                ));
            }
        }
        walk_zero_entitlement_rs(repo_root, &crates_dir, 0, &mut errors);
    }

    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    Ok(())
}

fn read_crate_manifests(crates_dir: &Path) -> Vec<std::path::PathBuf> {
    let mut manifests = Vec::new();
    let Ok(entries) = fs::read_dir(crates_dir) else {
        return manifests;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let manifest = path.join("Cargo.toml");
            if manifest.is_file() {
                manifests.push(manifest);
            }
        }
    }
    manifests.sort();
    manifests
}

fn walk_zero_entitlement_rs(repo_root: &Path, dir: &Path, depth: usize, errors: &mut Vec<String>) {
    if depth > MAX_WALK_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    let self_validator = repo_root.join("crates/sn-xtask/src/gates.rs");
    let crates_dir = repo_root.join("crates");

    for path in paths {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some("target") {
                continue;
            }
            walk_zero_entitlement_rs(repo_root, &path, depth + 1, errors);
            continue;
        }
        if !meta.is_file() || path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        if path == self_validator {
            continue;
        }
        let Ok(rel) = path.strip_prefix(&crates_dir) else {
            continue;
        };
        if !rel.components().any(|c| c.as_os_str() == "src") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for token in PROHIBITED_ENTITLEMENT_TOKENS {
            if text.contains(token) {
                let display = path.strip_prefix(repo_root).unwrap_or(&path).display();
                errors.push(format!(
                    "Prohibited commercial entitlement token '{token}' in {display}."
                ));
            }
        }
    }
}

fn inspect_gates(raw: &str, repo_root: &Path) -> (usize, usize, Vec<String>, Vec<String>) {
    let mut section = "";
    let mut primary = 0usize;
    let mut pqc = 0usize;
    let mut bad_statuses = Vec::new();
    let mut missing_evidence = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == "gates:" {
            section = "primary";
            continue;
        }
        if trimmed == "pqc_subgates:" {
            section = "pqc";
            continue;
        }
        if trimmed.starts_with("- id:") {
            if section == "primary" {
                primary += 1;
            } else if section == "pqc" {
                pqc += 1;
            }
        } else if let Some(val) = trimmed.strip_prefix("status:") {
            let st = val.trim().trim_matches('"').trim_matches('\'');
            if !VALID_STATUSES.contains(&st) {
                bad_statuses.push(st.to_owned());
            }
        } else if let Some(val) = trimmed.strip_prefix("evidence:") {
            let ev = val.trim().trim_matches('"').trim_matches('\'');
            if !ev.starts_with("http://") && !ev.starts_with("https://") {
                let rel = ev.split(" (").next().unwrap_or(ev).trim();
                if !rel.is_empty() && !repo_root.join(rel).exists() {
                    missing_evidence.push(rel.to_owned());
                }
            }
        }
    }
    (primary, pqc, bad_statuses, missing_evidence)
}

#[cfg(test)]
mod zero_entitlement_tests {
    use super::check_zero_entitlement_boundary;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn enforces_zero_entitlement_boundary() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!(
            "sn-ze-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        let clean_src = dir.join("crates/sn-clean/src");
        let self_src = dir.join("crates/sn-xtask/src");
        fs::create_dir_all(&clean_src)?;
        fs::create_dir_all(&self_src)?;
        fs::write(dir.join("Cargo.toml"), "[workspace]\nmembers = []\n")?;
        fs::write(
            dir.join("crates/sn-clean/Cargo.toml"),
            "[package]\nname = \"sn-clean\"\n",
        )?;
        fs::write(clean_src.join("lib.rs"), "pub fn ok() -> bool { true }\n")?;
        fs::write(
            self_src.join("gates.rs"),
            "const X: &str = \"sharbh-enterprise check_entitlement MeterUsage\";\n",
        )?;

        assert!(check_zero_entitlement_boundary(&dir).is_ok());

        let foo_src = dir.join("crates/sn-foo/src");
        fs::create_dir_all(&foo_src)?;
        fs::write(
            dir.join("crates/sn-foo/Cargo.toml"),
            "[dependencies]\nsharbh-enterprise = \"0.1\"\n",
        )?;
        fs::write(
            foo_src.join("lib.rs"),
            "pub fn check_entitlement() {}\npub struct MeterUsage;\n",
        )?;

        let err = match check_zero_entitlement_boundary(&dir) {
            Ok(()) => return Err("expected zero-entitlement check to fail".into()),
            Err(e) => e,
        };
        assert_eq!(err.lines().count(), 3, "unexpected errors:\n{err}");

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
