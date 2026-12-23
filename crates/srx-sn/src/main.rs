//! `srx-sn` CLI (`specs/sn.md` §6). Exit codes: 0 pass, 1 compile error, 2 stale CAS, 3 I/O error.

use srx_sn::{
    c11, cas, check_source, check_source_with_profile, frontend, guide, inspect, ir, pkg,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

fn print_usage() {
    eprintln!(
        "Usage: srx-sn <fmt|check|emit-c11|pkg-check|pkg-lock|pkg-emit-c11|cas-index|cas-patch|map-trap|stdlib-index|grammar-ebnf|graph|budget|fix-plan> [args...]"
    );
}

fn run() -> Result<(), (u8, String)> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Err((3, "Missing subcommand.".to_owned()));
    };
    if matches!(cmd, "-h" | "--help" | "help") {
        print_usage();
        return Ok(());
    }
    let rest = &args[1..];
    match cmd {
        "fmt" => cmd_fmt(rest),
        "check" => cmd_check(rest),
        "emit-c11" => cmd_emit_c11(rest),
        "pkg-check" => cmd_pkg_check(rest),
        "pkg-lock" => cmd_pkg_lock(rest),
        "pkg-emit-c11" => cmd_pkg_emit_c11(rest),
        "cas-index" => cmd_cas_index(rest),
        "cas-patch" => cmd_cas_patch(rest),
        "map-trap" => cmd_map_trap(rest),
        "stdlib-index" => cmd_stdlib_index(rest),
        "grammar-ebnf" => cmd_grammar_ebnf(rest),
        "graph" => cmd_graph(rest),
        "budget" => cmd_budget(rest),
        "fix-plan" => cmd_fix_plan(rest),
        other => Err((3, format!("Unknown subcommand '{other}'."))),
    }
}

fn cmd_fmt(args: &[String]) -> Result<(), (u8, String)> {
    let mut check_only = false;
    let mut paths = Vec::new();
    for a in args {
        if a == "--check" {
            check_only = true;
        } else {
            paths.push(PathBuf::from(a));
        }
    }
    if paths.is_empty() {
        return Err((3, "fmt requires at least one .sn path.".to_owned()));
    }
    for path in paths {
        let src = fs::read_to_string(&path)
            .map_err(|e| (3, format!("Failed reading '{}': {e}", path.display())))?;
        let ast = frontend::parse_module(&path.display().to_string(), &src).map_err(|errs| {
            for d in &errs {
                eprintln!(
                    "{}:{}:{}: [{}] {}",
                    d.file, d.span.line, d.span.col, d.code, d.message
                );
            }
            (1, "Parse failed.".to_owned())
        })?;
        let formatted = frontend::format_module(&ast);
        if check_only {
            if formatted != src {
                return Err((1, format!("Unformatted file: {}", path.display())));
            }
        } else if formatted != src {
            fs::write(&path, formatted)
                .map_err(|e| (3, format!("Failed writing '{}': {e}", path.display())))?;
        }
    }
    Ok(())
}

fn parse_profile(raw: &str) -> Result<ir::TargetProfile, (u8, String)> {
    match raw {
        "host" | "HostOsSlab" => Ok(ir::TargetProfile::HostOsSlab),
        "mcu" | "rp2350" | "McuStaticVault" => Ok(ir::TargetProfile::McuStaticVault),
        other => Err((
            3,
            format!("Unknown profile '{other}'. Expected 'host' or 'mcu'."),
        )),
    }
}

