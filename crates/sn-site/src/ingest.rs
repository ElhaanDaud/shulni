use crate::error::SiteError;
use crate::theme::{ShulniTheme, load_brand_asset_dims, parse_shulni_toml};
use srx_sn::guide;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct GateEntry {
    pub id: String,
    pub wave: String,
    pub status: String,
    pub threshold: String,
    pub evidence: String,
}

#[derive(Debug, Clone)]
pub struct GateLedger {
    pub primary: Vec<GateEntry>,
    pub pqc: Vec<GateEntry>,
}

#[derive(Debug, Clone)]
pub struct ToolchainEntry {
    pub target: String,
    pub cc: String,
    pub version_min: String,
    pub flags: Vec<String>,
    pub sanitizers: Vec<String>,
    pub objdump: String,
    pub sha256: String,
    pub is_pinned: bool,
}

#[derive(Debug, Clone)]
pub struct G2Task {
    pub id: String,
    pub category: String,
    pub title: String,
    pub target_loc: u32,
    pub prompt_budget_tokens: u32,
    pub verifier: String,
}

#[derive(Debug, Clone)]
pub struct G2Model {
    pub id: String,
    pub tier: String,
    pub quant: String,
}

#[derive(Debug, Clone)]
pub struct G2Manifest {
    pub min_runs: u32,
    pub stdlib_index_max_tokens: u32,
    pub turn_prompt_max_tokens: u32,
    pub models: Vec<G2Model>,
    pub arms: Vec<String>,
    pub tasks: Vec<G2Task>,
}

#[derive(Debug, Clone)]
pub struct CrateSummary {
    pub name: String,
    pub path: String,
    pub no_std: bool,
    pub modules: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone)]
pub struct DocPage {
    pub slug: String,
    pub title: String,
    pub group: String,
    pub summary: String,
    pub rel_path: String,
    pub source_dir: String,
    pub body_md: String,
}

#[derive(Debug, Clone)]
pub struct SiteData {
    pub version: String,
    pub changelog_md: String,
    pub theme: ShulniTheme,
    pub brand_dims: BTreeMap<String, (u32, u32)>,
    pub gates: GateLedger,
    pub toolchains: Vec<ToolchainEntry>,
    pub g2: G2Manifest,
    pub crates: Vec<CrateSummary>,
    pub docs: Vec<DocPage>,
    pub stdlib_index_yaml: String,
    pub stdlib_index_tokens: usize,
    pub ebnf_grammar: String,
    pub ebnf_rule_count: usize,
}

pub fn ingest_repo(repo_root: &Path) -> Result<SiteData, SiteError> {
    let version = fs::read_to_string(repo_root.join("VERSION"))?
        .trim()
        .to_owned();
    let changelog_md = fs::read_to_string(repo_root.join("CHANGELOG.md"))?;
    let toml_raw = fs::read_to_string(repo_root.join("brand/themes/shulni.toml"))?;
    let theme = parse_shulni_toml(&toml_raw)?;
    let brand_dims = load_brand_asset_dims(repo_root);

    let gates_raw = fs::read_to_string(repo_root.join(".srx/gates.yaml"))?;
    let gates = parse_gates_yaml(&gates_raw)?;
    if gates.primary.len() != 18 || gates.pqc.len() != 7 {
        return Err(SiteError::InvalidManifest(format!(
            "gates.yaml expected 18 primary + 7 PQC sub-gates, got {} + {}.",
            gates.primary.len(),
            gates.pqc.len()
        )));
    }

    let tc_raw = fs::read_to_string(repo_root.join(".srx/c11-toolchains.yaml"))?;
    let toolchains = parse_toolchains_yaml(&tc_raw)?;
    if toolchains.len() != 6 {
        return Err(SiteError::InvalidManifest(format!(
            "c11-toolchains.yaml expected 6 targets, got {}.",
            toolchains.len()
        )));
    }

    let tasks_raw = fs::read_to_string(repo_root.join("crates/srx-sn/bench/llm/tasks.yaml"))?;
    let g2 = parse_g2_tasks_yaml(&tasks_raw)?;
    if g2.tasks.len() != 30 {
        return Err(SiteError::InvalidManifest(format!(
            "tasks.yaml expected 30 G2 tasks, got {}.",
            g2.tasks.len()
        )));
    }

    let stdlib_index_yaml = guide::render_stdlib_index();
    let stdlib_index_tokens =
        guide::validate_stdlib_index(&stdlib_index_yaml, guide::MAX_STDLIB_INDEX_TOKENS)
            .map_err(SiteError::CompilerError)?;
    let ebnf_grammar = guide::render_llguidance_ebnf().to_owned();
    let ebnf_rule_count =
        guide::validate_ebnf_grammar(&ebnf_grammar).map_err(SiteError::CompilerError)?;

    let crates = collect_workspace_crates(repo_root)?;
    let docs = collect_docs(repo_root)?;

    Ok(SiteData {
        version,
        changelog_md,
        theme,
        brand_dims,
        gates,
        toolchains,
        g2,
        crates,
        docs,
        stdlib_index_yaml,
        stdlib_index_tokens,
        ebnf_grammar,
        ebnf_rule_count,
    })
}

