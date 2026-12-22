//! Emits build-time `boot.js` from `sn-arcade` layout constants.

use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let js = sn_arcade::boot::render_boot_js();
    if let Some(pos) = args.iter().position(|a| a == "--out") {
        let Some(path) = args.get(pos + 1) else {
            eprintln!("ERROR: --out requires a file path.");
            return ExitCode::FAILURE;
        };
        if let Err(err) = fs::write(path, js.as_bytes()) {
            eprintln!("ERROR: failed to write {path}: {err}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    print!("{js}");
    ExitCode::SUCCESS
}
