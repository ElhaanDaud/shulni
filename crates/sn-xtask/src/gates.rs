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

    println!(
        "OK: gates check passed ({primary} primary + {pqc} PQC gates, {tc_count} toolchains, {task_count} G2 tasks)."
    );
    Ok(())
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