fn collect_workspace_crates(repo_root: &Path) -> Result<Vec<CrateSummary>, SiteError> {
    let defs: &[(&str, &str, bool, &str)] = &[
        (
            "sn-base",
            "crates/sn-base",
            true,
            "Pure #![no_std], zero-alloc core standard library: checked math, FrameArena, SlabPool, and Secret<T> crypto contracts.",
        ),
        (
            "sn-sys",
            "crates/sn-sys",
            true,
            "Pure #![no_std], zero-alloc system primitives: SP 800-90B entropy monitor, tickless CoreReactor, and bounded SPSC ring.",
        ),
        (
            "srx-sn",
            "crates/srx-sn",
            false,
            "Zero-dependency Stage 1 bootstrap compiler: frontend lexer/parser, typed SSA IR, strict ISO C11 emitter, edit-CAS sidecars, and G2/G15 exporters.",
        ),
    ];
    let mut out = Vec::with_capacity(defs.len());
    for &(name, rel, no_std, summary) in defs {
        let src_dir = repo_root.join(rel).join("src");
        let mut modules = Vec::new();
        if src_dir.is_dir() {
            let mut entries: Vec<_> = fs::read_dir(&src_dir)?.filter_map(Result::ok).collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("rs")
                    && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                    && stem != "lib"
                    && stem != "main"
                {
                    modules.push(stem.to_owned());
                }
            }
        }
        out.push(CrateSummary {
            name: name.to_owned(),
            path: rel.to_owned(),
            no_std,
            modules,
            summary: summary.to_owned(),
        });
    }
    Ok(out)
}

