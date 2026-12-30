//! Parsing of `systemd-analyze verify` output.

use openidea_plugin::Severity;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyIssue {
    pub file: Option<String>,
    pub line: u32,
    pub column: u32,
    pub message: String,
    pub severity: Severity,
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if matches!(chars.peek(), Some('[')) {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn severity_of(message: &str) -> Severity {
    let lower = message.to_ascii_lowercase();
    if lower.contains("failed")
        || lower.contains("error")
        || lower.contains("not valid")
        || lower.contains("not found")
        || lower.contains("does not exist")
        || lower.contains("cannot")
        || lower.contains("missing")
    {
        Severity::Error
    } else {
        Severity::Warning
    }
}

/// Splits a leading `warning: ` / `error: ` style prefix (as printed by
/// `systemd-lsp`) from the message and maps it to a severity.
fn split_severity(message: &str) -> (Severity, &str) {
    if let Some((prefix, rest)) = message.split_once(':') {
        let severity = match prefix.trim().to_ascii_lowercase().as_str() {
            "error" => Some(Severity::Error),
            "warning" | "warn" => Some(Severity::Warning),
            "info" | "information" => Some(Severity::Info),
            "hint" => Some(Severity::Hint),
            _ => None,
        };
        let rest = rest.trim_start();
        if let Some(severity) = severity
            && !rest.is_empty()
        {
            return (severity, rest);
        }
    }
    (severity_of(message), message)
}

/// Parses the lines printed by `systemd-analyze verify`. The tool writes most
/// findings to stderr in the form `file:line: message` or `unit: message`.
pub fn parse_output(output: &str) -> Vec<VerifyIssue> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw_line in output.lines() {
        let line = strip_ansi(raw_line);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed = parse_location(line);
        let (file, line_no, column, message) = match parsed {
            Some((file, line_no, column, message)) => (Some(file), line_no, column, message),
            None => {
                if line.starts_with("Failed to")
                    || line.starts_with("Error")
                    || line.starts_with("error")
                {
                    // Keep file-less failures visible in the report, but they
                    // cannot be published as file diagnostics.
                    (None, 1, 1, line.to_string())
                } else {
                    continue;
                }
            }
        };
        if message.is_empty() {
            continue;
        }
        if !seen.insert((file.clone(), line_no, message.clone())) {
            continue;
        }
        let (severity, message) = split_severity(&message);
        let message = message.to_string();
        out.push(VerifyIssue {
            file,
            line: line_no.max(1),
            column: column.max(1),
            message,
            severity,
        });
    }
    out
}

fn parse_location(line: &str) -> Option<(String, u32, u32, String)> {
    if line.starts_with("Failed to ")
        || line.starts_with("Error ")
        || line.starts_with("error ")
        || line.starts_with("Error:")
        || line.starts_with("error:")
        || line.starts_with("Warning:")
        || line.starts_with("warning:")
    {
        return None;
    }
    let bytes = line.as_bytes();
    for (index, ch) in line.char_indices() {
        if ch != ':' {
            continue;
        }
        // Do not split a Windows drive prefix such as `C:\path`.
        if index == 1
            && bytes[0].is_ascii_alphabetic()
            && matches!(bytes.get(2), Some(b'/') | Some(b'\\'))
        {
            continue;
        }
        let file = line[..index].trim();
        if !looks_like_file(file) {
            continue;
        }
        let rest = line[index + 1..].trim_start();
        let mut digits_end = 0usize;
        let mut digits = false;
        for (at, c) in rest.char_indices() {
            if c.is_ascii_digit() {
                digits = true;
                digits_end = at + c.len_utf8();
            } else {
                break;
            }
        }
        if !digits {
            return Some((file.to_string(), 1, 1, rest.to_string()));
        }
        let line_no = rest[..digits_end].parse::<u32>().ok()?;
        let after = &rest[digits_end..];
        let (column, message) = if let Some(after) = after.strip_prefix(':') {
            let after = after.trim_start();
            // systemd-analyze uses `file:line: message`; accept `file:line:col: message`
            // when the next token is a small integer followed by `: `.
            let mut probe = after.char_indices();
            let mut end = 0usize;
            let mut has = false;
            for (at, c) in probe.by_ref() {
                if c.is_ascii_digit() {
                    has = true;
                    end = at + c.len_utf8();
                } else {
                    break;
                }
            }
            if has && after[end..].starts_with(':') {
                let col = after[..end].parse::<u32>().unwrap_or(1);
                (col, after[end + 1..].trim_start().to_string())
            } else {
                (1, after.to_string())
            }
        } else {
            (1, after.trim_start().to_string())
        };
        return Some((file.to_string(), line_no, column, message));
    }
    None
}

fn looks_like_file(candidate: &str) -> bool {
    if candidate.is_empty() {
        return false;
    }
    if candidate.chars().any(char::is_whitespace)
        && !(candidate.contains('/') || candidate.contains('\\'))
    {
        return false;
    }
    candidate.contains('.') || candidate.contains('/') || candidate.contains('\\')
}

/// Resolves the file field of a verify issue to an absolute project path.
pub fn resolve_path(root: &str, file: &str, units: &[(String, String)]) -> Option<String> {
    let root = crate::util::normalize_path(root);
    let file = file.trim();
    if file.is_empty() {
        return None;
    }
    if crate::util::is_absolute_path(file) {
        let candidate = crate::util::normalize_path(file);
        return crate::util::within_project_root(&root, &candidate).then_some(candidate);
    }
    // Exact unit name (foo.service) from the project index.
    if let Some((_, path)) = units.iter().find(|(name, _)| name == file) {
        return Some(path.clone());
    }
    // A path relative to the project root, possibly with `./`.
    let candidate =
        crate::util::normalize_path(&format!("{}/{}", root.trim_end_matches('/'), file));
    if crate::util::within_project_root(&root, &candidate) {
        return Some(candidate);
    }
    // The basename may match a project unit.
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    units
        .iter()
        .find(|(name, _)| name == base)
        .map(|(_, path)| path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_line_and_unit_messages() {
        let out = "foo.service:5: Unknown key name 'Foo' in section 'Service', ignoring.\n\
                   /p/bar.service:12: Failed to load bar.service: Invalid argument\n\
                   baz.service: Service has no ExecStart=.\n\
                   Failed to prepare filename x.service: No such file or directory\n";
        let issues = parse_output(out);
        assert_eq!(issues.len(), 4);
        assert_eq!(issues[0].file.as_deref(), Some("foo.service"));
        assert_eq!(issues[0].line, 5);
        assert!(issues[0].message.contains("Unknown key"));
        assert_eq!(issues[0].severity, Severity::Warning);
        assert_eq!(issues[1].file.as_deref(), Some("/p/bar.service"));
        assert_eq!(issues[1].line, 12);
        assert_eq!(issues[1].severity, Severity::Error);
        assert_eq!(issues[2].file.as_deref(), Some("baz.service"));
        assert_eq!(issues[2].line, 1);
        assert_eq!(issues[3].file, None);
        assert_eq!(issues[3].line, 1);
        assert_eq!(issues[3].severity, Severity::Error);
        assert!(issues[3].message.contains("Failed to prepare filename"));
    }

    #[test]
    fn parses_paths_with_spaces_and_windows_drive_paths() {
        let out = "/p/my units/foo.service:12: Unknown key name 'Foo'\n\
                   C:\\Program Files\\demo\\bar.service:7:3: error: bad value\n\
                   C:/work/my units/baz.service:4: warning: something\n";
        let issues = parse_output(out);
        assert_eq!(issues.len(), 3);
        assert_eq!(issues[0].file.as_deref(), Some("/p/my units/foo.service"));
        assert_eq!(issues[0].line, 12);
        assert_eq!(
            issues[1].file.as_deref(),
            Some("C:\\Program Files\\demo\\bar.service")
        );
        assert_eq!(issues[1].line, 7);
        assert_eq!(issues[1].column, 3);
        assert_eq!(issues[1].severity, Severity::Error);
        assert_eq!(issues[1].message, "bad value");
        assert_eq!(
            issues[2].file.as_deref(),
            Some("C:/work/my units/baz.service")
        );
        assert_eq!(issues[2].line, 4);
        assert_eq!(issues[2].severity, Severity::Warning);
        assert_eq!(issues[2].message, "something");
    }

    #[test]
    fn parses_systemd_lsp_output() {
        let out = "/p/foo.service:\n\
                   \x20 /p/foo.service:7:1: warning: Unknown directive 'Foo' in [Service] section\n\
                   \n\
                   /p/bar.service:\n\
                   \x20 /p/bar.service:3:2: error: Expected a section header\n\
                   \n\
                   \u{26a0} Found 1 warning(s) and 1 error(s) in 2 file(s) out of 2 total\n";
        let issues = parse_output(out);
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].file.as_deref(), Some("/p/foo.service"));
        assert_eq!(issues[0].line, 7);
        assert_eq!(issues[0].column, 1);
        assert_eq!(issues[0].severity, Severity::Warning);
        assert_eq!(
            issues[0].message,
            "Unknown directive 'Foo' in [Service] section"
        );
        assert_eq!(issues[1].file.as_deref(), Some("/p/bar.service"));
        assert_eq!(issues[1].line, 3);
        assert_eq!(issues[1].column, 2);
        assert_eq!(issues[1].severity, Severity::Error);
        assert_eq!(issues[1].message, "Expected a section header");
    }

    #[test]
    fn resolves_unit_names_and_relative_paths() {
        let units = vec![(
            "foo.service".to_string(),
            "/p/units/foo.service".to_string(),
        )];
        assert_eq!(
            resolve_path("/p", "foo.service", &units).as_deref(),
            Some("/p/units/foo.service")
        );
        assert_eq!(
            resolve_path("/p", "units/bar.service", &units).as_deref(),
            Some("/p/units/bar.service")
        );
        assert_eq!(resolve_path("/p", "/etc/passwd", &units), None);
        assert_eq!(
            resolve_path("/p", "my units/foo.service", &[]).as_deref(),
            Some("/p/my units/foo.service")
        );
        assert_eq!(
            resolve_path("C:\\proj", "C:\\proj\\my units\\foo.service", &[]).as_deref(),
            Some("C:/proj/my units/foo.service")
        );
        assert_eq!(
            resolve_path("C:\\proj", "units\\foo.service", &[]).as_deref(),
            Some("C:/proj/units/foo.service")
        );
    }
}
