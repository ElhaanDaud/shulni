//! Per-document `srx-sn` analysis backing LSP diagnostics, hover, symbols,
//! definitions, formatting, completion, and `fix-plan` code actions.

use crate::json::Json;
use srx_sn::frontend::{self, Diagnostic, Effect, FixKind, Module, Span, Ty};
use srx_sn::guide;
use srx_sn::inspect::{self, RepairItem};
use srx_sn::ir::{ModuleIr, TargetProfile};
use srx_sn::{CompileConfig, check_source_with_config};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const KEYWORDS: &[&str] = &[
    "pub",
    "use",
    "as",
    "const",
    "struct",
    "enum",
    "interface",
    "impl",
    "for",
    "extern",
    "fn",
    "let",
    "mut",
    "if",
    "else",
    "match",
    "while",
    "in",
    "loop",
    "return",
    "break",
    "continue",
    "requires",
    "ensures",
    "true",
    "false",
];

const PRIMITIVE_TYPES: &[&str] = &[
    "Unit",
    "Bool",
    "U8",
    "U16",
    "U32",
    "U64",
    "I8",
    "I16",
    "I32",
    "I64",
    "F32",
    "F64",
    "Str",
    "Bytes",
    "Option",
    "Result",
    "Handle",
    "Secret",
    "ArenaSlice",
    "LockGuard",
];

/// Analyzed state of one open `.sn` document.
#[derive(Clone, Debug)]
pub struct DocumentState {
    pub uri: String,
    pub path: String,
    pub version: i64,
    pub text: String,
    pub ast: Option<Module>,
    pub ir: Option<ModuleIr>,
    pub diagnostics: Vec<Diagnostic>,
    pub repair_items: Vec<RepairItem>,
}

/// Converts a `file://` URI into a local path string with `%XX` decoding.
pub fn uri_to_path(uri: &str) -> String {
    let raw = if let Some(rest) = uri.strip_prefix("file://") {
        if let Some(win) = rest.strip_prefix('/')
            && win.len() >= 2
            && win.as_bytes()[1] == b':'
        {
            win
        } else {
            rest
        }
    } else {
        uri
    };
    percent_decode(raw)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(&hi), Some(&lo)) = (bytes.get(i + 1), bytes.get(i + 2))
            && let (Some(h), Some(l)) = (hex_val(hi), hex_val(lo))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parses and validates `text` using `srx-sn` under `profile`.
pub fn analyze_document(
    uri: &str,
    version: i64,
    text: String,
    profile: TargetProfile,
) -> DocumentState {
    let path = uri_to_path(uri);
    let config = CompileConfig {
        target_profile: profile,
        ..CompileConfig::default()
    };
    let ast = frontend::parse_module(&path, &text).ok();
    let (ir, diagnostics) = match check_source_with_config(&path, &text, &config) {
        Ok(module_ir) => (Some(module_ir), Vec::new()),
        Err(errs) => (None, errs),
    };
    let repair_items = if diagnostics.is_empty() {
        Vec::new()
    } else {
        inspect::build_fix_plan(&path, &text)
    };
    DocumentState {
        uri: uri.to_owned(),
        path,
        version,
        text,
        ast,
        ir,
        diagnostics,
        repair_items,
    }
}