fn collect_docs(repo_root: &Path) -> Result<Vec<DocPage>, SiteError> {
    let entries: &[(&str, &str, &str, &str, &str)] = &[
        (
            "readme",
            "Shulni Overview (README)",
            "Overview",
            "Repository layout, design pillars, and Trinity iconography.",
            "README.md",
        ),
        (
            "design/shulni",
            "Language & Compiler Architecture",
            "Design",
            "3-Stratum memory model, Backend Tier 1/2/3 ladder, Prangri and Sharbh hosting.",
            "design/shulni.md",
        ),
        (
            "design/vision",
            "Shulni Vision, SWOT & Strategy",
            "Strategy",
            "MultiPL-E counter-strategy, SWOT, Porter, TCO, JTBD, STRIDE, FMEA, and TRIZ.",
            "design/vision.md",
        ),
        (
            "design/roadmap",
            "Release Roadmap (v0.1 to v1.0)",
            "Roadmap",
            "Dual-gate SemVer milestones, honest v0.0.1 compiler audit, and G0-G17 crosswalk.",
            "design/roadmap.md",
        ),
        (
            "design/gtm",
            "Go-To-Market (GTM) Strategy",
            "Strategy",
            "4-phase adoption ladder, C11 leaf drop-in wedge, KPIs, and pivot triggers.",
            "design/gtm.md",
        ),
        (
            "design/landscape",
            "Competitive Language Landscape",
            "Landscape",
            "16-language matrix, category SWOT, and cross-category STRIDE takeaways.",
            "design/landscape.md",
        ),
        (
            "design/workflows",
            "Agentic Compiler Workflows",
            "Workflows",
            "Worktree rules, .agents doors, 3-OS C11 matrix, and ABI lockstep checks.",
            "design/workflows.md",
        ),
        (
            "design/journeys",
            "User & Agent Journeys",
            "Design",
            "Five end-to-end journeys across Prangri, Sharbh, RP2350, C11 leaves, and local agents.",
            "design/journeys.md",
        ),
        (
            "design/portal",
            "Static Portal Architecture",
            "Design",
            "Dual-target sn-site architecture, zero-JS CSP, and sn-arcade WASM airlock.",
            "design/portal.md",
        ),
        (
            "design/settings",
            "Configuration & Policy Contract",
            "Design",
            "Tighten-only precedence, .srx policy files, env vars, and declarative sn.toml schema.",
            "design/settings.md",
        ),
        (
            "design/brand",
            "Brand & Palette Engineering",
            "Brand",
            "OKLCH lightness, WCAG 2.2 / CVD floors, RGB565, and DRM_FORMAT_C8 quantization.",
            "design/brand.md",
        ),
        (
            "features/matrix",
            "Feature-to-Gate Matrix",
            "Features",
            "Traceability matrix mapping Shulni features to crates, milestones, and gates.",
            "features/matrix.md",
        ),
        (
            "features/wishlist",
            "Feature Wishlist & Refusals",
            "Features",
            "Candidate v0.2-v1.0 enhancements paired with permanent anti-feature refusals.",
            "features/wishlist.md",
        ),
        (
            "learn/developer",
            "Developer Handbook",
            "Learn",
            "Daily compiler pipeline, 3-Stratum rules, C11 conformance, and Miri workflow.",
            "learn/developer.md",
        ),
        (
            "learn/architect",
            "Systems Architect Guide",
            "Learn",
            "ModuleSeam, FoundationBridge, Backend Tier 1/2/3, and SN-INV-01 boundaries.",
            "learn/architect.md",
        ),
        (
            "scripts/readme",
            "Pure-Rust Packaging Policy",
            "Operations",
            "Zero-shell automation policy, sn-xtask ownership, and signed release artifacts.",
            "scripts/README.md",
        ),
        (
            "principles/index",
            "Core Principles (SN-P01 to SN-P12)",
            "Constitution",
            "12 normative language principles across 4 precedence ranks.",
            "principles/README.md",
        ),
        (
            "plan/index",
            "Git-Native Feature Backlog & DAG",
            "Backlog",
            "Epics, tasks, dependency DAG, and satisfies_gates crosswalk.",
            "plan/README.md",
        ),
        (
            "features/freeze",
            "Feature Freeze & Refused Anti-Features",
            "Features",
            "Frozen contract items SN-FF-001 to SN-FF-032 and refused SN-AF items.",
            "features/freeze.md",
        ),
        (
            "brand/design",
            "Visual Design System & Dual Register",
            "Brand",
            "Mythic Emblem and Editorial UI registers, 20 SyntaxTokens, CVD, and G13 rules.",
            "brand/DESIGN.md",
        ),
        (
            "brand/iconography",
            "Canonical Iconography Specification",
            "Brand",
            "Classical Ugra-Shulini canon, asset suite, hard prohibitions, and CLI markers.",
            "brand/ICONOGRAPHY.md",
        ),
        (
            "dossiers/index",
            "Peer Language Dossier Catalog (15)",
            "Landscape",
            "Index of 15 live-verified agentic and systems/effect peer-language dossiers.",
            "dossiers/README.md",
        ),
        (
            "research/index",
            "Verified Literature Corpus",
            "Research",
            "25 verified T1-T5 academic and standards records backing SN-P01 to SN-P12.",
            "research/README.md",
        ),
        (
            "deferred",
            "Deferred Enforcement Register",
            "Governance",
            "Shrink-only ledger tracking live v0.0.1 spec-to-compiler gaps.",
            "DEFERRED.md",
        ),
        (
            "specs/sn",
            "Compiler & SSA IR Spec (srx-sn)",
            "Specification",
            "Grammar subset, typed SSA IR, strict ISO C11 lowering, and edit-CAS protocol.",
            "specs/sn.md",
        ),
        (
            "adr/0001-stage1-c11",
            "ADR-0001: Stage 1 ISO C11 Backend",
            "ADR",
            "Stage 1 strict ISO C11 backend, Wave 0-4 gates, and SN-INV-01 crypto exclusion.",
            "adr/0001-stage1-c11.md",
        ),
        (
            "agents",
            "Workspace Rules (AGENTS.md)",
            "Governance",
            "Clean-room posture, ASD-STE100 standard, and signed commit rules.",
            "AGENTS.md",
        ),
        (
            "contributing",
            "Contributing Guide",
            "Governance",
            "Contribution workflow, commit signing, and verification checks.",
            "CONTRIBUTING.md",
        ),
        (
            "security",
            "Security Policy",
            "Governance",
            "Vulnerability disclosure process and cryptographic boundary.",
            "SECURITY.md",
        ),
        (
            "changelog",
            "Changelog",
            "Releases",
            "SemVer release and scaffold history starting from 0.0.1.",
            "CHANGELOG.md",
        ),
    ];

    let mut out = Vec::with_capacity(entries.len());
    for &(slug, title, group, summary, rel_path) in entries {
        let body_md = fs::read_to_string(repo_root.join(rel_path))?;
        let source_dir = Path::new(rel_path)
            .parent()
            .and_then(Path::to_str)
            .unwrap_or("")
            .to_owned();
        out.push(DocPage {
            slug: slug.to_owned(),
            title: title.to_owned(),
            group: group.to_owned(),
            summary: summary.to_owned(),
            rel_path: rel_path.to_owned(),
            source_dir,
            body_md,
        });
    }
    Ok(out)
}

