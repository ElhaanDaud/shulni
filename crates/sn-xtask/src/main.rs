use std::process::ExitCode;

fn print_usage() {
    println!("Usage: cargo xtask <command> [args]");
    println!(
        "  docs sync               Regenerate synced blocks from brand/messaging.yaml and Cargo.toml"
    );
    println!(
        "  docs check [--strict]   Validate headers, links, ASD-STE100 rules, Mermaid, dossiers, and versions"
    );
    println!(
        "  changelog check         Validate CHANGELOG.d/ fragments and CHANGELOG.md alignment"
    );
    println!(
        "  changelog fold          Merge CHANGELOG.d/ fragments into CHANGELOG.md under [Unreleased]"
    );
    println!(
        "  plan sync               Regenerate plan/README.md dashboard, Mermaid DAG, and Kanban table"
    );
    println!(
        "  plan check              Validate plan/ metadata, references, DAG cycles, and README sync"
    );
    println!(
        "  agents render           Delegate rule, door, and hook projection to canonical srx-flow"
    );
    println!(
        "  agents check            Verify zero drift across projected agent files via srx-flow"
    );
    println!(
        "  flow <subcmd>           Forward worktree, issue, and PR commands to canonical srx-flow"
    );
    println!(
        "  gates check             Validate .srx/gates.yaml, .srx/c11-toolchains.yaml, and G2 tasks.yaml"
    );
    println!(
        "  site check              Verify sn-site dual-target static builds (website and gh-pages)"
    );
    println!(
        "  release <subcmd>        Build, smoke-test, assemble, and verify Shulni release bundles"
    );
    println!("  sn-diff [flags]         Run stateless host C11 + UBSan differential equivalence");
    println!(
        "  verify <subcmd>         Run Verify Lane V1 static checks (check, pkg-check, stdlib)"
    );
    println!(
        "  g2 [flags]              Run pure-Rust G2 local-LLM benchmark and BPE checks via Ollama"
    );
    println!(
        "  bench <subcmd> [flags]  Run pure-Rust verify, bpe, fixtures, g0, or sram benchmarks"
    );
    println!("  install-hooks           Configure git core.hooksPath .githooks");
    println!("  hook pre-commit         Run docs, plan, agents, gates, and fmt checks");
    println!("  hook commit-msg <file>  Verify DCO 1.1 Signed-off-by trailer");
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
            Some("sync") => sn_xtask::docs::sync(&root),
            Some("check") => {
                let strict = args.iter().skip(2).any(|a| a == "--strict");
                sn_xtask::docs::check_with_options(&root, strict)
            }
            other => Err(format!("Unknown docs subcommand: {other:?}")),
        },
        "changelog" => match args.get(1).map(String::as_str) {
            Some("check") => sn_xtask::changelog::check(&root),
            Some("fold") => sn_xtask::changelog::fold(&root),
            other => Err(format!("Unknown changelog subcommand: {other:?}")),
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
        "flow" => sn_xtask::flow::run(&root, &args[1..]),
        "gates" => match args.get(1).map(String::as_str) {
            Some("check") => sn_xtask::gates::check(&root),
            other => Err(format!("Unknown gates subcommand: {other:?}")),
        },
        "site" => match args.get(1).map(String::as_str) {
            Some("check") => sn_xtask::site::check(&root),
            other => Err(format!("Unknown site subcommand: {other:?}")),
        },
        "release" => sn_xtask::release::run(&root, &args[1..]),
        "sn-diff" => sn_xtask::sn_diff::run(&root, &args[1..]),
        "verify" => sn_xtask::verify::run(&root, &args[1..]),
        "g2" => sn_xtask::g2::run(&root, &args[1..]),
        "bench" => sn_xtask::bench::run(&root, &args[1..]),
        "install-hooks" => sn_xtask::hook::install_hooks(&root),
        "hook" => match args.get(1).map(String::as_str) {
            Some("pre-commit") => sn_xtask::hook::pre_commit(&root),
            Some("commit-msg") => sn_xtask::hook::commit_msg(&root, &args[2..]),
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
