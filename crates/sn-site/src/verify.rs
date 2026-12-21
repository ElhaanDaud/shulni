use crate::cli::SiteTarget;
use crate::error::SiteError;
use flate2::Compression;
use flate2::GzBuilder;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PAGE_GZIP_HARD_CAP: usize = 153_600;
pub const GH_PAGES_MAX_BYTES: u64 = 25 * 1024 * 1024;
pub const LLMS_FULL_MAX_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone)]
pub struct VerifyStats {
    pub js_file_count: usize,
    pub wasm_file_count: usize,
    pub max_page_gzip_bytes: usize,
    pub total_bytes: u64,
    pub broken_link_count: usize,
}

pub fn deterministic_gzip_len(bytes: &[u8]) -> Result<usize, SiteError> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .operating_system(0)
        .write(Vec::new(), Compression::best());
    encoder.write_all(bytes)?;
    let out = encoder.finish()?;
    Ok(out.len())
}

pub fn verify_site(
    repo_root: &Path,
    out_dir: &Path,
    target: SiteTarget,
    base_path: &str,
) -> Result<VerifyStats, SiteError> {
    let repo_js = count_repo_js_files(repo_root);
    if repo_js > 0 {
        return Err(SiteError::SecurityViolation(format!(
            "Repository contains {repo_js} tracked .js file(s)."
        )));
    }

    let mut js_count = 0usize;
    let mut wasm_count = 0usize;
    let mut total_bytes = 0u64;
    let mut html_files = Vec::new();
    walk_out(
        out_dir,
        &mut js_count,
        &mut wasm_count,
        &mut total_bytes,
        &mut html_files,
    )?;

    if js_count > 0 || wasm_count > 0 {
        return Err(SiteError::SecurityViolation(format!(
            "Static output contains {js_count} .js and {wasm_count} .wasm file(s); expected 0."
        )));
    }

    match target {
        SiteTarget::Website => {
            let headers_path = out_dir.join("_headers");
            if !headers_path.is_file() {
                return Err(SiteError::SecurityViolation(
                    "website output missing Cloudflare _headers file.".to_owned(),
                ));
            }
            let headers = fs::read_to_string(&headers_path)?;
            for required in [
                "script-src 'none'",
                "frame-ancestors 'none'",
                "form-action 'none'",
                "X-Frame-Options: DENY",
            ] {
                if !headers.contains(required) {
                    return Err(SiteError::SecurityViolation(format!(
                        "_headers missing required directive '{required}'."
                    )));
                }
            }
        }
        SiteTarget::GhPages => {
            if !out_dir.join(".nojekyll").is_file() {
                return Err(SiteError::SecurityViolation(
                    "gh-pages output missing .nojekyll.".to_owned(),
                ));
            }
            if total_bytes >= GH_PAGES_MAX_BYTES {
                return Err(SiteError::BudgetExceeded(format!(
                    "gh-pages output size {total_bytes} B exceeds 25 MiB limit."
                )));
            }
        }
    }

    let llms_full = out_dir.join("llms-full.txt");
    if llms_full.is_file() {
        let len = fs::metadata(&llms_full)?.len() as usize;
        if len > LLMS_FULL_MAX_BYTES {
            return Err(SiteError::BudgetExceeded(format!(
                "llms-full.txt size {len} B exceeds {LLMS_FULL_MAX_BYTES} B cap."
            )));
        }
    }

    let css_path = out_dir.join("assets/site.css");
    if css_path.is_file() {
        let css = fs::read_to_string(&css_path)?;
        check_duplicate_keyframes(&css_path, &css)?;
    }

    let mut broken = 0usize;
    let mut max_gzip = 0usize;
    let mut seen_titles: HashMap<String, String> = HashMap::new();

    for path in &html_files {
        let bytes = fs::read(path)?;
        let html = String::from_utf8_lossy(&bytes).into_owned();
        let lower = html.to_ascii_lowercase();
        for banned in [
            "<script",
            "<form",
            "href=\"javascript:",
            "src=\"javascript:",
            "action=\"javascript:",
            "formaction=\"javascript:",
            "<iframe",
            "<object",
            "onerror=",
            "onload=",
            "onclick=",
            "style=\"",
        ] {
            if lower.contains(banned) {
                return Err(SiteError::SecurityViolation(format!(
                    "{}: forbidden token '{banned}' detected.",
                    path.display()
                )));
            }
        }
        if !html.contains("<!--email_off-->") {
            return Err(SiteError::SecurityViolation(format!(
                "{}: missing <!--email_off--> Cloudflare Scrape Shield guard.",
                path.display()
            )));
        }
        if target == SiteTarget::GhPages
            && !lower.contains("http-equiv=\"content-security-policy\"")
        {
            return Err(SiteError::SecurityViolation(format!(
                "{}: gh-pages HTML missing <meta http-equiv=\"Content-Security-Policy\">.",
                path.display()
            )));
        }

        check_external_assets(path, &html)?;
        check_img_dimensions(path, &html)?;
        check_ids_and_labels(path, &html)?;
        check_internal_links(out_dir, path, &html, base_path, &mut broken)?;

        let rel_out = path
            .strip_prefix(out_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        let gz_len = deterministic_gzip_len(&bytes)?;
        if gz_len > max_gzip {
            max_gzip = gz_len;
        }
        if gz_len > PAGE_GZIP_HARD_CAP {
            return Err(SiteError::BudgetExceeded(format!(
                "{rel_out} gzip size {gz_len} B exceeds {PAGE_GZIP_HARD_CAP} B cap."
            )));
        }

        if rel_out != "404.html"
            && let Some(title) = extract_title(&html)
            && let Some(prev) = seen_titles.insert(title.clone(), rel_out.clone())
        {
            return Err(SiteError::InvalidManifest(format!(
                "Duplicate <title> '{title}' in '{prev}' and '{rel_out}'."
            )));
        }

        if !rel_out.starts_with("docs/") && !rel_out.starts_with("waves/") {
            let visible = strip_style_svg_and_code(&html);
            let lower_vis = visible.to_ascii_lowercase();
            for bad_word in ["utilize", "leverage", "ensure"] {
                if contains_whole_word(&lower_vis, bad_word) {
                    return Err(SiteError::SecurityViolation(format!(
                        "{rel_out}: non-STE100 filler verb '{bad_word}' in visible UI copy."
                    )));
                }
            }
            if contains_whole_word(&lower_vis, "prx") {
                return Err(SiteError::SecurityViolation(format!(
                    "{rel_out}: forbidden legacy prefix 'prx' in visible UI copy."
                )));
            }
        }
    }

    if broken > 0 {
        return Err(SiteError::BrokenLink(format!(
            "Found {broken} broken internal link(s)."
        )));
    }

    Ok(VerifyStats {
        js_file_count: repo_js + js_count,
        wasm_file_count: wasm_count,
        max_page_gzip_bytes: max_gzip,
        total_bytes,
        broken_link_count: broken,
    })
}

fn count_repo_js_files(repo_root: &Path) -> usize {
    if repo_root.join(".git").exists()
        && let Ok(out) = Command::new("git")
            .args(["ls-files", "*.js"])
            .current_dir(repo_root)
            .output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        return text.lines().filter(|l| !l.trim().is_empty()).count();
    }
    0
}

