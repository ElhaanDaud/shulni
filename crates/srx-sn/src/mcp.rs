//! Thin pure-Rust `stdio` MCP server for `srx-sn` (`srx-sn mcp`).
//!
//! Zero external crates, auto-detects newline-delimited JSON-RPC 2.0 and
//! `Content-Length` framing (`8 MiB` cap), scrubs every payload against `K-INV-12`,
//! and emits plain-English human-approval summaries for authority-widening deltas.

use crate::CompileConfig;
use crate::cas;
use crate::check_source_with_config;
use crate::fn_handles_from_source;
use crate::frontend::{Diagnostic, FixKind};
use crate::guide;
use crate::inspect;
use crate::ir;
use crate::repomap;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Maximum incoming/outgoing MCP message payload size (`8 MiB`).
pub const MAX_MCP_MESSAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_JSON_DEPTH: usize = 64;
const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Framing {
    Newline,
    ContentLength,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Json {
    Null,
    Bool(bool),
    Number(i64),
    Str(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[Json]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Object(map) => map.get(key),
            _ => None,
        }
    }

    fn obj(entries: impl IntoIterator<Item = (&'static str, Json)>) -> Self {
        let mut map = BTreeMap::new();
        for (k, v) in entries {
            map.insert(k.to_owned(), v);
        }
        Self::Object(map)
    }

    fn s(val: impl Into<String>) -> Self {
        Self::Str(val.into())
    }
}

fn write_json(val: &Json, out: &mut String) {
    match val {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(n) => {
            let _ = write!(out, "{n}");
        }
        Json::Str(s) => write_json_str(s, out),
        Json::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Json::Object(map) => {
            out.push('{');
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_json_str(k, out);
                out.push(':');
                write_json(v, out);
            }
            out.push('}');
        }
    }
}

