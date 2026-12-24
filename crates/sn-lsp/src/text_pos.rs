//! Linear-time line and column helpers for LSP position conversion.

use srx_sn::frontend::Span;

/// Character length of every line in one document, built once in `O(n)`.
///
/// Use one index for all spans of a document, so a request with `k` spans costs
/// `O(n + k)` and not `O(n * k)`.
#[derive(Debug)]
pub struct LineIndex {
    line_chars: Vec<usize>,
}

impl LineIndex {
    /// Builds the index for `text`. Lines split on `\n`; a trailing `\r` is not counted.
    pub fn new(text: &str) -> Self {
        Self {
            line_chars: text
                .split('\n')
                .map(|l| l.trim_end_matches('\r').chars().count())
                .collect(),
        }
    }

    /// Converts a 1-based `srx-sn` [`Span`] into a 0-based LSP range
    /// `(start_line, start_col, end_line, end_col)`.
    pub fn range(&self, span: Span) -> (u32, u32, u32, u32) {
        let max_line = self.line_chars.len().saturating_sub(1);
        let start_line = span.line.saturating_sub(1).min(max_line);
        let start_col = span.col.saturating_sub(1);
        let end_line = span.end_line.max(span.line).saturating_sub(1).min(max_line);
        let line_len = self.line_chars.get(start_line).copied().unwrap_or(0);
        let clamped_start = start_col.min(line_len);
        let end_col = if end_line == start_line {
            let raw_span_len = span.end_byte.saturating_sub(span.start_byte);
            if raw_span_len > 0 {
                clamped_start.saturating_add(raw_span_len).min(line_len)
            } else {
                clamped_start.saturating_add(1).min(line_len)
            }
        } else {
            self.line_chars.get(end_line).copied().unwrap_or(0)
        };
        (
            u32::try_from(start_line).unwrap_or(0),
            u32::try_from(clamped_start).unwrap_or(0),
            u32::try_from(end_line).unwrap_or(0),
            u32::try_from(end_col.max(clamped_start)).unwrap_or(0),
        )
    }
}

/// Incremental UTF-16 column counter for one line.
///
/// Each call encodes only the bytes after the previous offset, so a scan that
/// asks for increasing offsets costs `O(line length)` in total.
#[derive(Debug, Default)]
pub struct Utf16Cursor {
    byte: usize,
    units: usize,
}

impl Utf16Cursor {
    /// Returns the UTF-16 column of byte offset `byte` in `line`.
    ///
    /// `byte` must be a char boundary. An offset before the previous one restarts the
    /// count from the line start.
    pub fn column(&mut self, line: &str, byte: usize) -> u32 {
        if byte < self.byte {
            *self = Self::default();
        }
        self.units += line
            .get(self.byte..byte)
            .map_or(0, |seg| seg.encode_utf16().count());
        self.byte = byte;
        u32::try_from(self.units).unwrap_or(u32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::{LineIndex, Utf16Cursor};
    use srx_sn::frontend::Span;

    fn naive_range(text: &str, span: Span) -> (u32, u32, u32, u32) {
        let lines: Vec<&str> = text.split('\n').collect();
        let max_line = lines.len().saturating_sub(1);
        let start_line = span.line.saturating_sub(1).min(max_line);
        let start_col = span.col.saturating_sub(1);
        let end_line = span.end_line.max(span.line).saturating_sub(1).min(max_line);
        let len = |i: usize| {
            lines
                .get(i)
                .map_or(0, |l| l.trim_end_matches('\r').chars().count())
        };
        let clamped_start = start_col.min(len(start_line));
        let end_col = if end_line == start_line {
            let raw = span.end_byte.saturating_sub(span.start_byte);
            clamped_start
                .saturating_add(raw.max(1))
                .min(len(start_line))
        } else {
            len(end_line)
        };
        (
            u32::try_from(start_line).unwrap_or(0),
            u32::try_from(clamped_start).unwrap_or(0),
            u32::try_from(end_line).unwrap_or(0),
            u32::try_from(end_col.max(clamped_start)).unwrap_or(0),
        )
    }

    fn span(line: usize, col: usize, end_line: usize, len: usize) -> Span {
        Span {
            line,
            col,
            end_line,
            start_byte: 0,
            end_byte: len,
        }
    }

    #[test]
    fn line_index_range_matches_per_span_split_for_every_line_and_column() {
        let text = "fn a() {\r\n  é😀 x\n\n\tlet y = 1;\r\nend";
        let index = LineIndex::new(text);
        for line in 0..=7 {
            for col in 0..=12 {
                for end_line in [0, line, line + 1, 9] {
                    for len in [0, 1, 3, 40] {
                        let sp = span(line, col, end_line, len);
                        assert_eq!(index.range(sp), naive_range(text, sp), "{sp:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn utf16_cursor_matches_prefix_encoding_at_every_char_boundary() {
        let line = "a😀é b\u{10348}c  z";
        let mut cursor = Utf16Cursor::default();
        for (byte, _) in line.char_indices().chain([(line.len(), ' ')]) {
            let expected = u32::try_from(line[..byte].encode_utf16().count()).unwrap_or(0);
            assert_eq!(cursor.column(line, byte), expected, "byte {byte}");
        }
    }

    #[test]
    fn utf16_cursor_restarts_when_offset_moves_backward() {
        let line = "😀😀x";
        let mut cursor = Utf16Cursor::default();
        assert_eq!(cursor.column(line, 8), 4);
        assert_eq!(cursor.column(line, 4), 2);
        assert_eq!(cursor.column(line, 9), 5);
    }
}
