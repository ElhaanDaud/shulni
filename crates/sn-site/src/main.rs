use sn_site::cli::{Command, parse_args, usage_text};
use sn_site::{build_site, check_site, deploy_site};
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
        Command::Deploy(opts) => {
            let r = deploy_site(&opts)?;
            println!(
                "OK deploy project={} branch={} dry_run={} files={} unique_assets={} uploaded={} batches={} headers={} redirects={} id={} url={}",
                r.project,
                r.branch,
                r.dry_run,
                r.total_files,
                r.unique_assets,
                r.uploaded_assets,
                r.batch_count,
                r.has_headers,
                r.has_redirects,
                r.deployment_id.as_deref().unwrap_or("-"),
                r.deployment_url.as_deref().unwrap_or("-")
            );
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
