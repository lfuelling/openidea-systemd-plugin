//! Small text and path helpers shared by the providers.
//!
//! Ranges handed to the host are UTF-16 based (like LSP), while the scanners
//! work on bytes. The conversions live here.

use openidea_plugin::{Position, Range};

/// Byte offsets where every line starts.
pub fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    starts
}

pub fn line_of(starts: &[usize], offset: usize) -> usize {
    match starts.binary_search(&offset) {
        Ok(line) => line,
        Err(next) => next.saturating_sub(1),
    }
}

pub fn position(text: &str, starts: &[usize], offset: usize) -> Position {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let line = line_of(starts, offset);
    let start = starts[line];
    let character = text[start..offset].encode_utf16().count() as u32;
    Position {
        line: line as u32,
        character,
    }
}

pub fn range(text: &str, starts: &[usize], start: usize, end: usize) -> Range {
    Range {
        start: position(text, starts, start),
        end: position(text, starts, end),
    }
}

/// Byte offset of a UTF-16 position, clamped into the line.
pub fn offset(text: &str, starts: &[usize], at: Position) -> usize {
    let line = at.line as usize;
    if line >= starts.len() {
        return text.len();
    }
    let start = starts[line];
    let mut end = starts
        .get(line + 1)
        .map(|&next| next.saturating_sub(1).max(start))
        .unwrap_or(text.len());
    if end > start && text.as_bytes().get(end - 1) == Some(&b'\r') {
        end -= 1;
    }
    let mut utf16 = 0u32;
    for (i, ch) in text[start..end].char_indices() {
        if utf16 >= at.character {
            return start + i;
        }
        utf16 += ch.len_utf16() as u32;
    }
    end
}

pub fn strip_quotes(value: &str) -> &str {
    let value = value.trim();
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

/// Relative path for display; falls back to the absolute path.
pub fn display_path(root: &str, path: &str) -> String {
    let root = root.trim_end_matches('/');
    if path == root {
        return String::new();
    }
    path.strip_prefix(root)
        .and_then(|p| p.strip_prefix('/'))
        .map(|p| p.to_string())
        .unwrap_or_else(|| path.to_string())
}

pub fn normalize_path(path: &str) -> String {
    let path = path.replace('\\', "/");
    let (drive, body) = if path.len() >= 3
        && path.as_bytes()[0].is_ascii_alphabetic()
        && path.as_bytes()[1] == b':'
        && path.as_bytes()[2] == b'/'
    {
        (Some(&path[..2]), &path[2..])
    } else {
        (None, path.as_str())
    };
    let absolute = body.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in body.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if let Some(last) = parts.last()
                    && *last != ".."
                {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            _ => parts.push(part),
        }
    }
    let joined = parts.join("/");
    if let Some(drive) = drive {
        format!("{drive}/{joined}")
    } else if absolute {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

pub fn is_absolute_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with('/')
        || path.starts_with('\\')
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'/' || bytes[2] == b'\\'))
}

pub fn within_project_root(root: &str, candidate: &str) -> bool {
    let mut root = normalize_path(root);
    let mut candidate = normalize_path(candidate);
    if root.as_bytes().get(1) == Some(&b':') && root.as_bytes().get(2) == Some(&b'/') {
        root.make_ascii_lowercase();
        candidate.make_ascii_lowercase();
    }
    if root == "/" {
        return true;
    }
    let prefix = if root.ends_with('/') {
        root.clone()
    } else {
        format!("{root}/")
    };
    candidate == root.trim_end_matches('/') || candidate.starts_with(&prefix)
}

/// A path relative to the project root, rejecting paths outside the project.
pub fn project_relative(root: &str, path: &str) -> Option<String> {
    let root = normalize_path(root);
    let candidate = if is_absolute_path(path) {
        normalize_path(path)
    } else {
        normalize_path(&format!("{}/{}", root.trim_end_matches('/'), path))
    };
    within_project_root(&root, &candidate).then(|| display_path(&root, &candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_account_for_surrogate_pairs() {
        let text = "a😀b\nx";
        let starts = line_starts(text);
        assert_eq!(
            position(text, &starts, 5),
            Position {
                line: 0,
                character: 3
            }
        );
        assert_eq!(offset(text, &starts, Position::new(0, 3)), 5);
    }

    #[test]
    fn display_path_checks_the_path_boundary() {
        assert_eq!(display_path("/p", "/p/foo.service"), "foo.service");
        assert_eq!(
            display_path("/p/", "/p/units/foo.service"),
            "units/foo.service"
        );
        assert_eq!(display_path("/p", "/p2/foo.service"), "/p2/foo.service");
    }

    #[test]
    fn path_normalization_and_containment() {
        assert_eq!(
            normalize_path("/p/./units/../foo.service"),
            "/p/foo.service"
        );
        assert!(within_project_root("/p", "/p/foo.service"));
        assert!(!within_project_root("/p", "/p2/foo.service"));
        assert!(is_absolute_path("/etc/systemd/system"));
    }
}
