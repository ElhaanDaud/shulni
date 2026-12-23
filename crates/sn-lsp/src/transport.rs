//! LSP `Content-Length` framed JSON-RPC transport over `BufRead` / `Write`.

use std::io::{BufRead, Write};

/// Hard message size cap (`8 MiB`) to fail closed against malformed LSP frames.
pub const MAX_LSP_MESSAGE_BYTES: usize = 8 * 1024 * 1024;

/// Reads one `Content-Length`-framed UTF-8 message from `reader`.
///
/// Returns `Ok(None)` cleanly on EOF before any header line.
pub fn read_message<R: BufRead>(reader: &mut R) -> Result<Option<String>, String> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;

    loop {
        let mut line = String::new();
        let bytes_read = reader
            .read_line(&mut line)
            .map_err(|e| format!("LSP header read failed: {e}"))?;
        if bytes_read == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err("Unexpected EOF while reading LSP headers.".to_owned());
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        saw_any_header = true;
        if let Some((name, val)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            let len = val
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("Invalid Content-Length header '{}'.", val.trim()))?;
            if len == 0 {
                return Err("Content-Length must be greater than zero.".to_owned());
            }
            if len > MAX_LSP_MESSAGE_BYTES {
                return Err(format!(
                    "Content-Length {len} exceeds maximum {MAX_LSP_MESSAGE_BYTES}."
                ));
            }
            content_length = Some(len);
        }
    }

    let len = content_length.ok_or_else(|| "Missing Content-Length header.".to_owned())?;
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("LSP payload read failed: {e}"))?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| "LSP payload is not valid UTF-8.".to_owned())
}

/// Writes one `Content-Length`-framed UTF-8 message to `writer` and flushes.
pub fn write_message<W: Write>(writer: &mut W, payload: &str) -> Result<(), String> {
    if payload.len() > MAX_LSP_MESSAGE_BYTES {
        return Err(format!(
            "Outgoing LSP message {} bytes exceeds maximum {MAX_LSP_MESSAGE_BYTES}.",
            payload.len()
        ));
    }
    write!(
        writer,
        "Content-Length: {}\r\n\r\n{}",
        payload.len(),
        payload
    )
    .map_err(|e| format!("LSP write failed: {e}"))?;
    writer.flush().map_err(|e| format!("LSP flush failed: {e}"))
}