/// Converts a 1-based `srx-sn` [`Span`] into a 0-based LSP range `(start_line, start_col, end_line, end_col)`.
pub fn span_to_lsp_range(text: &str, span: Span) -> (u32, u32, u32, u32) {
    let lines: Vec<&str> = text.split('\n').collect();
    let max_line = lines.len().saturating_sub(1);
    let start_line = span.line.saturating_sub(1).min(max_line);
    let start_col = span.col.saturating_sub(1);
    let end_line = span.end_line.max(span.line).saturating_sub(1).min(max_line);
    let line_len = lines
        .get(start_line)
        .map(|l| l.trim_end_matches('\r').chars().count())
        .unwrap_or(0);
    let clamped_start = start_col.min(line_len);
    let end_col = if end_line == start_line {
        let raw_span_len = span.end_byte.saturating_sub(span.start_byte);
        if raw_span_len > 0 {
            clamped_start.saturating_add(raw_span_len).min(line_len)
        } else {
            clamped_start.saturating_add(1).min(line_len)
        }
    } else {
        lines
            .get(end_line)
            .map(|l| l.trim_end_matches('\r').chars().count())
            .unwrap_or(0)
    };
    (
        u32::try_from(start_line).unwrap_or(0),
        u32::try_from(clamped_start).unwrap_or(0),
        u32::try_from(end_line).unwrap_or(0),
        u32::try_from(end_col.max(clamped_start)).unwrap_or(0),
    )
}

fn lsp_range_json(start_line: u32, start_col: u32, end_line: u32, end_col: u32) -> Json {
    Json::obj([
        (
            "start",
            Json::obj([
                ("line", Json::Number(i64::from(start_line))),
                ("character", Json::Number(i64::from(start_col))),
            ]),
        ),
        (
            "end",
            Json::obj([
                ("line", Json::Number(i64::from(end_line))),
                ("character", Json::Number(i64::from(end_col))),
            ]),
        ),
    ])
}

/// Computes the full-document 0-based LSP end position `(end_line, end_char)`.
pub fn document_end_position(text: &str) -> (u32, u32) {
    let lines: Vec<&str> = text.split('\n').collect();
    let end_line = lines.len().saturating_sub(1);
    let end_char = lines
        .last()
        .map(|l| l.trim_end_matches('\r').chars().count())
        .unwrap_or(0);
    (
        u32::try_from(end_line).unwrap_or(0),
        u32::try_from(end_char).unwrap_or(0),
    )
}

/// Applies one LSP incremental or full text change event to `text`.
pub fn apply_text_change(
    text: &str,
    range: Option<(usize, usize, usize, usize)>,
    new_text: &str,
) -> String {
    let Some((sl, sc, el, ec)) = range else {
        return new_text.to_owned();
    };
    let start_off = line_col_to_byte_offset(text, sl, sc);
    let end_off = line_col_to_byte_offset(text, el, ec).max(start_off);
    let mut out = String::with_capacity(text.len().saturating_add(new_text.len()));
    if let Some(prefix) = text.get(..start_off) {
        out.push_str(prefix);
    }
    out.push_str(new_text);
    if let Some(suffix) = text.get(end_off..) {
        out.push_str(suffix);
    }
    out
}

