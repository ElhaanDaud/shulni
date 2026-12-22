use std::process::ExitCode;

fn print_usage() {
    println!("Usage: cargo xtask <command> [args]");
    println!(
        "  docs check              Validate headers, links, ASD-STE100 rules, Mermaid, arXiv, and crate versions"
    );
    println!(
        "  plan sync               Regenerate plan/README.md dashboard, Mermaid DAG, and Kanban table"
    );
    println!(
        "  plan check              Validate plan/ metadata, references, DAG cycles, and README sync"
    );
    println!(
        "  agents render           Project .agents/ rules, doors, and hooks across Core 6 runtimes"
    );
    println!(
        "  agents check            Verify zero drift and zero orphans across projected agent files"
    );
    println!(
        "  gates check             Validate .srx/gates.yaml, .srx/c11-toolchains.yaml, and G2 tasks.yaml"
    );
    println!(
        "  site check              Verify sn-site dual-target static builds (website and gh-pages)"
    );
    println!("  install-hooks           Configure git core.hooksPath .githooks");
    println!("  hook pre-commit         Run docs, plan, agents, gates, and fmt checks");
    println!("  hook pre-tool           Best-effort UX hygiene hook check");
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Err("Missing command.".to_owned());
    };
    let root = sn_xtask::detect_repo_root()?;
    match cmd {
        "docs" => match args.get(1).map(String::as_str) {
            Some("check") => sn_xtask::docs::check(&root),
            other => Err(format!("Unknown docs subcommand: {other:?}")),
        },
        "plan" => match args.get(1).map(String::as_str) {
            Some("sync") => sn_xtask::plan::sync(&root),
            Some("check") => sn_xtask::plan::check(&root),
            other => Err(format!("Unknown plan subcommand: {other:?}")),
        },
        "agents" => match args.get(1).map(String::as_str) {
            Some("render") => sn_xtask::agents::render(&root),
            Some("check") => sn_xtask::agents::check(&root),
            other => Err(format!("Unknown agents subcommand: {other:?}")),
        },
        "gates" => match args.get(1).map(String::as_str) {
            Some("check") => sn_xtask::gates::check(&root),
            other => Err(format!("Unknown gates subcommand: {other:?}")),
        },
        "site" => match args.get(1).map(String::as_str) {
            Some("check") => sn_xtask::site::check(&root),
            other => Err(format!("Unknown site subcommand: {other:?}")),
        },
        "install-hooks" => sn_xtask::hook::install_hooks(&root),
        "hook" => match args.get(1).map(String::as_str) {
            Some("pre-commit") => sn_xtask::hook::pre_commit(&root),
            Some("pre-tool") => sn_xtask::hook::pre_tool(),
            other => Err(format!("Unknown hook subcommand: {other:?}")),
        },
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => {
            print_usage();
            Err(format!("Unknown command: '{other}'."))
        }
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
