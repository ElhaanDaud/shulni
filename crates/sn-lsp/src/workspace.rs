//! Workspace-wide `sn.toml` discovery, path-dependency traversal, and source merging.

use crate::analysis::DocumentState;
use crate::text_pos::PositionEncoding;
use srx_sn::depot::{self, DepotIndex};
use srx_sn::pkg;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_ANCESTOR_DEPTH: usize = 8;
const MAX_SCAN_DEPTH: usize = 3;

/// Shared read-only view of open buffers, workspace root, and optional air-gapped depot.
#[derive(Clone, Copy, Debug)]
pub struct WorkspaceScope<'a> {
    pub open_docs: &'a BTreeMap<String, DocumentState>,
    pub workspace_root: Option<&'a Path>,
    pub depot_dir: Option<&'a Path>,
    /// Unit of every LSP `character` in results built from this scope.
    pub position_encoding: PositionEncoding,
}

/// Returns `true` when normalized `path` lies strictly inside normalized `dir`.
pub fn is_path_inside_dir(path: &Path, dir: &Path) -> bool {
    normalize_path(path).starts_with(normalize_path(dir))
}

/// Normalizes a filesystem path into a stable lookup key.
pub fn normalize_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Converts a local filesystem path into a `file://` URI.
pub fn path_to_file_uri(path: &Path) -> String {
    let norm = normalize_path(path);
    let raw = norm.display().to_string().replace('\\', "/");
    if raw.starts_with('/') {
        format!("file://{raw}")
    } else {
        format!("file:///{raw}")
    }
}

/// Walks up at most `MAX_ANCESTOR_DEPTH` ancestors from `doc_path` to locate `sn.toml`.
pub fn find_package_manifest(doc_path: &Path) -> Option<PathBuf> {
    let start = if doc_path.is_file() {
        doc_path.parent()?
    } else {
        doc_path.parent().unwrap_or(doc_path)
    };
    let mut current = Some(start);
    for _ in 0..MAX_ANCESTOR_DEPTH {
        let dir = current?;
        let candidate = dir.join("sn.toml");
        if candidate.is_file() {
            return Some(normalize_path(&candidate));
        }
        current = dir.parent();
    }
    None
}

/// Recursively collects `.sn` files belonging to `manifest_path` and its local path dependencies.
pub fn collect_package_files(manifest_path: &Path) -> Vec<PathBuf> {
    collect_package_files_with_depot(manifest_path, None)
}

/// Recursively collects `.sn` files, resolving dependencies strictly from `depot_dir` when set.
pub fn collect_package_files_with_depot(
    manifest_path: &Path,
    depot_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let loaded_depot = depot_dir.map(|dir| (dir, depot::load_depot_index(dir).ok()));
    let depot_ref = loaded_depot.as_ref().map(|(dir, idx)| (*dir, idx.as_ref()));
    let mut visited_manifests = BTreeSet::new();
    let mut files = BTreeSet::new();
    collect_pkg_recursive(manifest_path, depot_ref, &mut visited_manifests, &mut files);
    files.into_iter().collect()
}

fn collect_pkg_recursive(
    manifest_path: &Path,
    depot: Option<(&Path, Option<&DepotIndex>)>,
    visited_manifests: &mut BTreeSet<PathBuf>,
    files: &mut BTreeSet<PathBuf>,
) {
    let norm_manifest = normalize_path(manifest_path);
    if !visited_manifests.insert(norm_manifest.clone()) {
        return;
    }
    let Some(root_dir) = norm_manifest.parent() else {
        return;
    };
    let src_dir = root_dir.join("src");
    if src_dir.is_dir() {
        collect_sn_dir(&src_dir, 0, files);
    } else {
        collect_sn_dir(root_dir, 0, files);
    }
    let Ok(manifest_text) = fs::read_to_string(&norm_manifest) else {
        return;
    };
    let Ok(manifest) = pkg::parse_manifest(&manifest_text) else {
        return;
    };
    for (dep_name, dep) in &manifest.dependencies {
        let dep_manifest = if let Some((depot_dir, maybe_index)) = depot {
            let Some(index) = maybe_index else {
                continue;
            };
            let Some(entry) = index.packages.get(dep_name) else {
                continue;
            };
            depot_dir.join(&entry.dir_name).join("sn.toml")
        } else {
            root_dir.join(&dep.path).join("sn.toml")
        };
        if dep_manifest.is_file() {
            collect_pkg_recursive(&dep_manifest, depot, visited_manifests, files);
        }
    }
}

fn collect_sn_dir(dir: &Path, depth: usize, files: &mut BTreeSet<PathBuf>) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | ".git" | "node_modules") {
                continue;
            }
            collect_sn_dir(&path, depth + 1, files);
        } else if path.extension().and_then(|e| e.to_str()) == Some("sn") {
            files.insert(normalize_path(&path));
        }
    }
}

/// Discovers `sn.toml` manifests inside `root` up to `MAX_SCAN_DEPTH`.
pub fn discover_workspace_manifests(root: &Path) -> Vec<PathBuf> {
    let mut manifests = BTreeSet::new();
    scan_manifests(root, 0, &mut manifests);
    manifests.into_iter().collect()
}

fn scan_manifests(dir: &Path, depth: usize, out: &mut BTreeSet<PathBuf>) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let manifest = dir.join("sn.toml");
    if manifest.is_file() {
        out.insert(normalize_path(&manifest));
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut subdirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    subdirs.sort();
    for sub in subdirs {
        let name = sub.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches!(name, "target" | ".git" | "node_modules") {
            continue;
        }
        scan_manifests(&sub, depth + 1, out);
    }
}

/// Merges disk `.sn` sources from discovered `sn.toml` packages with `open_docs` taking precedence.
pub fn collect_workspace_sources(
    active_doc: Option<&DocumentState>,
    open_docs: &BTreeMap<String, DocumentState>,
    workspace_root: Option<&Path>,
) -> BTreeMap<PathBuf, String> {
    collect_workspace_sources_with_depot(
        active_doc,
        WorkspaceScope {
            open_docs,
            workspace_root,
            depot_dir: None,
            position_encoding: PositionEncoding::default(),
        },
    )
}

/// Merges disk `.sn` sources using `scope`, resolving deps strictly from `scope.depot_dir` when set.
pub fn collect_workspace_sources_with_depot(
    active_doc: Option<&DocumentState>,
    scope: WorkspaceScope<'_>,
) -> BTreeMap<PathBuf, String> {
    let mut manifests = BTreeSet::new();
    if let Some(doc) = active_doc
        && let Some(m) = find_package_manifest(Path::new(&doc.path))
    {
        manifests.insert(m);
    }
    for doc in scope.open_docs.values() {
        if let Some(m) = find_package_manifest(Path::new(&doc.path)) {
            manifests.insert(m);
        }
    }
    if let Some(root) = scope.workspace_root {
        for m in discover_workspace_manifests(root) {
            manifests.insert(m);
        }
    }

    let mut sources = BTreeMap::new();
    for manifest in manifests {
        for path in collect_package_files_with_depot(&manifest, scope.depot_dir) {
            if let Ok(text) = fs::read_to_string(&path) {
                sources.insert(path, text);
            }
        }
    }
    // Open buffers override disk contents so dirty edits stay immediately visible.
    for doc in scope.open_docs.values() {
        sources.insert(normalize_path(Path::new(&doc.path)), doc.text.clone());
    }
    if let Some(doc) = active_doc {
        sources.insert(normalize_path(Path::new(&doc.path)), doc.text.clone());
    }
    sources
}
