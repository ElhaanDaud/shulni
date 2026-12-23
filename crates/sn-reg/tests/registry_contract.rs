//! End-to-end contract tests for `sn-reg` (`SN-FF-032`).

use sn_reg::bundle::{self, BundleFile};
use sn_reg::store::RegistryStore;
use srx_sn::ir::TargetProfile;
use srx_sn::pkg;
use srx_sn::sha256::sha256_hex;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("sn-reg-{label}-{}-{nanos}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn repo_root() -> Result<PathBuf, String> {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .ok_or_else(|| "failed locating repo root".to_owned())
}

#[test]
fn publish_all_five_repo_packages_audit_and_verify_reproducibility() -> Result<(), String> {
    let root = repo_root()?;
    let reg_dir = temp_dir("all-five");
    let store = RegistryStore::open(reg_dir.clone());

    let manifests = [
        ("stdlib/sn-base/sn.toml", false),
        ("stdlib/sn-sys/sn.toml", false),
        ("stdlib/prangri-core/sn.toml", true),
        ("stdlib/sharbh-core/sn.toml", true),
        ("crates/srx-sn/wave4/selfhost/sn.toml", true),
    ];

    let mut published = Vec::new();
    for (rel, expect_mcu_ready) in manifests {
        let m_path = root.join(rel);
        let entry = store.publish(&m_path, TargetProfile::HostOsSlab)?;
        assert_eq!(
            entry.mcu_ready, expect_mcu_ready,
            "unexpected mcu_ready for {rel}"
        );
        // Idempotent re-publish returns exact same SHA-256.
        let again = store.publish(&m_path, TargetProfile::HostOsSlab)?;
        assert_eq!(
            entry.sha256, again.sha256,
            "non-deterministic hash for {rel}"
        );
        published.push(entry);
    }

    let report = store.audit_all()?;
    assert_eq!(report.total_entries, 5);
    assert_eq!(report.verified, 5);
    assert!(
        report.failures.is_empty(),
        "audit failures: {:?}",
        report.failures
    );

    // Unpacked sn_base copy passes verify_lockfile + check_package_with_profile.
    let fetch_dir = temp_dir("unpacked-sn-base");
    let summary = store.fetch("sn_base", &published[0].version, &fetch_dir, false)?;
    assert_eq!(summary.bundle_sha256, published[0].sha256);
    let unpacked_manifest = fetch_dir.join("sn.toml");
    let loaded = pkg::load_package(&unpacked_manifest).map_err(|e| format!("{e:?}"))?;
    let lock_text = fs::read_to_string(fetch_dir.join("sn.lock")).map_err(|e| e.to_string())?;
    pkg::verify_lockfile(&lock_text, &loaded.lock)?;
    let _ = pkg::check_package_with_profile(&unpacked_manifest, TargetProfile::HostOsSlab)
        .map_err(|e| format!("{e:?}"))?;

    let _ = fs::remove_dir_all(&reg_dir);
    let _ = fs::remove_dir_all(&fetch_dir);
    Ok(())
}

