//! Canonical `.agents/` rule, front-door, and hook projection across Core 6 runtimes.

use crate::collect_files_with_ext;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub struct Door {
    pub slug: String,
    pub description: String,
    pub body: String,
}

pub fn render(repo_root: &Path) -> Result<(), String> {
    let files = build_projected_files(repo_root)?;
    let mut expected_rels = BTreeSet::new();
    for (rel, content) in &files {
        expected_rels.insert(rel.as_str());
        let dst = repo_root.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating '{}': {e}", parent.display()))?;
        }
        fs::write(&dst, content).map_err(|e| format!("Failed writing '{rel}': {e}"))?;
    }
    remove_orphan_doors(repo_root, &expected_rels)?;
    println!(
        "OK: agents render wrote {} projected files from .agents/.",
        files.len()
    );
    Ok(())
}

pub fn check(repo_root: &Path) -> Result<(), String> {
    if !repo_root.join(".agents/rules/shulni.md").is_file() {
        return Err("Missing canonical .agents/rules/shulni.md.".to_owned());
    }
    let files = build_projected_files(repo_root)?;
    let mut drift = Vec::new();
    let mut expected_rels = BTreeSet::new();

    for (rel, expected) in &files {
        expected_rels.insert(rel.as_str());
        let dst = repo_root.join(rel);
        if !dst.is_file() {
            drift.push(format!("missing: {rel}"));
            continue;
        }
        let actual =
            fs::read_to_string(&dst).map_err(|e| format!("Failed reading '{rel}': {e}"))?;
        if actual != *expected {
            drift.push(format!("drift: {rel}"));
        }
    }

    for orphan in find_orphan_doors(repo_root, &expected_rels)? {
        drift.push(format!("orphan: {orphan}"));
    }

    if !drift.is_empty() {
        return Err(format!(
            "agents check failed ({} issue(s)); run `cargo xtask agents render`:\n  - {}",
            drift.len(),
            drift.join("\n  - ")
        ));
    }
    println!("OK: agents check passed ({} projected files).", files.len());
    Ok(())
}

pub fn build_projected_files(repo_root: &Path) -> Result<BTreeMap<String, String>, String> {
    let rule = fs::read_to_string(repo_root.join(".agents/rules/shulni.md"))
        .map_err(|e| format!("Failed reading .agents/rules/shulni.md: {e}"))?;
    let doors = load_doors(repo_root)?;
    let mut out = BTreeMap::new();

    out.insert("AGENTS.md".to_owned(), rule.clone());
    out.insert("GEMINI.md".to_owned(), rule.clone());
    out.insert(".claude/rules/shulni.md".to_owned(), rule.clone());
    out.insert(
        ".cursor/rules/shulni.mdc".to_owned(),
        format!(
            "---\ndescription: Canonical Shulni workspace rules\nalwaysApply: true\n---\n\n{rule}"
        ),
    );

    let mut door_slugs = BTreeSet::new();
    for d in &doors {
        door_slugs.insert(d.slug.as_str());
        let cmd_md = format!(
            "---\ndescription: {}\n---\n\n{}\n",
            d.description,
            d.body.trim()
        );
        out.insert(format!(".claude/commands/{}.md", d.slug), cmd_md.clone());
        out.insert(format!(".cursor/commands/{}.md", d.slug), cmd_md.clone());
        out.insert(format!(".opencode/commands/{}.md", d.slug), cmd_md);

        let escaped_desc = d.description.replace('"', "\\\"");
        let escaped_body = d.body.trim().replace("\"\"\"", "'\"'\"'");
        let gemini_toml =
            format!("description = \"{escaped_desc}\"\nprompt = \"\"\"\n{escaped_body}\n\"\"\"\n");
        out.insert(format!(".gemini/commands/{}.toml", d.slug), gemini_toml);

        let skill_md = format!(
            "---\nname: {}\ndescription: {}\n---\n\n{}\n",
            d.slug,
            d.description,
            d.body.trim()
        );
        out.insert(format!(".agents/skills/{}/SKILL.md", d.slug), skill_md);
    }

    // Mirror hand-authored skills (those without a matching door slug) to `.claude/skills/`.
    let skills_root = repo_root.join(".agents/skills");
    if skills_root.is_dir() {
        let mut entries = fs::read_dir(&skills_root)
            .map_err(|e| format!("Failed reading .agents/skills/: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Failed iterating .agents/skills/: {e}"))?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if door_slugs.contains(name.as_str()) {
                continue;
            }
            let skill_file = path.join("SKILL.md");
            if !skill_file.is_file() {
                continue;
            }
            let raw = fs::read_to_string(&skill_file)
                .map_err(|e| format!("Failed reading '.agents/skills/{name}/SKILL.md': {e}"))?;
            out.insert(format!(".claude/skills/{name}/SKILL.md"), raw);
        }
    }

    let hook_cmd = "cargo xtask hook pre-tool";
    out.insert(
        ".claude/settings.json".to_owned(),
        format!(
            "{{\n  \"hooks\": {{\n    \"PreToolUse\": [\n      {{\n        \"matcher\": \"Bash|Write|Edit\",\n        \"hooks\": [{{\"type\": \"command\", \"command\": \"{hook_cmd}\"}}]\n      }}\n    ]\n  }}\n}}\n"
        ),
    );
    out.insert(
        ".gemini/settings.json".to_owned(),
        format!(
            "{{\n  \"hooks\": {{\n    \"PreToolUse\": [\n      {{\n        \"matcher\": \"run_command|write_file|edit_file\",\n        \"hooks\": [{{\"type\": \"command\", \"command\": \"{hook_cmd}\"}}]\n      }}\n    ]\n  }}\n}}\n"
        ),
    );
    out.insert(
        ".codex/hooks.json".to_owned(),
        format!(
            "{{\n  \"hooks\": {{\n    \"PreToolUse\": [{{\"command\": \"{hook_cmd}\"}}]\n  }}\n}}\n"
        ),
    );
    out.insert(
        ".cursor/hooks.json".to_owned(),
        format!(
            "{{\n  \"version\": 1,\n  \"hooks\": {{\n    \"preToolUse\": [{{\"command\": \"{hook_cmd}\"}}]\n  }}\n}}\n"
        ),
    );

    Ok(out)
}