fn unquote_yaml(s: &str) -> String {
    let t = s.trim();
    if let Some(inner) = t.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
        return inner.replace("\\\"", "\"");
    }
    if let Some(inner) = t.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        return inner.to_owned();
    }
    t.to_owned()
}

fn parse_yaml_list(raw: &str) -> Vec<String> {
    let t = raw.trim();
    let Some(inner) = t.strip_prefix('[').and_then(|x| x.strip_suffix(']')) else {
        return Vec::new();
    };
    if inner.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    for ch in inner.chars() {
        if ch == '"' {
            in_quote = !in_quote;
            cur.push(ch);
        } else if ch == ',' && !in_quote {
            out.push(unquote_yaml(&cur));
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        out.push(unquote_yaml(&cur));
    }
    out
}

pub fn parse_gates_yaml(raw: &str) -> Result<GateLedger, SiteError> {
    let mut primary = Vec::new();
    let mut pqc = Vec::new();
    let mut section = "";
    let mut cur: Option<GateEntry> = None;

    let flush =
        |sec: &str, item: Option<GateEntry>, pri: &mut Vec<GateEntry>, sub: &mut Vec<GateEntry>| {
            if let Some(g) = item {
                if sec == "pqc_subgates" {
                    sub.push(g);
                } else {
                    pri.push(g);
                }
            }
        };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed == "gates:" {
            flush(section, cur.take(), &mut primary, &mut pqc);
            section = "gates";
            continue;
        }
        if trimmed == "pqc_subgates:" {
            flush(section, cur.take(), &mut primary, &mut pqc);
            section = "pqc_subgates";
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- id:") {
            flush(section, cur.take(), &mut primary, &mut pqc);
            cur = Some(GateEntry {
                id: unquote_yaml(rest),
                wave: String::new(),
                status: String::new(),
                threshold: String::new(),
                evidence: String::new(),
            });
            continue;
        }
        if let Some(ref mut g) = cur
            && let Some((k, v)) = trimmed.split_once(':')
        {
            match k.trim() {
                "wave" => g.wave = unquote_yaml(v),
                "status" => g.status = unquote_yaml(v),
                "threshold" => g.threshold = unquote_yaml(v),
                "evidence" => g.evidence = unquote_yaml(v),
                _ => {}
            }
        }
    }
    flush(section, cur.take(), &mut primary, &mut pqc);
    Ok(GateLedger { primary, pqc })
}