fn walk_out(
    dir: &Path,
    js_count: &mut usize,
    wasm_count: &mut usize,
    total_bytes: &mut u64,
    html_files: &mut Vec<PathBuf>,
) -> Result<(), SiteError> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let meta = entry.metadata()?;
        if meta.is_dir() {
            walk_out(&path, js_count, wasm_count, total_bytes, html_files)?;
        } else if meta.is_file() {
            *total_bytes += meta.len();
            match path.extension().and_then(|e| e.to_str()) {
                Some("js") | Some("mjs") => *js_count += 1,
                Some("wasm") => *wasm_count += 1,
                Some("html") => html_files.push(path),
                _ => {}
            }
        }
    }
    Ok(())
}

fn check_external_assets(path: &Path, html: &str) -> Result<(), SiteError> {
    for attr in ["src=\"", "srcset=\""] {
        let mut rest = html;
        while let Some(pos) = rest.find(attr) {
            let after = &rest[pos + attr.len()..];
            let Some(end) = after.find('"') else { break };
            let val = &after[..end];
            let lower = val.to_ascii_lowercase();
            if lower.starts_with("http://") || lower.starts_with("https://") {
                return Err(SiteError::SecurityViolation(format!(
                    "{}: external asset reference '{val}'.",
                    path.display()
                )));
            }
            rest = &after[end + 1..];
        }
    }
    Ok(())
}

fn check_img_dimensions(path: &Path, html: &str) -> Result<(), SiteError> {
    let mut rest = html;
    while let Some(pos) = rest.find("<img ") {
        let after = &rest[pos + 5..];
        let Some(gt) = after.find('>') else { break };
        let attrs = &after[..gt];
        if !has_positive_int_attr(attrs, "width=\"") || !has_positive_int_attr(attrs, "height=\"") {
            return Err(SiteError::InvalidManifest(format!(
                "{}: <img> missing positive integer width/height: <img {attrs}>",
                path.display()
            )));
        }
        rest = &after[gt + 1..];
    }
    Ok(())
}

fn has_positive_int_attr(attrs: &str, needle: &str) -> bool {
    let Some(pos) = attrs.find(needle) else {
        return false;
    };
    let rest = &attrs[pos + needle.len()..];
    let Some(end) = rest.find('"') else {
        return false;
    };
    let val = &rest[..end];
    !val.is_empty() && val.bytes().all(|b| b.is_ascii_digit()) && val != "0"
}