fn cmd_check(args: &[String]) -> Result<(), (u8, String)> {
    let mut json = false;
    let mut profile = ir::TargetProfile::HostOsSlab;
    let mut paths = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json = true,
            "--profile" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err((3, "check --profile requires 'host' or 'mcu'.".to_owned()));
                };
                profile = parse_profile(val)?;
            }
            p => paths.push(PathBuf::from(p)),
        }
        i += 1;
    }
    if paths.is_empty() {
        return Err((3, "check requires at least one .sn path.".to_owned()));
    }
    for path in paths {
        let start = Instant::now();
        let src = fs::read_to_string(&path)
            .map_err(|e| (3, format!("Failed reading '{}': {e}", path.display())))?;
        if let Err(errs) = check_source_with_profile(&path.display().to_string(), &src, profile) {
            let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(0);
            for (i, d) in errs.iter().enumerate() {
                if json {
                    println!(
                        "{}",
                        cas::format_diagnostic_jsonl(d, 0, &format!("@fn:{i}"), ms)
                    );
                } else {
                    eprintln!(
                        "{}:{}:{}: [{}] {}",
                        d.file, d.span.line, d.span.col, d.code, d.message
                    );
                }
            }
            return Err((1, format!("Check failed with {} error(s).", errs.len())));
        }
    }
    Ok(())
}

fn cmd_emit_c11(args: &[String]) -> Result<(), (u8, String)> {
    let mut out_dir: Option<PathBuf> = None;
    let mut abi_dir: Option<PathBuf> = None;
    let mut paths = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" => {
                i += 1;
                out_dir = args.get(i).map(PathBuf::from);
            }
            "--abi-dir" => {
                i += 1;
                abi_dir = args.get(i).map(PathBuf::from);
            }
            p => paths.push(PathBuf::from(p)),
        }
        i += 1;
    }
    let Some(out_dir) = out_dir else {
        return Err((3, "emit-c11 requires --out-dir <dir>.".to_owned()));
    };
    let Some(abi_dir) = abi_dir else {
        return Err((3, "emit-c11 requires --abi-dir <dir>.".to_owned()));
    };
    for path in paths {
        let src = fs::read_to_string(&path)
            .map_err(|e| (3, format!("Failed reading '{}': {e}", path.display())))?;
        let module = check_source(&path.display().to_string(), &src)
            .map_err(|_| (1, "Check failed before C11 emit.".to_owned()))?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("module");
        let artifacts =
            c11::emit_c11(&module, stem).map_err(|_| (1, "C11 emission rejected.".to_owned()))?;
        c11::write_artifacts(&artifacts, &out_dir, &abi_dir, stem).map_err(|e| (3, e))?;
    }
    Ok(())
}

fn cmd_pkg_check(args: &[String]) -> Result<(), (u8, String)> {
    let mut json = false;
    let mut locked = false;
    let mut profile = ir::TargetProfile::HostOsSlab;
    let mut manifest: Option<PathBuf> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json = true,
            "--locked" => locked = true,
            "--profile" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err((
                        3,
                        "pkg-check --profile requires 'host' or 'mcu'.".to_owned(),
                    ));
                };
                profile = parse_profile(val)?;
            }
            other if other.starts_with('-') => {
                return Err((3, format!("Unknown pkg-check argument '{other}'.")));
            }
            p => manifest = Some(PathBuf::from(p)),
        }
        i += 1;
    }
    let Some(manifest_path) = manifest else {
        return Err((3, "pkg-check requires a sn.toml path.".to_owned()));
    };
    let start = Instant::now();
    let (loaded, _ir) =
        pkg::check_package_with_profile(&manifest_path, profile).map_err(|errs| {
            let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(0);
            for (i, d) in errs.iter().enumerate() {
                if json {
                    println!(
                        "{}",
                        cas::format_diagnostic_jsonl(d, 0, &format!("@fn:{i}"), ms)
                    );
                } else {
                    eprintln!(
                        "{}:{}:{}: [{}] {}",
                        d.file, d.span.line, d.span.col, d.code, d.message
                    );
                }
            }
            (
                1,
                format!("Package check failed with {} error(s).", errs.len()),
            )
        })?;
    if locked {
        let lock_path = loaded.root_dir.join("sn.lock");
        let lock_raw = fs::read_to_string(&lock_path)
            .map_err(|e| (3, format!("Failed reading '{}': {e}", lock_path.display())))?;
        pkg::verify_lockfile(&lock_raw, &loaded.lock).map_err(|e| (1, e))?;
    }
    Ok(())
}

