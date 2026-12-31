//! Diagnostics for systemd unit, drop-in and network files.

use std::collections::{HashMap, HashSet};

use openidea_plugin::{Diagnostic, Severity};

use crate::directives::{
    BOOLEAN_VALUES, SECTIONS, ValueKind, directive_known, directive_repeatable_for_kind,
    directive_sections_for_kind, directive_valid_in_section_for_kind, section_known,
    similar_directive, similar_section, specifier_tokens, value_kind_in_section,
};
use crate::parser::ParsedUnit;
use crate::units::{FileKind, UnitType, file_kind, is_template_path, unit_name_from_path};
use crate::util;

fn diag(
    text: &str,
    starts: &[usize],
    start: usize,
    end: usize,
    severity: Severity,
    message: String,
    code: &str,
) -> Diagnostic {
    Diagnostic::new(util::range(text, starts, start, end), severity, message).code(code)
}

pub fn analyze(text: &str, path: &str, unknown_directives: bool) -> Vec<Diagnostic> {
    let parsed = ParsedUnit::parse(text);
    let starts = util::line_starts(text);
    let mut kind = file_kind(path);
    if kind == FileKind::Unknown {
        kind = FileKind::Unit(None);
    }
    let template = is_template_path(path);
    let mut out: Vec<Diagnostic> = Vec::new();

    for issue in &parsed.issues {
        out.push(diag(
            text,
            &starts,
            issue.start,
            issue.end,
            Severity::Warning,
            issue.message.clone(),
            issue.code,
        ));
    }

    // Sections: unknown names and mismatches with the unit type.
    let mut known_section_names: HashSet<String> = HashSet::new();
    for section in &parsed.sections {
        if section.name.starts_with("X-") {
            continue;
        }
        let known = section_valid_for_kind(&section.name, kind);
        if known {
            known_section_names.insert(section.name.to_ascii_lowercase());
            continue;
        }
        if !unknown_directives {
            continue;
        }
        let any = SECTIONS
            .iter()
            .find(|info| info.name.eq_ignore_ascii_case(&section.name));
        match kind {
            FileKind::Unit(Some(unit_type)) => {
                if let Some(info) = SECTIONS.iter().find(|info| {
                    info.name.eq_ignore_ascii_case(&section.name)
                        && info.file_kinds.contains(&"unit")
                }) {
                    let valid: Vec<_> = info.unit_types.iter().map(|t| format!(".{t}")).collect();
                    out.push(diag(
                        text,
                        &starts,
                        section.name_start,
                        section.name_end,
                        Severity::Warning,
                        format!(
                            "Section `[{}]` is not valid in a `{}` unit{}",
                            section.name,
                            unit_type.type_name(),
                            if valid.is_empty() {
                                String::new()
                            } else {
                                format!(" (valid in {})", valid.join(", "))
                            }
                        ),
                        "section-unit-type",
                    ));
                } else if any.is_some() {
                    out.push(diag(
                        text,
                        &starts,
                        section.name_start,
                        section.name_end,
                        Severity::Warning,
                        format!(
                            "Section `[{}]` is not valid in a systemd unit file",
                            section.name
                        ),
                        "section-wrong-file-kind",
                    ));
                } else {
                    let hint = similar_section(&section.name, "unit")
                        .map(|s| format!("; did you mean `[{s}]`?"))
                        .unwrap_or_default();
                    out.push(diag(
                        text,
                        &starts,
                        section.name_start,
                        section.name_end,
                        Severity::Warning,
                        format!("Unknown section `[{}]`{hint}", section.name),
                        "unknown-section",
                    ));
                }
            }
            FileKind::Unit(None) => {
                if any.is_some_and(|info| !info.file_kinds.contains(&"unit")) {
                    out.push(diag(
                        text,
                        &starts,
                        section.name_start,
                        section.name_end,
                        Severity::Warning,
                        format!(
                            "Section `[{}]` is not valid in a systemd unit file",
                            section.name
                        ),
                        "section-wrong-file-kind",
                    ));
                } else {
                    let hint = similar_section(&section.name, "unit")
                        .map(|s| format!("; did you mean `[{s}]`?"))
                        .unwrap_or_default();
                    out.push(diag(
                        text,
                        &starts,
                        section.name_start,
                        section.name_end,
                        Severity::Warning,
                        format!("Unknown section `[{}]`{hint}", section.name),
                        "unknown-section",
                    ));
                }
            }
            _ => {
                let file_kind_str = kind.as_str();
                if any.is_some() {
                    out.push(diag(
                        text,
                        &starts,
                        section.name_start,
                        section.name_end,
                        Severity::Warning,
                        format!(
                            "Section `[{}]` is not valid in a systemd {} file",
                            section.name,
                            file_kind_label(kind)
                        ),
                        "section-wrong-file-kind",
                    ));
                } else {
                    let hint = similar_section(&section.name, file_kind_str)
                        .map(|s| format!("; did you mean `[{s}]`?"))
                        .unwrap_or_default();
                    out.push(diag(
                        text,
                        &starts,
                        section.name_start,
                        section.name_end,
                        Severity::Warning,
                        format!("Unknown section `[{}]`{hint}", section.name),
                        "unknown-section",
                    ));
                }
            }
        }
    }

    // Required type-specific section in a top-level unit file.
    if let FileKind::Unit(Some(unit_type)) = kind
        && unit_name_from_path(path).is_some()
        && matches!(
            unit_type,
            UnitType::Service
                | UnitType::Socket
                | UnitType::Timer
                | UnitType::Mount
                | UnitType::Automount
                | UnitType::Swap
                | UnitType::Path
        )
        && !known_section_names.contains(&unit_type.section().to_ascii_lowercase())
    {
        out.push(diag(
            text,
            &starts,
            0,
            0,
            Severity::Warning,
            format!(
                "Missing `[{}]` section in this {} file",
                unit_type.section(),
                unit_type.type_name()
            ),
            "missing-section",
        ));
    }

    // Entries.
    let kind_str = kind.as_str();
    let mut seen_single: HashMap<(String, String), usize> = HashMap::new();
    for entry in &parsed.entries {
        let Some(section_index) = entry.section else {
            out.push(diag(
                text,
                &starts,
                entry.key_start,
                entry.key_end,
                Severity::Warning,
                format!("`{}=` is outside any section", entry.key),
                "directive-outside-section",
            ));
            continue;
        };
        let Some(section) = parsed.sections.get(section_index) else {
            continue;
        };
        if section.name.starts_with("X-") {
            continue;
        }
        if !section_valid_for_kind(&section.name, kind) {
            // The section warning above already explains the problem.
            continue;
        }
        if entry.key.starts_with("X-") {
            continue;
        }
        let section_name = section.name.as_str();
        if !directive_known(&entry.key) {
            if unknown_directives {
                let hint = similar_directive(&entry.key)
                    .map(|s| format!("; did you mean `{s}`?"))
                    .unwrap_or_default();
                out.push(diag(
                    text,
                    &starts,
                    entry.key_start,
                    entry.key_end,
                    Severity::Warning,
                    format!("Unknown directive `{}`{hint}", entry.key),
                    "unknown-directive",
                ));
            }
            continue;
        }
        if !directive_valid_in_section_for_kind(&entry.key, section_name, kind_str)
            && unknown_directives
        {
            let sections = directive_sections_for_kind(&entry.key, kind_str);
            let valid = sections
                .iter()
                .map(|s| format!("`[{s}]`"))
                .collect::<Vec<_>>()
                .join(", ");
            out.push(diag(
                text,
                &starts,
                entry.key_start,
                entry.key_end,
                Severity::Warning,
                format!(
                    "`{}` is not valid in section `[{}]`{}",
                    entry.key,
                    section_name,
                    if valid.is_empty() {
                        String::new()
                    } else {
                        format!(" (valid in {valid})")
                    }
                ),
                "directive-wrong-section",
            ));
        }

        // Duplicate single-value directives (an empty assignment resets).
        let duplicate_section = match kind {
            FileKind::Network | FileKind::Link | FileKind::NetDev => {
                format!("{}#{}", section_name.to_ascii_lowercase(), section_index)
            }
            _ => section_name.to_ascii_lowercase(),
        };
        let duplicate_key = (duplicate_section, entry.key.clone());
        if entry.is_empty_value() {
            seen_single.remove(&duplicate_key);
        } else if !directive_repeatable_for_kind(&entry.key, Some(section_name), kind_str) {
            if let Some(first_line) = seen_single.get(&duplicate_key) {
                out.push(diag(
                    text,
                    &starts,
                    entry.key_start,
                    entry.key_end,
                    Severity::Warning,
                    format!(
                        "`{}` is set more than once in `[{}]` (first on line {}); the last value wins",
                        entry.key,
                        section_name,
                        first_line + 1
                    ),
                    "duplicate-directive",
                ));
            } else {
                seen_single.insert(duplicate_key, entry.line);
            }
        }

        if entry.is_empty_value() {
            continue;
        }
        let value = entry.value_trimmed();
        let dynamic_value =
            template && (value.contains("{{") || value.contains("{%") || value.contains("{#"));
        if !dynamic_value {
            let value_kind = value_kind_in_section(&entry.key, section_name, kind_str);
            validate_value(text, &starts, entry, value, value_kind, &mut out);
        }

        // Specifiers are expanded in most settings; URLs and calendar
        // expressions may contain literal percent signs.
        if !dynamic_value
            && !matches!(
                entry.key.as_str(),
                "Documentation" | "OnCalendar" | "StandardInputData"
            )
        {
            for part in &entry.value_parts {
                let raw = &text[part.raw_start..part.raw_end];
                for token in specifier_tokens(raw) {
                    if !token.valid {
                        let start = part.raw_start + token.start;
                        let end = part.raw_start + token.end;
                        let shown = &text[start..end];
                        out.push(diag(
                            text,
                            &starts,
                            start,
                            end,
                            Severity::Warning,
                            format!(
                                "Unknown specifier `{shown}` in `{}` (write `%%` for a literal percent)",
                                entry.key
                            ),
                            "unknown-specifier",
                        ));
                    }
                }
            }
        }
    }

    out.sort_by(|a, b| {
        a.range
            .start
            .cmp(&b.range.start)
            .then(a.range.end.cmp(&b.range.end))
            .then(a.code.cmp(&b.code))
    });
    out.truncate(300);
    out
}

