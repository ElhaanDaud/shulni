//! Harness-side `edit-CAS` YAML sidecars, atomic `K <= 4` batch patching, and hash-free JSONL.

use crate::frontend::Diagnostic;
use crate::ir::ModuleIr;
use crate::sha256::sha256_hex;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::time::SystemTime;

/// Default maximum sidecar cache footprint (`50 MiB`, `specs/sn.md` §5).
pub const MAX_CACHE_BYTES: u64 = 50 * 1024 * 1024;

/// Maximum coupled functions allowed in one atomic batch refactor.
pub const MAX_BATCH_FUNCTIONS: usize = 4;

/// Sidecar entry for one function inside a `.sn` module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionLease {
    pub handle: String,
    pub name: String,
    pub start_line: usize,
    pub end_line: usize,
    pub body_hash: String,
    pub sig_hash: String,
    pub dep_env_hash: String,
    pub inferred_effect_hash: String,
    pub inferred_frame_bytes: usize,
}

/// Regenerable module sidecar stored under `target/sn-cache/<hash16>.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sidecar {
    pub schema_version: u32,
    pub prompt_epoch: u64,
    pub file_path: String,
    pub file_hash: String,
    pub functions: Vec<FunctionLease>,
}

/// One proposed edit inside an atomic `K <= 4` batch patch.
#[derive(Clone, Debug)]
pub struct PatchOp {
    pub target_file: PathBuf,
    pub handle: String,
    pub expect_body_hash: String,
    pub expect_sig_hash: String,
    pub expect_file_hash: String,
    pub new_content: String,
}

/// Error returned by `apply_batch_patch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CasError {
    StaleHandle(String),
    SplitRequired(String),
    Io(String),
}

/// Builds a `Sidecar` from checked `ModuleIr`.
pub fn build_sidecar(module: &ModuleIr, epoch: u64) -> Sidecar {
    let functions = module
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| FunctionLease {
            handle: format!("@fn:{i}"),
            name: f.name.clone(),
            start_line: f.span.line,
            end_line: f.span.end_line,
            body_hash: f.body_hash.clone(),
            sig_hash: f.sig_hash.clone(),
            dep_env_hash: f.dep_env_hash.clone(),
            inferred_effect_hash: sha256_hex(&f.inferred_effects.0.to_le_bytes()),
            inferred_frame_bytes: f.frame_layout.frame_bytes,
        })
        .collect();
    Sidecar {
        schema_version: 1,
        prompt_epoch: epoch,
        file_path: module.module_path.clone(),
        file_hash: module.source_hash.clone(),
        functions,
    }
}

/// Serializes a `Sidecar` into canonical YAML (`specs/sn.md` §5).
pub fn render_sidecar_yaml(sidecar: &Sidecar) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "schema_version: {}", sidecar.schema_version);
    let _ = writeln!(out, "prompt_epoch: {}", sidecar.prompt_epoch);
    let _ = writeln!(out, "file_path: \"{}\"", sidecar.file_path);
    let _ = writeln!(out, "file_hash: \"{}\"", sidecar.file_hash);
    let _ = writeln!(out, "functions:");
    for f in &sidecar.functions {
        let _ = writeln!(out, "  - handle: \"{}\"", f.handle);
        let _ = writeln!(out, "    name: \"{}\"", f.name);
        let _ = writeln!(
            out,
            "    span: {{ start_line: {}, end_line: {} }}",
            f.start_line, f.end_line
        );
        let _ = writeln!(out, "    body_hash: \"{}\"", f.body_hash);
        let _ = writeln!(out, "    sig_hash: \"{}\"", f.sig_hash);
        let _ = writeln!(out, "    dep_env_hash: \"{}\"", f.dep_env_hash);
        let _ = writeln!(
            out,
            "    inferred_effect_hash: \"{}\"",
            f.inferred_effect_hash
        );
        let _ = writeln!(out, "    inferred_frame_bytes: {}", f.inferred_frame_bytes);
    }
    out
}

/// Atomically writes a sidecar under `cache_dir/<hash16>.yaml` and enforces `max_bytes`.
pub fn write_sidecar(
    cache_dir: &Path,
    sidecar: &Sidecar,
    max_bytes: u64,
) -> Result<PathBuf, String> {
    fs::create_dir_all(cache_dir)
        .map_err(|e| format!("Failed creating cache dir '{}': {e}", cache_dir.display()))?;
    let key = &sidecar.file_hash[..16.min(sidecar.file_hash.len())];
    let final_path = cache_dir.join(format!("{key}.yaml"));
    let tmp_path = cache_dir.join(format!("{key}.yaml.tmp.{}", process::id()));
    let body = render_sidecar_yaml(sidecar);
    fs::write(&tmp_path, body)
        .map_err(|e| format!("Failed writing temp sidecar '{}': {e}", tmp_path.display()))?;
    fs::rename(&tmp_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed renaming temp sidecar: {e}")
    })?;
    enforce_cache_cap(cache_dir, max_bytes)?;
    Ok(final_path)
}

