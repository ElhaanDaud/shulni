//! Transitive dependency resolution and air-gapped `sn.depot.yaml` verification (`ADR-0006`).

use crate::bundle;
use crate::store::{RegistryEntry, RegistryStore};
use srx_sn::ir::TargetProfile;
use srx_sn::pkg;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const DEPOT_FILENAME: &str = "sn.depot.yaml";

/// One pinned package materialized inside an air-gapped offline depot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepotEntry {
    pub name: String,
    pub version: String,
    pub dir_name: String,
    pub sha256: String,
    pub mcu_ready: bool,
}

/// Complete offline dependency closure persisted in `sn.depot.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepotManifest {
    pub schema_version: u32,
    pub root_name: String,
    pub root_version: String,
    pub packages: Vec<DepotEntry>,
}

fn semver_key(ver: &str) -> (u64, u64, u64, bool, String) {
    let (core, pre) = match ver.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (ver, None),
    };
    let mut parts = core.split('.');
    let major = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    // Stable releases sort strictly higher than prereleases of the same core version.
    (
        major,
        minor,
        patch,
        pre.is_none(),
        pre.unwrap_or("").to_owned(),
    )
}

fn dep_dir_name(dep_name: &str, rel_path: &str) -> Result<String, String> {
    let base = rel_path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && *s != "." && *s != "..");
    let chosen = base
        .map(str::to_owned)
        .unwrap_or_else(|| dep_name.replace('_', "-"));
    bundle::validate_safe_rel_path(&chosen)?;
    if chosen.contains('/') {
        return Err(format!(
            "Depot dir_name must be single segment: '{chosen}'."
        ));
    }
    Ok(chosen)
}

fn pick_latest_version<'a>(
    entries: &'a [RegistryEntry],
    dep_name: &str,
    allow_yanked: bool,
) -> Result<&'a RegistryEntry, String> {
    entries
        .iter()
        .filter(|e| e.name == dep_name && (allow_yanked || !e.yanked))
        .max_by(|a, b| semver_key(&a.version).cmp(&semver_key(&b.version)))
        .ok_or_else(|| format!("Dependency '{dep_name}' not found in registry."))
}

struct ResolvedNode {
    entry: RegistryEntry,
    dir_name: String,
    bundle_bytes: Vec<u8>,
}

struct ResolveCtx<'a> {
    store: &'a RegistryStore,
    all_entries: &'a [RegistryEntry],
    allow_yanked: bool,
    active_stack: Vec<String>,
    resolved: BTreeMap<String, ResolvedNode>,
    topo_order: Vec<String>,
}

impl ResolveCtx<'_> {
    fn visit(&mut self, pkg_name: &str, pkg_version: &str, dir_name: String) -> Result<(), String> {
        if self.active_stack.iter().any(|n| n == pkg_name) {
            let mut chain = self.active_stack.clone();
            chain.push(pkg_name.to_owned());
            return Err(format!("Dependency cycle detected: {}", chain.join(" -> ")));
        }
        if self.resolved.contains_key(pkg_name) {
            return Ok(());
        }

        let (entry, bundle_bytes) =
            self.store
                .read_bundle_bytes(pkg_name, pkg_version, self.allow_yanked)?;
        let (_, files) = bundle::parse_and_verify_bundle(&bundle_bytes, &entry.sha256)?;
        let manifest_bytes = files
            .iter()
            .find(|f| f.rel_path == "sn.toml")
            .ok_or_else(|| format!("Package {pkg_name}@{pkg_version} missing sn.toml."))?;
        let manifest_text = std::str::from_utf8(&manifest_bytes.bytes)
            .map_err(|e| format!("sn.toml for {pkg_name}@{pkg_version} is invalid UTF-8: {e}"))?;
        let manifest = pkg::parse_manifest(manifest_text)
            .map_err(|e| format!("Invalid sn.toml for {pkg_name}@{pkg_version}: {e}"))?;

        self.active_stack.push(pkg_name.to_owned());
        for (dep_key, dep_spec) in &manifest.dependencies {
            let dep_entry = pick_latest_version(self.all_entries, dep_key, self.allow_yanked)?;
            let child_dir = dep_dir_name(dep_key, &dep_spec.path)?;
            self.visit(&dep_entry.name, &dep_entry.version, child_dir)?;
        }
        self.active_stack.pop();

        self.resolved.insert(
            pkg_name.to_owned(),
            ResolvedNode {
                entry,
                dir_name,
                bundle_bytes,
            },
        );
        self.topo_order.push(pkg_name.to_owned());
        Ok(())
    }
}

