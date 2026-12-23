//! Documentation, header, link, Mermaid, arXiv, ASD-STE100, and version checks.

use crate::{collect_files_with_ext, read_version, to_posix};
use std::fs;
use std::path::{Component, Path, PathBuf};

const DOC_DIRS: &[&str] = &[
    "design",
    "principles",
    "specs",
    "adr",
    "features",
    "brand",
    "dossiers",
    "research",
    "plan",
    "learn",
    "scripts",
    "CHANGELOG.d",
    "fuzz",
];

const DOSSIER_BASE_FRAMEWORKS: &[&str] = &[
    "### SWOT Analysis",
    "### STRIDE Threat Model",
    "### Competitive Positioning and TCO",
    "### Jobs-to-be-Done, Personas, and Switching Costs",
    "### Failure-Mode and Effects Analysis (FMEA)",
    "### Go-to-Market (GTM) Strategy",
];

const REQUIRED_ROOT_CONFIGS: &[&str] = &[
    "rust-toolchain.toml",
    "rustfmt.toml",
    "about.toml",
    ".srx/allowed_signers",
    ".srx/ste-glossary.toml",
];

const ROOT_DOCS: &[&str] = &["README.md", "AGENTS.md", "CONTRIBUTING.md", "DEFERRED.md"];

const BANNED_FILLER_VERBS: &[&str] = &[
    "utilize",
    "utilizes",
    "utilized",
    "leverage",
    "leverages",
    "leveraged",
    "ensure",
    "ensures",
    "ensured",
];

const BANNED_CONTRACTIONS: &[&str] = &[
    "don't",
    "can't",
    "won't",
    "isn't",
    "aren't",
    "doesn't",
    "haven't",
    "it's",
    "didn't",
    "wasn't",
    "weren't",
    "couldn't",
    "wouldn't",
    "shouldn't",
];

pub fn check(repo_root: &Path) -> Result<(), String> {
    check_with_options(repo_root, false)
}

pub fn check_with_options(repo_root: &Path, strict: bool) -> Result<(), String> {
    let version = read_version(repo_root)?;
    let mut errors = Vec::new();

    check_crate_versions(repo_root, &version, &mut errors)?;
    check_root_configs(repo_root, &mut errors);
    check_no_shell_scripts(repo_root, &mut errors)?;
    check_research_artifacts(repo_root, &mut errors);

    let mut files = Vec::new();
    for rel in ROOT_DOCS {
        let p = repo_root.join(rel);
        if p.is_file() {
            files.push(p);
        } else if *rel == "DEFERRED.md" {
            // DEFERRED.md lands in Wave C; warn only if absent? Let's require once created or skip cleanly.
            // To keep Wave A pre-commit green before Wave C lands, check only existing files here
            // and require DEFERRED.md presence if plan/ exists.
            if repo_root.join("plan").is_dir() {
                errors.push("Missing required root file DEFERRED.md.".to_owned());
            }
        }
    }
    for dir in DOC_DIRS {
        let dir_path = repo_root.join(dir);
        let found = collect_files_with_ext(&dir_path, "md")?;
        files.extend(found);
    }
    files.sort();
    files.dedup();

    for path in &files {
        let rel = path
            .strip_prefix(repo_root)
            .map(to_posix)
            .unwrap_or_else(|_| to_posix(path));
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
        validate_markdown_doc(repo_root, path, &rel, &content, &version, &mut errors);
        if rel.starts_with("dossiers/")
            && rel != "dossiers/README.md"
            && rel.ends_with("/README.md")
        {
            validate_dossier_frameworks(&rel, &content, strict, &mut errors);
        }
    }

    if repo_root.join("fuzz/Cargo.toml").is_file() {
        let fuzz_cargo = fs::read_to_string(repo_root.join("fuzz/Cargo.toml"))
            .map_err(|e| format!("Failed reading fuzz/Cargo.toml: {e}"))?;
        let expected = format!("version = \"{version}\"");
        if !fuzz_cargo.lines().any(|l| l.trim() == expected) {
            errors.push(format!(
                "fuzz/Cargo.toml: crate version must match {expected}."
            ));
        }
    }

    if repo_root.join("DEFERRED.md").is_file() {
        let deferred = fs::read_to_string(repo_root.join("DEFERRED.md"))
            .map_err(|e| format!("Failed reading DEFERRED.md: {e}"))?;
        if !deferred.contains("| ID |") {
            errors.push("DEFERRED.md missing register table header '| ID |'.".to_owned());
        }
    }

    if !errors.is_empty() {
        return Err(format!(
            "docs check failed with {} error(s):\n  - {}",
            errors.len(),
            errors.join("\n  - ")
        ));
    }
    println!(
        "OK: docs check passed ({} markdown files, VERSION={version}).",
        files.len()
    );
    Ok(())
}

