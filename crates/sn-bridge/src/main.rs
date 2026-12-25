//! `sn-bridge` CLI for inspecting, validating, and emitting `FoundationBridge` seams.

use sn_bridge::codegen;
use sn_bridge::schema;
use std::path::PathBuf;
use std::process::ExitCode;

fn print_usage() {
    println!("Usage: sn-bridge <list|list-ade|check|emit|verify-abi> [args]");
    println!("  list                                 Print canonical FoundationBridge seams");
    println!("  list-ade                             Print Sharbh ADE rollback switches");
    println!("  check                                Validate all seams against granularity rules");
    println!("  emit --seam <name|all> --out-dir <d> Emit .sn, abi/<seam>.h, and *_host.rs");
    println!(
        "  verify-abi                           Print pinned SRX_ABI_VERSION and struct sizes"
    );
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Err("Missing subcommand.".to_owned());
    };
    match cmd {
        "--version" | "-V" => {
            println!("sn-bridge {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "--help" | "-h" | "help" => {
            print_usage();
            Ok(())
        }
        "list" => {
            for s in schema::canonical_seams() {
                println!(
                    "{}\t{}\t{}\t{}",
                    s.seam_name,
                    s.kind.env_key(),
                    s.handle_type,
                    s.ops.len()
                );
            }
            Ok(())
        }
        "list-ade" => {
            for c in schema::AdeCrate::ALL {
                println!(
                    "{}\t{}\t{}\t{}",
                    c.slug(),
                    c.crate_label(),
                    c.track().label(),
                    c.env_key()
                );
            }
            Ok(())
        }
        "check" => {
            let seams = schema::canonical_seams();
            let mut all_errs = Vec::new();
            for s in &seams {
                if let Err(errs) = schema::validate_seam_spec(s) {
                    all_errs.extend(errs);
                }
            }
            if !all_errs.is_empty() {
                return Err(all_errs.join("\n"));
            }
            println!(
                "OK: {} FoundationBridge seams validated (SRX_ABI_VERSION={}).",
                seams.len(),
                schema::SRX_ABI_VERSION
            );
            Ok(())
        }
        "verify-abi" => {
            println!("SRX_ABI_VERSION={}", schema::SRX_ABI_VERSION);
            for s in schema::canonical_seams() {
                for st in &s.structs {
                    let layout = st.layout();
                    println!(
                        "{}::{} size={} align={}",
                        s.seam_name, st.name, layout.size, layout.align
                    );
                }
            }
            Ok(())
        }
        "emit" => {
            let mut seam_sel = "all".to_owned();
            let mut out_dir: Option<PathBuf> = None;
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--seam" => {
                        i += 1;
                        let Some(v) = args.get(i) else {
                            return Err("Missing value for --seam.".to_owned());
                        };
                        seam_sel = v.clone();
                    }
                    "--out-dir" => {
                        i += 1;
                        let Some(v) = args.get(i) else {
                            return Err("Missing value for --out-dir.".to_owned());
                        };
                        out_dir = Some(PathBuf::from(v));
                    }
                    other => return Err(format!("Unknown emit argument '{other}'.")),
                }
                i += 1;
            }
            let Some(out_dir) = out_dir else {
                return Err("emit requires --out-dir <dir>.".to_owned());
            };
            let seams = schema::canonical_seams();
            let mut emitted_count = 0usize;
            for s in &seams {
                if seam_sel != "all" && s.seam_name != seam_sel {
                    continue;
                }
                let emitted = codegen::emit_seam(s).map_err(|e| e.join("\n"))?;
                codegen::write_emitted_seam(&emitted, &out_dir)?;
                emitted_count += 1;
            }
            if emitted_count == 0 {
                return Err(format!("Unknown seam '{seam_sel}'."));
            }
            println!(
                "OK: emitted {emitted_count} FoundationBridge seam(s) into '{}'.",
                out_dir.display()
            );
            Ok(())
        }
        other => Err(format!("Unknown subcommand '{other}'.")),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("ERROR: {msg}");
            ExitCode::FAILURE
        }
    }
}