fn line_col_to_byte_offset(text: &str, target_line: usize, target_col: usize) -> usize {
    let mut line = 0usize;
    let mut col = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        if line == target_line && col == target_col {
            return byte_idx;
        }
        if ch == '\n' {
            if line == target_line {
                return byte_idx;
            }
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    text.len()
}

/// Extracts the identifier word (`[A-Za-z0-9_]+`) covering `(line0, col0)`.
pub fn word_at_position(text: &str, line0: usize, col0: usize) -> Option<String> {
    let line = text.lines().nth(line0)?;
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let idx = if col0 < chars.len() && is_ident_char(chars[col0]) {
        col0
    } else if col0 > 0 && col0 <= chars.len() && is_ident_char(chars[col0 - 1]) {
        col0 - 1
    } else {
        return None;
    };
    let mut start = idx;
    while start > 0 && is_ident_char(chars[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < chars.len() && is_ident_char(chars[end]) {
        end += 1;
    }
    Some(chars[start..end].iter().collect())
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn format_ty(ty: &Ty) -> String {
    match ty {
        Ty::Named(n) => n.clone(),
        Ty::Generic(n, args) => {
            let rendered: Vec<String> = args.iter().map(format_ty).collect();
            format!("{n}<{}>", rendered.join(", "))
        }
        Ty::Array(inner, len) => format!("[{}; {len}]", format_ty(inner)),
        Ty::Ref { is_mut, inner } => {
            if *is_mut {
                format!("&mut {}", format_ty(inner))
            } else {
                format!("&{}", format_ty(inner))
            }
        }
    }
}

fn format_effects(effects: &[Effect]) -> String {
    let mut names: Vec<&str> = effects.iter().map(|e| e.as_str()).collect();
    names.sort_unstable();
    format!("! {{{}}}", names.join(", "))
}

/// Renders LSP `Diagnostic[]` with `K-INV-12` secret scrubbing.
pub fn diagnostics_json(doc: &DocumentState) -> Json {
    let items = doc
        .diagnostics
        .iter()
        .map(|d| {
            let (sl, sc, el, ec) = span_to_lsp_range(&doc.text, d.span);
            let scrubbed_msg = inspect::scrub_secret_text(&d.message);
            let mut full_msg = scrubbed_msg;
            if !d.delta.is_empty() {
                let _ = write!(full_msg, " ({})", inspect::scrub_secret_text(&d.delta));
            }
            Json::obj([
                ("range", lsp_range_json(sl, sc, el, ec)),
                ("severity", Json::Number(1)),
                ("code", Json::s(d.code.clone())),
                ("source", Json::s("srx-sn")),
                ("message", Json::s(full_msg)),
            ])
        })
        .collect();
    Json::Array(items)
}

/// Renders LSP `DocumentSymbol[]` for all top-level items in `doc`.
pub fn document_symbols_json(doc: &DocumentState) -> Json {
    let Some(ast) = &doc.ast else {
        return Json::Array(Vec::new());
    };
    let mut items = Vec::new();

    for s in &ast.structs {
        let (sl, sc, el, ec) = span_to_lsp_range(&doc.text, s.span);
        let detail = doc
            .ir
            .as_ref()
            .and_then(|ir| ir.structs.iter().find(|si| si.name == s.name))
            .map(|si| format!("{} B, align {} B", si.size, si.align))
            .unwrap_or_else(|| "struct".to_owned());
        items.push(Json::obj([
            ("name", Json::s(s.name.clone())),
            ("detail", Json::s(detail)),
            ("kind", Json::Number(23)),
            ("range", lsp_range_json(sl, sc, el, ec)),
            (
                "selectionRange",
                lsp_range_json(sl, sc, sl, sc.saturating_add(s.name.len() as u32)),
            ),
        ]));
    }
    for en in &ast.enums {
        let (sl, sc, el, ec) = span_to_lsp_range(&doc.text, en.span);
        items.push(Json::obj([
            ("name", Json::s(en.name.clone())),
            (
                "detail",
                Json::s(format!("enum ({} variants)", en.variants.len())),
            ),
            ("kind", Json::Number(10)),
            ("range", lsp_range_json(sl, sc, el, ec)),
            (
                "selectionRange",
                lsp_range_json(sl, sc, sl, sc.saturating_add(en.name.len() as u32)),
            ),
        ]));
    }
    for iface in &ast.interfaces {
        let (sl, sc, el, ec) = span_to_lsp_range(&doc.text, iface.span);
        items.push(Json::obj([
            ("name", Json::s(iface.name.clone())),
            ("detail", Json::s("interface")),
            ("kind", Json::Number(11)),
            ("range", lsp_range_json(sl, sc, el, ec)),
            (
                "selectionRange",
                lsp_range_json(sl, sc, sl, sc.saturating_add(iface.name.len() as u32)),
            ),
        ]));
    }
    for c in &ast.consts {
        let (sl, sc, el, ec) = span_to_lsp_range(&doc.text, c.span);
        items.push(Json::obj([
            ("name", Json::s(c.name.clone())),
            ("detail", Json::s(format_ty(&c.ty))),
            ("kind", Json::Number(14)),
            ("range", lsp_range_json(sl, sc, el, ec)),
            (
                "selectionRange",
                lsp_range_json(sl, sc, sl, sc.saturating_add(c.name.len() as u32)),
            ),
        ]));
    }
    for ex in &ast.externs {
        let (sl, sc, el, ec) = span_to_lsp_range(&doc.text, ex.span);
        items.push(Json::obj([
            ("name", Json::s(ex.name.clone())),
            (
                "detail",
                Json::s(format!("extern fn {}", format_effects(&ex.effects))),
            ),
            ("kind", Json::Number(12)),
            ("range", lsp_range_json(sl, sc, el, ec)),
            (
                "selectionRange",
                lsp_range_json(sl, sc, sl, sc.saturating_add(ex.name.len() as u32)),
            ),
        ]));
    }
    for f in &ast.functions {
        let (sl, sc, el, ec) = span_to_lsp_range(&doc.text, f.span);
        let eff_text = f
            .effects
            .as_deref()
            .map(format_effects)
            .unwrap_or_else(|| "! {?}".to_owned());
        let detail = doc
            .ir
            .as_ref()
            .and_then(|ir| ir.functions.iter().find(|fi| fi.name == f.name))
            .map(|fi| format!("{eff_text} | frame {} B", fi.frame_layout.frame_bytes))
            .unwrap_or(eff_text);
        items.push(Json::obj([
            ("name", Json::s(f.name.clone())),
            ("detail", Json::s(detail)),
            ("kind", Json::Number(12)),
            ("range", lsp_range_json(sl, sc, el, ec)),
            (
                "selectionRange",
                lsp_range_json(sl, sc, sl, sc.saturating_add(f.name.len() as u32)),
            ),
        ]));
    }

    Json::Array(items)
}

/// Renders LSP `Hover | null` for the symbol at `(line0, col0)`.
pub fn hover_json(doc: &DocumentState, line0: usize, col0: usize) -> Json {
    let Some(word) = word_at_position(&doc.text, line0, col0) else {
        return Json::Null;
    };
    let Some(md) = build_hover_markdown(doc, &word) else {
        return Json::Null;
    };
    let scrubbed = inspect::scrub_secret_text(&md);
    Json::obj([(
        "contents",
        Json::obj([("kind", Json::s("markdown")), ("value", Json::s(scrubbed))]),
    )])
}

fn build_hover_markdown(doc: &DocumentState, word: &str) -> Option<String> {
    if let Some(ast) = &doc.ast {
        if let Some(f) = ast.functions.iter().find(|f| f.name == word) {
            let vis = if f.is_pub { "pub " } else { "" };
            let params: Vec<String> = f
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, format_ty(&p.ty)))
                .collect();
            let eff = f.effects.as_deref().map(format_effects).unwrap_or_default();
            let mut out = format!(
                "```shulni\n{vis}fn {}({}) -> {} {eff}\n```",
                f.name,
                params.join(", "),
                format_ty(&f.ret_ty)
            );
            if let Some(fi) = doc
                .ir
                .as_ref()
                .and_then(|ir| ir.functions.iter().find(|fi| fi.name == f.name))
            {
                let mode = if fi.has_yield {
                    "yielding"
                } else {
                    "non-yielding"
                };
                let _ = write!(
                    out,
                    "\n\n*Frame:* `{} B` ({mode}) | *Contracts:* `{}`",
                    fi.frame_layout.frame_bytes,
                    f.contracts.len()
                );
            }
            return Some(out);
        }
        if let Some(s) = ast.structs.iter().find(|s| s.name == word) {
            let vis = if s.is_pub { "pub " } else { "" };
            let fields: Vec<String> = s
                .fields
                .iter()
                .map(|fld| format!("    {}: {},", fld.name, format_ty(&fld.ty)))
                .collect();
            let mut out = format!(
                "```shulni\n{vis}struct {} {{\n{}\n}}\n```",
                s.name,
                fields.join("\n")
            );
            if let Some(si) = doc
                .ir
                .as_ref()
                .and_then(|ir| ir.structs.iter().find(|si| si.name == s.name))
            {
                let _ = write!(
                    out,
                    "\n\n*Layout:* `{} B` (align `{} B`)",
                    si.size, si.align
                );
            }
            return Some(out);
        }
        if let Some(en) = ast.enums.iter().find(|en| en.name == word) {
            let vis = if en.is_pub { "pub " } else { "" };
            let variants: Vec<String> = en
                .variants
                .iter()
                .map(|v| match &v.payload {
                    Some(p) => format!("    {}({}),", v.name, format_ty(p)),
                    None => format!("    {},", v.name),
                })
                .collect();
            return Some(format!(
                "```shulni\n{vis}enum {} {{\n{}\n}}\n```",
                en.name,
                variants.join("\n")
            ));
        }
        if let Some(c) = ast.consts.iter().find(|c| c.name == word) {
            let vis = if c.is_pub { "pub " } else { "" };
            return Some(format!(
                "```shulni\n{vis}const {}: {}\n```",
                c.name,
                format_ty(&c.ty)
            ));
        }
        if let Some(ex) = ast.externs.iter().find(|ex| ex.name == word) {
            let params: Vec<String> = ex
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, format_ty(&p.ty)))
                .collect();
            return Some(format!(
                "```shulni\nextern fn {}({}) -> {} {}\n```",
                ex.name,
                params.join(", "),
                format_ty(&ex.ret_ty),
                format_effects(&ex.effects)
            ));
        }
        if let Some(iface) = ast.interfaces.iter().find(|i| i.name == word) {
            let vis = if iface.is_pub { "pub " } else { "" };
            return Some(format!(
                "```shulni\n{vis}interface {} ({} methods)\n```",
                iface.name,
                iface.methods.len()
            ));
        }
    }

    match word {
        "Io" | "Timer" | "Task" | "BlockFfi" => Some(format!(
            "Effect `{word}` (yielding): requires state-machine hoisting across suspension points (`G12`)."
        )),
        "Alloc" => Some(
            "Effect `Alloc` (pure): allowed on `HostOsSlab`, rejected on `McuStaticVault` (`RP2350`, `G5`, `SN_MEM_03`).".to_owned(),
        ),
        "Entropy" | "PqcKem" | "PqcSign" => Some(format!(
            "Effect `{word}` (pure capability): constant-time crypto stays in external `-fno-lto` archives (`ADR-0001`)."
        )),
        "Secret" => Some(
            "`Secret<T>` (`SN-INV-01`): affine opaque `u64` handle; bans `Clone`, `Debug`, `Eq`, indexing, and struct/enum storage.".to_owned(),
        ),
        "Handle" => Some(
            "`Handle<T>`: ABA-safe packed `(index, generation)` `u64` handle with `.index()`, `.generation()`, and `.is_valid()`.".to_owned(),
        ),
        "ArenaSlice" => Some(
            "`ArenaSlice`: `16 B` offset-only descriptor (`arena_id`, `offset`, `len`, `reserved`) safe across yield points (`G12`).".to_owned(),
        ),
        _ => None,
    }
}