fn check_ids_and_labels(path: &Path, html: &str) -> Result<(), SiteError> {
    let mut ids = HashSet::new();
    let mut rest = html;
    while let Some(pos) = rest.find(" id=\"") {
        let after = &rest[pos + 5..];
        let Some(end) = after.find('"') else { break };
        let id = &after[..end];
        if !id.is_empty() && !ids.insert(id.to_owned()) {
            return Err(SiteError::InvalidManifest(format!(
                "{}: duplicate id=\"{id}\".",
                path.display()
            )));
        }
        rest = &after[end + 1..];
    }

    let mut rest_lbl = html;
    while let Some(pos) = rest_lbl.find(" for=\"") {
        let after = &rest_lbl[pos + 6..];
        let Some(end) = after.find('"') else { break };
        let target = &after[..end];
        if !target.is_empty() && !ids.contains(target) {
            return Err(SiteError::InvalidManifest(format!(
                "{}: orphaned label for=\"{target}\" with no matching id.",
                path.display()
            )));
        }
        rest_lbl = &after[end + 1..];
    }
    Ok(())
}

fn check_internal_links(
    out_dir: &Path,
    page_path: &Path,
    html: &str,
    base_path: &str,
    broken: &mut usize,
) -> Result<(), SiteError> {
    let bp = base_path.trim_end_matches('/');
    let mut checked = HashSet::new();
    for attr in ["href=\"", "src=\""] {
        let mut rest = html;
        while let Some(pos) = rest.find(attr) {
            let after = &rest[pos + attr.len()..];
            let Some(end) = after.find('"') else { break };
            let raw = &after[..end];
            rest = &after[end + 1..];
            if raw.is_empty()
                || raw.starts_with('#')
                || raw.starts_with("http://")
                || raw.starts_with("https://")
                || raw.starts_with("mailto:")
            {
                continue;
            }
            let path_part = raw.split(['#', '?']).next().unwrap_or(raw);
            if !checked.insert(path_part.to_owned()) {
                continue;
            }
            let stripped = if !bp.is_empty() {
                path_part.strip_prefix(bp).unwrap_or(path_part)
            } else {
                path_part
            };
            let rel = stripped.trim_start_matches('/');
            if rel == "build-manifest.json" {
                continue;
            }
            let exists = if rel.is_empty() {
                out_dir.join("index.html").is_file()
            } else if rel.ends_with('/') {
                out_dir.join(rel).join("index.html").is_file()
            } else {
                out_dir.join(rel).is_file() || out_dir.join(rel).join("index.html").is_file()
            };
            if !exists {
                eprintln!("BROKEN LINK in {}: '{raw}'", page_path.display());
                *broken += 1;
            }
        }
    }
    Ok(())
}

fn check_duplicate_keyframes(path: &Path, css: &str) -> Result<(), SiteError> {
    let mut seen = HashSet::new();
    let mut rest = css;
    while let Some(pos) = rest.find("@keyframes ") {
        let after = &rest[pos + 11..];
        let name: String = after
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if !name.is_empty() && !seen.insert(name.clone()) {
            return Err(SiteError::InvalidManifest(format!(
                "{}: duplicate @keyframes '{name}'.",
                path.display()
            )));
        }
        rest = after;
    }
    Ok(())
}

fn extract_title(html: &str) -> Option<String> {
    let start = html.find("<title>")? + 7;
    let end = html[start..].find("</title>")?;
    Some(html[start..start + end].trim().to_owned())
}

fn strip_style_svg_and_code(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while !rest.is_empty() {
        let mut next: Option<(usize, &str)> = None;
        for (open, close) in [("<svg", "</svg>"), ("<pre", "</pre>"), ("<code", "</code>")] {
            if let Some(pos) = rest.find(open)
                && next.is_none_or(|(best, _)| pos < best)
            {
                next = Some((pos, close));
            }
        }
        if let Some((start, end_tag)) = next {
            out.push_str(&rest[..start]);
            if let Some(end_pos) = rest[start..].find(end_tag) {
                rest = &rest[start + end_pos + end_tag.len()..];
            } else {
                break;
            }
        } else {
            out.push_str(rest);
            break;
        }
    }
    out
}

fn contains_whole_word(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut i = 0usize;
    while let Some(pos) = haystack[i..].find(needle) {
        let abs = i + pos;
        let prev_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let next_idx = abs + needle.len();
        let next_ok = next_idx >= bytes.len() || !bytes[next_idx].is_ascii_alphanumeric();
        if prev_ok && next_ok {
            return true;
        }
        i = abs + needle.len();
    }
    false
}