/// Resolves the transitive dependency closure for `root_name@root_version`, unpacks every
/// verified package into `dest_dir/<dir_name>`, and writes `dest_dir/sn.depot.yaml`.
pub fn resolve_closure(
    store: &RegistryStore,
    root_name: &str,
    root_version: &str,
    dest_dir: &Path,
    allow_yanked: bool,
) -> Result<DepotManifest, String> {
    let all_entries = store.list()?;
    let root_dir_name = dep_dir_name(root_name, "")?;
    let mut ctx = ResolveCtx {
        store,
        all_entries: &all_entries,
        allow_yanked,
        active_stack: Vec::new(),
        resolved: BTreeMap::new(),
        topo_order: Vec::new(),
    };
    ctx.visit(root_name, root_version, root_dir_name)?;
    let ResolveCtx {
        resolved,
        topo_order,
        ..
    } = ctx;

    // Ensure no two packages map to the same output directory name.
    let mut seen_dirs = BTreeSet::new();
    for node in resolved.values() {
        if !seen_dirs.insert(node.dir_name.clone()) {
            return Err(format!("Depot directory collision on '{}'.", node.dir_name));
        }
    }

    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed creating '{}': {e}", dest_dir.display()))?;

    let mut packages = Vec::with_capacity(topo_order.len());
    for pkg_name in &topo_order {
        if let Some(node) = resolved.get(pkg_name) {
            let pkg_out = dest_dir.join(&node.dir_name);
            bundle::verify_and_unpack_bundle(&node.bundle_bytes, &node.entry.sha256, &pkg_out)?;
            packages.push(DepotEntry {
                name: node.entry.name.clone(),
                version: node.entry.version.clone(),
                dir_name: node.dir_name.clone(),
                sha256: node.entry.sha256.clone(),
                mcu_ready: node.entry.mcu_ready,
            });
        }
    }
    packages.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.version.cmp(&b.version)));

    let depot = DepotManifest {
        schema_version: 1,
        root_name: root_name.to_owned(),
        root_version: root_version.to_owned(),
        packages,
    };
    let rendered = render_depot_yaml(&depot);
    let depot_path = dest_dir.join(DEPOT_FILENAME);
    fs::write(&depot_path, rendered)
        .map_err(|e| format!("Failed writing '{}': {e}", depot_path.display()))?;
    Ok(depot)
}