/// Renders LSP `Location | null` for go-to-definition at `(line0, col0)`.
pub fn definition_json(doc: &DocumentState, line0: usize, col0: usize) -> Json {
    let Some(word) = word_at_position(&doc.text, line0, col0) else {
        return Json::Null;
    };
    let Some(ast) = &doc.ast else {
        return Json::Null;
    };

    if let Some(span) = find_local_decl_span(ast, &word) {
        let (sl, sc, el, ec) = span_to_lsp_range(&doc.text, span);
        return Json::obj([
            ("uri", Json::s(doc.uri.clone())),
            ("range", lsp_range_json(sl, sc, el, ec)),
        ]);
    }

    // Best-effort sibling module lookup for `use mod::item`.
    if let Some(parent) = Path::new(&doc.path).parent() {
        for u in &ast.uses {
            let local = u
                .alias
                .as_deref()
                .or_else(|| u.path.last().map(String::as_str));
            if local == Some(word.as_str())
                && u.path.len() >= 2
                && let Some(item_name) = u.path.last()
            {
                let mod_file = parent.join(format!("{}.sn", u.path[u.path.len() - 2]));
                if let Ok(sibling_src) = fs::read_to_string(&mod_file)
                    && let Ok(sibling_ast) =
                        frontend::parse_module(&mod_file.display().to_string(), &sibling_src)
                    && let Some(span) = find_local_decl_span(&sibling_ast, item_name)
                {
                    let (sl, sc, el, ec) = span_to_lsp_range(&sibling_src, span);
                    let target_uri = format!("file://{}", mod_file.display());
                    return Json::obj([
                        ("uri", Json::s(target_uri)),
                        ("range", lsp_range_json(sl, sc, el, ec)),
                    ]);
                }
            }
        }
    }

    Json::Null
}