pub fn parse_toolchains_yaml(raw: &str) -> Result<Vec<ToolchainEntry>, SiteError> {
    let mut out = Vec::new();
    let mut cur: Option<ToolchainEntry> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- target:") {
            if let Some(tc) = cur.take() {
                out.push(tc);
            }
            cur = Some(ToolchainEntry {
                target: unquote_yaml(rest),
                cc: String::new(),
                version_min: String::new(),
                flags: Vec::new(),
                sanitizers: Vec::new(),
                objdump: String::new(),
                sha256: String::new(),
                is_pinned: false,
            });
            continue;
        }
        if let Some(ref mut tc) = cur
            && let Some((k, v)) = trimmed.split_once(':')
        {
            match k.trim() {
                "cc" => tc.cc = unquote_yaml(v),
                "version_min" => tc.version_min = unquote_yaml(v),
                "flags" => tc.flags = parse_yaml_list(v),
                "sanitizers" => tc.sanitizers = parse_yaml_list(v),
                "objdump" => tc.objdump = unquote_yaml(v),
                "sha256" => {
                    let digest = unquote_yaml(v);
                    tc.is_pinned = digest != "unpinned-host-dev" && !digest.is_empty();
                    tc.sha256 = digest;
                }
                _ => {}
            }
        }
    }
    if let Some(tc) = cur.take() {
        out.push(tc);
    }
    Ok(out)
}

pub fn parse_g2_tasks_yaml(raw: &str) -> Result<G2Manifest, SiteError> {
    let mut min_runs = 3u32;
    let mut stdlib_index_max_tokens = 2000u32;
    let mut turn_prompt_max_tokens = 4000u32;
    let mut models = Vec::new();
    let mut arms = Vec::new();
    let mut tasks = Vec::new();
    let mut section = "";
    let mut cur_model: Option<G2Model> = None;
    let mut cur_task: Option<G2Task> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed == "models:" {
            section = "models";
            continue;
        }
        if trimmed == "arms:" {
            if let Some(m) = cur_model.take() {
                models.push(m);
            }
            section = "arms";
            continue;
        }
        if trimmed == "tasks:" {
            section = "tasks";
            continue;
        }
        match section {
            "" => {
                if let Some((k, v)) = trimmed.split_once(':') {
                    match k.trim() {
                        "min_runs" => min_runs = v.trim().parse().unwrap_or(3),
                        "stdlib_index_max_tokens" => {
                            stdlib_index_max_tokens = v.trim().parse().unwrap_or(2000);
                        }
                        "turn_prompt_max_tokens" => {
                            turn_prompt_max_tokens = v.trim().parse().unwrap_or(4000);
                        }
                        _ => {}
                    }
                }
            }
            "models" => {
                if let Some(rest) = trimmed.strip_prefix("- id:") {
                    if let Some(m) = cur_model.take() {
                        models.push(m);
                    }
                    cur_model = Some(G2Model {
                        id: unquote_yaml(rest),
                        tier: String::new(),
                        quant: String::new(),
                    });
                } else if let Some(ref mut m) = cur_model
                    && let Some((k, v)) = trimmed.split_once(':')
                {
                    match k.trim() {
                        "tier" => m.tier = unquote_yaml(v),
                        "quant" => m.quant = unquote_yaml(v),
                        _ => {}
                    }
                }
            }
            "arms" => {
                if let Some(rest) = trimmed.strip_prefix("- ") {
                    arms.push(unquote_yaml(rest));
                }
            }
            "tasks" => {
                if let Some(rest) = trimmed.strip_prefix("- id:") {
                    if let Some(t) = cur_task.take() {
                        tasks.push(t);
                    }
                    cur_task = Some(G2Task {
                        id: unquote_yaml(rest),
                        category: String::new(),
                        title: String::new(),
                        target_loc: 0,
                        prompt_budget_tokens: 0,
                        verifier: String::new(),
                    });
                } else if let Some(ref mut t) = cur_task
                    && let Some((k, v)) = trimmed.split_once(':')
                {
                    match k.trim() {
                        "category" => t.category = unquote_yaml(v),
                        "title" => t.title = unquote_yaml(v),
                        "target_loc" => t.target_loc = v.trim().parse().unwrap_or(0),
                        "prompt_budget_tokens" => {
                            t.prompt_budget_tokens = v.trim().parse().unwrap_or(0);
                        }
                        "verifier" => t.verifier = unquote_yaml(v),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(m) = cur_model.take() {
        models.push(m);
    }
    if let Some(t) = cur_task.take() {
        tasks.push(t);
    }

    Ok(G2Manifest {
        min_runs,
        stdlib_index_max_tokens,
        turn_prompt_max_tokens,
        models,
        arms,
        tasks,
    })
}