#[test]
fn tamper_detection_immutability_yank_traversal_and_secret_scrubbing() -> Result<(), String> {
    let dir = temp_dir("security");
    let pkg_dir = dir.join("demo_pkg");
    let src_dir = pkg_dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;

    let manifest = "\
[package]
name = \"demo_reg\"
version = \"0.1.0\"
entry = \"src/lib.sn\"

[dependencies]
";
    let lib_v1 = "pub fn answer() -> U32 ! {} {\n    42\n}\n";
    fs::write(pkg_dir.join("sn.toml"), manifest).map_err(|e| e.to_string())?;
    fs::write(src_dir.join("lib.sn"), lib_v1).map_err(|e| e.to_string())?;
    let loaded = pkg::load_package(&pkg_dir.join("sn.toml")).map_err(|e| format!("{e:?}"))?;
    fs::write(pkg_dir.join("sn.lock"), pkg::render_lockfile(&loaded.lock))
        .map_err(|e| e.to_string())?;

    let reg_dir = dir.join("registry");
    let store = RegistryStore::open(reg_dir.clone());
    let entry = store.publish(&pkg_dir.join("sn.toml"), TargetProfile::McuStaticVault)?;
    assert!(entry.mcu_ready);

    // Immutability: modifying source with same (name, version) must fail publish.
    fs::write(
        src_dir.join("lib.sn"),
        "pub fn answer() -> U32 ! {} {\n    43\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let loaded2 = pkg::load_package(&pkg_dir.join("sn.toml")).map_err(|e| format!("{e:?}"))?;
    fs::write(pkg_dir.join("sn.lock"), pkg::render_lockfile(&loaded2.lock))
        .map_err(|e| e.to_string())?;
    let conflict = store.publish(&pkg_dir.join("sn.toml"), TargetProfile::McuStaticVault);
    assert!(conflict.is_err(), "expected immutable release conflict");

    // Yank blocks fetch unless allow_yanked=true.
    store.yank("demo_reg", "0.1.0")?;
    let out_dir = dir.join("out");
    assert!(store.fetch("demo_reg", "0.1.0", &out_dir, false).is_err());
    let ok = store.fetch("demo_reg", "0.1.0", &out_dir, true)?;
    assert_eq!(ok.bundle_sha256, entry.sha256);

    // Tamper detection: flipping 1 byte breaks audit_all and fetch.
    let blob_path = reg_dir
        .join("blobs")
        .join("sha256")
        .join(format!("{}.bundle", entry.sha256));
    let mut blob = fs::read(&blob_path).map_err(|e| e.to_string())?;
    if let Some(last) = blob.last_mut() {
        *last ^= 0x01;
    }
    fs::write(&blob_path, &blob).map_err(|e| e.to_string())?;
    let audit = store.audit_all()?;
    assert_eq!(audit.verified, 0);
    assert_eq!(audit.failures.len(), 1);
    assert!(
        store
            .fetch("demo_reg", "0.1.0", &dir.join("bad_out"), true)
            .is_err()
    );

    // Path traversal rejected fail-closed.
    assert!(bundle::validate_safe_rel_path("../evil.sn").is_err());
    assert!(bundle::validate_safe_rel_path("/etc/passwd").is_err());
    assert!(bundle::validate_safe_rel_path("src\\win.sn").is_err());

    // K-INV-12 secret prefix rejected during bundle encode/decode.
    let secret_bytes = b"let k = \"sk_live_deadbeef\"\n".to_vec();
    let (sec_bundle, sec_hash) = bundle::encode_bundle(
        "sec",
        "0.1.0",
        "0",
        "0",
        true,
        1,
        vec![BundleFile {
            rel_path: "src/lib.sn".to_owned(),
            sha256: sha256_hex(&secret_bytes),
            bytes: secret_bytes,
        }],
    )?;
    assert!(bundle::verify_and_unpack_bundle(&sec_bundle, &sec_hash, &dir.join("sec")).is_err());

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn cli_end_to_end_version_publish_list_audit_fetch_and_yank() -> Result<(), String> {
    let root = repo_root()?;
    let bin = env!("CARGO_BIN_EXE_sn-reg");
    let dir = temp_dir("cli");
    let reg_dir = dir.join("reg");
    let out_dir = dir.join("fetched");

    let ver = Command::new(bin)
        .arg("--version")
        .output()
        .map_err(|e| e.to_string())?;
    assert!(ver.status.success());
    assert!(
        String::from_utf8_lossy(&ver.stdout)
            .contains(&format!("sn-reg {}", env!("CARGO_PKG_VERSION")))
    );

    let pub_out = Command::new(bin)
        .args(["publish", "--registry"])
        .arg(&reg_dir)
        .arg(root.join("stdlib/prangri-core/sn.toml"))
        .args(["--profile", "rp2350"])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        pub_out.status.success(),
        "publish failed: {}",
        String::from_utf8_lossy(&pub_out.stderr)
    );
    assert!(String::from_utf8_lossy(&pub_out.stdout).contains("prangri_core@0.2.0"));

    let list_out = Command::new(bin)
        .args(["list", "--registry"])
        .arg(&reg_dir)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(list_out.status.success());
    assert!(String::from_utf8_lossy(&list_out.stdout).contains("prangri_core@0.2.0"));

    let audit_out = Command::new(bin)
        .args(["audit", "--registry"])
        .arg(&reg_dir)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(audit_out.status.success());
    assert!(String::from_utf8_lossy(&audit_out.stdout).contains("1/1"));

    let fetch_out = Command::new(bin)
        .args(["fetch", "--registry"])
        .arg(&reg_dir)
        .args(["prangri_core", "0.2.0", "--out"])
        .arg(&out_dir)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(fetch_out.status.success());
    assert!(out_dir.join("sn.toml").is_file());
    assert!(out_dir.join("sn.lock").is_file());

    let yank_out = Command::new(bin)
        .args(["yank", "--registry"])
        .arg(&reg_dir)
        .args(["prangri_core", "0.2.0"])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(yank_out.status.success());

    let denied = Command::new(bin)
        .args(["fetch", "--registry"])
        .arg(&reg_dir)
        .args(["prangri_core", "0.2.0", "--out"])
        .arg(dir.join("denied"))
        .output()
        .map_err(|e| e.to_string())?;
    assert!(!denied.status.success());

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