/// Evicts oldest sidecars until total bytes in `cache_dir` are `<= max_bytes`.
pub fn enforce_cache_cap(cache_dir: &Path, max_bytes: u64) -> Result<usize, String> {
    let entries = fs::read_dir(cache_dir)
        .map_err(|e| format!("Failed reading cache dir '{}': {e}", cache_dir.display()))?;
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("yaml") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let len = meta.len();
        total = total.saturating_add(len);
        files.push((modified, len, path));
    }
    if total <= max_bytes {
        return Ok(0);
    }
    files.sort_by_key(|(t, _, p)| (*t, p.clone()));
    let mut evicted = 0usize;
    for (_, len, path) in files {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
            evicted += 1;
        }
    }
    Ok(evicted)
}

/// Applies up to `MAX_BATCH_FUNCTIONS` (`4`) lease-checked patches atomically.
pub fn apply_batch_patch(sidecar: &Sidecar, ops: &[PatchOp]) -> Result<(), CasError> {
    if ops.len() > MAX_BATCH_FUNCTIONS {
        return Err(CasError::SplitRequired(format!(
            "Batch patch touches {} functions; max is {MAX_BATCH_FUNCTIONS}. Split the refactor.",
            ops.len()
        )));
    }
    let lease_map: BTreeMap<&str, &FunctionLease> = sidecar
        .functions
        .iter()
        .map(|f| (f.handle.as_str(), f))
        .collect();

    // Validate every lease before writing any file.
    let mut backups: Vec<(PathBuf, Vec<u8>)> = Vec::with_capacity(ops.len());
    for op in ops {
        let Some(lease) = lease_map.get(op.handle.as_str()) else {
            return Err(CasError::StaleHandle(format!(
                "Handle '{}' not found in epoch {}.",
                op.handle, sidecar.prompt_epoch
            )));
        };
        if op.expect_body_hash != lease.body_hash
            || op.expect_sig_hash != lease.sig_hash
            || op.expect_file_hash != sidecar.file_hash
        {
            return Err(CasError::StaleHandle(format!(
                "Stale edit-CAS lease for '{}' in epoch {}.",
                op.handle, sidecar.prompt_epoch
            )));
        }
        let prev = fs::read(&op.target_file).map_err(|e| {
            CasError::Io(format!(
                "Failed reading '{}': {e}",
                op.target_file.display()
            ))
        })?;
        let actual_hash = sha256_hex(&prev);
        if actual_hash != op.expect_file_hash {
            return Err(CasError::StaleHandle(format!(
                "File hash mismatch on '{}'; rebuild sidecar.",
                op.target_file.display()
            )));
        }
        backups.push((op.target_file.clone(), prev));
    }

    // Write atomically; roll back all touched files on any failure.
    let mut written: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for (op, (path, prev)) in ops.iter().zip(backups) {
        let tmp = op
            .target_file
            .with_extension(format!("sn.tmp.{}", process::id()));
        let write_res =
            fs::write(&tmp, &op.new_content).and_then(|()| fs::rename(&tmp, &op.target_file));
        if let Err(err) = write_res {
            let _ = fs::remove_file(&tmp);
            for (bpath, bdata) in written {
                let _ = fs::write(&bpath, bdata);
            }
            return Err(CasError::Io(format!(
                "Failed writing '{}': {err}; rolled back batch.",
                op.target_file.display()
            )));
        }
        written.push((path, prev));
    }
    Ok(())
}

/// Formats one diagnostic as a hash-free JSONL line (`specs/sn.md` §5).
pub fn format_diagnostic_jsonl(
    diag: &Diagnostic,
    epoch: u64,
    handle: &str,
    check_ms: u64,
) -> String {
    format!(
        "{{\"ep\":{epoch},\"h\":\"{}\",\"op\":\"err\",\"code\":\"{}\",\"loc\":\"{}:{}:{}\",\"fn\":\"{}\",\"msg\":\"{}\",\"fix_kind\":\"{}\",\"auto_fixable\":{},\"requires_human_approval\":{},\"delta\":\"{}\",\"check_ms\":{check_ms}}}",
        json_escape(handle),
        json_escape(&diag.code),
        json_escape(&diag.file),
        diag.span.line,
        diag.span.col,
        json_escape(&diag.fn_name),
        json_escape(&diag.message),
        diag.fix_kind.as_str(),
        diag.fix_kind.auto_fixable(),
        diag.fix_kind.requires_human_approval(),
        json_escape(&diag.delta),
    )
}

fn json_escape(input: &str) -> String {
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