fn write_json_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn to_json_string(val: &Json) -> String {
    let mut out = String::new();
    write_json(val, &mut out);
    out
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > MAX_JSON_DEPTH {
            return Err("JSON nesting depth exceeded maximum.".to_owned());
        }
        self.skip_ws();
        let Some(b) = self.peek() else {
            return Err("Unexpected end of JSON input.".to_owned());
        };
        match b {
            b'n' => {
                self.expect_lit(b"null")?;
                Ok(Json::Null)
            }
            b't' => {
                self.expect_lit(b"true")?;
                Ok(Json::Bool(true))
            }
            b'f' => {
                self.expect_lit(b"false")?;
                Ok(Json::Bool(false))
            }
            b'"' => Ok(Json::Str(self.parse_string()?)),
            b'[' => self.parse_array(depth + 1),
            b'{' => self.parse_object(depth + 1),
            b'-' | b'0'..=b'9' => Ok(Json::Number(self.parse_number()?)),
            other => Err(format!(
                "Unexpected byte 0x{other:02x} at position {}.",
                self.pos
            )),
        }
    }

    fn expect_lit(&mut self, lit: &[u8]) -> Result<(), String> {
        let end = self.pos.saturating_add(lit.len());
        if self.bytes.get(self.pos..end) == Some(lit) {
            self.pos = end;
            Ok(())
        } else {
            Err(format!("Invalid JSON literal at position {}.", self.pos))
        }
    }

    fn parse_number(&mut self) -> Result<i64, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while let Some(b'0'..=b'9') = self.peek() {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return Err(format!("Expected digit at position {}.", self.pos));
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(
                "Floating-point numbers are not supported in MCP integer fields.".to_owned(),
            );
        }
        let slice = self
            .bytes
            .get(start..self.pos)
            .ok_or_else(|| "Invalid number slice.".to_owned())?;
        let text = std::str::from_utf8(slice).map_err(|_| "Invalid UTF-8 in number.")?;
        text.parse::<i64>()
            .map_err(|_| format!("Integer out of range: '{text}'."))
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let mut val = 0u16;
        for _ in 0..4 {
            let b = self
                .bump()
                .ok_or_else(|| "Truncated \\u escape in JSON string.".to_owned())?;
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(format!("Invalid hex digit 0x{b:02x} in \\u escape.")),
            };
            val = (val << 4) | digit;
        }
        Ok(val)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.bump() != Some(b'"') {
            return Err("Expected '\"' starting JSON string.".to_owned());
        }
        let mut out = String::new();
        while let Some(b) = self.peek() {
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = self
                        .bump()
                        .ok_or_else(|| "Truncated escape in JSON string.".to_owned())?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err("Missing low surrogate in JSON string.".to_owned());
                                }
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err("Invalid low surrogate in JSON string.".to_owned());
                                }
                                let scalar = 0x1_0000u32
                                    + ((u32::from(code) - 0xD800) << 10)
                                    + (u32::from(low) - 0xDC00);
                                let ch = char::from_u32(scalar)
                                    .ok_or_else(|| "Invalid surrogate scalar.".to_owned())?;
                                out.push(ch);
                            } else {
                                let ch = char::from_u32(u32::from(code)).ok_or_else(|| {
                                    format!("Invalid unicode escape \\u{code:04x}.")
                                })?;
                                out.push(ch);
                            }
                        }
                        other => {
                            return Err(format!("Invalid escape '\\{}' in JSON.", other as char));
                        }
                    }
                }
                c if c < 0x20 => {
                    return Err("Unescaped control character in JSON string.".to_owned());
                }
                _ => {
                    let start = self.pos;
                    while let Some(next) = self.peek() {
                        if next == b'"' || next == b'\\' || next < 0x20 {
                            break;
                        }
                        self.pos += 1;
                    }
                    let slice = self
                        .bytes
                        .get(start..self.pos)
                        .ok_or_else(|| "Invalid string slice.".to_owned())?;
                    let chunk =
                        std::str::from_utf8(slice).map_err(|_| "Invalid UTF-8 in JSON string.")?;
                    out.push_str(chunk);
                }
            }
        }
        Err("Unterminated JSON string.".to_owned())
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, String> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => return Ok(Json::Array(items)),
                _ => return Err(format!("Expected ',' or ']' at position {}.", self.pos)),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, String> {
        self.pos += 1;
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bump() != Some(b':') {
                return Err(format!("Expected ':' at position {}.", self.pos));
            }
            let val = self.parse_value(depth)?;
            map.insert(key, val);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => return Ok(Json::Object(map)),
                _ => return Err(format!("Expected ',' or '}}' at position {}.", self.pos)),
            }
        }
    }
}

fn parse_json(input: &str) -> Result<Json, String> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("Trailing input at byte {}.", parser.pos));
    }
    Ok(val)
}

fn read_message<R: BufRead>(reader: &mut R) -> Result<Option<(Framing, String)>, String> {
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("MCP read failed: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.len() > MAX_MCP_MESSAGE_BYTES {
            return Err("Incoming MCP message exceeds 8 MiB limit.".to_owned());
        }
        if trimmed.starts_with('{') {
            return Ok(Some((Framing::Newline, trimmed.to_owned())));
        }
        // Otherwise treat as Content-Length framed header block.
        let mut content_length: Option<usize> = None;
        let mut current = line;
        loop {
            let hdr = current.trim_end_matches(['\r', '\n']);
            if hdr.is_empty() {
                break;
            }
            if let Some((name, val)) = hdr.split_once(':')
                && name.trim().eq_ignore_ascii_case("content-length")
            {
                let len = val
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| format!("Invalid Content-Length header '{}'.", val.trim()))?;
                if len == 0 || len > MAX_MCP_MESSAGE_BYTES {
                    return Err(format!("Content-Length {len} out of allowed bounds."));
                }
                content_length = Some(len);
            }
            current.clear();
            let got = reader
                .read_line(&mut current)
                .map_err(|e| format!("MCP header read failed: {e}"))?;
            if got == 0 {
                return Err("Unexpected EOF while reading MCP headers.".to_owned());
            }
        }
        let len = content_length.ok_or_else(|| "Missing Content-Length header.".to_owned())?;
        let mut buf = vec![0u8; len];
        reader
            .read_exact(&mut buf)
            .map_err(|e| format!("MCP payload read failed: {e}"))?;
        let payload =
            String::from_utf8(buf).map_err(|_| "MCP payload is not valid UTF-8.".to_owned())?;
        return Ok(Some((Framing::ContentLength, payload)));
    }
}

