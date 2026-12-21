pub mod cli;
pub mod diagrams;
pub mod drills;
pub mod error;
pub mod highlight;
pub mod ingest;
pub mod manifest;
pub mod markdown;
pub mod routes;
pub mod theme;
pub mod verify;
pub mod waves;

use crate::cli::{BuildOptions, CheckOptions};
use crate::error::SiteError;
use crate::ingest::ingest_repo;
use crate::manifest::{BuildManifest, ModuleManifestEntry, resolve_git_sha};
use crate::routes::{UrlResolver, emit_site};
use crate::theme::{prune_unreferenced_brand_assets, write_theme_and_assets};
use crate::verify::verify_site;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct CheckReport {
    pub manifests: Vec<BuildManifest>,
}

pub fn build_site(opts: &BuildOptions) -> Result<BuildManifest, SiteError> {
    let data = ingest_repo(&opts.repo)?;
    let wave_bundle = waves::compile_wave_bundle(&opts.repo)?;
    let drills = drills::load_drills(&opts.repo)?;

    if opts.out.exists() {
        fs::remove_dir_all(&opts.out)?;
    }
    fs::create_dir_all(&opts.out)?;

    write_theme_and_assets(&opts.repo, &opts.out, &data.theme)?;
    let asset_versions = compute_asset_versions(&opts.out.join("assets"))?;
    let resolver =
        UrlResolver::new(&opts.origin, &opts.base_path).with_asset_versions(asset_versions);
    let git_sha = resolve_git_sha(&opts.repo);
    let route_count = emit_site(
        &data,
        &wave_bundle,
        &drills,
        opts.target,
        &resolver,
        &git_sha,
        &opts.out,
    )?;
    prune_unreferenced_brand_assets(&opts.out)?;
    let stats = verify_site(&opts.repo, &opts.out, opts.target, &resolver.base_path)?;

    let sn_modules: Vec<ModuleManifestEntry> = wave_bundle
        .modules
        .iter()
        .map(|m| ModuleManifestEntry {
            slug: m.slug.clone(),
            wave: m.wave.clone(),
            source_path: m.source_path.clone(),
            source_sha256: m.source_sha256.clone(),
            c11_sha256: m.c11_sha256.clone(),
            abi_parity: m.abi_parity,
        })
        .collect();

    let manifest = BuildManifest {
        target: opts.target.as_str().to_owned(),
        security_header_mode: opts.target.security_header_mode().to_owned(),
        git_sha,
        version: data.version,
        origin: resolver.origin,
        base_path: if resolver.base_path.is_empty() {
            "/".to_owned()
        } else {
            resolver.base_path
        },
        route_count,
        js_file_count: stats.js_file_count,
        wasm_file_count: stats.wasm_file_count,
        broken_link_count: stats.broken_link_count,
        max_page_gzip_bytes: stats.max_page_gzip_bytes,
        total_bytes: stats.total_bytes,
        stdlib_index_tokens: data.stdlib_index_tokens,
        ebnf_rule_count: data.ebnf_rule_count,
        gate_count: data.gates.primary.len() + data.gates.pqc.len(),
        g2_task_count: data.g2.tasks.len(),
        toolchain_target_count: data.toolchains.len(),
        sn_modules,
    };
    manifest.write_to(&opts.out)?;
    Ok(manifest)
}

pub fn check_site(opts: &CheckOptions) -> Result<CheckReport, SiteError> {
    let mut manifests = Vec::new();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for target in &opts.verify_targets {
        let owned_temp;
        let out_dir = match &opts.out {
            Some(base) => base.join(target.as_str()),
            None => {
                owned_temp =
                    std::env::temp_dir().join(format!("sn-site-check-{}-{nanos}", target.as_str()));
                owned_temp
            }
        };
        let build_opts = BuildOptions {
            target: *target,
            repo: opts.repo.clone(),
            out: out_dir.clone(),
            origin: target.default_origin().to_owned(),
            base_path: target.default_base_path().to_owned(),
        };
        let manifest = build_site(&build_opts)?;
        if opts.out.is_none() {
            let _ = fs::remove_dir_all(&out_dir);
        }
        manifests.push(manifest);
    }
    Ok(CheckReport { manifests })
}

fn compute_asset_versions(assets_dir: &Path) -> Result<BTreeMap<String, String>, SiteError> {
    let mut out = BTreeMap::new();
    collect_asset_hashes(assets_dir, assets_dir, &mut out)?;
    Ok(out)
}

fn collect_asset_hashes(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, String>,
) -> Result<(), SiteError> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_asset_hashes(root, &path, out)?;
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            let key = rel.to_string_lossy().replace('\\', "/");
            let bytes = fs::read(&path)?;
            let hex = srx_sn::sha256::sha256_hex(&bytes);
            out.insert(key, hex.chars().take(12).collect());
        }
    }
    Ok(())
}