fn cmd_pkg_lock(args: &[String]) -> Result<(), (u8, String)> {
    let mut check_only = false;
    let mut manifest: Option<PathBuf> = None;
    for a in args {
        match a.as_str() {
            "--check" => check_only = true,
            other if other.starts_with('-') => {
                return Err((3, format!("Unknown pkg-lock argument '{other}'.")));
            }
            p => manifest = Some(PathBuf::from(p)),
        }
    }
    let Some(manifest_path) = manifest else {
        return Err((3, "pkg-lock requires a sn.toml path.".to_owned()));
    };
    let loaded = pkg::load_package(&manifest_path).map_err(|errs| {
        for d in &errs {
            eprintln!(
                "{}:{}:{}: [{}] {}",
                d.file, d.span.line, d.span.col, d.code, d.message
            );
        }
        (1, "Package load failed before lock generation.".to_owned())
    })?;
    let lock_path = loaded.root_dir.join("sn.lock");
    if check_only {
        let existing = fs::read_to_string(&lock_path)
            .map_err(|e| (3, format!("Failed reading '{}': {e}", lock_path.display())))?;
        pkg::verify_lockfile(&existing, &loaded.lock).map_err(|e| (1, e))?;
    } else {
        let rendered = pkg::render_lockfile(&loaded.lock);
        fs::write(&lock_path, rendered)
            .map_err(|e| (3, format!("Failed writing '{}': {e}", lock_path.display())))?;
    }
    Ok(())
}

fn cmd_pkg_emit_c11(args: &[String]) -> Result<(), (u8, String)> {
    let mut out_dir: Option<PathBuf> = None;
    let mut abi_dir: Option<PathBuf> = None;
    let mut locked = false;
    let mut manifest: Option<PathBuf> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" => {
                i += 1;
                out_dir = args.get(i).map(PathBuf::from);
            }
            "--abi-dir" => {
                i += 1;
                abi_dir = args.get(i).map(PathBuf::from);
            }
            "--locked" => locked = true,
            other if other.starts_with('-') => {
                return Err((3, format!("Unknown pkg-emit-c11 argument '{other}'.")));
            }
            p => manifest = Some(PathBuf::from(p)),
        }
        i += 1;
    }
    let Some(manifest_path) = manifest else {
        return Err((3, "pkg-emit-c11 requires a sn.toml path.".to_owned()));
    };
    let Some(out_dir) = out_dir else {
        return Err((3, "pkg-emit-c11 requires --out-dir <dir>.".to_owned()));
    };
    let Some(abi_dir) = abi_dir else {
        return Err((3, "pkg-emit-c11 requires --abi-dir <dir>.".to_owned()));
    };
    let (loaded, ir) = pkg::check_package(&manifest_path)
        .map_err(|_| (1, "Package check failed before C11 emit.".to_owned()))?;
    if locked {
        let lock_path = loaded.root_dir.join("sn.lock");
        let lock_raw = fs::read_to_string(&lock_path)
            .map_err(|e| (3, format!("Failed reading '{}': {e}", lock_path.display())))?;
        pkg::verify_lockfile(&lock_raw, &loaded.lock).map_err(|e| (1, e))?;
    }
    let stem = loaded.manifest.name.replace('-', "_");
    let artifacts =
        c11::emit_c11(&ir, &stem).map_err(|_| (1, "C11 emission rejected.".to_owned()))?;
    c11::write_artifacts(&artifacts, &out_dir, &abi_dir, &stem).map_err(|e| (3, e))?;
    Ok(())
}

