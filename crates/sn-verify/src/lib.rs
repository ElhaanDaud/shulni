//! Isolated `Verify Lane V1` pure-Rust static verifier for Shulni (`.sn`).
//!
//! Zero external crates, `#![forbid(unsafe_code)]`, zero proof-guided C11 trap elision.

pub mod analyzer;
pub mod cache;
pub mod domain;
pub mod falsify;
pub mod smt2;

pub use analyzer::{FnAnalysis, ObligationKind, ObligationReport, ObligationStatus, VerifyVerdict};
pub use smt2::{
    Smt2EmitReport, Smt2Obligation, emit_module_smt2, emit_package_smt2, emit_source_smt2,
    write_smt2_report,
};

use srx_sn::frontend::Diagnostic;
use srx_sn::inspect::scrub_secret_text;
use srx_sn::ir::{ModuleIr, TargetProfile};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Configuration for `Verify Lane V1` runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerifyConfig {
    pub cache_dir: Option<PathBuf>,
    pub profile: TargetProfile,
    pub strict_no_trap: bool,
}

/// Per-function verification report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnVerifyReport {
    pub handle: String,
    pub name: String,
    pub is_no_trap: bool,
    pub verdict: VerifyVerdict,
    pub proved: usize,
    pub refuted: usize,
    pub unknown: usize,
    pub verify_ms: u64,
    pub cache_hit: bool,
    pub cex: String,
    pub obligations: Vec<ObligationReport>,
}

impl FnVerifyReport {
    /// Emits a single `K-INV-12`-scrubbed JSONL line.
    pub fn to_jsonl(&self) -> String {
        let safe_cex = scrub_secret_text(&self.cex).replace(['\n', '\r', '\t'], " ");
        format!(
            "{{\"h\":\"{}\",\"fn\":\"{}\",\"no_trap\":{},\"verdict\":\"{}\",\"proved\":{},\"refuted\":{},\"unknown\":{},\"verify_ms\":{},\"cache_hit\":{},\"cex\":\"{}\"}}",
            json_escape(&self.handle),
            json_escape(&self.name),
            self.is_no_trap,
            self.verdict.as_str(),
            self.proved,
            self.refuted,
            self.unknown,
            self.verify_ms,
            self.cache_hit,
            json_escape(&safe_cex),
        )
    }
}

/// Module- or package-level verification report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleVerifyReport {
    pub functions: Vec<FnVerifyReport>,
}

impl ModuleVerifyReport {
    pub fn has_refuted(&self) -> bool {
        self.functions
            .iter()
            .any(|f| f.verdict == VerifyVerdict::Refuted)
    }

    pub fn has_strict_no_trap_failure(&self) -> bool {
        self.functions.iter().any(|f| {
            f.is_no_trap && matches!(f.verdict, VerifyVerdict::Refuted | VerifyVerdict::Unknown)
        })
    }

    pub fn no_trap_count(&self) -> usize {
        self.functions.iter().filter(|f| f.is_no_trap).count()
    }

    pub fn find_fn(&self, name: &str) -> Option<&FnVerifyReport> {
        self.functions
            .iter()
            .find(|f| f.name == name || f.name.ends_with(&format!("_{name}")))
    }
}

/// Verifies a single `.sn` source buffer.
pub fn verify_source(
    file: &str,
    src: &str,
    config: &VerifyConfig,
) -> Result<ModuleVerifyReport, Vec<Diagnostic>> {
    let module = srx_sn::check_source_with_profile(file, src, config.profile)?;
    Ok(verify_module_ir(&module, config))
}

/// Verifies a `sn.toml` package.
pub fn verify_package(
    manifest_path: &Path,
    config: &VerifyConfig,
) -> Result<ModuleVerifyReport, Vec<Diagnostic>> {
    let (_pkg, module) = srx_sn::pkg::check_package_with_profile(manifest_path, config.profile)?;
    Ok(verify_module_ir(&module, config))
}

/// Verifies every function in an already lowered [`ModuleIr`].
pub fn verify_module_ir(module: &ModuleIr, config: &VerifyConfig) -> ModuleVerifyReport {
    let mut reports = Vec::with_capacity(module.functions.len());
    for (idx, func) in module.functions.iter().enumerate() {
        let start = Instant::now();
        let handle = format!("@fn:{idx}");
        let is_no_trap = func.attrs.is_no_trap;
        let key = cache::provenance_key(
            &module.source_hash,
            &func.sig_hash,
            &func.contract_hash,
            &func.body_hash,
            &func.dep_env_hash,
            is_no_trap,
        );

        if let Some(dir) = &config.cache_dir
            && let Some(hit) = cache::load(dir, &key)
        {
            let verdict = match hit.verdict.as_str() {
                "proved" => VerifyVerdict::Proved,
                "refuted" => VerifyVerdict::Refuted,
                "unsupported" => VerifyVerdict::Unsupported,
                _ => VerifyVerdict::Unknown,
            };
            reports.push(FnVerifyReport {
                handle,
                name: func.name.clone(),
                is_no_trap: hit.is_no_trap,
                verdict,
                proved: hit.proved,
                refuted: hit.refuted,
                unknown: hit.unknown,
                verify_ms: elapsed_ms(start),
                cache_hit: true,
                cex: hit.cex,
                obligations: Vec::new(),
            });
            continue;
        }

        let res = analyzer::analyze_function(module, func);
        if let Some(dir) = &config.cache_dir {
            let entry = cache::CachedVerdict {
                is_no_trap,
                verdict: res.verdict.as_str().to_owned(),
                proved: res.proved,
                refuted: res.refuted,
                unknown: res.unknown,
                cex: res.cex.clone(),
            };
            let _ = cache::store(dir, &key, &entry);
        }
        reports.push(FnVerifyReport {
            handle,
            name: func.name.clone(),
            is_no_trap,
            verdict: res.verdict,
            proved: res.proved,
            refuted: res.refuted,
            unknown: res.unknown,
            verify_ms: elapsed_ms(start),
            cache_hit: false,
            cex: res.cex,
            obligations: res.obligations,
        });
    }
    ModuleVerifyReport { functions: reports }
}

fn elapsed_ms(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

pub(crate) fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}