/// Verifies every materialized package in `depot_dir` against `sn.depot.yaml` and `sn.lock`.
pub fn verify_depot(depot_dir: &Path) -> Result<DepotManifest, String> {
    let depot_path = depot_dir.join(DEPOT_FILENAME);
    let raw = fs::read_to_string(&depot_path)
        .map_err(|e| format!("Failed reading '{}': {e}", depot_path.display()))?;
    let depot = parse_depot_yaml(&raw)?;
    if depot.schema_version != 1 {
        return Err(format!(
            "Unsupported sn.depot.yaml schema_version {}.",
            depot.schema_version
        ));
    }
    if depot.packages.is_empty() {
        return Err("sn.depot.yaml contains zero packages.".to_owned());
    }

    for entry in &depot.packages {
        bundle::validate_safe_rel_path(&entry.dir_name)?;
        if entry.dir_name.contains('/') {
            return Err(format!("Unsafe depot dir_name '{}'.", entry.dir_name));
        }
        let manifest_path = depot_dir.join(&entry.dir_name).join("sn.toml");
        if !manifest_path.is_file() {
            return Err(format!(
                "Missing materialized manifest '{}' for {}@{}.",
                manifest_path.display(),
                entry.name,
                entry.version
            ));
        }
        let packed =
            bundle::pack_package(&manifest_path, TargetProfile::HostOsSlab).map_err(|e| {
                format!(
                    "Integrity check failed for {}@{}: {e}",
                    entry.name, entry.version
                )
            })?;
        if packed.bundle_sha256 != entry.sha256 {
            return Err(format!(
                "SHA-256 mismatch for materialized {}@{}: expected {}, got {}.",
                entry.name, entry.version, entry.sha256, packed.bundle_sha256
            ));
        }
        if packed.name != entry.name || packed.version != entry.version {
            return Err(format!(
                "Metadata mismatch in '{}': expected {}@{}, found {}@{}.",
                entry.dir_name, entry.name, entry.version, packed.name, packed.version
            ));
        }
    }
    Ok(depot)
}

fn unquote_yaml(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn render_depot_yaml(depot: &DepotManifest) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "schema_version: {}", depot.schema_version);
    let _ = writeln!(out, "root_name: \"{}\"", depot.root_name);
    let _ = writeln!(out, "root_version: \"{}\"", depot.root_version);
    let _ = writeln!(out, "packages:");
    for p in &depot.packages {
        let _ = writeln!(out, "  - name: \"{}\"", p.name);
        let _ = writeln!(out, "    version: \"{}\"", p.version);
        let _ = writeln!(out, "    dir_name: \"{}\"", p.dir_name);
        let _ = writeln!(out, "    sha256: \"{}\"", p.sha256);
        let _ = writeln!(out, "    mcu_ready: {}", p.mcu_ready);
    }
    out
}

fn parse_depot_yaml(yaml: &str) -> Result<DepotManifest, String> {
    let mut schema_version = 0u32;
    let mut root_name = String::new();
    let mut root_version = String::new();
    let mut packages = Vec::new();
    let mut cur: Option<DepotEntry> = None;

    for raw_line in yaml.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "packages:" {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("schema_version:")
            && cur.is_none()
        {
            schema_version = rest
                .trim()
                .parse::<u32>()
                .map_err(|e| format!("Bad schema_version '{rest}': {e}"))?;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("root_name:")
            && cur.is_none()
        {
            root_name = unquote_yaml(rest);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("root_version:")
            && cur.is_none()
        {
            root_version = unquote_yaml(rest);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- name:") {
            if let Some(prev) = cur.take() {
                packages.push(prev);
            }
            cur = Some(DepotEntry {
                name: unquote_yaml(rest),
                version: String::new(),
                dir_name: String::new(),
                sha256: String::new(),
                mcu_ready: false,
            });
            continue;
        }
        let Some(entry) = cur.as_mut() else {
            return Err(format!("Unexpected line in sn.depot.yaml: '{trimmed}'."));
        };
        if let Some(rest) = trimmed.strip_prefix("version:") {
            entry.version = unquote_yaml(rest);
        } else if let Some(rest) = trimmed.strip_prefix("dir_name:") {
            entry.dir_name = unquote_yaml(rest);
        } else if let Some(rest) = trimmed.strip_prefix("sha256:") {
            entry.sha256 = unquote_yaml(rest);
        } else if let Some(rest) = trimmed.strip_prefix("mcu_ready:") {
            entry.mcu_ready = rest.trim() == "true";
        } else {
            return Err(format!("Unknown sn.depot.yaml key: '{trimmed}'."));
        }
    }
    if let Some(last) = cur.take() {
        packages.push(last);
    }
    Ok(DepotManifest {
        schema_version,
        root_name,
        root_version,
        packages,
    })
}
