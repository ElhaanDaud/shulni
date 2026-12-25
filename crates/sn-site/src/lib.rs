pub mod cli;
pub mod diagrams;
pub mod drills;
pub mod error;
pub mod highlight;
pub mod ingest;
pub mod manifest;
pub mod markdown;
pub mod nx;
pub mod og;
pub mod pages_deploy;
pub mod routes;
pub mod showcase;
pub mod theme;
pub mod verify;
pub mod waves;
pub mod webfont;

use crate::cli::{BuildOptions, CheckOptions, SiteTarget};
use crate::error::SiteError;
use crate::ingest::ingest_repo;
use crate::manifest::{BuildManifest, ModuleManifestEntry, resolve_git_sha};
use crate::routes::{ArcadeAssets, IslandAssets, UrlResolver, emit_site};
use crate::theme::{prune_unreferenced_brand_assets, write_theme_and_assets};
use crate::verify::{deterministic_gzip_len, verify_site_full};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct CheckReport {
    pub manifests: Vec<BuildManifest>,
}

/// Encode raw bytes as standard RFC 4648 base64 for Subresource Integrity.
pub fn base64_encode(bytes: &[u8]) -> String {
    const LUT: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(LUT[((triple >> 18) & 0x3f) as usize] as char);
        out.push(LUT[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(LUT[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(LUT[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Compute `sha256-<base64>` SRI digest using pure-Rust `srx_sn::sha256`.
pub fn sha256_sri(bytes: &[u8]) -> String {
    let digest = srx_sn::sha256::sha256_bytes(bytes);
    format!("sha256-{}", base64_encode(&digest))
}

fn stage_arcade_assets(arcade_dir: &Path, out_dir: &Path) -> Result<ArcadeAssets, SiteError> {
    let wasm_src = arcade_dir.join("sn_arcade.wasm");
    let boot_src = arcade_dir.join("boot.js");
    if !wasm_src.is_file() {
        return Err(SiteError::InvalidManifest(format!(
            "Missing staged arcade WASM '{}'.",
            wasm_src.display()
        )));
    }
    if !boot_src.is_file() {
        return Err(SiteError::InvalidManifest(format!(
            "Missing staged arcade boot.js '{}'.",
            boot_src.display()
        )));
    }
    let wasm_bytes = fs::read(&wasm_src)?;
    let boot_bytes = fs::read(&boot_src)?;
    let dst_dir = out_dir.join("assets/arcade");
    fs::create_dir_all(&dst_dir)?;
    fs::write(dst_dir.join("sn_arcade.wasm"), &wasm_bytes)?;
    fs::write(dst_dir.join("boot.js"), &boot_bytes)?;
    Ok(ArcadeAssets {
        wasm_sri: sha256_sri(&wasm_bytes),
        boot_sri: sha256_sri(&boot_bytes),
        wasm_gzip_bytes: deterministic_gzip_len(&wasm_bytes)?,
        boot_js_gzip_bytes: deterministic_gzip_len(&boot_bytes)?,
    })
}

/// Compute lowercase 12-hex-char SHA-256 content-address prefix.
pub fn sha256_hex12(bytes: &[u8]) -> String {
    srx_sn::sha256::sha256_hex(bytes).chars().take(12).collect()
}

fn stage_island_assets(island_dir: &Path, out_dir: &Path) -> Result<IslandAssets, SiteError> {
    let wasm_src = island_dir.join("sn_island.wasm");
    let boot_src = island_dir.join("boot.js");
    if !wasm_src.is_file() {
        return Err(SiteError::InvalidManifest(format!(
            "Missing staged island WASM '{}'.",
            wasm_src.display()
        )));
    }
    if !boot_src.is_file() {
        return Err(SiteError::InvalidManifest(format!(
            "Missing staged island boot.js '{}'.",
            boot_src.display()
        )));
    }
    let wasm_bytes = fs::read(&wasm_src)?;
    let boot_bytes = fs::read(&boot_src)?;
    let wasm_name = format!("{}-sn_island.wasm", sha256_hex12(&wasm_bytes));
    let boot_name = format!("{}-sn_island.js", sha256_hex12(&boot_bytes));
    let dst_dir = out_dir.join("assets/islands");
    fs::create_dir_all(&dst_dir)?;
    fs::write(dst_dir.join(&wasm_name), &wasm_bytes)?;
    fs::write(dst_dir.join(&boot_name), &boot_bytes)?;
    Ok(IslandAssets {
        wasm_rel: format!("islands/{wasm_name}"),
        boot_rel: format!("islands/{boot_name}"),
        wasm_sri: sha256_sri(&wasm_bytes),
        boot_sri: sha256_sri(&boot_bytes),
        wasm_gzip_bytes: deterministic_gzip_len(&wasm_bytes)?,
        boot_js_gzip_bytes: deterministic_gzip_len(&boot_bytes)?,
    })
}

pub fn build_site(opts: &BuildOptions) -> Result<BuildManifest, SiteError> {
    let data = ingest_repo(&opts.repo)?;
    let wave_bundle = waves::compile_wave_bundle(&opts.repo)?;
    let drills = drills::load_drills(&opts.repo)?;

    if opts.out.exists() {
        fs::remove_dir_all(&opts.out)?;
    }
    fs::create_dir_all(&opts.out)?;

    write_theme_and_assets(
        &opts.repo,
        &opts.out,
        &data.theme,
        opts.target,
        opts.fonts_dir.as_deref(),
    )?;
    crate::og::write_route_og_cards(&opts.out)?;
    let arcade = match (opts.target, opts.arcade_dir.as_deref()) {
        (SiteTarget::Website, Some(dir)) => Some(stage_arcade_assets(dir, &opts.out)?),
        _ => None,
    };
    let island = match (opts.target, opts.island_dir.as_deref()) {
        (SiteTarget::Website, Some(dir)) => Some(stage_island_assets(dir, &opts.out)?),
        _ => None,
    };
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
        arcade.as_ref(),
        island.as_ref(),
        &opts.out,
    )?;
    prune_unreferenced_brand_assets(&opts.out)?;
    let stats = verify_site_full(
        &opts.repo,
        &opts.out,
        opts.target,
        &resolver.base_path,
        arcade.is_some(),
        island.is_some(),
    )?;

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
        arcade_wasm_gzip_bytes: arcade.as_ref().map(|a| a.wasm_gzip_bytes),
        arcade_boot_js_gzip_bytes: arcade.as_ref().map(|a| a.boot_js_gzip_bytes),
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
            arcade_dir: opts.arcade_dir.clone(),
            island_dir: if *target == SiteTarget::Website {
                opts.island_dir.clone()
            } else {
                None
            },
            fonts_dir: opts.fonts_dir.clone(),
        };
        let manifest = build_site(&build_opts)?;
        if opts.out.is_none() {
            let _ = fs::remove_dir_all(&out_dir);
        }
        manifests.push(manifest);
    }
    Ok(CheckReport { manifests })
}

pub fn deploy_site(
    opts: &crate::pages_deploy::DeployOptions,
) -> Result<crate::pages_deploy::DeployReport, SiteError> {
    crate::pages_deploy::deploy_pages(opts)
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