fn find_local_decl_span(ast: &Module, name: &str) -> Option<Span> {
    ast.functions
        .iter()
        .find(|f| f.name == name)
        .map(|f| f.span)
        .or_else(|| ast.structs.iter().find(|s| s.name == name).map(|s| s.span))
        .or_else(|| ast.enums.iter().find(|e| e.name == name).map(|e| e.span))
        .or_else(|| {
            ast.interfaces
                .iter()
                .find(|i| i.name == name)
                .map(|i| i.span)
        })
        .or_else(|| ast.consts.iter().find(|c| c.name == name).map(|c| c.span))
        .or_else(|| ast.externs.iter().find(|e| e.name == name).map(|e| e.span))
}

/// Renders LSP `TextEdit[]` applying canonical `srx-sn` formatting.
pub fn formatting_json(doc: &DocumentState) -> Json {
    let Some(ast) = &doc.ast else {
        return Json::Array(Vec::new());
    };
    let formatted = frontend::format_module(ast);
    if formatted == doc.text {
        return Json::Array(Vec::new());
    }
    let (end_line, end_char) = document_end_position(&doc.text);
    Json::Array(vec![Json::obj([
        ("range", lsp_range_json(0, 0, end_line, end_char)),
        ("newText", Json::s(formatted)),
    ])])
}