fn load_doors(repo_root: &Path) -> Result<Vec<Door>, String> {
    let paths = collect_files_with_ext(&repo_root.join(".agents/doors"), "md")?;
    let mut doors = Vec::new();
    for path in paths {
        let slug = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Invalid door filename '{}'.", path.display()))?
            .to_owned();
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
        let (description, body) = parse_front_matter(&raw);
        if description.is_empty() {
            return Err(format!(
                ".agents/doors/{slug}.md: missing front-matter 'description:' field."
            ));
        }
        doors.push(Door {
            slug,
            description,
            body,
        });
    }
    doors.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(doors)
}

fn parse_front_matter(raw: &str) -> (String, String) {
    if let Some(rest) = raw.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---\n")
    {
        let fm = &rest[..end];
        let body = rest[end + 5..].to_owned();
        let mut desc = String::new();
        for line in fm.lines() {
            if let Some(v) = line.strip_prefix("description:") {
                desc = v.trim().trim_matches('"').to_owned();
            }
        }
        return (desc, body);
    }
    (String::new(), raw.to_owned())
}

fn find_orphan_doors(repo_root: &Path, expected: &BTreeSet<&str>) -> Result<Vec<String>, String> {
    let mut orphans = Vec::new();
    for (dir, ext) in [
        (".claude/commands", "md"),
        (".claude/skills", "md"),
        (".cursor/commands", "md"),
        (".opencode/commands", "md"),
        (".gemini/commands", "toml"),
    ] {
        for p in collect_files_with_ext(&repo_root.join(dir), ext)? {
            if let Ok(rel) = p.strip_prefix(repo_root) {
                let r = crate::to_posix(rel);
                if !expected.contains(r.as_str()) {
                    orphans.push(r);
                }
            }
        }
    }
    Ok(orphans)
}

fn remove_orphan_doors(repo_root: &Path, expected: &BTreeSet<&str>) -> Result<(), String> {
    for rel in find_orphan_doors(repo_root, expected)? {
        let p = repo_root.join(&rel);
        fs::remove_file(&p).map_err(|e| format!("Failed removing orphan '{rel}': {e}"))?;
    }
    Ok(())
}