fn cmd_cas_index(args: &[String]) -> Result<(), (u8, String)> {
    let mut cache_dir = PathBuf::from("target/sn-cache");
    let mut epoch = 0u64;
    let mut paths = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--cache-dir" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    cache_dir = PathBuf::from(p);
                } else {
                    return Err((3, "Missing value for --cache-dir.".to_owned()));
                }
            }
            "--epoch" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    epoch = v
                        .parse::<u64>()
                        .map_err(|e| (3, format!("Bad --epoch: {e}")))?;
                } else {
                    return Err((3, "Missing value for --epoch.".to_owned()));
                }
            }
            other if other.starts_with('-') => {
                return Err((3, format!("Unknown cas-index argument '{other}'.")));
            }
            p => paths.push(PathBuf::from(p)),
        }
        i += 1;
    }
    for path in paths {
        let src = fs::read_to_string(&path)
            .map_err(|e| (3, format!("Failed reading '{}': {e}", path.display())))?;
        let module = check_source(&path.display().to_string(), &src)
            .map_err(|_| (1, "Check failed before indexing.".to_owned()))?;
        let sidecar = cas::build_sidecar(&module, epoch);
        cas::write_sidecar(&cache_dir, &sidecar, cas::MAX_CACHE_BYTES).map_err(|e| (3, e))?;
    }
    Ok(())
}

fn cmd_cas_patch(args: &[String]) -> Result<(), (u8, String)> {
    let mut cache_dir = PathBuf::from("target/sn-cache");
    let mut target: Option<PathBuf> = None;
    let mut handle: Option<String> = None;
    let mut patch_file: Option<PathBuf> = None;
    let mut expect_body_hash: Option<String> = None;
    let mut expect_sig_hash: Option<String> = None;
    let mut expect_file_hash: Option<String> = None;
    let mut epoch = 0u64;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--cache-dir" => {
                i += 1;
                cache_dir = args
                    .get(i)
                    .map(PathBuf::from)
                    .ok_or_else(|| (3, "Missing value for --cache-dir.".to_owned()))?;
            }
            "--target" => {
                i += 1;
                target = args.get(i).map(PathBuf::from);
            }
            "--handle" => {
                i += 1;
                handle = args.get(i).cloned();
            }
            "--patch-file" => {
                i += 1;
                patch_file = args.get(i).map(PathBuf::from);
            }
            "--expect-body-hash" => {
                i += 1;
                expect_body_hash = args.get(i).cloned();
            }
            "--expect-sig-hash" => {
                i += 1;
                expect_sig_hash = args.get(i).cloned();
            }
            "--expect-file-hash" => {
                i += 1;
                expect_file_hash = args.get(i).cloned();
            }
            "--epoch" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    epoch = v
                        .parse::<u64>()
                        .map_err(|e| (3, format!("Bad --epoch: {e}")))?;
                } else {
                    return Err((3, "Missing value for --epoch.".to_owned()));
                }
            }
            other => {
                return Err((3, format!("Unknown cas-patch argument '{other}'.")));
            }
        }
        i += 1;
    }
    let Some(target) = target else {
        return Err((3, "cas-patch requires --target <file>.".to_owned()));
    };
    let Some(handle) = handle else {
        return Err((3, "cas-patch requires --handle <@fn:k>.".to_owned()));
    };
    let Some(patch_file) = patch_file else {
        return Err((3, "cas-patch requires --patch-file <path>.".to_owned()));
    };
    let sidecar = cas::load_lease_sidecar(&cache_dir, epoch, &target).map_err(|err| match err {
        cas::CasError::StaleHandle(m)
        | cas::CasError::SplitRequired(m)
        | cas::CasError::OverlapSpan(m) => (2, m),
        cas::CasError::Io(m) | cas::CasError::LockFailed(m) => (3, m),
    })?;
    let Some(lease) = sidecar.functions.iter().find(|f| f.handle == handle) else {
        return Err((2, format!("Handle '{handle}' not found in epoch {epoch}.")));
    };
    let new_content = fs::read_to_string(&patch_file).map_err(|e| {
        (
            3,
            format!("Failed reading patch '{}': {e}", patch_file.display()),
        )
    })?;
    let op = cas::PatchOp {
        target_file: Path::new(&target).to_path_buf(),
        handle,
        expect_body_hash: expect_body_hash.unwrap_or_else(|| lease.body_hash.clone()),
        expect_sig_hash: expect_sig_hash.unwrap_or_else(|| lease.sig_hash.clone()),
        expect_file_hash: expect_file_hash.unwrap_or_else(|| sidecar.file_hash.clone()),
        start_byte: None,
        end_byte: None,
        new_content,
    };
    let mut sidecars = std::collections::BTreeMap::new();
    sidecars.insert(target, sidecar);
    cas::apply_batch_patch(&cache_dir, &sidecars, &[op]).map_err(|err| match err {
        cas::CasError::StaleHandle(m)
        | cas::CasError::SplitRequired(m)
        | cas::CasError::OverlapSpan(m) => (2, m),
        cas::CasError::Io(m) | cas::CasError::LockFailed(m) => (3, m),
    })
}