fn file_kind_label(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Unit(_) => "unit",
        FileKind::Network => "network",
        FileKind::Link => "link",
        FileKind::NetDev => "netdev",
        FileKind::Unknown => "unit",
    }
}

fn section_valid_for_kind(name: &str, kind: FileKind) -> bool {
    match kind {
        FileKind::Unit(Some(unit_type)) => {
            if !section_known(name, "unit") {
                return false;
            }
            SECTIONS.iter().any(|info| {
                info.name.eq_ignore_ascii_case(name)
                    && info.file_kinds.contains(&"unit")
                    && (info.unit_types.is_empty()
                        || info.unit_types.contains(&unit_type.type_name()))
            })
        }
        FileKind::Unit(None) => SECTIONS
            .iter()
            .any(|info| info.name.eq_ignore_ascii_case(name) && info.file_kinds.contains(&"unit")),
        FileKind::Network | FileKind::Link | FileKind::NetDev => section_known(name, kind.as_str()),
        FileKind::Unknown => false,
    }
}

fn validate_value(
    text: &str,
    starts: &[usize],
    entry: &crate::parser::Entry,
    value: &str,
    kind: ValueKind,
    out: &mut Vec<Diagnostic>,
) {
    let (value_start, value_end) = entry.value_range();
    let token = entry.tokens().into_iter().next();
    let range_for =
        |token_range: Option<(usize, usize)>| token_range.unwrap_or((value_start, value_end));
    let mut warn = |start: usize, end: usize, message: String, code: &str| {
        out.push(diag(
            text,
            starts,
            start,
            end,
            Severity::Warning,
            message,
            code,
        ));
    };
    let token_text = token
        .as_ref()
        .map(|t| util::strip_quotes(&t.text).to_string());
    let token_range = token.as_ref().map(|t| (t.raw_start, t.raw_end));
    match kind {
        ValueKind::Boolean => {
            let lower = value.to_ascii_lowercase();
            if !BOOLEAN_VALUES.contains(&lower.as_str())
                && !matches!(lower.as_str(), "y" | "n" | "t" | "f")
            {
                warn(
                    value_start,
                    value_end,
                    format!(
                        "Invalid boolean value `{value}` for `{}` (expected yes/no, true/false, on/off or 1/0)",
                        entry.key
                    ),
                    "invalid-value",
                );
            }
        }
        ValueKind::Enum(choices) => {
            let candidate = token_text.as_deref().unwrap_or(value);
            if !choices.contains(&candidate) {
                warn(
                    range_for(token_range).0,
                    range_for(token_range).1,
                    format!(
                        "Invalid value `{candidate}` for `{}`; expected one of {}",
                        entry.key,
                        choices
                            .iter()
                            .map(|c| format!("`{c}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    "invalid-value",
                );
            }
        }
        ValueKind::EnumPrefix(choices) => {
            let candidate = token_text.as_deref().unwrap_or(value);
            let head = candidate
                .split_once(':')
                .map(|(head, _)| head)
                .unwrap_or(candidate);
            if !choices.contains(&head) {
                warn(
                    range_for(token_range).0,
                    range_for(token_range).1,
                    format!(
                        "Invalid value `{candidate}` for `{}`; expected one of {}",
                        entry.key,
                        choices
                            .iter()
                            .map(|c| format!("`{c}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    "invalid-value",
                );
            }
        }
        ValueKind::TimeSpan => {
            if !valid_timespan(value) {
                warn(
                    value_start,
                    value_end,
                    format!("Invalid time span `{value}` for `{}`", entry.key),
                    "invalid-value",
                );
            }
        }
        ValueKind::ByteSize => {
            if !valid_bytesize(value) {
                warn(
                    value_start,
                    value_end,
                    format!("Invalid byte size `{value}` for `{}`", entry.key),
                    "invalid-value",
                );
            }
        }
        ValueKind::Percent => {
            if !valid_percent(value) {
                warn(
                    value_start,
                    value_end,
                    format!("Invalid percentage `{value}` for `{}`", entry.key),
                    "invalid-value",
                );
            }
        }
        ValueKind::Umask => {
            if !valid_umask(value) {
                warn(
                    value_start,
                    value_end,
                    format!(
                        "Invalid file mode `{value}` for `{}` (expected octal)",
                        entry.key
                    ),
                    "invalid-value",
                );
            }
        }
        ValueKind::Signal => {
            if !valid_signal(value) {
                warn(
                    value_start,
                    value_end,
                    format!("Invalid signal `{value}` for `{}`", entry.key),
                    "invalid-value",
                );
            }
        }
        ValueKind::Integer => {
            let value = value.trim();
            if !value.eq_ignore_ascii_case("infinity") && value.parse::<i64>().is_err() {
                warn(
                    value_start,
                    value_end,
                    format!("Invalid integer `{value}` for `{}`", entry.key),
                    "invalid-value",
                );
            }
        }
        ValueKind::UnitList
        | ValueKind::TargetList
        | ValueKind::UnitName
        | ValueKind::AliasList => {
            for token in entry.tokens() {
                let name = util::strip_quotes(&token.text);
                if !valid_unit_name(name) {
                    warn(
                        token.raw_start,
                        token.raw_end,
                        format!("Invalid unit name `{name}` for `{}`", entry.key),
                        "invalid-unit-name",
                    );
                }
            }
        }
        ValueKind::Path | ValueKind::PathList | ValueKind::Command | ValueKind::String => {}
    }
}

fn valid_timespan(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("infinity") {
        return true;
    }
    if value.is_empty() {
        return false;
    }
    let mut rest = value;
    let mut any = false;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
        if rest.is_empty() {
            break;
        }
        let mut chars = rest.char_indices().peekable();
        let mut consumed = 0usize;
        let mut digits = false;
        while let Some(&(index, ch)) = chars.peek() {
            if ch.is_ascii_digit() {
                digits = true;
                consumed = index + ch.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        if let Some(&(index, '.')) = chars.peek() {
            let mut probe = chars.clone();
            probe.next();
            let mut frac = false;
            while let Some(&(_, ch)) = probe.peek() {
                if ch.is_ascii_digit() {
                    frac = true;
                    probe.next();
                } else {
                    break;
                }
            }
            if frac {
                consumed = index + 1;
                let mut inner = chars.clone();
                inner.next();
                while let Some(&(i, ch)) = inner.peek() {
                    if ch.is_ascii_digit() {
                        consumed = i + ch.len_utf8();
                        inner.next();
                    } else {
                        break;
                    }
                }
                chars = inner;
            }
        }
        if !digits {
            return false;
        }
        rest = &rest[consumed..];
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
        let unit_start = rest.len();
        let mut unit_end = 0usize;
        for (index, ch) in rest.char_indices() {
            if ch.is_ascii_alphabetic() || ch == 'μ' {
                unit_end = index + ch.len_utf8();
            } else {
                break;
            }
        }
        let unit = &rest[..unit_end];
        let _ = unit_start;
        if !valid_time_unit(unit) {
            return false;
        }
        rest = &rest[unit_end..];
        any = true;
    }
    any
}

fn valid_time_unit(unit: &str) -> bool {
    matches!(
        unit,
        "" | "us"
            | "usec"
            | "μs"
            | "ms"
            | "msec"
            | "s"
            | "sec"
            | "second"
            | "seconds"
            | "m"
            | "min"
            | "minute"
            | "minutes"
            | "h"
            | "hr"
            | "hour"
            | "hours"
            | "d"
            | "day"
            | "days"
            | "w"
            | "week"
            | "weeks"
            | "M"
            | "month"
            | "months"
            | "y"
            | "year"
            | "years"
    )
}

fn valid_bytesize(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("infinity") {
        return true;
    }
    if let Some(number) = value.strip_suffix('%') {
        return number.trim().parse::<f64>().is_ok_and(|v| v >= 0.0);
    }
    let bytes = value.as_bytes();
    let mut i = 0usize;
    let mut digits = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        digits = true;
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        let mut frac = false;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            frac = true;
            i += 1;
        }
        if !frac {
            return false;
        }
    }
    if !digits {
        return false;
    }
    let unit = value[i..].trim();
    matches!(
        unit,
        "" | "B"
            | "K"
            | "M"
            | "G"
            | "T"
            | "P"
            | "E"
            | "KB"
            | "MB"
            | "GB"
            | "TB"
            | "PB"
            | "EB"
            | "KiB"
            | "MiB"
            | "GiB"
            | "TiB"
            | "PiB"
            | "EiB"
    )
}

fn valid_percent(value: &str) -> bool {
    let value = value.trim();
    let Some(number) = value.strip_suffix('%') else {
        return false;
    };
    number.trim().parse::<f64>().is_ok_and(|v| v >= 0.0)
}

fn valid_umask(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && value.len() <= 4 && value.bytes().all(|b| (b'0'..=b'7').contains(&b))
}

fn valid_signal(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return false;
    }
    if let Ok(number) = value.parse::<u32>() {
        return number <= 64;
    }
    let upper = value.to_ascii_uppercase();
    let Some(rest) = upper.strip_prefix("SIG") else {
        return false;
    };
    !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-')
}

fn valid_unit_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name.len() <= 255
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b':' | b'_' | b'.' | b'-' | b'@' | b'\\' | b'%')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(text: &str, path: &str) -> Vec<(String, String)> {
        analyze(text, path, true)
            .into_iter()
            .map(|d| (d.code.unwrap_or_default(), d.message))
            .collect()
    }

    #[test]
    fn valid_service_has_no_diagnostics() {
        let text = "[Unit]\nDescription=Demo service\nAfter=network.target\n\n[Service]\nType=simple\nExecStart=/usr/bin/demo --flag\nRestart=on-failure\nRestartSec=5s\n\n[Install]\nWantedBy=multi-user.target\n";
        assert_eq!(codes(text, "/p/demo.service"), vec![]);
    }

    #[test]
    fn flags_unknown_directive_and_section() {
        let text = "[Servce]\nType=simple\n[Service]\nExecStrat=/bin/true\n";
        let out = codes(text, "/p/demo.service");
        assert!(
            out.iter()
                .any(|(code, msg)| code == "unknown-section" && msg.contains("Service"))
        );
        assert!(
            out.iter()
                .any(|(code, msg)| code == "unknown-directive" && msg.contains("ExecStart"))
        );
    }

    #[test]
    fn flags_invalid_boolean_enum_time_and_units() {
        let text = "[Service]\nType=bogus\nPrivateTmp=maybe\nTimeoutStartSec=not-a-time\nExecStart=/bin/true\n[Install]\nWantedBy=bad/name.target\n";
        let out = codes(text, "/p/demo.service");
        assert!(
            out.iter()
                .any(|(code, msg)| code == "invalid-value" && msg.contains("bogus"))
        );
        assert!(
            out.iter()
                .any(|(code, msg)| code == "invalid-value" && msg.contains("maybe"))
        );
        assert!(
            out.iter()
                .any(|(code, msg)| code == "invalid-value" && msg.contains("not-a-time"))
        );
        assert!(out.iter().any(|(code, _msg)| code == "invalid-unit-name"));
    }

    #[test]
    fn flags_wrong_section_and_duplicates() {
        let text = "[Unit]\nExecStart=/bin/true\nDescription=One\nDescription=Two\n[Service]\nExecStart=/bin/true\n";
        let out = codes(text, "/p/demo.service");
        assert!(
            out.iter()
                .any(|(code, _)| code == "directive-wrong-section")
        );
        assert!(
            out.iter()
                .any(|(code, msg)| code == "duplicate-directive" && msg.contains("Description"))
        );
    }

    #[test]
    fn flags_unknown_specifiers_but_allows_escaped_percent() {
        let text = "[Service]\nExecStart=/bin/echo %i %% %Q\n";
        let out = codes(text, "/p/demo.service");
        assert_eq!(out.len(), 1);
        assert!(out[0].0 == "unknown-specifier" && out[0].1.contains("%Q"));
    }

    #[test]
    fn unit_type_mismatch_and_missing_section() {
        let timer = "[Unit]\nDescription=Bad\n[Service]\nExecStart=/bin/true\n";
        let out = codes(timer, "/p/backup.timer");
        assert!(out.iter().any(|(code, _)| code == "section-unit-type"));
        assert!(out.iter().any(|(code, _)| code == "missing-section"));
    }

    #[test]
    fn accepts_x_prefixed_extensions_and_resets() {
        let text = "[Unit]\nX-Custom=value\n[Service]\nDescription=ignored\n[Service]\nExecStart=/bin/true\nExecStart=\nExecStart=/bin/true\n";
        // Description is in the wrong section, but X-Custom is ignored; reset
        // allows ExecStart to be set again without a duplicate warning.
        let out = codes(text, "/p/demo.service");
        assert!(!out.iter().any(|(_, msg)| msg.contains("X-Custom")));
        assert!(!out.iter().any(|(code, _)| code == "duplicate-directive"));
    }

    #[test]
    fn validates_network_files_with_network_sections() {
        let text = "[Match]\nName=en*\n\n[Network]\nDHCP=yes\nAddress=192.168.1.2/24\n";
        assert_eq!(codes(text, "/p/10-eth.network"), vec![]);
        let bad = "[Service]\nType=simple\n";
        let out = codes(bad, "/p/10-eth.network");
        assert!(
            out.iter()
                .any(|(code, _)| code == "section-wrong-file-kind")
        );
    }

    #[test]
    fn timespans_and_bytesizes_accept_common_forms() {
        for value in [
            "5s", "5sec", "1min", "1h 30min", "500ms", "infinity", "1.5h",
        ] {
            assert!(valid_timespan(value), "{value}");
        }
        for value in ["not-a-time", "5x", ""] {
            assert!(!valid_timespan(value), "{value}");
        }
        for value in ["64M", "1G", "512K", "100%", "infinity", "1.5GiB"] {
            assert!(valid_bytesize(value), "{value}");
        }
        for value in ["lots", "64MBx", ""] {
            assert!(!valid_bytesize(value), "{value}");
        }
    }

    #[test]
    fn type_is_validated_as_service_enum_only_in_service_section() {
        let mount = "[Mount]\nWhat=/dev/sda1\nWhere=/data\nType=ext4\n";
        assert_eq!(codes(mount, "/p/data.mount"), vec![]);
        let link = "[Match]\nType=ether\n";
        assert_eq!(codes(link, "/p/10-eth.link"), vec![]);
        let netdev = "[NetDev]\nName=wlan0\nKind=wlan\n[WLAN]\nPhysicalDevice=phy0\nType=station\n";
        assert_eq!(codes(netdev, "/p/wlan.netdev"), vec![]);
        let netdev_type = "[NetDev]\nName=br0\nKind=bridge\nType=bridge\n";
        assert_eq!(codes(netdev_type, "/p/br0.netdev"), vec![]);
        let network = "[Match]\nType=ether\n[Route]\nDestination=10.0.0.0/8\nGateway=192.168.1.1\nType=unicast\n";
        assert_eq!(codes(network, "/p/10-eth.network"), vec![]);
        let bad = "[Service]\nType=ext4\nExecStart=/bin/true\n";
        let out = codes(bad, "/p/demo.service");
        assert!(
            out.iter()
                .any(|(code, msg)| code == "invalid-value" && msg.contains("ext4"))
        );
    }

    #[test]
    fn network_values_are_not_treated_as_booleans() {
        let network = "[Match]\nName=en*\n[Link]\nActivationPolicy=up\nRequiredForOnline=carrier\n[Network]\nDHCP=yes\nIgnoreCarrierLoss=5s\nIPMasquerade=ipv4\nIPForward=ipv4\nUseDomains=route\n[DHCPv4]\nSendOption=42:string:hello\n[DHCPv6]\nWithoutRA=solicit\n[Address]\nAddress=192.168.1.2/24\nBroadcast=192.168.1.255\n";
        assert_eq!(codes(network, "/p/10-eth.network"), vec![]);
        let link = "[Link]\nWakeOnLan=magic\n";
        assert_eq!(codes(link, "/p/10-eth.link"), vec![]);
    }

    #[test]
    fn bandwidth_and_credentials_are_repeatable() {
        let service = "[Unit]\nDescription=Demo\n[Service]\nExecStart=/bin/true\nIOReadBandwidthMax=/dev/sda 100M\nIOReadBandwidthMax=/dev/sdb 50M\nIOWriteBandwidthMax=/dev/sda 10M\nLoadCredential=a:/path/a\nLoadCredential=b:/path/b\nLoadCredentialEncrypted=c:/path/c\nImportCredential=d\nImportCredential=e\nSetCredential=f:value\nSetCredential=g:value\nSetCredentialEncrypted=h:value\nBindPaths=/a /b\nBindPaths=/c\nReadWritePaths=/var /tmp\nReadWritePaths=/run\n";
        assert_eq!(codes(service, "/p/demo.service"), vec![]);
    }

    #[test]
    fn append_on_repeat_directives_are_not_duplicates() {
        // systemd appends to these lists on every assignment; only an empty
        // assignment resets them, so repeating the directive is intentional.
        let service = "[Service]\nExecStart=/bin/true\nRuntimeDirectory=a\nRuntimeDirectory=b\nStateDirectory=s1\nStateDirectory=s2\nCacheDirectory=c\nCacheDirectory=d\nLogsDirectory=l\nLogsDirectory=m\nConfigurationDirectory=e\nConfigurationDirectory=f\nSystemCallLog=read:log\nSystemCallLog=write:log\nRestrictNetworkInterfaces=lo\nRestrictNetworkInterfaces=eth0\n";
        assert_eq!(codes(service, "/p/demo.service"), vec![]);
        // Every [Match] key of a networkd file is a list match that is merged
        // when the key is repeated.
        let network = "[Match]\nName=eth0\nName=wlan0\nMACAddress=00:11:22:33:44:55\nMACAddress=66:77:88:99:aa:bb\nDriver=e1000e\nDriver=r8169\nType=ether\nType=wlan\n[Network]\nDHCP=yes\n";
        assert_eq!(codes(network, "/p/10-eth.network"), vec![]);
        let link = "[Match]\nOriginalName=en*\nOriginalName=wl*\nDriver=e1000e\nDriver=r8169\n[Link]\nNamePolicy=keep\n";
        assert_eq!(codes(link, "/p/10-eth.link"), vec![]);
        let netdev = "[Match]\nHost=foo\nHost=bar\n[NetDev]\nName=br0\nKind=bridge\n";
        assert_eq!(codes(netdev, "/p/br0.netdev"), vec![]);
        // Single-valued settings are still flagged.
        let duplicate = "[Service]\nExecStart=/bin/true\nType=simple\nType=oneshot\n";
        assert!(
            codes(duplicate, "/p/demo.service")
                .iter()
                .any(|(code, _)| code == "duplicate-directive")
        );
    }

    #[test]
    fn shared_sections_are_disambiguated_by_file_kind() {
        let network = "[Link]\nDescription=link-only\n";
        let out = codes(network, "/p/10-eth.network");
        assert!(
            out.iter()
                .any(|(code, msg)| code == "directive-wrong-section" && msg.contains("Description"))
        );
        assert_eq!(codes("[Link]\nDescription=ok\n", "/p/10-eth.link"), vec![]);

        let netdev_bridge = "[NetDev]\nName=br0\nKind=bridge\n[Bridge]\nSTP=yes\n";
        assert_eq!(codes(netdev_bridge, "/p/br0.netdev"), vec![]);
        let network_bridge = "[Bridge]\nSTP=yes\n";
        let out = codes(network_bridge, "/p/10-eth.network");
        assert!(
            out.iter()
                .any(|(code, msg)| code == "directive-wrong-section" && msg.contains("STP"))
        );
        assert_eq!(
            codes("[Bridge]\nFastLeave=yes\n", "/p/10-eth.network"),
            vec![]
        );

        let out = codes("[Match]\nDriver=foo\n", "/p/10-eth.netdev");
        assert!(
            out.iter()
                .any(|(code, msg)| code == "directive-wrong-section" && msg.contains("Driver"))
        );

        let routes = "[Route]\nDestination=10.0.0.0/8\nGateway=192.168.1.1\n[Route]\nDestination=192.168.0.0/16\nGateway=192.168.1.2\n";
        assert_eq!(codes(routes, "/p/10-eth.network"), vec![]);
    }

    #[test]
    fn diagnostics_use_utf16_positions() {
        let text = "[Unit]\nDescription=😀\n[Service]\nPrivateTmp=maybe\n";
        let diagnostics = analyze(text, "/p/demo.service", true);
        let diag = diagnostics
            .iter()
            .find(|d| d.code.as_deref() == Some("invalid-value"))
            .unwrap();
        assert_eq!(diag.range.start.line, 3);
        assert_eq!(diag.range.start.character, 11);
    }
}