pub fn validate_markdown_doc(
    repo_root: &Path,
    path: &Path,
    rel: &str,
    content: &str,
    version: &str,
    errors: &mut Vec<String>,
) {
    let is_plan_item = rel.starts_with("plan/epics/") || rel.starts_with("plan/tasks/");
    let is_agents_readme = rel == ".agents/README.md";
    let is_changelog_fragment = rel.starts_with("CHANGELOG.d/") && rel != "CHANGELOG.d/README.md";
    if !is_plan_item && !is_agents_readme && !is_changelog_fragment {
        let head = strip_front_matter(content);
        let header_window: String = head.lines().take(24).collect::<Vec<_>>().join("\n");
        let expected_ver = format!("`{version}`");
        if !header_window.contains("Author:") {
            errors.push(format!("{rel}: missing 'Author:' header field."));
        }
        if !header_window.contains("Version:") || !header_window.contains(&expected_ver) {
            errors.push(format!(
                "{rel}: missing 'Version:' header matching {expected_ver}."
            ));
        }
        if !header_window.contains("Status:") {
            errors.push(format!("{rel}: missing 'Status:' header field."));
        }
        if !header_window.contains("ASD-STE100 Issue 9") {
            errors.push(format!(
                "{rel}: missing 'Standard: ASD-STE100 Issue 9' header field."
            ));
        }
    }

    let mut in_fence = false;
    let mut in_mermaid = false;
    for (idx, line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if !in_fence {
                in_fence = true;
                in_mermaid = trimmed.starts_with("```mermaid");
            } else {
                in_fence = false;
                in_mermaid = false;
            }
            continue;
        }
        if in_fence {
            if in_mermaid {
                check_mermaid_line(rel, line_no, line, errors);
            }
            continue;
        }

        let prose = strip_inline_code(line);
        check_ste_prose(rel, line_no, &prose, errors);
        check_bare_arxiv(rel, line_no, &prose, errors);
        check_relative_links(repo_root, path, rel, line_no, &prose, errors);
    }
}

fn strip_front_matter(content: &str) -> &str {
    if let Some(rest) = content.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---\n")
    {
        return &rest[end + 5..];
    }
    content
}

fn strip_inline_code(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    for ch in line.chars() {
        if ch == '`' {
            in_code = !in_code;
            out.push(' ');
        } else if !in_code {
            out.push(ch);
        }
    }
    out
}

fn check_mermaid_line(rel: &str, line_no: usize, line: &str, errors: &mut Vec<String>) {
    let lower = line.to_ascii_lowercase();
    for bad_tag in [
        "<br>", "<br/>", "<br />", "<b>", "</b>", "<i>", "</i>", "<span>", "</div>",
    ] {
        if lower.contains(bad_tag) {
            errors.push(format!(
                "{rel}:{line_no}: HTML tag '{bad_tag}' is forbidden inside Mermaid diagram."
            ));
        }
    }
}

fn check_ste_prose(rel: &str, line_no: usize, prose: &str, errors: &mut Vec<String>) {
    // Strip markdown link targets before prose scanning so URLs never trigger false positives.
    let stripped = strip_link_urls(prose);
    let lower = stripped.to_ascii_lowercase();
    for word in BANNED_FILLER_VERBS {
        if contains_word(&lower, word) {
            errors.push(format!(
                "{rel}:{line_no}: banned ASD-STE100 filler verb '{word}'."
            ));
        }
    }
    let normalized = lower.replace('\u{2019}', "'");
    for contraction in BANNED_CONTRACTIONS {
        if contains_word(&normalized, contraction) {
            errors.push(format!(
                "{rel}:{line_no}: banned ASD-STE100 contraction '{contraction}'."
            ));
        }
    }
}

