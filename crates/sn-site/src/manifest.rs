use crate::error::SiteError;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct ModuleManifestEntry {
    pub slug: String,
    pub wave: String,
    pub source_path: String,
    pub source_sha256: String,
    pub c11_sha256: String,
    pub abi_parity: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct BuildManifest {
    pub target: String,
    pub security_header_mode: String,
    pub git_sha: String,
    pub version: String,
    pub origin: String,
    pub base_path: String,
    pub route_count: usize,
    pub js_file_count: usize,
    pub wasm_file_count: usize,
    pub broken_link_count: usize,
    pub max_page_gzip_bytes: usize,
    pub total_bytes: u64,
    pub stdlib_index_tokens: usize,
    pub ebnf_rule_count: usize,
    pub gate_count: usize,
    pub g2_task_count: usize,
    pub toolchain_target_count: usize,
    pub arcade_wasm_gzip_bytes: Option<usize>,
    pub arcade_boot_js_gzip_bytes: Option<usize>,
    pub sn_modules: Vec<ModuleManifestEntry>,
}

impl BuildManifest {
    pub fn to_json_string(&self) -> String {
        let mut s = String::from("{\n");
        push_num(&mut s, "schema_version", 1, true);
        push_str(&mut s, "target", &self.target, true);
        push_str(
            &mut s,
            "security_header_mode",
            &self.security_header_mode,
            true,
        );
        push_str(&mut s, "git_sha", &self.git_sha, true);
        push_str(&mut s, "version", &self.version, true);
        push_str(&mut s, "origin", &self.origin, true);
        push_str(&mut s, "base_path", &self.base_path, true);
        push_num(&mut s, "route_count", self.route_count as u64, true);
        push_num(&mut s, "js_file_count", self.js_file_count as u64, true);
        push_num(&mut s, "wasm_file_count", self.wasm_file_count as u64, true);
        push_num(
            &mut s,
            "broken_link_count",
            self.broken_link_count as u64,
            true,
        );
        push_num(
            &mut s,
            "max_page_gzip_bytes",
            self.max_page_gzip_bytes as u64,
            true,
        );
        push_num(&mut s, "total_bytes", self.total_bytes, true);
        push_num(
            &mut s,
            "stdlib_index_tokens",
            self.stdlib_index_tokens as u64,
            true,
        );
        push_num(&mut s, "ebnf_rule_count", self.ebnf_rule_count as u64, true);
        push_num(&mut s, "gate_count", self.gate_count as u64, true);
        push_num(&mut s, "g2_task_count", self.g2_task_count as u64, true);
        push_num(
            &mut s,
            "toolchain_target_count",
            self.toolchain_target_count as u64,
            true,
        );
        if let Some(gz) = self.arcade_wasm_gzip_bytes {
            push_num(&mut s, "arcade_wasm_gzip_bytes", gz as u64, true);
        }
        if let Some(gz) = self.arcade_boot_js_gzip_bytes {
            push_num(&mut s, "arcade_boot_js_gzip_bytes", gz as u64, true);
        }
        s.push_str("  \"sn_modules\": [\n");
        for (idx, m) in self.sn_modules.iter().enumerate() {
            s.push_str("    {\n");
            s.push_str(&format!("      \"slug\": \"{}\",\n", json_escape(&m.slug)));
            s.push_str(&format!("      \"wave\": \"{}\",\n", json_escape(&m.wave)));
            s.push_str(&format!(
                "      \"source_path\": \"{}\",\n",
                json_escape(&m.source_path)
            ));
            s.push_str(&format!(
                "      \"source_sha256\": \"{}\",\n",
                json_escape(&m.source_sha256)
            ));
            s.push_str(&format!(
                "      \"c11_sha256\": \"{}\",\n",
                json_escape(&m.c11_sha256)
            ));
            let parity = match m.abi_parity {
                Some(true) => "true",
                Some(false) => "false",
                None => "null",
            };
            s.push_str(&format!("      \"abi_parity\": {parity}\n"));
            s.push_str(if idx + 1 < self.sn_modules.len() {
                "    },\n"
            } else {
                "    }\n"
            });
        }
        s.push_str("  ]\n}\n");
        s
    }

    pub fn write_to(&self, out_dir: &Path) -> Result<(), SiteError> {
        fs::write(out_dir.join("build-manifest.json"), self.to_json_string())?;
        Ok(())
    }
}

fn push_str(out: &mut String, key: &str, val: &str, comma: bool) {
    out.push_str(&format!("  \"{key}\": \"{}\"", json_escape(val)));
    if comma {
        out.push(',');
    }
    out.push('\n');
}

fn push_num(out: &mut String, key: &str, val: u64, comma: bool) {
    out.push_str(&format!("  \"{key}\": {val}"));
    if comma {
        out.push(',');
    }
    out.push('\n');
}

pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn resolve_git_sha(repo_root: &Path) -> String {
    if let Ok(sha) = env::var("SRX_GIT_SHA")
        && !sha.trim().is_empty()
    {
        return sha.trim().to_owned();
    }
    if let Ok(sha) = env::var("GITHUB_SHA")
        && !sha.trim().is_empty()
    {
        return sha.trim().to_owned();
    }
    if let Ok(output) = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(repo_root)
        .output()
        && output.status.success()
        && let Ok(text) = String::from_utf8(output.stdout)
    {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    "unknown".to_owned()
}
