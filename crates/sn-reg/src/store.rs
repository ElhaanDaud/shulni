//! Content-addressed filesystem registry (`index.yaml` + `blobs/sha256/<hex>.bundle`).

use crate::bundle::{self, BundleSummary};
use srx_sn::ir::TargetProfile;
use srx_sn::sha256::sha256_hex;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// One immutable release entry in `index.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryEntry {
    pub name: String,
    pub version: String,
    pub sha256: String,
    pub manifest_sha256: String,
    pub lock_sha256: String,
    pub module_count: u32,
    pub mcu_ready: bool,
    pub yanked: bool,
}

/// Result of auditing every blob referenced in `index.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditReport {
    pub total_entries: usize,
    pub verified: usize,
    pub failures: Vec<String>,
}

/// Local `SHA-256` content-addressed Shulni package registry.
#[derive(Clone, Debug)]
pub struct RegistryStore {
    root: PathBuf,
}

impl RegistryStore {
    /// Opens (or initializes on first write) a registry rooted at `root`.
    pub fn open(root: PathBuf) -> Self {
        Self { root }
    }

    /// Returns the registry root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("index.yaml")
    }

    fn blob_path(&self, sha256: &str) -> PathBuf {
        self.root
            .join("blobs")
            .join("sha256")
            .join(format!("{sha256}.bundle"))
    }

    /// Lists all published entries sorted deterministically by `(name, version)`.
    pub fn list(&self) -> Result<Vec<RegistryEntry>, String> {
        let path = self.index_path();
        if !path.is_file() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
        parse_index_yaml(&raw)
    }

    fn save_index(&self, mut entries: Vec<RegistryEntry>) -> Result<(), String> {
        entries.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.version.cmp(&b.version)));
        fs::create_dir_all(&self.root)
            .map_err(|e| format!("Failed creating '{}': {e}", self.root.display()))?;
        let rendered = render_index_yaml(&entries);
        let path = self.index_path();
        fs::write(&path, rendered)
            .map_err(|e| format!("Failed writing '{}': {e}", path.display()))?;
        Ok(())
    }

    /// Packs, verifies, stores immutably, and indexes one `.sn` package release.
    pub fn publish(
        &self,
        manifest_path: &Path,
        profile: TargetProfile,
    ) -> Result<RegistryEntry, String> {
        let packed = bundle::pack_package(manifest_path, profile)?;
        let mut entries = self.list()?;
        if let Some(existing) = entries
            .iter()
            .find(|e| e.name == packed.name && e.version == packed.version)
        {
            if existing.sha256 == packed.bundle_sha256 {
                return Ok(existing.clone());
            }
            return Err(format!(
                "Immutable release conflict for {}@{}: existing {}, new {}.",
                packed.name, packed.version, existing.sha256, packed.bundle_sha256
            ));
        }

        let blob_path = self.blob_path(&packed.bundle_sha256);
        if blob_path.is_file() {
            let existing_bytes = fs::read(&blob_path)
                .map_err(|e| format!("Failed reading '{}': {e}", blob_path.display()))?;
            let actual = sha256_hex(&existing_bytes);
            if actual != packed.bundle_sha256 {
                return Err(format!(
                    "Existing blob '{}' failed integrity check (got {actual}).",
                    blob_path.display()
                ));
            }
        } else {
            if let Some(parent) = blob_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating '{}': {e}", parent.display()))?;
            }
            fs::write(&blob_path, &packed.bundle_bytes)
                .map_err(|e| format!("Failed writing '{}': {e}", blob_path.display()))?;
        }

        let entry = RegistryEntry {
            name: packed.name,
            version: packed.version,
            sha256: packed.bundle_sha256,
            manifest_sha256: packed.manifest_sha256,
            lock_sha256: packed.lock_sha256,
            module_count: packed.module_count,
            mcu_ready: packed.mcu_ready,
            yanked: false,
        };
        entries.push(entry.clone());
        self.save_index(entries)?;
        Ok(entry)
    }

    /// Reads and verifies the raw bundle bytes for `name@version` without unpacking.
    pub fn read_bundle_bytes(
        &self,
        name: &str,
        version: &str,
        allow_yanked: bool,
    ) -> Result<(RegistryEntry, Vec<u8>), String> {
        let entries = self.list()?;
        let entry = entries
            .into_iter()
            .find(|e| e.name == name && e.version == version)
            .ok_or_else(|| format!("Package {name}@{version} not found in registry."))?;
        if entry.yanked && !allow_yanked {
            return Err(format!(
                "Package {name}@{version} is yanked (pass --allow-yanked to override)."
            ));
        }
        let blob_path = self.blob_path(&entry.sha256);
        let bytes = fs::read(&blob_path)
            .map_err(|e| format!("Failed reading blob '{}': {e}", blob_path.display()))?;
        Ok((entry, bytes))
    }

    /// Fetches, verifies `SHA-256`, and unpacks `name@version` into `dest_dir`.
    pub fn fetch(
        &self,
        name: &str,
        version: &str,
        dest_dir: &Path,
        allow_yanked: bool,
    ) -> Result<BundleSummary, String> {
        let (entry, bytes) = self.read_bundle_bytes(name, version, allow_yanked)?;
        bundle::verify_and_unpack_bundle(&bytes, &entry.sha256, dest_dir)
    }

    /// Marks `name@version` as yanked in `index.yaml` without deleting the immutable blob.
    pub fn yank(&self, name: &str, version: &str) -> Result<(), String> {
        let mut entries = self.list()?;
        let entry = entries
            .iter_mut()
            .find(|e| e.name == name && e.version == version)
            .ok_or_else(|| format!("Package {name}@{version} not found in registry."))?;
        entry.yanked = true;
        self.save_index(entries)
    }

    /// Verifies every indexed entry has an intact content-addressed blob and valid file hashes.
    pub fn audit_all(&self) -> Result<AuditReport, String> {
        let entries = self.list()?;
        let mut verified = 0usize;
        let mut failures = Vec::new();
        for entry in &entries {
            let blob_path = self.blob_path(&entry.sha256);
            let bytes = match fs::read(&blob_path) {
                Ok(b) => b,
                Err(e) => {
                    failures.push(format!(
                        "{}@{}: missing blob ({e})",
                        entry.name, entry.version
                    ));
                    continue;
                }
            };
            match bundle::parse_and_verify_bundle(&bytes, &entry.sha256) {
                Ok((summary, _)) => {
                    if summary.name != entry.name || summary.version != entry.version {
                        failures.push(format!(
                            "{}@{}: metadata mismatch ({}@{})",
                            entry.name, entry.version, summary.name, summary.version
                        ));
                    } else {
                        verified += 1;
                    }
                }
                Err(err) => {
                    failures.push(format!("{}@{}: {err}", entry.name, entry.version));
                }
            }
        }
        Ok(AuditReport {
            total_entries: entries.len(),
            verified,
            failures,
        })
    }
}

