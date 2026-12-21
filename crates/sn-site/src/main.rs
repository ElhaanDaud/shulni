use sn_site::cli::{Command, parse_args, usage_text};
use sn_site::{build_site, check_site};
use std::env;
use std::process::ExitCode;

fn run() -> Result<(), sn_site::error::SiteError> {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(&args)? {
        Command::Help => {
            println!("{}", usage_text());
        }
        Command::Version => {
            println!("sn-site {}", env!("CARGO_PKG_VERSION"));
        }
        Command::Build(opts) => {
            let manifest = build_site(&opts)?;
            print!("{}", manifest.to_json_string());
        }
        Command::Check(opts) => {
            let report = check_site(&opts)?;
            for m in &report.manifests {
                println!(
                    "OK target={} routes={} js={} wasm={} broken_links={} max_gz={}B total={}B",
                    m.target,
                    m.route_count,
                    m.js_file_count,
                    m.wasm_file_count,
                    m.broken_link_count,
                    m.max_page_gzip_bytes,
                    m.total_bytes
                );
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("ERROR: {err}");
            ExitCode::FAILURE
        }
    }
}
