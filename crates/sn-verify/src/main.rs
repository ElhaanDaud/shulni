//! `sn-verify` CLI — Verify Lane V1 static checker and Verify Lane V2 Phase 1 `emit-smt2`.

use sn_verify::{
    VerifyConfig, emit_package_smt2, emit_source_smt2, verify_package, verify_source,
    write_smt2_report,
};
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        eprintln!(
            "usage: sn-verify <check <file.sn> | pkg-check <sn.toml> | emit-smt2 <file.sn|sn.toml> --out-dir <dir>> [--json] [--cache-dir <dir>] [--strict-no-trap] [--all]"
        );
        return ExitCode::from(2);
    }

    let cmd = args[0].as_str();
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut json = false;
    let mut all = false;
    let mut strict_no_trap = false;
    let mut cache_dir: Option<PathBuf> = None;
    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json = true,
            "--all" => all = true,
            "--strict-no-trap" => strict_no_trap = true,
            "--cache-dir" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: missing value for --cache-dir");
                    return ExitCode::from(2);
                };
                cache_dir = Some(PathBuf::from(val));
            }
            "--out-dir" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: missing value for --out-dir");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(val));
            }
            other if other.starts_with('-') => {
                eprintln!("error: unknown flag '{other}'");
                return ExitCode::from(2);
            }
            path => target = Some(PathBuf::from(path)),
        }
        i += 1;
    }

    let Some(target_path) = target else {
        eprintln!("error: missing input path");
        return ExitCode::from(2);
    };
    let config = VerifyConfig {
        cache_dir,
        strict_no_trap,
        ..VerifyConfig::default()
    };

    if cmd == "emit-smt2" {
        let Some(dir) = out_dir else {
            eprintln!("error: missing --out-dir <dir> for emit-smt2");
            return ExitCode::from(2);
        };
        let only_unknown = !all;
        let smt_res = if target_path.file_name() == Some(OsStr::new("sn.toml")) {
            emit_package_smt2(&target_path, config.profile, only_unknown)
        } else {
            match fs::read_to_string(&target_path) {
                Ok(src) => emit_source_smt2(
                    &target_path.display().to_string(),
                    &src,
                    config.profile,
                    only_unknown,
                ),
                Err(e) => {
                    eprintln!("error: read failed: {e}");
                    return ExitCode::from(2);
                }
            }
        };
        let report = match smt_res {
            Ok(r) => r,
            Err(diags) => {
                let msg = diags
                    .into_iter()
                    .map(|d| d.message)
                    .collect::<Vec<_>>()
                    .join("; ");
                eprintln!("error: {msg}");
                return ExitCode::from(2);
            }
        };
        if let Err(msg) = write_smt2_report(&report, &dir) {
            eprintln!("error: {msg}");
            return ExitCode::from(2);
        }
        if json {
            for obl in &report.obligations {
                println!("{}", obl.to_jsonl());
            }
        } else {
            println!(
                "emitted {} .smt2 obligation(s) to {} (skipped_secret_fns={}, skipped_unsupported={})",
                report.obligations.len(),
                dir.display(),
                report.skipped_secret_fns,
                report.skipped_unsupported_obligations
            );
        }
        return ExitCode::SUCCESS;
    }

    let report = match cmd {
        "check" => run_check(&target_path, &config),
        "pkg-check" => verify_package(&target_path, &config).map_err(|diags| {
            diags
                .into_iter()
                .map(|d| d.message)
                .collect::<Vec<_>>()
                .join("; ")
        }),
        other => {
            eprintln!("error: unknown subcommand '{other}'");
            return ExitCode::from(2);
        }
    };

    let report = match report {
        Ok(r) => r,
        Err(msg) => {
            eprintln!("error: {msg}");
            return ExitCode::from(2);
        }
    };

    for f in &report.functions {
        if json {
            println!("{}", f.to_jsonl());
        } else {
            let tag = if f.is_no_trap { " [no_trap]" } else { "" };
            println!(
                "{} {}{tag}: {} (proved={}, refuted={}, unknown={}, cache_hit={}){}",
                f.handle,
                f.name,
                f.verdict.as_str(),
                f.proved,
                f.refuted,
                f.unknown,
                f.cache_hit,
                if f.cex.is_empty() {
                    String::new()
                } else {
                    format!(" cex={}", f.cex)
                }
            );
        }
    }

    if report.has_refuted() || (config.strict_no_trap && report.has_strict_no_trap_failure()) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn run_check(path: &Path, config: &VerifyConfig) -> Result<sn_verify::ModuleVerifyReport, String> {
    let src = fs::read_to_string(path).map_err(|e| format!("read failed: {e}"))?;
    let label = path.display().to_string();
    verify_source(&label, &src, config).map_err(|diags| {
        diags
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
            .join("; ")
    })
}
