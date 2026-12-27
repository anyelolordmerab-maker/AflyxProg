//! Source text ownership and byte-to-position mapping.
//!
//! All compiler spans are UTF-8 byte ranges. This module is the single
//! conversion boundary for user-facing line/column positions, including LSP's
//! UTF-16 columns. Offsets that are not UTF-8 boundaries are rejected.

use std::sync::Arc;

use crate::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileSpan {
    pub file: FileId,
    pub range: Span,
}

impl FileSpan {
    pub fn new(file: FileId, range: Span) -> Self {
        Self { file, range }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceLocation {
    /// One-based line number.
    pub line: usize,
    /// One-based UTF-8 byte column.
    pub byte_column: usize,
    /// One-based Unicode scalar-value column.
    pub scalar_column: usize,
    /// One-based UTF-16 code-unit column (LSP convention).
    pub utf16_column: usize,
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    name: Arc<str>,
    text: Arc<str>,
    line_starts: Arc<[usize]>,
}

impl SourceFile {
    pub fn new(name: impl Into<Arc<str>>, text: impl Into<Arc<str>>) -> Self {
        let text = text.into();
        let mut line_starts = vec![0];
        let bytes = text.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'\r' if bytes.get(index + 1) == Some(&b'\n') => {
                    index += 2;
                    line_starts.push(index);
                }
                b'\r' | b'\n' => {
                    index += 1;
                    line_starts.push(index);
                }
                _ => index += 1,
            }
        }
        Self {
            name: name.into(),
            text,
            line_starts: line_starts.into(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Convert a UTF-8 byte offset into one-based source coordinates.
    /// Returns None for out-of-range offsets and offsets inside a UTF-8 scalar.
    pub fn location(&self, offset: usize) -> Option<SourceLocation> {
        if offset > self.text.len() || !self.text.is_char_boundary(offset) {
            return None;
        }
        let line_index = self.line_starts.partition_point(|start| *start <= offset) - 1;
        let line_start = self.line_starts[line_index];
        let prefix = &self.text[line_start..offset];
        Some(SourceLocation {
            line: line_index + 1,
            byte_column: offset - line_start + 1,
            scalar_column: prefix.chars().count() + 1,
            utf16_column: prefix.encode_utf16().count() + 1,
        })
    }

    /// Return a line without its line terminator. CRLF is treated as one
    /// terminator; the source itself is never normalized or rewritten.
    pub fn line_text(&self, one_based_line: usize) -> Option<&str> {
        let index = one_based_line.checked_sub(1)?;
        let start = *self.line_starts.get(index)?;
        let mut end = self
            .line_starts
            .get(index + 1)
            .copied()
            .unwrap_or(self.text.len());
        if end > start && self.text.as_bytes().get(end - 1) == Some(&b'\n') {
            end -= 1;
        }
        if end > start && self.text.as_bytes().get(end - 1) == Some(&b'\r') {
            end -= 1;
        }
        self.text.get(start..end)
    }

    pub fn line_start(&self, one_based_line: usize) -> Option<usize> {
        self.line_starts
            .get(one_based_line.checked_sub(1)?)
            .copied()
    }

    pub fn slice(&self, span: Span) -> Option<&str> {
        if span.start > span.end {
            return None;
        }
        self.text.get(span.start..span.end)
    }

    pub fn clamp_span(&self, span: Span) -> Span {
        let mut start = span.start.min(self.text.len());
        while !self.text.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = span.end.min(self.text.len()).max(start);
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        Span::new(start, end)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, file: SourceFile) -> Option<FileId> {
        let id = FileId(u32::try_from(self.files.len()).ok()?);
        self.files.push(file);
        Some(id)
    }

    pub fn add_source(
        &mut self,
        name: impl Into<Arc<str>>,
        text: impl Into<Arc<str>>,
    ) -> Option<FileId> {
        self.add(SourceFile::new(name, text))
    }

    pub fn file(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(id.0 as usize)
    }

    pub fn location(&self, span: FileSpan) -> Option<SourceLocation> {
        self.file(span.file)?.location(span.range.start)
    }

    pub fn slice(&self, span: FileSpan) -> Option<&str> {
        self.file(span.file)?.slice(span.range)
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{SourceFile, SourceMap};
    use crate::Span;

    #[test]
    fn maps_utf8_scalar_and_utf16_columns_without_changing_byte_spans() {
        let file = SourceFile::new("unicode.aflyx", "aé🦀z\n");
        let location = file.location("aé🦀".len()).expect("valid boundary");
        assert_eq!(location.line, 1);
        assert_eq!(location.byte_column, 8);
        assert_eq!(location.scalar_column, 4);
        assert_eq!(location.utf16_column, 5);
        assert_eq!(file.slice(Span::new(1, 3)), Some("é"));
    }

    #[test]
    fn maps_crlf_and_preserves_final_empty_line() {
        let file = SourceFile::new("lines.aflyx", "uno\r\ndos\n");
        assert_eq!(file.line_count(), 3);
        assert_eq!(file.line_text(1), Some("uno"));
        assert_eq!(file.line_text(2), Some("dos"));
        assert_eq!(file.line_text(3), Some(""));
        assert_eq!(file.location(5).expect("line two").line, 2);
    }

    #[test]
    fn rejects_offsets_inside_utf8_scalars_and_outside_source() {
        let file = SourceFile::new("bad-offset.aflyx", "á");
        assert!(file.location(1).is_none());
        assert!(file.location(3).is_none());
        assert!(file.slice(Span::new(1, 2)).is_none());
    }

    #[test]
    fn clamps_invalid_spans_to_valid_utf8_boundaries() {
        let file = SourceFile::new("span.aflyx", "áx");
        assert_eq!(file.clamp_span(Span::new(1, 2)), Span::new(0, 2));
        assert_eq!(file.clamp_span(Span::new(90, 100)), Span::new(3, 3));
        assert_eq!(file.clamp_span(Span::new(2, 1)), Span::new(2, 2));
    }

    #[test]
    fn maps_lf_crlf_and_bare_cr_as_logical_line_endings() {
        let file = SourceFile::new("mixed-lines.aflyx", "uno\rdos\r\ntres\n");
        assert_eq!(file.line_count(), 4);
        assert_eq!(file.line_text(1), Some("uno"));
        assert_eq!(file.line_text(2), Some("dos"));
        assert_eq!(file.line_text(3), Some("tres"));
        assert_eq!(file.line_text(4), Some(""));
        assert_eq!(file.location(4).expect("after bare CR").line, 2);
        assert_eq!(file.location(9).expect("after CRLF").line, 3);
    }

    #[test]
    fn file_spans_keep_file_identity_across_multiple_sources() {
        use super::FileSpan;

        let mut map = SourceMap::new();
        let first = map.add_source("first.aflyx", "uno").expect("first file");
        let second = map.add_source("second.aflyx", "dos").expect("second file");
        let first_span = FileSpan::new(first, Span::new(0, 3));
        let second_span = FileSpan::new(second, Span::new(0, 3));
        assert_eq!(map.slice(first_span), Some("uno"));
        assert_eq!(map.slice(second_span), Some("dos"));
        assert_eq!(map.location(second_span).expect("location").line, 1);
    }

    #[test]
    fn source_map_assigns_deterministic_file_ids() {
        let mut map = SourceMap::new();
        let first = map.add_source("a.aflyx", "a").expect("file id");
        let second = map.add_source("b.aflyx", "b").expect("file id");
        assert_eq!(first.0, 0);
        assert_eq!(second.0, 1);
        assert_eq!(map.file(first).expect("first").name(), "a.aflyx");
        assert_eq!(map.file_count(), 2);
    }
}