fn cmd_map_trap(args: &[String]) -> Result<(), (u8, String)> {
    let mut map_path: Option<PathBuf> = None;
    let mut symbol: Option<String> = None;
    let mut line: Option<u32> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--map" => {
                i += 1;
                map_path = args.get(i).map(PathBuf::from);
            }
            "--symbol" => {
                i += 1;
                symbol = args.get(i).cloned();
            }
            "--line" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err((3, "map-trap --line requires a positive integer.".to_owned()));
                };
                line = Some(
                    val.parse::<u32>()
                        .map_err(|e| (3, format!("Bad --line value '{val}': {e}")))?,
                );
            }
            other => {
                return Err((3, format!("Unknown map-trap argument '{other}'.")));
            }
        }
        i += 1;
    }
    let Some(map_path) = map_path else {
        return Err((3, "map-trap requires --map <path.map.yaml>.".to_owned()));
    };
    let yaml = fs::read_to_string(&map_path)
        .map_err(|e| (3, format!("Failed reading '{}': {e}", map_path.display())))?;
    c11::scrub_source_map_for_diagnostics(&yaml).map_err(|e| (1, e))?;
    let entry = match (symbol.as_deref(), line) {
        (Some(sym), None) => c11::lookup_trap_by_c_symbol(&yaml, sym).map_err(|e| (1, e))?,
        (None, Some(c_line)) => c11::lookup_trap_by_c_line(&yaml, c_line).map_err(|e| (1, e))?,
        _ => {
            return Err((
                3,
                "map-trap requires exactly one of --symbol <c_symbol> or --line <u32>.".to_owned(),
            ));
        }
    };
    let report = c11::format_trap_report(&entry).map_err(|e| (1, e))?;
    println!("{report}");
    Ok(())
}

fn cmd_stdlib_index(args: &[String]) -> Result<(), (u8, String)> {
    let mut max_tokens = guide::MAX_STDLIB_INDEX_TOKENS;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--max-tokens" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err((
                        3,
                        "stdlib-index --max-tokens requires an integer.".to_owned(),
                    ));
                };
                max_tokens = val
                    .parse::<usize>()
                    .map_err(|e| (3, format!("Bad --max-tokens value '{val}': {e}")))?;
            }
            other => {
                return Err((3, format!("Unknown stdlib-index argument '{other}'.")));
            }
        }
        i += 1;
    }
    let index = guide::render_stdlib_index();
    let _tokens = guide::validate_stdlib_index(&index, max_tokens).map_err(|e| (1, e))?;
    print!("{index}");
    Ok(())
}

fn cmd_grammar_ebnf(args: &[String]) -> Result<(), (u8, String)> {
    if let Some(other) = args.first() {
        return Err((3, format!("Unknown grammar-ebnf argument '{other}'.")));
    }
    let ebnf = guide::render_llguidance_ebnf();
    let _rules = guide::validate_ebnf_grammar(ebnf).map_err(|e| (1, e))?;
    print!("{ebnf}");
    Ok(())
}

fn cmd_graph(args: &[String]) -> Result<(), (u8, String)> {
    let mut target: Option<PathBuf> = None;
    for a in args {
        if a == "--json" {
            continue;
        }
        if a.starts_with('-') {
            return Err((3, format!("Unknown graph argument '{a}'.")));
        }
        if target.is_some() {
            return Err((3, "graph accepts exactly one .sn path.".to_owned()));
        }
        target = Some(PathBuf::from(a));
    }
    let Some(path) = target else {
        return Err((3, "graph requires one .sn path.".to_owned()));
    };
    let src = fs::read_to_string(&path)
        .map_err(|e| (3, format!("Failed reading '{}': {e}", path.display())))?;
    let module = check_source(&path.display().to_string(), &src)
        .map_err(|_| (1, "Check failed before graph output.".to_owned()))?;
    println!("{}", inspect::render_graph_json(&module));
    Ok(())
}

