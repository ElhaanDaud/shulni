//! `sn-lsp` stdio binary entry point.

use sn_lsp::LspServer;
use srx_sn::ir::TargetProfile;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

fn print_usage() {
    println!("Usage: sn-lsp [--profile <host|rp2350>] [--depot <dir>] [--version] [--help]");
}

fn run() -> Result<u8, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut profile = TargetProfile::HostOsSlab;
    let mut depot_dir: Option<PathBuf> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--version" | "-V" => {
                println!("sn-lsp {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(0);
            }
            "--profile" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err("--profile requires 'host' or 'rp2350'.".to_owned());
                };
                profile = match val.as_str() {
                    "host" | "HostOsSlab" => TargetProfile::HostOsSlab,
                    "rp2350" | "mcu" | "McuStaticVault" | "McuRp2350" => {
                        TargetProfile::McuStaticVault
                    }
                    other => {
                        return Err(format!(
                            "Unknown profile '{other}'. Expected 'host' or 'rp2350'."
                        ));
                    }
                };
            }
            "--depot" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err("--depot requires a directory path.".to_owned());
                };
                depot_dir = Some(PathBuf::from(val));
            }
            other if other.starts_with("--depot=") => {
                let val = other.trim_start_matches("--depot=");
                if val.is_empty() {
                    return Err("--depot= requires a non-empty directory path.".to_owned());
                }
                depot_dir = Some(PathBuf::from(val));
            }
            other => {
                return Err(format!("Unknown argument '{other}'."));
            }
        }
        i += 1;
    }

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut server = LspServer::with_depot(profile, depot_dir);
    server.run_stdio(&mut stdin.lock(), &mut stdout.lock())
}

fn main() -> ExitCode {
    match run() {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("ERROR: {err}");
            ExitCode::from(2)
        }
    }
}