fn strip_link_urls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b']' && i + 1 < bytes.len() && bytes[i + 1] == b'(' {
            out.push(']');
            i += 2;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'(' {
                    depth += 1;
                } else if bytes[i] == b')' {
                    depth -= 1;
                }
                i += 1;
            }
            out.push(' ');
            continue;
        }
        if let Some(ch) = s[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut start = 0usize;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let end = abs + needle.len();
        let left_ok =
            abs == 0 || (!bytes[abs - 1].is_ascii_alphanumeric() && bytes[abs - 1] != b'_');
        let right_ok =
            end >= bytes.len() || (!bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_');
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn check_bare_arxiv(rel: &str, line_no: usize, prose: &str, errors: &mut Vec<String>) {
    let lower = prose.to_ascii_lowercase();
    let mut start = 0usize;
    while let Some(pos) = lower[start..].find("arxiv:") {
        let abs = start + pos;
        let after = &lower[abs + 6..];
        let digits: String = after
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if digits.len() >= 9 && digits.contains('.') {
            // Check whether it is inside a clickable markdown link label or URL.
            let line_prefix = &prose[..abs];
            if !line_prefix.ends_with('[') && !line_prefix.contains("https://arxiv.org/abs/") {
                errors.push(format!(
                    "{rel}:{line_no}: bare 'arXiv:{digits}' must be a clickable https://arxiv.org/abs/{digits} link."
                ));
            }
        }
        start = abs + 6;
    }
}

fn check_relative_links(
    repo_root: &Path,
    path: &Path,
    rel: &str,
    line_no: usize,
    prose: &str,
    errors: &mut Vec<String>,
) {
    let Some(parent) = path.parent() else {
        return;
    };
    let mut rest = prose;
    while let Some(open) = rest.find("](") {
        let after = &rest[open + 2..];
        let Some(close) = after.find(')') else {
            break;
        };
        let target = after[..close].trim();
        rest = &after[close + 1..];
        if target.is_empty()
            || target.starts_with('#')
            || target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("mailto:")
        {
            continue;
        }
        let target_no_frag = target.split('#').next().unwrap_or(target);
        if target_no_frag.is_empty() {
            continue;
        }
        let posix_target = target_no_frag.replace('\\', "/");
        let joined = if let Some(abs) = posix_target.strip_prefix('/') {
            repo_root.join(abs)
        } else {
            parent.join(&posix_target)
        };
        let normalized = normalize_path(&joined);
        if !normalized.exists() {
            errors.push(format!("{rel}:{line_no}: broken relative link '{target}'."));
        }
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn check_crate_versions(
    repo_root: &Path,
    version: &str,
    errors: &mut Vec<String>,
) -> Result<(), String> {
    let root_cargo = repo_root.join("Cargo.toml");
    let root_text = fs::read_to_string(&root_cargo)
        .map_err(|e| format!("Failed reading root Cargo.toml: {e}"))?;
    let expected = format!("version = \"{version}\"");
    if !root_text.lines().any(|l| l.trim() == expected) {
        errors.push(format!(
            "Cargo.toml: missing workspace version matching {expected}."
        ));
    }

    let crates_dir = repo_root.join("crates");
    if !crates_dir.is_dir() {
        return Ok(());
    }
    let mut entries = fs::read_dir(&crates_dir)
        .map_err(|e| format!("Failed reading crates/: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed iterating crates/: {e}"))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let cargo = entry.path().join("Cargo.toml");
        if !cargo.is_file() {
            continue;
        }
        let rel = cargo
            .strip_prefix(repo_root)
            .map(to_posix)
            .unwrap_or_else(|_| to_posix(&cargo));
        let text =
            fs::read_to_string(&cargo).map_err(|e| format!("Failed reading '{rel}': {e}"))?;
        let inherits = text.lines().any(|l| l.trim() == "version.workspace = true");
        let literal = text.lines().any(|l| l.trim() == expected);
        if !inherits && !literal {
            errors.push(format!(
                "{rel}: crate version must match {expected} or version.workspace = true."
            ));
        }
    }
    Ok(())
}

fn check_root_configs(repo_root: &Path, errors: &mut Vec<String>) {
    for rel in REQUIRED_ROOT_CONFIGS {
        let p = repo_root.join(rel);
        match fs::symlink_metadata(&p) {
            Ok(meta) if !meta.file_type().is_symlink() && meta.is_file() && meta.len() > 0 => {
                if *rel == ".srx/allowed_signers"
                    && let Ok(content) = fs::read_to_string(&p)
                {
                    if content.to_ascii_lowercase().contains("private key") {
                        errors.push(
                            ".srx/allowed_signers must never contain a private key.".to_owned(),
                        );
                    }
                    if !content.contains("ssh-ed25519 ") {
                        errors.push(
                            ".srx/allowed_signers missing required ssh-ed25519 entry.".to_owned(),
                        );
                    }
                }
            }
            _ => errors.push(format!("Missing or empty required config file '{rel}'.")),
        }
    }
}

fn check_no_shell_scripts(repo_root: &Path, errors: &mut Vec<String>) -> Result<(), String> {
    for dir_name in ["scripts", "benches"] {
        let dir = repo_root.join(dir_name);
        if !dir.is_dir() {
            continue;
        }
        for ext in ["sh", "bash", "ps1"] {
            for p in collect_files_with_ext(&dir, ext)? {
                let rel = p
                    .strip_prefix(repo_root)
                    .map(to_posix)
                    .unwrap_or_else(|_| to_posix(&p));
                errors.push(format!(
                    "{rel}: shell and PowerShell scripts are forbidden under {dir_name}/."
                ));
            }
        }
    }
    Ok(())
}

fn check_research_artifacts(repo_root: &Path, errors: &mut Vec<String>) {
    for rel in ["research/references.bib", "research/receipts.jsonl"] {
        let p = repo_root.join(rel);
        match fs::metadata(&p) {
            Ok(meta) if meta.is_file() && meta.len() > 0 => {}
            _ => errors.push(format!("Missing or empty required research file '{rel}'.")),
        }
    }
}

pub fn validate_dossier_frameworks(
    rel: &str,
    content: &str,
    _strict: bool,
    errors: &mut Vec<String>,
) {
    if !content.contains("## How Shulni Surpasses or Uses This") {
        errors.push(format!(
            "{rel}: missing required '## How Shulni Surpasses or Uses This' section."
        ));
    }
    for heading in DOSSIER_BASE_FRAMEWORKS {
        if !content.contains(heading) {
            errors.push(format!("{rel}: missing required framework '{heading}'."));
        }
    }
}