fn write_message<W: Write>(writer: &mut W, framing: Framing, payload: &str) -> Result<(), String> {
    if payload.len() > MAX_MCP_MESSAGE_BYTES {
        return Err("Outgoing MCP message exceeds 8 MiB limit.".to_owned());
    }
    match framing {
        Framing::Newline => {
            writeln!(writer, "{payload}").map_err(|e| format!("MCP write failed: {e}"))?;
        }
        Framing::ContentLength => {
            write!(
                writer,
                "Content-Length: {}\r\n\r\n{}",
                payload.len(),
                payload
            )
            .map_err(|e| format!("MCP write failed: {e}"))?;
        }
    }
    writer.flush().map_err(|e| format!("MCP flush failed: {e}"))
}

fn jsonrpc_ok(id: Json, result: Json) -> Json {
    Json::obj([("jsonrpc", Json::s("2.0")), ("id", id), ("result", result)])
}

fn jsonrpc_err(id: Json, code: i64, message: &str) -> Json {
    let safe = inspect::scrub_secret_text(message);
    Json::obj([
        ("jsonrpc", Json::s("2.0")),
        ("id", id),
        (
            "error",
            Json::obj([("code", Json::Number(code)), ("message", Json::s(safe))]),
        ),
    ])
}

fn tool_text_result(text: &str, is_error: bool) -> Json {
    let safe = inspect::scrub_secret_text(text);
    Json::obj([
        (
            "content",
            Json::Array(vec![Json::obj([
                ("type", Json::s("text")),
                ("text", Json::s(safe)),
            ])]),
        ),
        ("isError", Json::Bool(is_error)),
    ])
}