fn unquote_yaml(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn render_index_yaml(entries: &[RegistryEntry]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "schema_version: 1");
    let _ = writeln!(out, "entries:");
    for e in entries {
        let _ = writeln!(out, "  - name: \"{}\"", e.name);
        let _ = writeln!(out, "    version: \"{}\"", e.version);
        let _ = writeln!(out, "    sha256: \"{}\"", e.sha256);
        let _ = writeln!(out, "    manifest_sha256: \"{}\"", e.manifest_sha256);
        let _ = writeln!(out, "    lock_sha256: \"{}\"", e.lock_sha256);
        let _ = writeln!(out, "    module_count: {}", e.module_count);
        let _ = writeln!(out, "    mcu_ready: {}", e.mcu_ready);
        let _ = writeln!(out, "    yanked: {}", e.yanked);
    }
    out
}

fn parse_index_yaml(yaml: &str) -> Result<Vec<RegistryEntry>, String> {
    let mut entries = Vec::new();
    let mut cur: Option<RegistryEntry> = None;
    for raw_line in yaml.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("schema_version:")
            || trimmed == "entries:"
        {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- name:") {
            if let Some(prev) = cur.take() {
                entries.push(prev);
            }
            cur = Some(RegistryEntry {
                name: unquote_yaml(rest),
                version: String::new(),
                sha256: String::new(),
                manifest_sha256: String::new(),
                lock_sha256: String::new(),
                module_count: 0,
                mcu_ready: false,
                yanked: false,
            });
            continue;
        }
        let Some(entry) = cur.as_mut() else {
            return Err(format!("Unexpected line in index.yaml: '{trimmed}'."));
        };
        if let Some(rest) = trimmed.strip_prefix("version:") {
            entry.version = unquote_yaml(rest);
        } else if let Some(rest) = trimmed.strip_prefix("sha256:") {
            entry.sha256 = unquote_yaml(rest);
        } else if let Some(rest) = trimmed.strip_prefix("manifest_sha256:") {
            entry.manifest_sha256 = unquote_yaml(rest);
        } else if let Some(rest) = trimmed.strip_prefix("lock_sha256:") {
            entry.lock_sha256 = unquote_yaml(rest);
        } else if let Some(rest) = trimmed.strip_prefix("module_count:") {
            entry.module_count = rest
                .trim()
                .parse::<u32>()
                .map_err(|e| format!("Bad module_count '{rest}': {e}"))?;
        } else if let Some(rest) = trimmed.strip_prefix("mcu_ready:") {
            entry.mcu_ready = rest.trim() == "true";
        } else if let Some(rest) = trimmed.strip_prefix("yanked:") {
            entry.yanked = rest.trim() == "true";
        } else {
            return Err(format!("Unknown index.yaml key: '{trimmed}'."));
        }
    }
    if let Some(last) = cur.take() {
        entries.push(last);
    }
    Ok(entries)
}