/// Renders LSP `CodeAction[]` derived from `srx-sn` `fix-plan` repair items.
pub fn code_actions_json(doc: &DocumentState, req_start_line: u32, req_end_line: u32) -> Json {
    let mut actions = Vec::new();
    for item in &doc.repair_items {
        let item_line = u32::try_from(item.line.saturating_sub(1)).unwrap_or(0);
        if item_line < req_start_line || item_line > req_end_line.saturating_add(1) {
            continue;
        }
        let kind_label = match item.fix_kind {
            FixKind::Mechanical => "mechanical",
            FixKind::SignatureWidening => "signature-widening",
            FixKind::CapabilityChange => "capability-change",
            FixKind::SplitRequired => "split-required",
            FixKind::PqcUnsafe => "pqc-unsafe",
            FixKind::ContractChange => "contract-change",
            FixKind::StaleHandle => "stale-handle",
        };
        let title = format!(
            "[{}] {} ({})",
            item.code,
            inspect::scrub_secret_text(&item.action),
            kind_label
        );
        let mut entries = vec![
            ("title", Json::s(title)),
            ("kind", Json::s("quickfix")),
            (
                "diagnostics",
                Json::Array(vec![Json::obj([
                    (
                        "range",
                        lsp_range_json(
                            item_line,
                            u32::try_from(item.col.saturating_sub(1)).unwrap_or(0),
                            item_line,
                            u32::try_from(item.col).unwrap_or(1),
                        ),
                    ),
                    ("severity", Json::Number(1)),
                    ("code", Json::s(item.code.clone())),
                    ("source", Json::s("srx-sn")),
                    (
                        "message",
                        Json::s(inspect::scrub_secret_text(&item.message)),
                    ),
                ])]),
            ),
        ];
        if item.code == "SN_IR_01"
            && let Some((il, ic)) = missing_effect_insert_pos(&doc.text, item_line as usize)
        {
            let mut changes_map = std::collections::BTreeMap::new();
            changes_map.insert(
                doc.uri.clone(),
                Json::Array(vec![Json::obj([
                    ("range", lsp_range_json(il, ic, il, ic)),
                    ("newText", Json::s(" ! {}")),
                ])]),
            );
            entries.push(("edit", Json::obj([("changes", Json::Object(changes_map))])));
        }
        actions.push(Json::obj(entries));
    }
    Json::Array(actions)
}