/// Formats a plain-English human-approval summary for diagnostics with
/// `requires_human_approval == true`.
pub fn format_approval_summary(diags: &[(&Diagnostic, &str)]) -> Option<String> {
    let mut lines = Vec::new();
    for (d, handle) in diags {
        if !d.fix_kind.requires_human_approval() {
            continue;
        }
        let reason = match d.fix_kind {
            FixKind::SignatureWidening => "Function signature changed",
            FixKind::CapabilityChange => "Effect capability changed",
            FixKind::ContractChange => "Contract or @no_trap guarantee changed",
            FixKind::PqcUnsafe => "Post-quantum secret safety violation",
            _ => "Approval required",
        };
        let msg = inspect::scrub_secret_text(&d.message);
        let delta = inspect::scrub_secret_text(&d.delta);
        if delta.is_empty() {
            lines.push(format!("- {handle} [{reason}]: {msg}"));
        } else {
            lines.push(format!("- {handle} [{reason}]: {msg} (delta: {delta})"));
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(format!(
            "Human approval required for {} change(s):\n{}",
            lines.len(),
            lines.join("\n")
        ))
    }
}

fn tools_list_payload() -> Json {
    let schema_obj = |props: Vec<(&'static str, Json)>, req: Vec<&'static str>| {
        Json::obj([
            ("type", Json::s("object")),
            ("properties", Json::obj(props)),
            (
                "required",
                Json::Array(req.into_iter().map(Json::s).collect()),
            ),
        ])
    };
    let int_prop = || Json::obj([("type", Json::s("integer"))]);
    let str_prop = || Json::obj([("type", Json::s("string"))]);
    let bool_prop = || Json::obj([("type", Json::s("boolean"))]);
    let str_arr_prop = || Json::obj([("type", Json::s("array")), ("items", str_prop())]);

    let tools = vec![
        Json::obj([
            ("name", Json::s("shulni_stdlib_index")),
            (
                "description",
                Json::s("Return the compact G15 Shulni stdlib index (<= 2,000 tokens)."),
            ),
            (
                "inputSchema",
                schema_obj(vec![("max_tokens", int_prop())], vec![]),
            ),
        ]),
        Json::obj([
            ("name", Json::s("shulni_repo_map")),
            (
                "description",
                Json::s("Return a deterministic integer-ranked project repo map."),
            ),
            (
                "inputSchema",
                schema_obj(
                    vec![
                        ("path", str_prop()),
                        ("seeds", str_arr_prop()),
                        ("max_tokens", int_prop()),
                    ],
                    vec!["path"],
                ),
            ),
        ]),
        Json::obj([
            ("name", Json::s("shulni_cas_index")),
            (
                "description",
                Json::s("Index a .sn file into edit-CAS v3 @fn:k leases."),
            ),
            (
                "inputSchema",
                schema_obj(
                    vec![
                        ("file", str_prop()),
                        ("cache_dir", str_prop()),
                        ("epoch", int_prop()),
                    ],
                    vec!["file"],
                ),
            ),
        ]),
        Json::obj([
            ("name", Json::s("shulni_cas_patch")),
            (
                "description",
                Json::s(
                    "Apply a locked @fn:k edit-CAS patch and emit plain-English approval deltas.",
                ),
            ),
            (
                "inputSchema",
                schema_obj(
                    vec![
                        ("file", str_prop()),
                        ("handle", str_prop()),
                        ("new_content", str_prop()),
                        ("cache_dir", str_prop()),
                        ("epoch", int_prop()),
                        ("lock_contracts", bool_prop()),
                        ("expect_body_hash", str_prop()),
                        ("expect_sig_hash", str_prop()),
                        ("expect_file_hash", str_prop()),
                    ],
                    vec!["file", "handle", "new_content"],
                ),
            ),
        ]),
        Json::obj([
            ("name", Json::s("shulni_check")),
            (
                "description",
                Json::s("Run Tier 0 Check with capped JSONL diagnostics and approval summaries."),
            ),
            (
                "inputSchema",
                schema_obj(
                    vec![
                        ("file", str_prop()),
                        ("profile", str_prop()),
                        ("max_diagnostics", int_prop()),
                    ],
                    vec!["file"],
                ),
            ),
        ]),
        Json::obj([
            ("name", Json::s("shulni_fix")),
            (
                "description",
                Json::s("Apply only FixKind::Mechanical machine-applicable edits."),
            ),
            (
                "inputSchema",
                schema_obj(
                    vec![("file", str_prop()), ("dry_run", bool_prop())],
                    vec!["file"],
                ),
            ),
        ]),
    ];
    Json::obj([("tools", Json::Array(tools))])
}

fn call_tool(name: &str, args: &Json, default_cache_dir: &Path) -> Json {
    match name {
        "shulni_stdlib_index" => {
            let max_tokens = args
                .get("max_tokens")
                .and_then(Json::as_i64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(guide::MAX_STDLIB_INDEX_TOKENS);
            let idx = guide::render_stdlib_index();
            match guide::validate_stdlib_index(&idx, max_tokens) {
                Ok(_) => tool_text_result(&idx, false),
                Err(e) => tool_text_result(&e, true),
            }
        }
        "shulni_repo_map" => {
            let Some(path) = args.get("path").and_then(Json::as_str) else {
                return tool_text_result("Missing required string argument 'path'.", true);
            };
            let seeds: Vec<PathBuf> = args
                .get("seeds")
                .and_then(Json::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Json::as_str)
                        .map(PathBuf::from)
                        .collect()
                })
                .unwrap_or_default();
            let max_tokens = args
                .get("max_tokens")
                .and_then(Json::as_i64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(repomap::DEFAULT_REPO_MAP_MAX_TOKENS);
            match repomap::build_repo_map(&[PathBuf::from(path)], &seeds) {
                Ok(map) => {
                    tool_text_result(&repomap::render_repo_map_text(&map, max_tokens), false)
                }
                Err(e) => tool_text_result(&e, true),
            }
        }
        "shulni_cas_index" => {
            let Some(file) = args.get("file").and_then(Json::as_str) else {
                return tool_text_result("Missing required string argument 'file'.", true);
            };
            let cache_dir = args
                .get("cache_dir")
                .and_then(Json::as_str)
                .map_or_else(|| default_cache_dir.to_path_buf(), PathBuf::from);
            let epoch = args
                .get("epoch")
                .and_then(Json::as_i64)
                .and_then(|v| u64::try_from(v).ok())
                .unwrap_or(0);
            let src = match fs::read_to_string(file) {
                Ok(s) => s,
                Err(e) => return tool_text_result(&format!("Failed reading '{file}': {e}"), true),
            };
            let config = CompileConfig {
                cache_dir: Some(cache_dir.clone()),
                ..CompileConfig::default()
            };
            let module = match check_source_with_config(file, &src, &config) {
                Ok(m) => m,
                Err(errs) => {
                    let pairs: Vec<(&Diagnostic, &str)> =
                        errs.iter().map(|d| (d, "@file")).collect();
                    let lines =
                        cas::cap_diagnostics_jsonl(&pairs, epoch, 0, cas::DiagCapConfig::default());
                    return tool_text_result(&lines.join("\n"), true);
                }
            };
            let sidecar = cas::build_sidecar(&module, epoch);
            if let Err(e) = cas::write_sidecar(&cache_dir, &sidecar, cas::MAX_CACHE_BYTES) {
                return tool_text_result(&e, true);
            }
            tool_text_result(&cas::render_sidecar_yaml(&sidecar), false)
        }
        "shulni_cas_patch" => {
            let Some(file) = args.get("file").and_then(Json::as_str) else {
                return tool_text_result("Missing required string argument 'file'.", true);
            };
            let Some(handle) = args.get("handle").and_then(Json::as_str) else {
                return tool_text_result("Missing required string argument 'handle'.", true);
            };
            let Some(new_content) = args.get("new_content").and_then(Json::as_str) else {
                return tool_text_result("Missing required string argument 'new_content'.", true);
            };
            let cache_dir = args
                .get("cache_dir")
                .and_then(Json::as_str)
                .map_or_else(|| default_cache_dir.to_path_buf(), PathBuf::from);
            let epoch = args
                .get("epoch")
                .and_then(Json::as_i64)
                .and_then(|v| u64::try_from(v).ok())
                .unwrap_or(0);
            let lock_contracts = args
                .get("lock_contracts")
                .and_then(Json::as_bool)
                .unwrap_or(true);
            let target = PathBuf::from(file);
            let sidecar = match cas::load_lease_sidecar(&cache_dir, epoch, &target) {
                Ok(s) => s,
                Err(e) => return tool_text_result(&format!("{e:?}"), true),
            };
            let Some(lease) = sidecar.functions.iter().find(|f| f.handle == handle) else {
                return tool_text_result(
                    &format!("Handle '{handle}' not found in epoch {epoch}."),
                    true,
                );
            };
            let op = cas::PatchOp {
                target_file: target.clone(),
                handle: handle.to_owned(),
                expect_body_hash: args
                    .get("expect_body_hash")
                    .and_then(Json::as_str)
                    .map_or_else(|| lease.body_hash.clone(), str::to_owned),
                expect_sig_hash: args
                    .get("expect_sig_hash")
                    .and_then(Json::as_str)
                    .map_or_else(|| lease.sig_hash.clone(), str::to_owned),
                expect_file_hash: args
                    .get("expect_file_hash")
                    .and_then(Json::as_str)
                    .map_or_else(|| sidecar.file_hash.clone(), str::to_owned),
                start_byte: None,
                end_byte: None,
                new_content: new_content.to_owned(),
            };
            let mut sidecars = BTreeMap::new();
            sidecars.insert(target, sidecar);
            match cas::apply_batch_patch_with_config(
                &cache_dir,
                &sidecars,
                &[op],
                lock_contracts,
                &CompileConfig::default(),
            ) {
                Ok(()) => tool_text_result(
                    &format!(
                        "{{\"status\":\"patched\",\"file\":\"{}\",\"handle\":\"{handle}\"}}",
                        inspect::scrub_secret_text(file)
                    ),
                    false,
                ),
                Err(cas::CasError::ContractLocked(violations)) => {
                    let pairs: Vec<(&Diagnostic, &str)> = violations
                        .iter()
                        .map(|v| (&v.diag, v.handle.as_str()))
                        .collect();
                    let jsonl =
                        cas::cap_diagnostics_jsonl(&pairs, epoch, 0, cas::DiagCapConfig::default())
                            .join("\n");
                    let summary = format_approval_summary(&pairs).unwrap_or_default();
                    let combined = format!("{summary}\n{jsonl}");
                    tool_text_result(&combined, true)
                }
                Err(cas::CasError::CandidateCheckFailed(errs)) => {
                    let pairs: Vec<(&Diagnostic, &str)> =
                        errs.iter().map(|d| (d, handle)).collect();
                    let jsonl =
                        cas::cap_diagnostics_jsonl(&pairs, epoch, 0, cas::DiagCapConfig::default())
                            .join("\n");
                    let body = if let Some(summary) = format_approval_summary(&pairs) {
                        format!("{summary}\n{jsonl}")
                    } else {
                        jsonl
                    };
                    tool_text_result(&body, true)
                }
                Err(other) => tool_text_result(&format!("{other:?}"), true),
            }
        }
        "shulni_check" => {
            let Some(file) = args.get("file").and_then(Json::as_str) else {
                return tool_text_result("Missing required string argument 'file'.", true);
            };
            let profile = match args.get("profile").and_then(Json::as_str) {
                Some("rp2350" | "mcu" | "McuRp2350") => ir::TargetProfile::MCU_RP2350,
                _ => ir::TargetProfile::HOST,
            };
            let max_diagnostics = args
                .get("max_diagnostics")
                .and_then(Json::as_i64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(cas::DEFAULT_MAX_DIAGNOSTICS);
            let src = match fs::read_to_string(file) {
                Ok(s) => s,
                Err(e) => return tool_text_result(&format!("Failed reading '{file}': {e}"), true),
            };
            let start = Instant::now();
            let config = CompileConfig {
                target_profile: profile,
                ..CompileConfig::default()
            };
            match check_source_with_config(file, &src, &config) {
                Ok(module) => tool_text_result(
                    &format!(
                        "{{\"status\":\"ok\",\"file\":\"{}\",\"warnings\":{}}}",
                        inspect::scrub_secret_text(file),
                        module.warnings.len()
                    ),
                    false,
                ),
                Err(errs) => {
                    let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(0);
                    let handles = fn_handles_from_source(file, &src);
                    let pairs: Vec<(&Diagnostic, &str)> = errs
                        .iter()
                        .map(|d| {
                            let h = handles
                                .get(&d.fn_name)
                                .map(String::as_str)
                                .unwrap_or("@file");
                            (d, h)
                        })
                        .collect();
                    let cap = cas::DiagCapConfig {
                        max_diagnostics,
                        max_bytes: cas::DEFAULT_MAX_DIAG_BYTES,
                    };
                    let jsonl = cas::cap_diagnostics_jsonl(&pairs, 0, ms, cap).join("\n");
                    let body = if let Some(summary) = format_approval_summary(&pairs) {
                        format!("{summary}\n{jsonl}")
                    } else {
                        jsonl
                    };
                    tool_text_result(&body, true)
                }
            }
        }
        "shulni_fix" => {
            let Some(file) = args.get("file").and_then(Json::as_str) else {
                return tool_text_result("Missing required string argument 'file'.", true);
            };
            let dry_run = args.get("dry_run").and_then(Json::as_bool).unwrap_or(false);
            let src = match fs::read_to_string(file) {
                Ok(s) => s,
                Err(e) => return tool_text_result(&format!("Failed reading '{file}': {e}"), true),
            };
            let (updated, applied, skipped) = match inspect::apply_mechanical_fixes(file, &src) {
                Ok(v) => v,
                Err(e) => return tool_text_result(&e, true),
            };
            let changed = updated != src;
            if changed && !dry_run {
                let path = Path::new(file);
                let parent = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
                let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
                let tmp = parent.join(format!(".{fname}.mcpfix.tmp.{}", std::process::id()));
                if let Err(e) = fs::write(&tmp, &updated) {
                    return tool_text_result(&format!("Failed writing temp fix: {e}"), true);
                }
                if let Err(e) = fs::rename(&tmp, path) {
                    let _ = fs::remove_file(&tmp);
                    return tool_text_result(&format!("Failed replacing '{file}': {e}"), true);
                }
            }
            tool_text_result(
                &format!(
                    "{{\"file\":\"{}\",\"applied\":{applied},\"skipped\":{skipped},\"changed\":{changed},\"dry_run\":{dry_run}}}",
                    inspect::scrub_secret_text(file)
                ),
                false,
            )
        }
        other => tool_text_result(&format!("Unknown tool '{other}'."), true),
    }
}

fn handle_request(req: &Json, default_cache_dir: &Path) -> Option<Json> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Json::as_str).unwrap_or("");

    // Notifications omit `id` and expect no reply.
    let id = id?;

    let resp = match method {
        "initialize" => jsonrpc_ok(
            id,
            Json::obj([
                ("protocolVersion", Json::s(MCP_PROTOCOL_VERSION)),
                ("capabilities", Json::obj([("tools", Json::obj([]))])),
                (
                    "serverInfo",
                    Json::obj([
                        ("name", Json::s("srx-sn")),
                        ("version", Json::s(env!("CARGO_PKG_VERSION"))),
                    ]),
                ),
            ]),
        ),
        "ping" => jsonrpc_ok(id, Json::obj([])),
        "tools/list" => jsonrpc_ok(id, tools_list_payload()),
        "tools/call" => {
            let params = req.get("params");
            let tool_name = params
                .and_then(|p| p.get("name"))
                .and_then(Json::as_str)
                .unwrap_or("");
            let empty_args = Json::obj([]);
            let args = params
                .and_then(|p| p.get("arguments"))
                .unwrap_or(&empty_args);
            let result = call_tool(tool_name, args, default_cache_dir);
            jsonrpc_ok(id, result)
        }
        other => jsonrpc_err(id, -32601, &format!("Method not found: '{other}'.")),
    };
    Some(resp)
}

/// Runs the pure-Rust MCP JSON-RPC 2.0 server loop over `reader` and `writer`.
pub fn serve_stdio<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    default_cache_dir: &Path,
) -> Result<(), String> {
    while let Some((framing, raw)) = read_message(reader)? {
        let msg = match parse_json(&raw) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = to_json_string(&jsonrpc_err(Json::Null, -32700, &e));
                write_message(writer, framing, &err_resp)?;
                continue;
            }
        };
        if let Some(reply) = handle_request(&msg, default_cache_dir) {
            let encoded = to_json_string(&reply);
            write_message(writer, framing, &encoded)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("srx-sn-mcp-{label}-{}-{nanos}", std::process::id()))
    }

    fn run_stdio(input: &str, cache_dir: &Path) -> Result<String, String> {
        let mut reader = Cursor::new(input.as_bytes());
        let mut out = Vec::new();
        serve_stdio(&mut reader, &mut out, cache_dir)?;
        String::from_utf8(out).map_err(|e| e.to_string())
    }

    #[test]
    fn mcp_lifecycle_tools_and_approval_summary() -> Result<(), String> {
        let dir = unique_dir("life");
        let cache = dir.join("cache");
        fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        let file = dir.join("mod.sn");
        let src = "@no_trap\npub fn safe_add(a: U64, b: U64) -> U64 ! {} { a + b }\n";
        fs::write(&file, src).map_err(|e| e.to_string())?;
        let file_esc = file.display().to_string().replace('\\', "\\\\");
        let cache_esc = cache.display().to_string().replace('\\', "\\\\");

        let mut script = String::new();
        script.push_str("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n");
        script.push_str("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
        script.push_str("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n");
        let _ = writeln!(
            script,
            "{{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{{\"name\":\"shulni_stdlib_index\",\"arguments\":{{}}}}}}"
        );
        let _ = writeln!(
            script,
            "{{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{{\"name\":\"shulni_cas_index\",\"arguments\":{{\"file\":\"{file_esc}\",\"cache_dir\":\"{cache_esc}\",\"epoch\":1}}}}}}"
        );
        let _ = writeln!(
            script,
            "{{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"tools/call\",\"params\":{{\"name\":\"shulni_cas_patch\",\"arguments\":{{\"file\":\"{file_esc}\",\"cache_dir\":\"{cache_esc}\",\"epoch\":1,\"handle\":\"@fn:0\",\"lock_contracts\":true,\"new_content\":\"pub fn safe_add(a: U64, b: U64) -> U64 ! {{}} {{ a + b }}\"}}}}}}"
        );
        let _ = writeln!(
            script,
            "{{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"tools/call\",\"params\":{{\"name\":\"shulni_check\",\"arguments\":{{\"file\":\"{file_esc}\"}}}}}}"
        );
        let _ = writeln!(
            script,
            "{{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tools/call\",\"params\":{{\"name\":\"shulni_fix\",\"arguments\":{{\"file\":\"{file_esc}\",\"dry_run\":true}}}}}}"
        );
        script.push_str("{\"jsonrpc\":\"2.0\",\"id\":8,\"method\":\"ping\"}\n");

        let output = run_stdio(&script, &cache)?;
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 8, "got: {output}");
        assert!(lines[0].contains("2024-11-05"));
        assert!(lines[1].contains("shulni_repo_map"));
        assert!(lines[2].contains("schema_version: 1"));
        assert!(lines[3].contains("schema_version: 3"));
        assert!(lines[4].contains("Human approval required"));
        assert!(lines[4].contains("\"isError\":true"));
        assert!(lines[5].contains("\\\"status\\\":\\\"ok\\\""));
        assert!(lines[6].contains("\\\"dry_run\\\":true"));
        assert!(lines[7].contains("\"result\":{}"));

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn mcp_supports_content_length_framing_and_scrubs_secrets() -> Result<(), String> {
        let dir = unique_dir("cl");
        let body = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"SRX-PQC-SK1:canary\",\"arguments\":{}}}";
        let framed = format!("Content-Length: {}\r\n\r\n{body}", body.len());
        let output = run_stdio(&framed, &dir)?;
        assert!(output.starts_with("Content-Length: "));
        assert!(output.contains("[REDACTED:K-INV-12]"));
        assert!(!output.contains("canary"));
        Ok(())
    }

    #[test]
    fn mcp_handles_malformed_json_gracefully() -> Result<(), String> {
        let dir = unique_dir("bad");
        let output = run_stdio("{not json\n", &dir)?;
        assert!(output.contains("-32700"));
        Ok(())
    }
}
