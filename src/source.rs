//! Source text ownership and byte-to-position mapping.
//!
//! All compiler spans are UTF-8 byte ranges. This module is the single
//! conversion boundary for user-facing line/column positions, including LSP's
//! UTF-16 and terminal display columns. Offsets that are not UTF-8 boundaries are rejected.

use std::sync::Arc;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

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
    /// One-based extended grapheme-cluster column (UAX #29).
    pub grapheme_column: usize,
    /// One-based terminal display column using the requested tab stop.
    pub display_column: usize,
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
    /// The default terminal tab stop is four display columns.
    pub fn location(&self, offset: usize) -> Option<SourceLocation> {
        self.location_with_tab_width(offset, 4)
    }

    /// Convert an offset using an explicit terminal tab stop.
    pub fn location_with_tab_width(
        &self,
        offset: usize,
        tab_width: usize,
    ) -> Option<SourceLocation> {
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
            grapheme_column: prefix.graphemes(true).count() + 1,
            display_column: Self::display_width(prefix, 0, tab_width) + 1,
        })
    }

    /// Expand tabs using the same display-width policy as source coordinates.
    pub fn expand_tabs(text: &str, tab_width: usize) -> String {
        let tab_width = tab_width.max(1);
        let mut expanded = String::new();
        let mut column = 0;
        for grapheme in text.graphemes(true) {
            if grapheme == "\t" {
                let spaces = tab_width - column % tab_width;
                expanded.push_str(&" ".repeat(spaces));
                column += spaces;
            } else {
                expanded.push_str(grapheme);
                column += UnicodeWidthStr::width(grapheme);
            }
        }
        expanded
    }

    /// Return terminal display width in columns, expanding tabs to the next tab stop.
    /// Grapheme clusters are measured with Unicode width tables rather than scalar count.
    pub fn display_width(text: &str, initial_column: usize, tab_width: usize) -> usize {
        let tab_width = tab_width.max(1);
        let mut column = initial_column;
        for grapheme in text.graphemes(true) {
            if grapheme == "\t" {
                column += tab_width - column % tab_width;
            } else {
                column += UnicodeWidthStr::width(grapheme);
            }
        }
        column - initial_column
    }

    /// Return a line without its line terminator. LF, CRLF and bare CR are
    /// treated as logical terminators; the source is never rewritten.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceMapConfig {
    pub tab_width: usize,
}

impl Default for SourceMapConfig {
    fn default() -> Self {
        Self { tab_width: 4 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
    config: SourceMapConfig,
}

impl SourceMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn new_with_config(config: SourceMapConfig) -> Self {
        Self {
            files: Vec::new(),
            config,
        }
    }

    pub fn config(&self) -> SourceMapConfig {
        self.config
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
        self.location_with_tab_width(span, self.config.tab_width)
    }

    pub fn location_with_tab_width(
        &self,
        span: FileSpan,
        tab_width: usize,
    ) -> Option<SourceLocation> {
        self.file(span.file)?
            .location_with_tab_width(span.range.start, tab_width)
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
    fn source_map_config_is_applied_by_default_location_queries() {
        let mut sources = SourceMap::new_with_config(super::SourceMapConfig { tab_width: 8 });
        let file = sources.add_source("tabs.aflyx", "a\tb").expect("source");
        let span = super::FileSpan::new(file, Span::new(2, 3));
        assert_eq!(sources.location(span).unwrap().display_column, 9);
        assert_eq!(sources.config().tab_width, 8);
    }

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
    fn distinguishes_scalar_grapheme_and_terminal_display_columns() {
        let source = SourceFile::new("columns.aflyx", "a\u{301}界🦀z");
        let offset = "a\u{301}界🦀".len();
        let location = source.location(offset).expect("valid UTF-8 boundary");
        assert_eq!(location.scalar_column, 4);
        assert_eq!(location.grapheme_column, 3);
        assert_eq!(location.display_column, 6);
    }

    #[test]
    fn unicode18_grapheme_and_terminal_width_cases_cover_emoji_flags_and_zwj() {
        for (text, expected_graphemes, expected_width) in [
            ("e\u{301}", 1, 1),
            ("🇫🇷", 1, 2),
            ("❤️", 1, 2),
            ("👨‍👩‍👧‍👦", 1, 2),
            ("漢", 1, 2),
        ] {
            let file = SourceFile::new("grapheme.aflyx", text);
            let location = file.location(text.len()).expect("end boundary");
            assert_eq!(location.grapheme_column, expected_graphemes + 1, "{text:?}");
            assert_eq!(location.display_column, expected_width + 1, "{text:?}");
        }
    }

    #[test]
    fn unicode18_extended_grapheme_goldens_cover_more_script_and_emoji_classes() {
        for text in [
            "e\u{301}",
            "🇫🇷",
            "🇬🇧",
            "👍🏽",
            "👨‍👩‍👧‍👦",
            "🏳️‍🌈",
            "1️⃣",
            "क्‍ष",
            "क्ष",
            "한",
            "שָׁלוֹם",
        ] {
            let file = SourceFile::new("unicode-golden.aflyx", text);
            let location = file.location(text.len()).expect("end boundary");
            assert_eq!(
                location.grapheme_column - 1,
                1,
                "expected one extended grapheme for {text:?}"
            );
        }
    }

    #[test]
    fn expands_tabs_from_the_current_display_column() {
        let source = SourceFile::new("tabs.aflyx", "a\tb");
        let location = source.location(2).expect("after tab");
        assert_eq!(location.scalar_column, 3);
        assert_eq!(location.grapheme_column, 3);
        assert_eq!(location.display_column, 5);
        assert_eq!(SourceFile::display_width("\tX", 1, 4), 4);
        assert_eq!(SourceFile::display_width("\tX", 0, 4), 5);
    }

    #[test]
    fn source_map_exposes_configurable_terminal_tab_stops() {
        let mut sources = SourceMap::new();
        let file = sources.add_source("tabs.aflyx", "a\tb").expect("source");
        let span = FileSpan::new(file, Span::new(2, 3));
        assert_eq!(
            sources.location_with_tab_width(span, 4).unwrap().display_column,
            5
        );
        assert_eq!(
            sources.location_with_tab_width(span, 8).unwrap().display_column,
            9
        );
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