fn missing_effect_insert_pos(text: &str, line0: usize) -> Option<(u32, u32)> {
    let line = text.lines().nth(line0)?;
    let brace_col = line.find('{')?;
    let trimmed_before = line.get(..brace_col)?.trim_end();
    if trimmed_before.contains('!') {
        return None;
    }
    let col = trimmed_before.chars().count();
    Some((
        u32::try_from(line0).unwrap_or(0),
        u32::try_from(col).unwrap_or(0),
    ))
}

/// Renders LSP `CompletionItem[]` for Shulni keywords, types, effects, and in-file symbols.
///
/// Strictly excludes every keyword in `guide::FORBIDDEN_KEYWORDS`.
pub fn completion_json(doc: &DocumentState) -> Json {
    let forbidden: BTreeSet<&str> = guide::FORBIDDEN_KEYWORDS.iter().copied().collect();
    let mut seen = BTreeSet::new();
    let mut items = Vec::new();

    for &kw in KEYWORDS {
        if !forbidden.contains(kw) && seen.insert(kw.to_owned()) {
            items.push(Json::obj([
                ("label", Json::s(kw)),
                ("kind", Json::Number(14)),
                ("detail", Json::s("keyword")),
            ]));
        }
    }
    for &ty in PRIMITIVE_TYPES {
        if seen.insert(ty.to_owned()) {
            items.push(Json::obj([
                ("label", Json::s(ty)),
                ("kind", Json::Number(22)),
                ("detail", Json::s("type")),
            ]));
        }
    }
    for &eff in &guide::REQUIRED_EFFECTS {
        if seen.insert(eff.to_owned()) {
            items.push(Json::obj([
                ("label", Json::s(eff)),
                ("kind", Json::Number(13)),
                ("detail", Json::s("effect")),
            ]));
        }
    }

    if let Some(ast) = &doc.ast {
        for f in &ast.functions {
            if seen.insert(f.name.clone()) {
                items.push(Json::obj([
                    ("label", Json::s(f.name.clone())),
                    ("kind", Json::Number(3)),
                    ("detail", Json::s("fn")),
                ]));
            }
        }
        for s in &ast.structs {
            if seen.insert(s.name.clone()) {
                items.push(Json::obj([
                    ("label", Json::s(s.name.clone())),
                    ("kind", Json::Number(22)),
                    ("detail", Json::s("struct")),
                ]));
            }
        }
        for en in &ast.enums {
            if seen.insert(en.name.clone()) {
                items.push(Json::obj([
                    ("label", Json::s(en.name.clone())),
                    ("kind", Json::Number(13)),
                    ("detail", Json::s("enum")),
                ]));
            }
        }
        for c in &ast.consts {
            if seen.insert(c.name.clone()) {
                items.push(Json::obj([
                    ("label", Json::s(c.name.clone())),
                    ("kind", Json::Number(21)),
                    ("detail", Json::s("const")),
                ]));
            }
        }
    }

    Json::Array(items)
}
