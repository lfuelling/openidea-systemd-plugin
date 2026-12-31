//! A parser for systemd unit files, drop-ins and networkd configuration.
//!
//! systemd's syntax is INI-like but has a few important differences: comments
//! only start at the beginning of a line, values may be continued with a
//! trailing backslash and the same section may appear more than once. The
//! parser keeps byte offsets for every key, value part and section header so
//! the editor providers can map findings back to exact ranges.

use crate::util;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValuePart {
    /// Raw slice of this part in the document.
    pub raw_start: usize,
    pub raw_end: usize,
    /// Slice of the logical (continuation-joined) value.
    pub logical_start: usize,
    pub logical_end: usize,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueToken {
    pub text: String,
    pub raw_start: usize,
    pub raw_end: usize,
    pub logical_start: usize,
    pub logical_end: usize,
    pub line: usize,
}

impl ValueToken {
    /// Raw byte range of the token content, excluding a surrounding pair of
    /// matching single or double quotes.
    pub fn content_range(&self) -> (usize, usize) {
        let mut start = self.raw_start;
        let mut end = self.raw_end;
        if self.text.len() >= 2
            && ((self.text.starts_with('"') && self.text.ends_with('"'))
                || (self.text.starts_with('\'') && self.text.ends_with('\'')))
        {
            start += 1;
            end -= 1;
        }
        (start, end)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub key_start: usize,
    pub key_end: usize,
    pub equals: usize,
    pub value: String,
    pub value_parts: Vec<ValuePart>,
    /// First and last line (0-based) of this logical entry.
    pub line: usize,
    pub end_line: usize,
    /// Index into [`ParsedUnit::sections`], if the entry is inside a section.
    pub section: Option<usize>,
}

impl Entry {
    pub fn value_trimmed(&self) -> &str {
        self.value.trim()
    }

    pub fn is_empty_value(&self) -> bool {
        self.value.trim().is_empty()
    }

    /// Raw range of the whole value (from the first non-whitespace value
    /// character to the last one). Empty values use the position after `=`.
    pub fn value_range(&self) -> (usize, usize) {
        match (self.value_parts.first(), self.value_parts.last()) {
            (Some(first), Some(last)) => (first.raw_start, last.raw_end),
            _ => (self.equals + 1, self.equals + 1),
        }
    }

    pub fn contains_key(&self, offset: usize) -> bool {
        self.key_start <= offset && offset <= self.key_end
    }

    /// Whitespace-separated tokens of the logical value with raw positions.
    pub fn tokens(&self) -> Vec<ValueToken> {
        let mut out = Vec::new();
        let value = self.value.as_str();
        let mut search_from = 0usize;
        while search_from < value.len() {
            let rest = &value[search_from..];
            let Some(rel_start) = rest.find(|c: char| !c.is_ascii_whitespace()) else {
                break;
            };
            let start = search_from + rel_start;
            let rest = &value[start..];
            let rel_end = rest
                .find(|c: char| c.is_ascii_whitespace())
                .unwrap_or(rest.len());
            let end = start + rel_end;
            // Map logical [start, end) to raw offsets. A token normally lives
            // in one part; if it spans a continuation, use the first part's
            // start and the last part's end.
            let mut raw_start = None;
            let mut raw_end = None;
            let mut line = self.line;
            for part in self.value_parts.iter() {
                if part.logical_end <= start || part.logical_start >= end {
                    continue;
                }
                if raw_start.is_none() {
                    raw_start = Some(part.raw_start + start.saturating_sub(part.logical_start));
                    line = part.line;
                }
                raw_end = Some(part.raw_start + (end.min(part.logical_end) - part.logical_start));
            }
            let (Some(raw_start), Some(raw_end)) = (raw_start, raw_end) else {
                search_from = end;
                continue;
            };
            out.push(ValueToken {
                text: value[start..end].to_string(),
                raw_start,
                raw_end,
                logical_start: start,
                logical_end: end,
                line,
            });
            search_from = end;
        }
        out
    }

    /// The token under `offset` (or touching it at the cursor), with byte range.
    pub fn token_at(&self, offset: usize) -> Option<ValueToken> {
        self.tokens()
            .into_iter()
            .find(|token| token.raw_start <= offset && offset <= token.raw_end)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub name_start: usize,
    pub name_end: usize,
    pub line: usize,
    /// Last line belonging to this section (up to the next section header).
    pub end_line: usize,
    pub entries: Vec<usize>,
}

impl Section {
    pub fn contains_header(&self, offset: usize) -> bool {
        self.start <= offset && offset <= self.end
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseIssue {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub message: String,
    pub code: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct ParsedUnit {
    pub sections: Vec<Section>,
    pub entries: Vec<Entry>,
    pub issues: Vec<ParseIssue>,
    pub line_count: usize,
}

impl ParsedUnit {
    pub fn parse(text: &str) -> Self {
        let starts = util::line_starts(text);
        let line_count = starts.len();
        let line_slice = |line: usize| -> (&str, usize, usize) {
            let start = starts[line];
            let mut end = starts
                .get(line + 1)
                .map(|&next| next.saturating_sub(1).max(start))
                .unwrap_or(text.len());
            if end > start && text.as_bytes().get(end - 1) == Some(&b'\r') {
                end -= 1;
            }
            (&text[start..end], start, end)
        };

        let mut parsed = ParsedUnit {
            line_count,
            ..ParsedUnit::default()
        };
        let mut current_section: Option<usize> = None;
        let mut i = 0usize;
        while i < line_count {
            let (raw, line_start, _) = line_slice(i);
            // systemd skips a UTF-8 byte order mark at the very start of a
            // file; `str::trim_start()` does not treat U+FEFF as whitespace,
            // so without this the first line would be reported as malformed.
            // `raw` itself is left untouched so that byte offsets stay
            // document-based; `leading` simply includes the mark.
            let trimmed = if i == 0 {
                raw.strip_prefix('\u{feff}').unwrap_or(raw).trim_start()
            } else {
                raw.trim_start()
            };
            let leading = raw.len() - trimmed.len();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                i += 1;
                continue;
            }
            // Standalone Jinja statements, comments and expressions are opaque
            // to systemd syntax (they usually appear in Ansible templates).
            if trimmed.starts_with("{%") || trimmed.starts_with("{#") || trimmed.starts_with("{{") {
                i += 1;
                continue;
            }
            if trimmed.starts_with('[') {
                let header = trimmed;
                if let Some(close) = header.find(']') {
                    let after = &header[close + 1..];
                    if !after.trim().is_empty() {
                        parsed.issues.push(ParseIssue {
                            start: line_start + leading,
                            end: line_start + raw.len(),
                            line: i,
                            message: "Unexpected text after section header".into(),
                            code: "malformed-section",
                        });
                    }
                    let inner = &header[1..close];
                    let name_trimmed = inner.trim();
                    let name_lead = inner.len() - inner.trim_start().len();
                    let name_start = line_start + leading + 1 + name_lead;
                    let name_end = name_start + name_trimmed.len();
                    if name_trimmed.is_empty() {
                        parsed.issues.push(ParseIssue {
                            start: line_start + leading,
                            end: line_start + leading + close + 1,
                            line: i,
                            message: "Empty section name".into(),
                            code: "malformed-section",
                        });
                    } else if !valid_section_name(name_trimmed) {
                        parsed.issues.push(ParseIssue {
                            start: name_start,
                            end: name_end,
                            line: i,
                            message: format!("Invalid section name `{name_trimmed}`"),
                            code: "malformed-section",
                        });
                    }
                    let section_index = parsed.sections.len();
                    parsed.sections.push(Section {
                        name: name_trimmed.to_string(),
                        start: line_start + leading,
                        end: line_start + leading + close + 1,
                        name_start,
                        name_end,
                        line: i,
                        end_line: i,
                        entries: Vec::new(),
                    });
                    current_section = Some(section_index);
                } else {
                    parsed.issues.push(ParseIssue {
                        start: line_start + leading,
                        end: line_start + raw.len(),
                        line: i,
                        message: "Section header is missing a closing `]`".into(),
                        code: "malformed-section",
                    });
                }
                i += 1;
                continue;
            }
            if let Some(eq) = raw.find('=') {
                let key_raw = &raw[..eq];
                let key_trim = key_raw.trim();
                let key_lead = key_raw.len() - key_raw.trim_start().len();
                let key_start = line_start + key_lead;
                let key_end = key_start + key_trim.len();
                if key_trim.is_empty() {
                    parsed.issues.push(ParseIssue {
                        start: line_start + leading,
                        end: line_start + eq + 1,
                        line: i,
                        message: "Missing directive name before `=`".into(),
                        code: "malformed-line",
                    });
                    i += 1;
                    continue;
                }
                if !valid_directive_name(key_trim) {
                    parsed.issues.push(ParseIssue {
                        start: key_start,
                        end: key_end,
                        line: i,
                        message: format!("Invalid directive name `{key_trim}`"),
                        code: "malformed-line",
                    });
                }
                let mut value = String::new();
                let mut parts: Vec<ValuePart> = Vec::new();
                let mut cur_line = i;
                let mut seg_rel_start = eq + 1;
                loop {
                    let (line_raw, cur_start, _) = line_slice(cur_line);
                    let (content_end, continues) = continuation_end(line_raw);
                    if content_end < seg_rel_start {
                        // The backslash is before the value start; nothing to add.
                    } else {
                        let slice = &line_raw[seg_rel_start..content_end];
                        let trimmed_part = slice.trim_matches(|c: char| c.is_ascii_whitespace());
                        if !trimmed_part.is_empty() {
                            let part_lead = slice.len() - slice.trim_start().len();
                            let raw_start = cur_start + seg_rel_start + part_lead;
                            let raw_end = raw_start + trimmed_part.len();
                            if !value.is_empty() {
                                value.push(' ');
                            }
                            let logical_start = value.len();
                            value.push_str(trimmed_part);
                            let logical_end = value.len();
                            parts.push(ValuePart {
                                raw_start,
                                raw_end,
                                logical_start,
                                logical_end,
                                line: cur_line,
                            });
                        }
                    }
                    if !continues || cur_line + 1 >= line_count {
                        break;
                    }
                    cur_line += 1;
                    seg_rel_start = 0;
                }
                let section = current_section;
                let entry_index = parsed.entries.len();
                if let Some(section_index) = section {
                    parsed.sections[section_index].entries.push(entry_index);
                }
                parsed.entries.push(Entry {
                    key: key_trim.to_string(),
                    key_start,
                    key_end,
                    equals: line_start + eq,
                    value,
                    value_parts: parts,
                    line: i,
                    end_line: cur_line,
                    section,
                });
                i = cur_line + 1;
                continue;
            }
            parsed.issues.push(ParseIssue {
                start: line_start + leading,
                end: line_start + raw.trim_end().len(),
                line: i,
                message: "Expected `Key=Value` or a `[Section]` header".into(),
                code: "malformed-line",
            });
            i += 1;
        }

        for index in 0..parsed.sections.len() {
            let end_line = parsed
                .sections
                .get(index + 1)
                .map(|next| next.line.saturating_sub(1))
                .unwrap_or_else(|| line_count.saturating_sub(1));
            parsed.sections[index].end_line = end_line.max(parsed.sections[index].line);
        }
        parsed
    }

    pub fn section_index_for_line(&self, line: usize) -> Option<usize> {
        self.sections
            .iter()
            .enumerate()
            .rev()
            .find(|(_, section)| section.line <= line)
            .map(|(index, _)| index)
    }

    pub fn section_header_at(&self, offset: usize) -> Option<&Section> {
        self.sections
            .iter()
            .find(|section| section.contains_header(offset))
    }

    pub fn entry_at_key(&self, offset: usize) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.contains_key(offset))
    }

    pub fn entry_at_value(&self, offset: usize) -> Option<&Entry> {
        self.entries.iter().find(|entry| {
            entry
                .value_parts
                .iter()
                .any(|part| part.raw_start <= offset && offset <= part.raw_end)
        })
    }

    pub fn entry_on_line(&self, line: usize) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.line <= line && line <= entry.end_line)
    }
}

fn valid_section_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn valid_directive_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Returns the end of the line's content without the continuation backslash
/// and whether the next line is part of this logical value.
fn continuation_end(line: &str) -> (usize, bool) {
    let bytes = line.as_bytes();
    let mut end = bytes.len();
    // Trailing carriage returns are already stripped by the caller, but be
    // defensive for CRLF text passed directly.
    while end > 0 && bytes[end - 1] == b'\r' {
        end -= 1;
    }
    let mut backslashes = 0usize;
    let mut probe = end;
    while probe > 0 && bytes[probe - 1] == b'\\' {
        backslashes += 1;
        probe -= 1;
    }
    if backslashes % 2 == 1 {
        (end - 1, true)
    } else {
        (end, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_entries_and_comments() {
        let text = "# comment\n[Unit]\nDescription=Demo service\n; another\n[Service]\nExecStart=/bin/true\n";
        let parsed = ParsedUnit::parse(text);
        assert_eq!(parsed.sections.len(), 2);
        assert_eq!(parsed.sections[0].name, "Unit");
        assert_eq!(parsed.sections[1].name, "Service");
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].key, "Description");
        assert_eq!(parsed.entries[0].value, "Demo service");
        assert_eq!(parsed.entries[1].key, "ExecStart");
        assert_eq!(parsed.entries[1].section, Some(1));
        assert!(parsed.issues.is_empty());
        let key = &text[parsed.entries[0].key_start..parsed.entries[0].key_end];
        assert_eq!(key, "Description");
        let (start, end) = parsed.entries[0].value_range();
        assert_eq!(&text[start..end], "Demo service");
    }

    #[test]
    fn joins_continued_values_and_maps_tokens() {
        let text = "[Service]\nExecStart=/bin/echo \\\n    hello \\\n    world\n";
        let parsed = ParsedUnit::parse(text);
        assert!(parsed.issues.is_empty());
        let entry = &parsed.entries[0];
        assert_eq!(entry.value, "/bin/echo hello world");
        assert_eq!(entry.line, 1);
        assert_eq!(entry.end_line, 3);
        let tokens = entry.tokens();
        let texts: Vec<_> = tokens.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["/bin/echo", "hello", "world"]);
        for token in &tokens {
            assert_eq!(&text[token.raw_start..token.raw_end], token.text);
        }
    }

    #[test]
    fn token_content_ranges_exclude_quotes_on_continuation_lines() {
        let text = "[Unit]\nAfter=\"db.service\" 'cache.service' \\\n    \"other.service\"\n";
        let parsed = ParsedUnit::parse(text);
        let tokens = parsed.entries[0].tokens();
        assert_eq!(tokens.len(), 3);
        let names: Vec<_> = tokens
            .iter()
            .map(|token| {
                let (start, end) = token.content_range();
                &text[start..end]
            })
            .collect();
        assert_eq!(names, ["db.service", "cache.service", "other.service"]);
        assert_eq!(tokens[2].line, 2);
        let (start, end) = tokens[2].content_range();
        assert!(!text[start..end].contains('\n'));
    }

    #[test]
    fn reports_malformed_lines_and_headers() {
        let parsed = ParsedUnit::parse("[Unit\nnot-a-pair\n[Service]\n=value\n");
        let codes: Vec<_> = parsed.issues.iter().map(|i| i.code).collect();
        assert!(codes.contains(&"malformed-section"));
        assert!(codes.contains(&"malformed-line"));
        assert!(parsed.sections.iter().any(|s| s.name == "Service"));
    }

    #[test]
    fn entries_before_a_section_are_kept_without_section() {
        let parsed = ParsedUnit::parse("Description=before\n[Unit]\nDescription=inside\n");
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].section, None);
        assert_eq!(parsed.entries[1].section, Some(0));
    }

    #[test]
    fn skips_a_leading_byte_order_mark_like_systemd() {
        // systemd strips a UTF-8 BOM at the start of a unit file; Rust's
        // trim_start() does not treat U+FEFF as whitespace, so without
        // handling the first section header would become a malformed line.
        let text = "\u{feff}[Unit]\nDescription=inside\n";
        let parsed = ParsedUnit::parse(text);
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        assert_eq!(parsed.sections.len(), 1);
        assert_eq!(parsed.sections[0].name, "Unit");
        assert_eq!(
            &text[parsed.sections[0].start..parsed.sections[0].end],
            "[Unit]"
        );
        assert_eq!(parsed.entries[0].section, Some(0));
        // Only the very first bytes of the file are a BOM.
        let parsed = ParsedUnit::parse(" \u{feff}[Unit]\n");
        assert!(
            parsed
                .issues
                .iter()
                .any(|issue| issue.code == "malformed-line")
        );
    }
}