fn cmd_budget(args: &[String]) -> Result<(), (u8, String)> {
    let mut max_frame_bytes: Option<usize> = None;
    let mut max_sram_bytes: Option<usize> = None;
    let mut paths = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => {}
            "--max-frame-bytes" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err((
                        3,
                        "budget --max-frame-bytes requires a non-negative integer.".to_owned(),
                    ));
                };
                max_frame_bytes = Some(
                    val.parse::<usize>()
                        .map_err(|e| (3, format!("Bad --max-frame-bytes value '{val}': {e}")))?,
                );
            }
            "--max-sram-bytes" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err((
                        3,
                        "budget --max-sram-bytes requires a non-negative integer.".to_owned(),
                    ));
                };
                max_sram_bytes = Some(
                    val.parse::<usize>()
                        .map_err(|e| (3, format!("Bad --max-sram-bytes value '{val}': {e}")))?,
                );
            }
            other if other.starts_with('-') => {
                return Err((3, format!("Unknown budget argument '{other}'.")));
            }
            p => paths.push(PathBuf::from(p)),
        }
        i += 1;
    }
    if paths.is_empty() {
        return Err((3, "budget requires at least one .sn path.".to_owned()));
    }
    let mut loaded = Vec::with_capacity(paths.len());
    for path in paths {
        let src = fs::read_to_string(&path)
            .map_err(|e| (3, format!("Failed reading '{}': {e}", path.display())))?;
        let module = check_source(&path.display().to_string(), &src)
            .map_err(|_| (1, "Check failed before budget computation.".to_owned()))?;
        loaded.push((module, src));
    }
    let refs: Vec<(&srx_sn::ir::ModuleIr, &str)> =
        loaded.iter().map(|(m, s)| (m, s.as_str())).collect();
    let budget = inspect::compute_corpus_budget(&refs);
    let (json, within_budget) =
        inspect::render_budget_json(&budget, max_frame_bytes, max_sram_bytes);
    println!("{json}");
    if within_budget {
        Ok(())
    } else {
        Err((1, "Static budget limit exceeded.".to_owned()))
    }
}

fn cmd_fix_plan(args: &[String]) -> Result<(), (u8, String)> {
    let mut target: Option<PathBuf> = None;
    for a in args {
        if a == "--json" {
            continue;
        }
        if a.starts_with('-') {
            return Err((3, format!("Unknown fix-plan argument '{a}'.")));
        }
        if target.is_some() {
            return Err((3, "fix-plan accepts exactly one .sn path.".to_owned()));
        }
        target = Some(PathBuf::from(a));
    }
    let Some(path) = target else {
        return Err((3, "fix-plan requires one .sn path.".to_owned()));
    };
    let src = fs::read_to_string(&path)
        .map_err(|e| (3, format!("Failed reading '{}': {e}", path.display())))?;
    let path_str = path.display().to_string();
    let repairs = inspect::build_fix_plan(&path_str, &src);
    println!("{}", inspect::render_fix_plan_json(&path_str, &repairs));
    Ok(())
}

const MAIN_STACK_BYTES: usize = 8 * 1024 * 1024;

fn main() -> ExitCode {
    let outcome = match std::thread::Builder::new()
        .name("srx-sn-main".to_owned())
        .stack_size(MAIN_STACK_BYTES)
        .spawn(run)
    {
        Ok(handle) => match handle.join() {
            Ok(res) => res,
            Err(_) => Err((3, "srx-sn worker thread panicked.".to_owned())),
        },
        Err(_) => run(),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, msg)) => {
            eprintln!("ERROR: {msg}");
            ExitCode::from(code)
        }
    }
}
