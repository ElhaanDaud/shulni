use sn_site::build_site;
use sn_site::cli::{BuildOptions, CANONICAL_ORIGIN, SiteTarget};
use sn_site::diagrams::{compile_mermaid_layout, rects_overlap};
use sn_site::ingest::ingest_repo;
use sn_site::theme::parse_shulni_toml;
use sn_site::verify::verify_site;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("../.."))
}

fn temp_out(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("sn-site-test-{label}-{nanos}"))
}

#[test]
fn website_target_builds_and_verifies_all_invariants() -> Result<(), String> {
    let repo = repo_root();
    let out = temp_out("website");
    let manifest = build_site(&BuildOptions {
        target: SiteTarget::Website,
        repo,
        out: out.clone(),
        origin: "https://shulni.sharbh.dev".to_owned(),
        base_path: "/".to_owned(),
    })
    .map_err(|e| e.to_string())?;

    assert_eq!(manifest.js_file_count, 0);
    assert_eq!(manifest.wasm_file_count, 0);
    assert_eq!(manifest.broken_link_count, 0);
    assert_eq!(manifest.security_header_mode, "http_headers");
    assert_eq!(manifest.gate_count, 25);
    assert_eq!(manifest.g2_task_count, 30);
    assert_eq!(manifest.toolchain_target_count, 6);
    assert_eq!(manifest.sn_modules.len(), 10);
    assert!(manifest.max_page_gzip_bytes <= 153_600);
    assert!(out.join("_headers").is_file());
    assert!(out.join("_redirects").is_file());
    assert!(out.join("spec/stdlib-index.yaml").is_file());
    assert!(out.join("spec/grammar.lark").is_file());

    // README raw HTML normalization: no escaped `<p align=` leakage.
    let readme_html =
        fs::read_to_string(out.join("docs/readme/index.html")).map_err(|e| e.to_string())?;
    assert!(!readme_html.contains("&lt;p align="));
    assert!(readme_html.contains("<!--email_off-->"));

    // Relative links fall back to SharbhDev/shulni, not SharbhDev/sharbh.
    assert!(!readme_html.contains("github.com/SharbhDev/sharbh/blob/main/CONDUCT.md"));

    // Negative-invariant gallery emits real compiler error codes.
    let inv_html =
        fs::read_to_string(out.join("waves/invariants/index.html")).map_err(|e| e.to_string())?;
    for code in ["EFF_LEAK", "SN_IR_02", "SN_INV_01", "C11_NO_CRYPTO"] {
        assert!(inv_html.contains(code), "missing diagnostic {code}");
    }

    // All Wave 1, 3, and 4 modules verify exact ABI header parity.
    for m in &manifest.sn_modules {
        if m.wave != "0" {
            assert_eq!(m.abi_parity, Some(true), "ABI drift in {}", m.slug);
        }
    }

    // Bidirectional Trinity cross-links on homepage and llms.txt.
    let home_html = fs::read_to_string(out.join("index.html")).map_err(|e| e.to_string())?;
    let llms_txt = fs::read_to_string(out.join("llms.txt")).map_err(|e| e.to_string())?;
    for url in ["https://sharbh.dev/", "https://prangri.sharbh.dev/"] {
        assert!(home_html.contains(url), "index.html missing {url}");
        assert!(llms_txt.contains(url), "llms.txt missing {url}");
    }

    let _ = fs::remove_dir_all(&out);
    Ok(())
}

#[test]
fn gh_pages_target_rewrites_base_path_and_keeps_canonical_origin() -> Result<(), String> {
    let repo = repo_root();
    let out = temp_out("gh-pages");
    let manifest = build_site(&BuildOptions {
        target: SiteTarget::GhPages,
        repo,
        out: out.clone(),
        origin: "https://sharbhdev.github.io".to_owned(),
        base_path: "/shulni".to_owned(),
    })
    .map_err(|e| e.to_string())?;

    assert_eq!(manifest.security_header_mode, "meta_csp_only");
    assert_eq!(manifest.broken_link_count, 0);
    assert!(out.join(".nojekyll").is_file());
    assert!(!out.join("_headers").exists());

    let home = fs::read_to_string(out.join("index.html")).map_err(|e| e.to_string())?;
    assert!(home.contains("href=\"/shulni/waves/\""));
    assert!(home.contains(&format!(
        "<link rel=\"canonical\" href=\"{CANONICAL_ORIGIN}/\">"
    )));
    assert!(home.contains("<meta name=\"robots\" content=\"noindex\">"));
    assert!(home.contains("<meta http-equiv=\"Content-Security-Policy\""));

    let _ = fs::remove_dir_all(&out);
    Ok(())
}

#[test]
fn shulni_toml_rejects_missing_sections() {
    let bad = "[themes.shulni-dark]\npolarity = \"dark\"\n";
    assert!(parse_shulni_toml(bad).is_err());
}

#[test]
fn mermaid_compiler_parses_dotted_labeled_edges_without_overlap() -> Result<(), String> {
    let src = "\
flowchart TD
    A[\"Node A\"] --> B[\"Node B\"]
    B -. \"SRX_GUI_BACKEND=srx-sbc or gpui\" .-> C[\"Node C\"]
";
    let (rects, svg) =
        compile_mermaid_layout(src).ok_or_else(|| "failed to compile mermaid".to_owned())?;
    assert_eq!(rects.len(), 3);
    assert!(svg.contains("mmd-edge--dashed"));
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            assert!(!rects_overlap(rects[i], rects[j]));
        }
    }
    Ok(())
}

#[test]
fn ingest_validates_expected_counts() -> Result<(), String> {
    let data = ingest_repo(&repo_root()).map_err(|e| e.to_string())?;
    assert_eq!(data.gates.primary.len(), 18);
    assert_eq!(data.gates.pqc.len(), 7);
    assert_eq!(data.g2.tasks.len(), 30);
    assert_eq!(data.toolchains.len(), 6);
    assert!(data.stdlib_index_tokens <= 2000);
    Ok(())
}

#[test]
fn verify_rejects_inline_style_and_duplicate_id() -> Result<(), String> {
    let repo = repo_root();
    let dir = temp_out("bad-verify");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(
        dir.join("_headers"),
        "/*\n  Content-Security-Policy: script-src 'none'; frame-ancestors 'none'; form-action 'none'\n  X-Frame-Options: DENY\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        dir.join("index.html"),
        "<html><head><title>A</title></head><body><!--email_off--><div style=\"color:red\">x</div><!--/email_off--></body></html>",
    )
    .map_err(|e| e.to_string())?;
    assert!(verify_site(&repo, &dir, SiteTarget::Website, "/").is_err());

    fs::write(
        dir.join("index.html"),
        "<html><head><title>A</title></head><body><!--email_off--><div id=\"dup\"></div><div id=\"dup\"></div><!--/email_off--></body></html>",
    )
    .map_err(|e| e.to_string())?;
    assert!(verify_site(&repo, &dir, SiteTarget::Website, "/").is_err());

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
