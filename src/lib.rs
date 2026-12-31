//! systemd support for OpenIDEA.
//!
//! Features:
//! * unit file language support for `.service`, `.socket`, `.timer`, `.mount`,
//!   `.automount`, `.swap`, `.path`, `.slice`, `.target`, `.device`, `.scope`,
//!   drop-in `.conf` files and networkd `.network`/`.link`/`.netdev` files
//! * highlighting, folding, outline and semantic tokens
//! * directive, section, specifier and unit documentation on hover
//! * completion for sections, directives, values, units and specifiers
//! * cross-file navigation between unit references, aliases and templates
//! * validation of sections, directives, booleans, enums, time spans, byte
//!   sizes, modes, signals, unit names and specifiers
//! * `systemd-analyze verify` diagnostics
//! * project structure and dependency reports, Search Everywhere and Run Anything

mod directives;
mod directives_data;
mod lint;
mod parser;
mod structure;
mod units;
mod util;
mod validate;

use std::collections::{HashMap, HashSet};

use openidea_plugin::diagnostics::DiagnosticsProvider;
use openidea_plugin::execution::{RunAnything, RunAnythingItem};
use openidea_plugin::host::{self, Project};
use openidea_plugin::hover::{Hover, HoverProvider};
use openidea_plugin::indexing::{Anchor, Document as IndexDocument, DocumentIndexer, Edges};
use openidea_plugin::language_features::{
    DocumentLink, DocumentSymbol, FoldRange, Highlight as FeatureHighlight, LanguageFeatures,
};
use openidea_plugin::providers::{CompletionItem, CompletionKind, Document, Providers};
use openidea_plugin::search::{SearchItem, SearchPage, SearchProvider, SearchTarget};
use openidea_plugin::semantic_tokens::{SemanticToken, SemanticTokens, TokenKind, TokenModifier};
use openidea_plugin::syntax::{
    Fold, FoldKind, Highlight, Symbol, SymbolKind, SyntaxProvider, Token,
};
use openidea_plugin::{
    Context, Diagnostic, Error, Event, Invocation, Location, Plugin, Position, Range,
    register_plugin,
};

use crate::directives::{
    BOOLEAN_VALUES, SECTIONS, ValueKind, directive_markdown, directives_for_section,
    directives_for_section_for_kind, find_directive, section_info, section_markdown,
    sections_for_kind, similar_directive, specifier_info, specifier_markdown, specifier_tokens,
    specifiers_expanded_in, value_kind_for,
};
use crate::directives_data::RawDirective;
use crate::parser::{Entry, ParsedUnit};
use crate::units::{
    COMMON_UNITS, FileKind, UnitIndex, UnitType, common_unit, common_units_of_type, file_kind,
    is_relevant, is_systemd_path, is_template_path, unit_aliases, unit_name_from_path,
    unit_reference_directive, unit_references, value_kind_of_directive,
};

const COMMANDS: &[(&str, &str)] = &[
    (
        "systemd.verify",
        "Verify systemd units with systemd-analyze or systemd-lsp",
    ),
    ("systemd.structure", "Show systemd project structure"),
    ("systemd.dependencies", "Show systemd unit dependencies"),
    ("systemd.refresh-index", "Rebuild systemd unit index"),
    ("systemd.open-unit", "Open a systemd unit"),
    ("systemd.docs", "Show systemd directive documentation"),
];

const VERIFY_TERMINAL_TITLE: &str = "systemd Verify";
const DOC_CHANNEL_STRUCTURE: &str = "systemd Structure";
const DOC_CHANNEL_DEPENDENCIES: &str = "systemd Dependencies";
const DOC_CHANNEL_DOCS: &str = "systemd Docs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VerifyKind {
    Analyze,
    Lsp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct VerifyTool {
    program: String,
    kind: VerifyKind,
}

impl VerifyTool {
    /// Name used for diagnostic source and code.
    fn name(&self) -> &'static str {
        match self.kind {
            VerifyKind::Analyze => "systemd-analyze",
            VerifyKind::Lsp => "systemd-lsp",
        }
    }

    /// Short label for the verify report.
    fn report_label(&self) -> String {
        match self.kind {
            VerifyKind::Analyze => format!("{} verify", self.name()),
            VerifyKind::Lsp => self.name().to_string(),
        }
    }

    fn args(&self, files: &[String]) -> Vec<String> {
        match self.kind {
            VerifyKind::Analyze => {
                let mut args = vec!["verify".to_string()];
                args.extend(files.iter().cloned());
                args
            }
            VerifyKind::Lsp => files.to_vec(),
        }
    }
}

/// Tools to try for the verify command, in order. Only the two declared
/// process capabilities are ever invoked: `systemd-analyze` (with a
/// `systemd-lsp` fallback when `systemd-analyze` is unavailable or not
/// granted) or `systemd-lsp` directly. Arbitrary programs cannot be granted,
/// so other configured values are ignored; executable paths are overridden
/// per capability under Settings › Plugins.
fn verify_tools(configured: &str) -> Vec<VerifyTool> {
    match configured.trim() {
        "systemd-lsp" => vec![VerifyTool {
            program: "systemd-lsp".to_string(),
            kind: VerifyKind::Lsp,
        }],
        _ => vec![
            VerifyTool {
                program: "systemd-analyze".to_string(),
                kind: VerifyKind::Analyze,
            },
            VerifyTool {
                program: "systemd-lsp".to_string(),
                kind: VerifyKind::Lsp,
            },
        ],
    }
}

fn verify_failure(failures: Vec<(String, Error)>) -> Error {
    if failures.len() == 1 {
        return failures.into_iter().next().unwrap().1;
    }
    if failures
        .iter()
        .all(|(_, error)| matches!(error, Error::Denied(_)))
    {
        let caps: Vec<&str> = failures
            .iter()
            .filter_map(|(_, error)| match error {
                Error::Denied(cap) => Some(cap.as_str()),
                _ => None,
            })
            .collect();
        return Error::Denied(caps.join(" or "));
    }
    let details: Vec<String> = failures
        .iter()
        .map(|(program, error)| format!("{program}: {error}"))
        .collect();
    Error::Failed(format!(
        "no systemd verify tool available ({})",
        details.join("; ")
    ))
}

fn default_range() -> Range {
    Range::new(Position::new(0, 0), Position::new(0, 0))
}

fn range_at(text: &str, starts: &[usize], start: usize, end: usize) -> Range {
    util::range(text, starts, start, end)
}

fn line_bounds(text: &str, starts: &[usize], line: usize) -> (usize, usize) {
    let start = starts.get(line).copied().unwrap_or(text.len());
    let mut end = starts
        .get(line + 1)
        .map(|&next| next.saturating_sub(1).max(start))
        .unwrap_or(text.len());
    if end > start && text.as_bytes().get(end - 1) == Some(&b'\r') {
        end -= 1;
    }
    (start, end)
}

/// Ranges of Jinja expressions, statements and comments in a template.
fn jinja_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index + 1 < bytes.len() {
        let close = match (bytes[index], bytes[index + 1]) {
            (b'{', b'{') => b"}}".as_slice(),
            (b'{', b'%') => b"%}".as_slice(),
            (b'{', b'#') => b"#}".as_slice(),
            _ => {
                index += 1;
                continue;
            }
        };
        let Some(offset) = text[index + 2..].find(std::str::from_utf8(close).unwrap_or("")) else {
            break;
        };
        let end = index + 2 + offset + 2;
        out.push((index, end));
        index = end;
    }
    out
}

fn effective_file_kind(path: &str) -> FileKind {
    match file_kind(path) {
        FileKind::Unknown => FileKind::Unit(None),
        kind => kind,
    }
}

/// Directives to offer in `section` of the file at `path`. Section names such
/// as `[Link]`, `[Match]` or `[Bridge]` are shared by `.network`, `.link` and
/// `.netdev` files with different keys, so the list is narrowed to the file
/// kind the path identifies; this keeps completion in agreement with the
/// validator, which rejects the other keys as wrong for the section. Paths
/// without a recognisable kind keep the kind-agnostic list.
fn completable_directives(section: &str, path: &str) -> Vec<&'static RawDirective> {
    match file_kind(path) {
        FileKind::Unknown => directives_for_section(section),
        kind => directives_for_section_for_kind(section, kind.as_str()),
    }
}

/// Syntax providers receive only the language id, not the document path. For
/// networkd's shared `systemd-network` language, infer network/link/netdev from
/// the sections and directives present so section details use the right man page.
fn outline_file_kind(language: &str, parsed: &ParsedUnit) -> &'static str {
    if language != "systemd-network" {
        return "unit";
    }
    let mut candidates: Option<HashSet<&'static str>> = None;
    let mut narrow = |allowed: HashSet<&'static str>| {
        if allowed.is_empty() {
            return;
        }
        match &mut candidates {
            Some(current) => current.retain(|kind| allowed.contains(kind)),
            None => candidates = Some(allowed),
        }
    };
    for section in &parsed.sections {
        let section_allowed: HashSet<&'static str> = SECTIONS
            .iter()
            .filter(|info| info.name.eq_ignore_ascii_case(&section.name))
            .flat_map(|info| info.file_kinds.iter().copied())
            .filter(|kind| matches!(*kind, "network" | "link" | "netdev"))
            .collect();
        narrow(section_allowed);
        for entry_index in &section.entries {
            let Some(entry) = parsed.entries.get(*entry_index) else {
                continue;
            };
            let directive_allowed: HashSet<&'static str> = directives_data::DIRECTIVES
                .iter()
                .filter(|directive| {
                    directive.name == entry.key
                        && directive
                            .sections
                            .iter()
                            .any(|name| name.eq_ignore_ascii_case(&section.name))
                })
                .filter_map(|directive| match directive.man {
                    "systemd.network" => Some("network"),
                    "systemd.link" => Some("link"),
                    "systemd.netdev" => Some("netdev"),
                    _ => None,
                })
                .collect();
            narrow(directive_allowed);
        }
    }
    match candidates {
        Some(kinds) if kinds.len() == 1 => kinds.iter().next().copied().unwrap_or("network"),
        Some(kinds) if kinds.contains("network") => "network",
        Some(kinds) if kinds.contains("link") => "link",
        Some(kinds) if kinds.contains("netdev") => "netdev",
        _ => "network",
    }
}

fn section_name_of<'a>(parsed: &'a ParsedUnit, entry: &Entry) -> Option<&'a str> {
    entry
        .section
        .and_then(|index| parsed.sections.get(index))
        .map(|section| section.name.as_str())
}

fn lint_range(text: Option<&str>, line: u32, column: u32) -> Range {
    let Some(text) = text else {
        let start = Position::new(line.saturating_sub(1), column.saturating_sub(1));
        return Range::new(start, Position::new(start.line, start.character + 1));
    };
    let starts = util::line_starts(text);
    let last_line = starts.len().saturating_sub(1) as u32;
    let line_index = line.saturating_sub(1).min(last_line);
    let (line_start, line_end) = line_bounds(text, &starts, line_index as usize);
    let content = &text[line_start..line_end];
    let utf16_len = content.encode_utf16().count() as u32;
    let start_char = column.saturating_sub(1).min(utf16_len);
    let end_char = (start_char + 1).min(utf16_len);
    Range::new(
        Position::new(line_index, start_char),
        Position::new(line_index, end_char),
    )
}

fn truncate(value: &str, max: usize) -> String {
    let value = value.trim();
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[derive(Clone, Debug)]
struct ValueTokenCtx {
    start: usize,
    end: usize,
    prefix: String,
}

fn value_token_context(text: &str, entry: &Entry, offset: usize) -> Option<ValueTokenCtx> {
    let part = entry
        .value_parts
        .iter()
        .find(|part| part.raw_start <= offset && offset <= part.raw_end)?;
    let raw = &text[part.raw_start..part.raw_end];
    let rel = offset.saturating_sub(part.raw_start).min(raw.len());
    let bytes = raw.as_bytes();
    let mut start = rel;
    while start > 0 && !bytes[start - 1].is_ascii_whitespace() {
        start -= 1;
    }
    let mut end = rel;
    while end < bytes.len() && !bytes[end].is_ascii_whitespace() {
        end += 1;
    }
    let prefix = raw[start..rel].to_string();
    Some(ValueTokenCtx {
        start: part.raw_start + start,
        end: part.raw_start + end,
        prefix,
    })
}

fn resolve_project_path(project: &Project, root: &str, value: &str) -> Option<String> {
    let mut value = value.trim().trim_matches(['"', '\'']);
    for prefix in ["file:", "append:", "truncate:"] {
        if let Some(rest) = value.strip_prefix(prefix) {
            value = rest;
            break;
        }
    }
    value = value.trim_start_matches('-');
    if value.is_empty()
        || value.contains('%')
        || value.starts_with('~')
        || value.contains(char::is_whitespace)
    {
        return None;
    }
    let candidate = if util::is_absolute_path(value) {
        util::normalize_path(value)
    } else {
        util::normalize_path(&format!("{}/{}", root.trim_end_matches('/'), value))
    };
    if !util::within_project_root(root, &candidate) {
        return None;
    }
    project
        .exists(&candidate)
        .ok()
        .filter(|exists| *exists)
        .map(|_| candidate)
}

fn command_path_token(value: &str) -> Option<String> {
    let mut value = util::strip_quotes(value);
    for prefix in ["file:", "append:", "truncate:"] {
        if let Some(rest) = value.strip_prefix(prefix) {
            value = rest;
            break;
        }
    }
    let stripped = value.trim_start_matches(['@', '-', '+', '!', ':']);
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_string())
    }
}

/// The path reference under `offset`, if the directive's value holds a
/// project file path.
fn path_reference_at(
    project: &Project,
    root: &str,
    parsed: &ParsedUnit,
    entry: &Entry,
    offset: usize,
) -> Option<(String, usize, usize)> {
    let section = section_name_of(parsed, entry);
    let kind = value_kind_of_directive(&entry.key, section);
    match kind {
        ValueKind::Path | ValueKind::PathList => {
            let token = entry.token_at(offset)?;
            let raw = util::strip_quotes(&token.text);
            let path = resolve_project_path(project, root, raw)?;
            Some((path, token.raw_start, token.raw_end))
        }
        ValueKind::Command => {
            let token = entry.token_at(offset)?;
            let raw = if token.logical_start == 0 {
                command_path_token(&token.text)?
            } else {
                util::strip_quotes(&token.text).to_string()
            };
            let path = resolve_project_path(project, root, &raw)?;
            Some((path, token.raw_start, token.raw_end))
        }
        _ => None,
    }
}

fn unit_markdown(index: Option<&UnitIndex>, root: Option<&str>, name: &str) -> String {
    let name = util::strip_quotes(name);
    if let Some(unit) = index.and_then(|index| index.find(name)) {
        let mut out = format!("### `{}`\n\n", unit.name);
        if unit.name != name {
            out.push_str(&format!(
                "_`{name}` resolves to template `{}`._\n\n",
                unit.name
            ));
        }
        if let Some(kind) = unit.kind {
            out.push_str(&format!("**{}**", kind.label()));
        } else {
            out.push_str("**Unit file**");
        }
        if let Some(root) = root {
            out.push_str(&format!(" · `{}`", util::display_path(root, &unit.path)));
        }
        out.push('\n');
        if let Some(description) = &unit.description {
            out.push_str(&format!("\n{description}\n"));
        }
        if !unit.aliases.is_empty() {
            out.push_str(&format!("\n- **Aliases:** {}\n", unit.aliases.join(", ")));
        }
        if !unit.install_targets.is_empty() {
            out.push_str(&format!(
                "- **Wanted by:** {}\n",
                unit.install_targets.join(", ")
            ));
        }
        if !unit.drop_ins.is_empty() {
            out.push_str(&format!(
                "- **Drop-ins:** {} file(s)\n",
                unit.drop_ins.len()
            ));
        }
        if let Some(kind) = unit.kind {
            out.push_str(&format!(
                "\n[{}]({}/{}.html)\n",
                directives::man_label(kind.man()),
                directives::DOCS_BASE,
                kind.man()
            ));
        }
        return out;
    }
    if let Some(common) = common_unit(name) {
        return format!(
            "### `{}`\n\n{}\n\n**{}** · system unit\n\n[{}]({}/{}.html)\n",
            common.name,
            common.summary,
            common.kind.label(),
            directives::man_label(common.kind.man()),
            directives::DOCS_BASE,
            common.kind.man()
        );
    }
    let mut out = format!("### `{name}`\n\n_Unit not found in the project._\n");
    if let Some(kind) = UnitType::from_filename(name) {
        out.push_str(&format!(
            "\n**{}**\n\n[{}]({}/{}.html)\n",
            kind.label(),
            directives::man_label(kind.man()),
            directives::DOCS_BASE,
            kind.man()
        ));
    }
    out
}

fn common_unit_markdown(common: &units::CommonUnit) -> String {
    format!(
        "### `{}`\n\n{}\n\n**{}** · system unit\n\n[{}]({}/{}.html)\n",
        common.name,
        common.summary,
        common.kind.label(),
        directives::man_label(common.kind.man()),
        directives::DOCS_BASE,
        common.kind.man()
    )
}

fn docs_for_query(query: &str) -> Result<String, Error> {
    let query = query.trim();
    if query.is_empty() {
        return Err(Error::Invalid(
            "missing systemd directive or section".into(),
        ));
    }
    if let Some(rest) = query.strip_prefix('%') {
        let code = rest.chars().next().unwrap_or('%');
        if let Some(spec) = specifier_info(code) {
            return Ok(specifier_markdown(spec));
        }
        return Err(Error::NotFound(format!("unknown specifier `{query}`")));
    }
    let section = query
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(query);
    if let Some(info) = SECTIONS
        .iter()
        .find(|info| info.name.eq_ignore_ascii_case(section))
    {
        return Ok(section_markdown(info));
    }
    let name = query.trim_end_matches('=');
    if let Some(directive) = find_directive(name, None) {
        let kind = value_kind_for(directive);
        return Ok(directive_markdown(directive, None, kind));
    }
    Err(Error::NotFound(format!(
        "no systemd documentation for `{query}`"
    )))
}

#[derive(Clone, Debug)]
struct Cache {
    root: String,
    generation: u64,
    index: UnitIndex,
}

#[derive(Default)]
pub struct SystemdPlugin {
    cache: Option<Cache>,
    lint_paths: HashSet<String>,
}

impl SystemdPlugin {
    fn ensure_cache(&mut self, project: &Project, refresh: bool) -> Result<(), Error> {
        let root = project.root()?;
        let generation = project.generation().unwrap_or(0);
        if !refresh
            && let Some(cache) = &self.cache
            && cache.root == root
            && cache.generation == generation
        {
            return Ok(());
        }
        let index = UnitIndex::build(project)?;
        self.cache = Some(Cache {
            root,
            generation,
            index,
        });
        Ok(())
    }

    fn ensure_cache_for_provider(&mut self, project: &Project) {
        let _ = self.ensure_cache(project, false);
    }

    fn verify_project(
        &mut self,
        project: &Project,
        target: Option<String>,
    ) -> Result<String, Error> {
        let root = project.root()?;
        let configured = host::setting_string("systemd.analyze.executable")
            .unwrap_or_else(|| "systemd-analyze".to_string());
        self.ensure_cache(project, false)?;
        let index = self.cache.as_ref().map(|cache| &cache.index);
        let mut files: Vec<String> = Vec::new();
        if let Some(target) = target {
            let path = if let Some(unit) = index.and_then(|index| index.find(&target)) {
                unit.path.clone()
            } else if util::is_absolute_path(&target) {
                util::normalize_path(&target)
            } else {
                let candidate =
                    util::normalize_path(&format!("{}/{}", root.trim_end_matches('/'), target));
                if util::within_project_root(&root, &candidate)
                    && project.exists(&candidate).unwrap_or(false)
                {
                    candidate
                } else {
                    return Err(Error::NotFound(format!("unit `{target}` not found")));
                }
            };
            if !util::within_project_root(&root, &path) {
                return Err(Error::Invalid("path outside the project".into()));
            }
            if is_template_path(&path) {
                return Err(Error::Invalid(format!(
                    "`{target}` is a template, not a systemd unit file"
                )));
            }
            if units::drop_in_parent(&path).is_some() {
                return Err(Error::Invalid(format!(
                    "`{target}` is a drop-in; verify its parent unit instead"
                )));
            }
            if unit_name_from_path(&path).is_none() {
                return Err(Error::Invalid(format!(
                    "`{target}` is not a systemd unit file"
                )));
            }
            files.push(path);
        } else if let Some(index) = index {
            let mut paths: Vec<String> = index.units.iter().map(|unit| unit.path.clone()).collect();
            paths.sort();
            files.extend(paths);
        }
        if files.is_empty() {
            return Err(Error::NotFound(
                "no systemd unit files found in the project".into(),
            ));
        }
        let mut failures = Vec::new();
        let mut ran: Option<(VerifyTool, openidea_plugin::ProcessOutput)> = None;
        for tool in verify_tools(&configured) {
            let args = tool.args(&files);
            match project.run_process(&tool.program, &args, None) {
                Ok(output) => {
                    ran = Some((tool, output));
                    break;
                }
                Err(error) => failures.push((tool.program, error)),
            }
        }
        let Some((tool, output)) = ran else {
            return Err(verify_failure(failures));
        };
        let source = tool.name();
        let report_label = tool.report_label();
        let combined = format!("{}\n{}", output.stdout, output.stderr);
        let issues = lint::parse_output(&combined);
        let unit_pairs: Vec<(String, String)> = index
            .map(|index| {
                index
                    .units
                    .iter()
                    .map(|unit| (unit.name.clone(), unit.path.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let mut grouped: HashMap<String, Vec<Diagnostic>> = HashMap::new();
        for issue in &issues {
            let path = issue
                .file
                .as_deref()
                .and_then(|file| lint::resolve_path(&root, file, &unit_pairs));
            if let Some(path) = &path {
                let text = project.read_file(path).ok();
                let range = lint_range(text.as_deref(), issue.line, issue.column);
                let mut diagnostic =
                    Diagnostic::new(range, issue.severity, issue.message.clone()).code(source);
                diagnostic.source = Some(source.into());
                grouped.entry(path.clone()).or_default().push(diagnostic);
            }
        }
        let current_paths: HashSet<String> = grouped.keys().cloned().collect();
        for path in self.lint_paths.difference(&current_paths) {
            let _ = host::publish_diagnostics(path, &[]);
        }
        for (path, diagnostics) in &grouped {
            let _ = host::publish_diagnostics(path, diagnostics);
        }
        self.lint_paths = current_paths;
        // `open_terminal` opens a terminal tab with `keepOpen`: the tab stays
        // visible after the verify tool exits.
        host::open_terminal(VERIFY_TERMINAL_TITLE, &tool.program, &tool.args(&files))?;
        if issues.is_empty() {
            match output.status {
                Some(0) => return Ok(format!("{report_label} found no issues")),
                Some(status) => {
                    let details = if !output.stderr.trim().is_empty() {
                        output.stderr.trim().to_string()
                    } else if !output.stdout.trim().is_empty() {
                        output.stdout.trim().to_string()
                    } else {
                        format!("{} exited with status {status}", tool.name())
                    };
                    return Err(Error::Failed(details));
                }
                None => {
                    return Err(Error::Failed(format!(
                        "{} was terminated by a signal",
                        tool.name()
                    )));
                }
            }
        }
        Ok(format!("{report_label} found {} issue(s)", issues.len()))
    }

    fn show_docs(&self, query: &str) -> Result<String, Error> {
        let markdown = docs_for_query(query)?;
        let _ = host::output_clear(DOC_CHANNEL_DOCS);
        let _ = host::output_append(DOC_CHANNEL_DOCS, &markdown);
        let _ = host::output_reveal(DOC_CHANNEL_DOCS);
        Ok(format!("documentation for {query}"))
    }

    fn open_unit(&mut self, project: &Project, query: &str) -> Result<String, Error> {
        let root = project.root()?;
        self.ensure_cache(project, false)?;
        let path = if let Some(unit) = self
            .cache
            .as_ref()
            .and_then(|cache| cache.index.find(query))
        {
            unit.path.clone()
        } else {
            let candidate = if util::is_absolute_path(query) {
                util::normalize_path(query)
            } else {
                util::normalize_path(&format!("{}/{}", root.trim_end_matches('/'), query))
            };
            if util::within_project_root(&root, &candidate)
                && project.exists(&candidate).unwrap_or(false)
            {
                candidate
            } else {
                return Err(Error::NotFound(format!("unit `{query}` not found")));
            }
        };
        host::open_location(&path, 0, 0)?;
        Ok(path)
    }

    fn focus_unit_name(&mut self, project: &Project, path: Option<String>) -> Option<String> {
        let path = path?;
        if let Some(name) = unit_name_from_path(&path) {
            return Some(name);
        }
        if let Some(target) = units::drop_in_parent(&path) {
            return Some(target);
        }
        let root = project.root().ok()?;
        let rel = util::project_relative(&root, &path)?;
        Some(rel.rsplit('/').next().unwrap_or(&rel).to_string())
    }
}

impl Plugin for SystemdPlugin {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        let _ = host::subscribe(openidea_plugin::EventKind::ProjectClosed);
        Ok(())
    }

    fn deactivate(&mut self) {
        for path in std::mem::take(&mut self.lint_paths) {
            let _ = host::publish_diagnostics(&path, &[]);
        }
        self.cache = None;
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        match id {
            "systemd.verify" => {
                let project = ctx
                    .project()
                    .or_else(host::invoking_project)
                    .ok_or_else(|| Error::Invalid("not inside a project".into()))?;
                let target = ctx
                    .selected_paths()
                    .first()
                    .cloned()
                    .or_else(|| ctx.editor().map(|editor| editor.path()));
                self.verify_project(&project, target).map(Some)
            }
            "systemd.structure" => {
                let project = ctx
                    .project()
                    .or_else(host::invoking_project)
                    .ok_or_else(|| Error::Invalid("not inside a project".into()))?;
                self.ensure_cache(&project, true)?;
                let index = self
                    .cache
                    .as_ref()
                    .map(|cache| &cache.index)
                    .ok_or_else(|| Error::Failed("index unavailable".into()))?;
                let tree = structure::render_structure(index);
                let summary = structure::structure_summary(index);
                let _ = host::output_clear(DOC_CHANNEL_STRUCTURE);
                let _ = host::output_append(DOC_CHANNEL_STRUCTURE, &tree);
                let _ = host::output_reveal(DOC_CHANNEL_STRUCTURE);
                Ok(Some(summary))
            }
            "systemd.dependencies" => {
                let project = ctx
                    .project()
                    .or_else(host::invoking_project)
                    .ok_or_else(|| Error::Invalid("not inside a project".into()))?;
                self.ensure_cache(&project, false)?;
                let focus = match arg.map(str::trim).filter(|arg| !arg.is_empty()) {
                    Some(arg) => Some(arg.to_string()),
                    None => {
                        let path = ctx
                            .selected_paths()
                            .first()
                            .cloned()
                            .or_else(|| ctx.editor().map(|editor| editor.path()));
                        self.focus_unit_name(&project, path)
                    }
                };
                let report = {
                    let index = self
                        .cache
                        .as_ref()
                        .map(|cache| &cache.index)
                        .ok_or_else(|| Error::Failed("index unavailable".into()))?;
                    structure::render_dependencies(index, focus.as_deref())
                };
                let _ = host::output_clear(DOC_CHANNEL_DEPENDENCIES);
                let _ = host::output_append(DOC_CHANNEL_DEPENDENCIES, &report);
                let _ = host::output_reveal(DOC_CHANNEL_DEPENDENCIES);
                Ok(Some(match focus {
                    Some(name) => format!("dependencies for {name}"),
                    None => "dependency report written to systemd Dependencies".into(),
                }))
            }
            "systemd.refresh-index" => {
                let project = ctx
                    .project()
                    .or_else(host::invoking_project)
                    .ok_or_else(|| Error::Invalid("not inside a project".into()))?;
                self.ensure_cache(&project, true)?;
                let (files, units, drop_ins) = self
                    .cache
                    .as_ref()
                    .map(|cache| {
                        (
                            cache.index.scanned_files,
                            cache.index.units.len(),
                            cache.index.drop_ins.len(),
                        )
                    })
                    .unwrap_or((0, 0, 0));
                Ok(Some(format!(
                    "indexed {files} file(s): {units} unit(s), {drop_ins} drop-in(s)"
                )))
            }
            "systemd.open-unit" => {
                let query = match arg {
                    Some(arg) if !arg.trim().is_empty() => arg.trim().to_string(),
                    _ => host::input("systemd unit name or path", None)?.unwrap_or_default(),
                };
                if query.is_empty() {
                    return Err(Error::Cancelled);
                }
                let project = ctx
                    .project()
                    .or_else(host::invoking_project)
                    .ok_or_else(|| Error::Invalid("not inside a project".into()))?;
                self.open_unit(&project, &query).map(Some)
            }
            "systemd.docs" => {
                let query = match arg {
                    Some(arg) if !arg.trim().is_empty() => arg.trim().to_string(),
                    _ => host::input(
                        "systemd directive, section or specifier (e.g. ExecStart, Service, %i)",
                        None,
                    )?
                    .unwrap_or_default(),
                };
                if query.is_empty() {
                    return Err(Error::Cancelled);
                }
                self.show_docs(&query).map(Some)
            }
            _ => Err(Error::NotFound(id.to_string())),
        }
    }

    fn handle_events(&mut self, events: &[Event], _ctx: &Invocation) {
        for event in events {
            if let Event::ProjectClosed(root) = event {
                let normalized = util::normalize_path(root);
                let matches_root = |path: &str| util::within_project_root(&normalized, path);
                let cache_matches = self
                    .cache
                    .as_ref()
                    .is_some_and(|cache| util::normalize_path(&cache.root) == normalized);
                let lint_under: Vec<String> = self
                    .lint_paths
                    .iter()
                    .filter(|path| matches_root(path))
                    .cloned()
                    .collect();
                for path in lint_under {
                    let _ = host::publish_diagnostics(&path, &[]);
                    self.lint_paths.remove(&path);
                }
                if cache_matches {
                    self.cache = None;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------------------------

impl Providers for SystemdPlugin {
    fn completion(
        &mut self,
        doc: &Document,
        at: Position,
        _trigger: Option<&str>,
    ) -> Vec<CompletionItem> {
        if !is_relevant(&doc.path, &doc.language) {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(&doc.text);
        let starts = util::line_starts(&doc.text);
        let offset = util::offset(&doc.text, &starts, at);
        let line = util::line_of(&starts, offset);
        let kind = effective_file_kind(&doc.path);
        let project = host::project_of(&doc.path);
        if let Some(project) = &project {
            self.ensure_cache_for_provider(project);
        }
        let index = self.cache.as_ref().map(|cache| &cache.index);
        let (line_start, line_end) = line_bounds(&doc.text, &starts, line);
        let line_text = &doc.text[line_start..line_end];
        let before_cursor = &doc.text[line_start..offset.min(line_end)];
        let trimmed_before = before_cursor.trim_start();

        // Section header completion.
        if trimmed_before.starts_with('[') {
            let leading = line_text.len() - line_text.trim_start().len();
            let bracket_start = line_start + leading;
            let close = line_text.find(']').map(|index| line_start + index);
            if let Some(close) = close
                && offset > close
            {
                return Vec::new();
            }
            let prefix_start = bracket_start + 1;
            let prefix_end =
                offset.clamp(prefix_start, close.unwrap_or(line_end).max(prefix_start));
            let prefix = &doc.text[prefix_start..prefix_end];
            let replace_end = close.unwrap_or(offset).max(prefix_start);
            let replace = range_at(&doc.text, &starts, prefix_start, replace_end);
            let mut items = Vec::new();
            for section in sections_for_kind(kind.as_str()) {
                if !prefix.is_empty()
                    && !section
                        .name
                        .to_ascii_lowercase()
                        .starts_with(&prefix.to_ascii_lowercase())
                {
                    continue;
                }
                let mut item = CompletionItem::new(section.name, CompletionKind::Module);
                item.detail = Some(directives::man_label(section.man).to_string());
                item.documentation = Some(section_markdown(section));
                item.replace = Some(replace);
                item.sort_text = Some(section.name.to_string());
                items.push(item);
                if items.len() >= 100 {
                    break;
                }
            }
            return items;
        }

        // Key or value completion on an existing entry line.
        if let Some(entry) = parsed.entry_on_line(line) {
            if line == entry.line && offset <= entry.equals {
                return directive_completions(
                    doc, &parsed, entry, offset, line_start, line_text, &starts,
                );
            }
            if offset > entry.equals {
                return value_completions(&doc.text, &parsed, entry, offset, &starts, index);
            }
        }

        // A new line (no `=` yet) or a blank line: complete directives for the
        // current section.
        let trimmed_line = line_text.trim_start();
        if trimmed_line.starts_with('#') || trimmed_line.starts_with(';') {
            return Vec::new();
        }
        let Some(section_index) = parsed.section_index_for_line(line) else {
            return Vec::new();
        };
        let section_name = parsed.sections[section_index].name.clone();
        if section_name.starts_with("X-") {
            return Vec::new();
        }
        let leading = line_text.len() - trimmed_line.len();
        let prefix_start = line_start + leading;
        let prefix_end = offset.clamp(prefix_start, line_end);
        let prefix = doc.text[prefix_start..prefix_end].trim();
        let mut items = Vec::new();
        let replace = range_at(&doc.text, &starts, prefix_start, prefix_end);
        for directive in completable_directives(&section_name, &doc.path) {
            if !prefix.is_empty()
                && !directive
                    .name
                    .to_ascii_lowercase()
                    .starts_with(&prefix.to_ascii_lowercase())
            {
                continue;
            }
            let kind = value_kind_for(directive);
            let mut item = CompletionItem::new(directive.name, CompletionKind::Property);
            item.detail = Some(truncate(directive.summary, 120));
            item.documentation = Some(directive_markdown(directive, Some(&section_name), kind));
            item.insert_text = format!("{}=", directive.name);
            item.replace = Some(replace);
            item.sort_text = Some(directive.name.to_string());
            items.push(item);
            if items.len() >= 300 {
                break;
            }
        }
        items
    }

    fn definition(&mut self, doc: &Document, at: Position) -> Vec<Location> {
        if !is_relevant(&doc.path, &doc.language) {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(&doc.text);
        let starts = util::line_starts(&doc.text);
        let offset = util::offset(&doc.text, &starts, at);
        let project = host::project_of(&doc.path);
        if let Some(project) = &project {
            self.ensure_cache_for_provider(project);
        }
        let index = self.cache.as_ref().map(|cache| &cache.index);
        let Some(entry) = parsed.entry_at_value(offset) else {
            return Vec::new();
        };
        if unit_reference_directive(&entry.key) {
            let Some(token) = entry.token_at(offset) else {
                return Vec::new();
            };
            let name = util::strip_quotes(&token.text);
            if let Some(unit) = index.and_then(|index| index.find(name)) {
                return vec![Location {
                    path: unit.path.clone(),
                    range: default_range(),
                }];
            }
            return Vec::new();
        }
        if let (Some(project), Some(index)) = (&project, index)
            && let Some((path, _, _)) =
                path_reference_at(project, &index.root, &parsed, entry, offset)
        {
            return vec![Location {
                path,
                range: default_range(),
            }];
        }
        Vec::new()
    }
}

fn directive_completions(
    doc: &Document,
    parsed: &ParsedUnit,
    entry: &Entry,
    offset: usize,
    line_start: usize,
    line_text: &str,
    starts: &[usize],
) -> Vec<CompletionItem> {
    let text = doc.text.as_str();
    let Some(section_name) = section_name_of(parsed, entry) else {
        return Vec::new();
    };
    if section_name.starts_with("X-") {
        return Vec::new();
    }
    let leading = line_text.len() - line_text.trim_start().len();
    let key_start = line_start + leading;
    let eq_pos = line_text.find('=').map(|index| line_start + index);
    let has_eq = eq_pos.is_some();
    let replace_end = eq_pos.unwrap_or(offset);
    let prefix_end = offset.clamp(key_start, replace_end.max(key_start));
    let prefix = &text[key_start..prefix_end];
    let replace = range_at(text, starts, key_start, replace_end.max(key_start));
    let mut items = Vec::new();
    for directive in completable_directives(section_name, &doc.path) {
        if !prefix.is_empty()
            && !directive
                .name
                .to_ascii_lowercase()
                .starts_with(&prefix.to_ascii_lowercase())
        {
            continue;
        }
        let kind = value_kind_for(directive);
        let mut item = CompletionItem::new(directive.name, CompletionKind::Property);
        item.detail = Some(truncate(directive.summary, 120));
        item.documentation = Some(directive_markdown(directive, Some(section_name), kind));
        item.insert_text = if has_eq {
            directive.name.to_string()
        } else {
            format!("{}=", directive.name)
        };
        item.replace = Some(replace);
        item.sort_text = Some(directive.name.to_string());
        items.push(item);
        if items.len() >= 300 {
            break;
        }
    }
    items
}

fn value_completions(
    text: &str,
    parsed: &ParsedUnit,
    entry: &Entry,
    offset: usize,
    starts: &[usize],
    index: Option<&UnitIndex>,
) -> Vec<CompletionItem> {
    let section_name = section_name_of(parsed, entry).unwrap_or("");
    let Some(directive) = find_directive(&entry.key, Some(section_name)) else {
        return Vec::new();
    };
    let value_kind = value_kind_for(directive);
    let ctx = value_token_context(text, entry, offset);
    let (token_start, token_end, prefix) = match &ctx {
        Some(ctx) => (ctx.start, ctx.end, ctx.prefix.as_str()),
        None => (offset, offset, ""),
    };
    let replace = if prefix.is_empty() {
        range_at(text, starts, offset, offset)
    } else {
        range_at(text, starts, token_start, token_end)
    };

    // Specifier completion after `%` in any value.
    if let Some(percent) = prefix.rfind('%') {
        let escaped = percent > 0 && prefix.as_bytes()[percent - 1] == b'%';
        if !escaped {
            let spec_prefix = &prefix[percent + 1..];
            if spec_prefix.chars().all(|c| c.is_ascii_alphanumeric()) {
                let replace = range_at(
                    text,
                    starts,
                    token_start + percent,
                    token_start + prefix.len(),
                );
                let needle = format!("%{spec_prefix}");
                let mut items = Vec::new();
                for spec in directives::SPECIFIERS {
                    let label = format!("%{}", spec.code);
                    if !label.starts_with(&needle) {
                        continue;
                    }
                    let mut item = CompletionItem::new(&label, CompletionKind::Constant);
                    item.detail = Some(spec.name.to_string());
                    item.documentation = Some(specifier_markdown(spec));
                    item.replace = Some(replace);
                    item.sort_text = Some(label.clone());
                    items.push(item);
                }
                if !items.is_empty() {
                    return items;
                }
            }
        }
    }

    let mut items = Vec::new();
    match value_kind {
        ValueKind::Enum(choices) | ValueKind::EnumPrefix(choices) => {
            for choice in choices {
                if !prefix.is_empty()
                    && !choice
                        .to_ascii_lowercase()
                        .starts_with(&prefix.to_ascii_lowercase())
                {
                    continue;
                }
                let mut item = CompletionItem::new(choice, CompletionKind::EnumMember);
                item.detail = Some(format!("value for {}", entry.key));
                item.documentation = Some(directive_markdown(
                    directive,
                    Some(section_name),
                    value_kind,
                ));
                item.replace = Some(replace);
                items.push(item);
            }
        }
        ValueKind::Boolean => {
            for choice in BOOLEAN_VALUES {
                if !prefix.is_empty()
                    && !choice
                        .to_ascii_lowercase()
                        .starts_with(&prefix.to_ascii_lowercase())
                {
                    continue;
                }
                let mut item = CompletionItem::new(choice, CompletionKind::Value);
                item.detail = Some("boolean".into());
                item.documentation = Some(directive_markdown(
                    directive,
                    Some(section_name),
                    value_kind,
                ));
                item.replace = Some(replace);
                items.push(item);
            }
        }
        ValueKind::UnitList
        | ValueKind::TargetList
        | ValueKind::UnitName
        | ValueKind::AliasList => {
            let filter = match value_kind {
                ValueKind::TargetList => Some(UnitType::Target),
                _ if entry.key == "Service" => Some(UnitType::Service),
                _ if entry.key == "Slice" => Some(UnitType::Slice),
                _ => None,
            };
            let mut seen: HashSet<String> = HashSet::new();
            let mut local: Vec<(String, String)> = index
                .map(|index| index.completion_names(filter))
                .unwrap_or_default();
            local.sort_by(|a, b| a.0.cmp(&b.0));
            // The index was built for this project, so its root is the
            // project root; asking the host for it once per item would cost
            // a host round-trip for every unit shown.
            let root = index.map(|index| index.root.as_str());
            for (name, detail) in local {
                if !prefix.is_empty()
                    && !name
                        .to_ascii_lowercase()
                        .starts_with(&prefix.to_ascii_lowercase())
                {
                    continue;
                }
                if !seen.insert(name.clone()) {
                    continue;
                }
                let mut item = CompletionItem::new(&name, CompletionKind::Unit);
                item.detail = Some(detail);
                item.documentation = Some(unit_markdown(index, root, &name));
                item.replace = Some(replace);
                item.sort_text = Some(format!("0{name}"));
                items.push(item);
            }
            let common: Vec<&units::CommonUnit> = match filter {
                Some(kind) => common_units_of_type(kind),
                None => COMMON_UNITS.iter().collect(),
            };
            for unit in common {
                if !prefix.is_empty()
                    && !unit
                        .name
                        .to_ascii_lowercase()
                        .starts_with(&prefix.to_ascii_lowercase())
                {
                    continue;
                }
                if !seen.insert(unit.name.to_string()) {
                    continue;
                }
                let mut item = CompletionItem::new(unit.name, CompletionKind::Unit);
                item.detail = Some(unit.summary.to_string());
                item.documentation = Some(common_unit_markdown(unit));
                item.replace = Some(replace);
                item.sort_text = Some(format!("1{}", unit.name));
                items.push(item);
            }
        }
        _ => {}
    }
    items.truncate(300);
    items
}

impl LanguageFeatures for SystemdPlugin {
    fn document_links(&mut self, doc: &Document) -> Vec<DocumentLink> {
        if !is_relevant(&doc.path, &doc.language) {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(&doc.text);
        let starts = util::line_starts(&doc.text);
        let project = host::project_of(&doc.path);
        if let Some(project) = &project {
            self.ensure_cache_for_provider(project);
        }
        let index = self.cache.as_ref().map(|cache| &cache.index);
        let mut out = Vec::new();

        // Unit references.
        for reference in unit_references(&parsed) {
            if let Some(unit) = index.and_then(|index| index.find(&reference.name)) {
                out.push(DocumentLink {
                    range: range_at(&doc.text, &starts, reference.start, reference.end),
                    target: unit.path.clone(),
                });
                if out.len() >= 2000 {
                    return out;
                }
            }
        }

        // File path references and command paths.
        if let (Some(project), Some(index)) = (&project, index) {
            for entry in &parsed.entries {
                let section = section_name_of(&parsed, entry);
                let kind = value_kind_of_directive(&entry.key, section);
                if !matches!(
                    kind,
                    ValueKind::Path | ValueKind::PathList | ValueKind::Command
                ) {
                    continue;
                }
                for token in entry.tokens() {
                    let raw = if kind == ValueKind::Command && token.logical_start == 0 {
                        match command_path_token(&token.text) {
                            Some(value) => value,
                            None => continue,
                        }
                    } else {
                        util::strip_quotes(&token.text).to_string()
                    };
                    if let Some(target) = resolve_project_path(project, &index.root, &raw) {
                        out.push(DocumentLink {
                            range: range_at(&doc.text, &starts, token.raw_start, token.raw_end),
                            target,
                        });
                        if out.len() >= 2000 {
                            return out;
                        }
                    }
                }
            }
        }

        // HTTP(S) links in Documentation=.
        for entry in &parsed.entries {
            if entry.key != "Documentation" {
                continue;
            }
            for token in entry.tokens() {
                let raw = util::strip_quotes(&token.text);
                if raw.starts_with("http://") || raw.starts_with("https://") {
                    out.push(DocumentLink {
                        range: range_at(&doc.text, &starts, token.raw_start, token.raw_end),
                        target: raw.to_string(),
                    });
                    if out.len() >= 2000 {
                        return out;
                    }
                }
            }
        }
        out
    }

    fn document_highlights(&mut self, doc: &Document, at: Position) -> Vec<FeatureHighlight> {
        if !is_relevant(&doc.path, &doc.language) {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(&doc.text);
        let starts = util::line_starts(&doc.text);
        let offset = util::offset(&doc.text, &starts, at);
        let mut out = Vec::new();

        if let Some(entry) = parsed.entry_at_key(offset) {
            for other in parsed.entries.iter().filter(|other| other.key == entry.key) {
                out.push(FeatureHighlight {
                    range: range_at(&doc.text, &starts, other.key_start, other.key_end),
                    kind: "write".into(),
                });
            }
            return out;
        }
        if let Some(section) = parsed.section_header_at(offset) {
            for other in parsed
                .sections
                .iter()
                .filter(|other| other.name == section.name)
            {
                out.push(FeatureHighlight {
                    range: range_at(&doc.text, &starts, other.name_start, other.name_end),
                    kind: "write".into(),
                });
            }
            return out;
        }
        if let Some(entry) = parsed.entry_at_value(offset) {
            if unit_reference_directive(&entry.key)
                && let Some(token) = entry.token_at(offset)
            {
                let name = util::strip_quotes(&token.text);
                for reference in unit_references(&parsed) {
                    if reference.name == name {
                        out.push(FeatureHighlight {
                            range: range_at(&doc.text, &starts, reference.start, reference.end),
                            kind: "read".into(),
                        });
                    }
                }
                return out;
            }
            if let Some(part) = entry
                .value_parts
                .iter()
                .find(|part| part.raw_start <= offset && offset <= part.raw_end)
            {
                let raw = &doc.text[part.raw_start..part.raw_end];
                for token in specifier_tokens(raw) {
                    let start = part.raw_start + token.start;
                    let end = part.raw_start + token.end;
                    if start <= offset && offset <= end {
                        for other_part in &entry.value_parts {
                            let other_raw = &doc.text[other_part.raw_start..other_part.raw_end];
                            for other in specifier_tokens(other_raw) {
                                if other.code == token.code {
                                    out.push(FeatureHighlight {
                                        range: range_at(
                                            &doc.text,
                                            &starts,
                                            other_part.raw_start + other.start,
                                            other_part.raw_start + other.end,
                                        ),
                                        kind: "read".into(),
                                    });
                                }
                            }
                        }
                        return out;
                    }
                }
            }
        }
        out
    }

    fn folding(&mut self, doc: &Document) -> Vec<FoldRange> {
        if !is_relevant(&doc.path, &doc.language) {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(&doc.text);
        parsed
            .sections
            .iter()
            .filter(|section| section.end_line > section.line)
            .map(|section| FoldRange {
                start_line: section.line as u32,
                end_line: section.end_line as u32,
                kind: "region".into(),
            })
            .collect()
    }

    fn document_symbols(&mut self, doc: &Document) -> Vec<DocumentSymbol> {
        if !is_relevant(&doc.path, &doc.language) {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(&doc.text);
        let starts = util::line_starts(&doc.text);
        let mut out: Vec<DocumentSymbol> = Vec::new();
        for section in &parsed.sections {
            if out.len() >= 2000 {
                break;
            }
            let (header_start, header_end) = line_bounds(&doc.text, &starts, section.line);
            let (_end_line_start, end_line_end) = line_bounds(&doc.text, &starts, section.end_line);
            let _ = header_start;
            let section_index = out.len() as u32;
            let detail = section_info(&section.name, effective_file_kind(&doc.path).as_str())
                .map(|info| directives::man_label(info.man).to_string())
                .unwrap_or_default();
            out.push(DocumentSymbol {
                name: section.name.clone(),
                detail,
                kind: "namespace".into(),
                range: range_at(
                    &doc.text,
                    &starts,
                    header_start,
                    end_line_end.max(header_end),
                ),
                selection_range: range_at(&doc.text, &starts, section.name_start, section.name_end),
                parent: None,
            });
            for entry_index in &section.entries {
                if out.len() >= 2000 {
                    break;
                }
                let Some(entry) = parsed.entries.get(*entry_index) else {
                    continue;
                };
                let (entry_start, entry_end) = line_bounds(&doc.text, &starts, entry.line);
                let (last_start, last_end) = line_bounds(&doc.text, &starts, entry.end_line);
                let _ = (entry_start, last_start);
                out.push(DocumentSymbol {
                    name: entry.key.clone(),
                    detail: truncate(&entry.value, 120),
                    kind: "property".into(),
                    range: range_at(&doc.text, &starts, entry_start, last_end.max(entry_end)),
                    selection_range: range_at(&doc.text, &starts, entry.key_start, entry.key_end),
                    parent: Some(section_index),
                });
            }
        }
        out
    }
}

impl DocumentIndexer for SystemdPlugin {
    fn index(&mut self, doc: &IndexDocument) -> Edges {
        let mut edges = Edges::default();
        if !is_systemd_path(&doc.path) {
            return edges;
        }
        let parsed = ParsedUnit::parse(&doc.text);
        let starts = util::line_starts(&doc.text);
        if !matches!(effective_file_kind(&doc.path), FileKind::Unit(_)) {
            return edges;
        }
        const MAX_EDGES: usize = 4096;
        if let Some(name) = unit_name_from_path(&doc.path)
            && edges.definitions.len() < MAX_EDGES
        {
            edges.definitions.push(Anchor {
                key: format!("systemd:unit:{name}"),
                range: default_range(),
            });
        }
        for alias in unit_aliases(&parsed) {
            if edges.definitions.len() >= MAX_EDGES {
                break;
            }
            edges.definitions.push(Anchor {
                key: format!("systemd:unit:{}", alias.name),
                range: range_at(&doc.text, &starts, alias.start, alias.end),
            });
        }
        let remaining = MAX_EDGES.saturating_sub(edges.definitions.len());
        for reference in unit_references(&parsed).into_iter().take(remaining) {
            edges.references.push(Anchor {
                key: format!("systemd:unit:{}", reference.name),
                range: range_at(&doc.text, &starts, reference.start, reference.end),
            });
        }
        edges
    }
}

impl DiagnosticsProvider for SystemdPlugin {
    fn diagnostics(&mut self, doc: &Document) -> Vec<Diagnostic> {
        if !is_relevant(&doc.path, &doc.language) {
            return Vec::new();
        }
        let unknown_directives =
            host::setting_bool("systemd.diagnostics.unknownDirectives").unwrap_or(true);
        validate::analyze(&doc.text, &doc.path, unknown_directives)
    }
}

impl HoverProvider for SystemdPlugin {
    fn hover(&mut self, doc: &Document, at: Position) -> Option<Hover> {
        if !is_relevant(&doc.path, &doc.language) {
            return None;
        }
        let parsed = ParsedUnit::parse(&doc.text);
        let starts = util::line_starts(&doc.text);
        let offset = util::offset(&doc.text, &starts, at);
        let kind = effective_file_kind(&doc.path);
        let project = host::project_of(&doc.path);
        if let Some(project) = &project {
            self.ensure_cache_for_provider(project);
        }
        let index = self.cache.as_ref().map(|cache| &cache.index);

        if let Some(section) = parsed.section_header_at(offset) {
            if let Some(info) = section_info(&section.name, kind.as_str()) {
                return Some(Hover::new(section_markdown(info)).range(range_at(
                    &doc.text,
                    &starts,
                    section.name_start,
                    section.name_end,
                )));
            }
            let hint = directives::similar_section(&section.name, kind.as_str())
                .map(|s| format!(" Did you mean `[{s}]`?"))
                .unwrap_or_default();
            return Some(
                Hover::new(format!(
                    "### `[{}]`\n\nUnknown systemd section.{hint}",
                    section.name
                ))
                .range(range_at(
                    &doc.text,
                    &starts,
                    section.name_start,
                    section.name_end,
                )),
            );
        }

        if let Some(entry) = parsed.entry_at_key(offset) {
            let section = section_name_of(&parsed, entry);
            if let Some(directive) = find_directive(&entry.key, section) {
                let kind = value_kind_for(directive);
                let markdown = directive_markdown(directive, section, kind);
                return Some(Hover::new(markdown).range(range_at(
                    &doc.text,
                    &starts,
                    entry.key_start,
                    entry.key_end,
                )));
            }
            let hint = similar_directive(&entry.key)
                .map(|s| format!(" Did you mean `{s}`?"))
                .unwrap_or_default();
            return Some(
                Hover::new(format!(
                    "### `{}=`\n\nUnknown systemd directive.{hint}",
                    entry.key
                ))
                .range(range_at(
                    &doc.text,
                    &starts,
                    entry.key_start,
                    entry.key_end,
                )),
            );
        }

        if let Some(entry) = parsed.entry_at_value(offset) {
            let section = section_name_of(&parsed, entry);
            // Same keys the validator exempts: a `%20` in a `Documentation=`
            // URL is not a specifier.
            if specifiers_expanded_in(&entry.key)
                && let Some(part) = entry
                    .value_parts
                    .iter()
                    .find(|part| part.raw_start <= offset && offset <= part.raw_end)
            {
                let raw = &doc.text[part.raw_start..part.raw_end];
                for token in specifier_tokens(raw) {
                    let start = part.raw_start + token.start;
                    let end = part.raw_start + token.end;
                    if start <= offset && offset <= end {
                        let markdown = if token.valid {
                            let code = if token.code == '%' { '%' } else { token.code };
                            specifier_info(code)
                                .map(specifier_markdown)
                                .unwrap_or_default()
                        } else {
                            let shown = &doc.text[start..end];
                            format!(
                                "### `{shown}`\n\nUnknown systemd specifier. Write `%%` for a literal percent sign.\n\n[systemd.unit(5) — Specifiers]({}/systemd.unit.html#Specifiers)\n",
                                directives::DOCS_BASE
                            )
                        };
                        return Some(
                            Hover::new(markdown).range(range_at(&doc.text, &starts, start, end)),
                        );
                    }
                }
            }
            if unit_reference_directive(&entry.key)
                && let Some(token) = entry.token_at(offset)
            {
                let markdown = unit_markdown(
                    index,
                    project.as_ref().and_then(|p| p.root().ok()).as_deref(),
                    &token.text,
                );
                return Some(Hover::new(markdown).range(range_at(
                    &doc.text,
                    &starts,
                    token.raw_start,
                    token.raw_end,
                )));
            }
            if let (Some(project), Some(index)) = (&project, index)
                && let Some((path, start, end)) =
                    path_reference_at(project, &index.root, &parsed, entry, offset)
            {
                let markdown = format!(
                    "### `{}`\n\nProject path.\n\n`{}`\n",
                    util::display_path(&index.root, &path),
                    path
                );
                return Some(Hover::new(markdown).range(range_at(&doc.text, &starts, start, end)));
            }
            if let Some(directive) = find_directive(&entry.key, section) {
                let value_kind = value_kind_for(directive);
                let mut markdown = directive_markdown(directive, section, value_kind);
                markdown.push_str(&format!("\n**Current value:** `{}`\n", entry.value.trim()));
                return Some(Hover::new(markdown).range(range_at(
                    &doc.text,
                    &starts,
                    entry.value_range().0,
                    entry.value_range().1,
                )));
            }
        }
        None
    }
}

impl SemanticTokens for SystemdPlugin {
    fn semantic_tokens(&mut self, doc: &Document) -> Vec<SemanticToken> {
        if !is_relevant(&doc.path, &doc.language) {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(&doc.text);
        let starts = util::line_starts(&doc.text);
        let jinja = if is_template_path(&doc.path) {
            jinja_spans(&doc.text)
        } else {
            Vec::new()
        };
        let in_jinja = |start: usize, end: usize| {
            jinja
                .iter()
                .any(|(span_start, span_end)| start < *span_end && *span_start < end)
        };
        // (start, end, kind, modifiers, priority)
        let mut raw: Vec<(usize, usize, TokenKind, Vec<TokenModifier>, u8)> = Vec::new();

        // Comments (full-line only in systemd syntax).
        for line in 0..parsed.line_count {
            let (start, end) = line_bounds(&doc.text, &starts, line);
            let text = &doc.text[start..end];
            let trimmed = text.trim_start();
            if trimmed.starts_with('#') || trimmed.starts_with(';') {
                let leading = text.len() - trimmed.len();
                raw.push((start + leading, end, TokenKind::Comment, vec![], 2));
            }
        }

        for section in &parsed.sections {
            if let Some(open) = doc.text[section.start..section.end].find('[') {
                raw.push((
                    section.start + open,
                    section.start + open + 1,
                    TokenKind::Operator,
                    vec![],
                    2,
                ));
            }
            raw.push((
                section.name_start,
                section.name_end,
                TokenKind::Namespace,
                vec![],
                3,
            ));
            if section.end > section.start
                && doc.text.as_bytes().get(section.end - 1) == Some(&b']')
            {
                raw.push((section.end - 1, section.end, TokenKind::Operator, vec![], 2));
            }
        }

        for entry in &parsed.entries {
            raw.push((
                entry.key_start,
                entry.key_end,
                TokenKind::Property,
                vec![],
                3,
            ));
            if entry.equals < doc.text.len() {
                raw.push((
                    entry.equals,
                    entry.equals + 1,
                    TokenKind::Operator,
                    vec![],
                    2,
                ));
            }
            let section = section_name_of(&parsed, entry);
            let directive = find_directive(&entry.key, section);
            let value_kind = directive.map(value_kind_for).unwrap_or(ValueKind::String);

            // Specifiers anywhere in the value.
            let mut spec_ranges: Vec<(usize, usize)> = Vec::new();
            for part in &entry.value_parts {
                let raw_part = &doc.text[part.raw_start..part.raw_end];
                for token in specifier_tokens(raw_part) {
                    let start = part.raw_start + token.start;
                    let end = part.raw_start + token.end;
                    if in_jinja(start, end) {
                        continue;
                    }
                    spec_ranges.push((start, end));
                    raw.push((start, end, TokenKind::Macro, vec![], 4));
                }
            }
            for token in entry.tokens() {
                if in_jinja(token.raw_start, token.raw_end) {
                    continue;
                }
                let overlaps_spec = spec_ranges
                    .iter()
                    .any(|(start, end)| token.raw_start < *end && *start < token.raw_end);
                if overlaps_spec {
                    continue;
                }
                let text = util::strip_quotes(&token.text);
                let kind = match value_kind {
                    ValueKind::Boolean => {
                        if BOOLEAN_VALUES.contains(&text.to_ascii_lowercase().as_str()) {
                            TokenKind::Keyword
                        } else {
                            TokenKind::String
                        }
                    }
                    ValueKind::Enum(choices) | ValueKind::EnumPrefix(choices) => {
                        let head = text.split_once(':').map(|(h, _)| h).unwrap_or(text);
                        if choices.contains(&head) {
                            TokenKind::EnumMember
                        } else {
                            TokenKind::String
                        }
                    }
                    ValueKind::TimeSpan
                    | ValueKind::ByteSize
                    | ValueKind::Percent
                    | ValueKind::Umask
                    | ValueKind::Integer
                    | ValueKind::Signal => {
                        if text
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_digit() || c == '+' || c == '-')
                        {
                            TokenKind::Number
                        } else {
                            TokenKind::String
                        }
                    }
                    ValueKind::UnitList
                    | ValueKind::TargetList
                    | ValueKind::UnitName
                    | ValueKind::AliasList => TokenKind::Class,
                    _ => TokenKind::String,
                };
                raw.push((token.raw_start, token.raw_end, kind, vec![], 1));
            }
        }

        raw.sort_by_key(|(start, end, _, _, priority)| {
            (*start, *end, std::cmp::Reverse(*priority))
        });
        let mut kept: Vec<(usize, usize, TokenKind, Vec<TokenModifier>)> = Vec::new();
        let mut last_end = 0usize;
        for (start, end, kind, modifiers, _) in raw {
            if end <= start || start < last_end {
                continue;
            }
            if kept.len() >= 6000 {
                break;
            }
            last_end = end;
            kept.push((start, end, kind, modifiers));
        }
        kept.into_iter()
            .map(|(start, end, kind, modifiers)| {
                let mut token = SemanticToken::new(range_at(&doc.text, &starts, start, end), kind);
                for modifier in modifiers {
                    token = token.modifier(modifier);
                }
                token
            })
            .collect()
    }
}

impl SearchProvider for SystemdPlugin {
    fn search(
        &mut self,
        category: &str,
        query: &str,
        limit: u32,
        ctx: &Invocation,
    ) -> Result<SearchPage, Error> {
        let query = query.trim().to_ascii_lowercase();
        let mut items = Vec::new();
        match category {
            "systemd-units" => {
                // One plugin instance serves every window. Only the index
                // built for the invoking project may be shown: when the
                // window has no project, or indexing it fails, the cached
                // index may belong to a different project.
                let index = ctx
                    .project()
                    .and_then(|project| self.ensure_cache(&project, false).ok())
                    .and_then(|_| self.cache.as_ref().map(|cache| &cache.index));
                if let Some(index) = index {
                    let mut units: Vec<_> = index.units.iter().collect();
                    units.sort_by(|a, b| a.name.cmp(&b.name));
                    for unit in units {
                        let haystack = format!(
                            "{} {} {} {}",
                            unit.name,
                            unit.description.as_deref().unwrap_or(""),
                            unit.path,
                            unit.kind.map(|k| k.type_name()).unwrap_or("")
                        )
                        .to_ascii_lowercase();
                        if !query.is_empty() && !haystack.contains(&query) {
                            continue;
                        }
                        items.push(SearchItem {
                            id: format!("unit:{}", unit.name),
                            title: unit.name.clone(),
                            description: Some(unit.detail(&index.root)),
                            target: SearchTarget::Location(Location {
                                path: unit.path.clone(),
                                range: default_range(),
                            }),
                        });
                    }
                }
            }
            "systemd-directives" => {
                let mut seen: HashSet<&'static str> = HashSet::new();
                for directive in directives_data::DIRECTIVES {
                    if !seen.insert(directive.name) {
                        continue;
                    }
                    let haystack = format!(
                        "{} {} {} {}",
                        directive.name,
                        directive.summary,
                        directive.man,
                        directive.sections.join(" ")
                    )
                    .to_ascii_lowercase();
                    if !query.is_empty() && !haystack.contains(&query) {
                        continue;
                    }
                    items.push(SearchItem {
                        id: format!("directive:{}", directive.name),
                        title: format!("{}=", directive.name),
                        description: Some(truncate(directive.summary, 140)),
                        target: SearchTarget::Command {
                            id: "systemd.docs".into(),
                            arg: Some(directive.name.to_string()),
                        },
                    });
                }
            }
            "systemd-commands" => {
                for (id, title) in COMMANDS {
                    if !query.is_empty()
                        && !title.to_ascii_lowercase().contains(&query)
                        && !id.to_ascii_lowercase().contains(&query)
                    {
                        continue;
                    }
                    items.push(SearchItem {
                        id: format!("command:{id}"),
                        title: (*title).to_string(),
                        description: Some((*id).to_string()),
                        target: SearchTarget::Command {
                            id: (*id).to_string(),
                            arg: None,
                        },
                    });
                }
            }
            _ => return Ok(SearchPage::default()),
        }
        let has_more = items.len() > limit as usize;
        items.truncate(limit as usize);
        Ok(SearchPage { items, has_more })
    }
}

impl RunAnything for SystemdPlugin {
    fn suggest(&mut self, _project: &str, prefix: &str, text: &str) -> Vec<RunAnythingItem> {
        let tail = if let Some(rest) = text.strip_prefix(prefix) {
            rest.trim_start().to_ascii_lowercase()
        } else if prefix.starts_with(text) {
            String::new()
        } else {
            return Vec::new();
        };
        let options = [
            (
                "verify",
                "Verify systemd units with systemd-analyze or systemd-lsp",
            ),
            ("structure", "Show the systemd project structure"),
            ("dependencies", "Show systemd unit dependencies"),
            ("docs", "Show directive, section or specifier documentation"),
            ("open", "Open a systemd unit file"),
            ("refresh", "Rebuild the systemd unit index"),
        ];
        options
            .iter()
            .filter(|(command, _)| command.starts_with(&tail))
            .map(|(command, detail)| {
                let needs_arg = matches!(*command, "docs" | "open");
                let line = if needs_arg {
                    format!("systemd {command} ")
                } else {
                    format!("systemd {command}")
                };
                RunAnythingItem {
                    label: format!("systemd {command}"),
                    detail: Some((*detail).to_string()),
                    line: Some(line),
                }
            })
            .collect()
    }

    fn run(&mut self, project: &str, prefix: &str, line: &str) -> bool {
        let rest = line.strip_prefix(prefix).unwrap_or(line).trim();
        let Some(project) = host::invoking_project().or_else(|| host::project_of(project)) else {
            return false;
        };
        let active_path = || -> Option<String> {
            let editors = host::open_editors().ok()?;
            editors
                .iter()
                .find(|editor| editor.active)
                .or_else(|| editors.first())
                .map(|editor| editor.path.clone())
        };
        let result: Result<(), Error> = match rest {
            "verify" => self.verify_project(&project, None).map(|_| ()),
            "structure" => self.ensure_cache(&project, true).and_then(|_| {
                let index = self
                    .cache
                    .as_ref()
                    .map(|cache| &cache.index)
                    .ok_or_else(|| Error::Failed("index unavailable".into()))?;
                let tree = structure::render_structure(index);
                let _ = host::output_clear(DOC_CHANNEL_STRUCTURE);
                let _ = host::output_append(DOC_CHANNEL_STRUCTURE, &tree);
                let _ = host::output_reveal(DOC_CHANNEL_STRUCTURE);
                Ok(())
            }),
            "refresh" => self.ensure_cache(&project, true),
            "dependencies" => {
                let focus = self.focus_unit_name(&project, active_path());
                self.ensure_cache(&project, false).and_then(|_| {
                    let report = {
                        let index = self
                            .cache
                            .as_ref()
                            .map(|cache| &cache.index)
                            .ok_or_else(|| Error::Failed("index unavailable".into()))?;
                        structure::render_dependencies(index, focus.as_deref())
                    };
                    let _ = host::output_clear(DOC_CHANNEL_DEPENDENCIES);
                    let _ = host::output_append(DOC_CHANNEL_DEPENDENCIES, &report);
                    let _ = host::output_reveal(DOC_CHANNEL_DEPENDENCIES);
                    Ok(())
                })
            }
            rest if rest == "docs" || rest.starts_with("docs ") => {
                let query = rest.strip_prefix("docs").unwrap_or("").trim();
                if query.is_empty() {
                    return false;
                }
                self.show_docs(query).map(|_| ())
            }
            rest if rest == "open" || rest.starts_with("open ") => {
                let query = rest.strip_prefix("open").unwrap_or("").trim();
                if query.is_empty() {
                    return false;
                }
                self.open_unit(&project, query).map(|_| ())
            }
            _ => return false,
        };
        if let Err(error) = result {
            host::notify(
                openidea_plugin::NotificationLevel::Error,
                "systemd",
                &error.to_string(),
            );
        }
        true
    }
}

impl SyntaxProvider for SystemdPlugin {
    fn highlights(&mut self, language: &str, text: &str) -> Vec<Token> {
        if language != "systemd-unit" && language != "systemd-network" {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(text);
        let starts = util::line_starts(text);
        let mut tokens = Vec::new();
        for line in 0..parsed.line_count {
            let (start, end) = line_bounds(text, &starts, line);
            let line_text = &text[start..end];
            let trimmed = line_text.trim_start();
            if trimmed.starts_with('#') || trimmed.starts_with(';') {
                let leading = line_text.len() - trimmed.len();
                tokens.push(Token {
                    range: start + leading..end,
                    kind: Highlight::Comment,
                });
            }
        }
        for section in &parsed.sections {
            if let Some(open) = text[section.start..section.end].find('[') {
                tokens.push(Token {
                    range: section.start + open..section.start + open + 1,
                    kind: Highlight::Operator,
                });
            }
            tokens.push(Token {
                range: section.name_start..section.name_end,
                kind: Highlight::Namespace,
            });
            if section.end > section.start && text.as_bytes().get(section.end - 1) == Some(&b']') {
                tokens.push(Token {
                    range: section.end - 1..section.end,
                    kind: Highlight::Operator,
                });
            }
        }
        for entry in &parsed.entries {
            tokens.push(Token {
                range: entry.key_start..entry.key_end,
                kind: Highlight::Property,
            });
            if entry.equals < text.len() {
                tokens.push(Token {
                    range: entry.equals..entry.equals + 1,
                    kind: Highlight::Operator,
                });
            }
            for part in &entry.value_parts {
                let raw = &text[part.raw_start..part.raw_end];
                let mut cursor = 0usize;
                for spec in specifier_tokens(raw) {
                    if spec.start > cursor {
                        tokens.push(Token {
                            range: part.raw_start + cursor..part.raw_start + spec.start,
                            kind: Highlight::String,
                        });
                    }
                    tokens.push(Token {
                        range: part.raw_start + spec.start..part.raw_start + spec.end,
                        kind: Highlight::Macro,
                    });
                    cursor = spec.end;
                }
                if cursor < raw.len() {
                    tokens.push(Token {
                        range: part.raw_start + cursor..part.raw_start + raw.len(),
                        kind: Highlight::String,
                    });
                }
            }
        }
        tokens.sort_by_key(|token| token.range.start);
        let mut kept: Vec<Token> = Vec::new();
        let mut last_end = 0usize;
        for token in tokens {
            if token.range.end <= token.range.start || token.range.start < last_end {
                continue;
            }
            if kept.len() >= 6000 {
                break;
            }
            last_end = token.range.end;
            kept.push(token);
        }
        kept
    }

    fn outline(&mut self, language: &str, text: &str) -> Vec<Symbol> {
        if language != "systemd-unit" && language != "systemd-network" {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(text);
        let starts = util::line_starts(text);
        let file_kind = outline_file_kind(language, &parsed);
        let mut out: Vec<Symbol> = Vec::new();
        for section in &parsed.sections {
            if out.len() >= 2000 {
                break;
            }
            let (header_start, header_end) = line_bounds(text, &starts, section.line);
            let (_, end_line_end) = line_bounds(text, &starts, section.end_line);
            let section_index = out.len();
            let detail = section_info(&section.name, file_kind)
                .map(|info| directives::man_label(info.man).to_string())
                .or_else(|| Some("section".into()));
            out.push(Symbol {
                name: section.name.clone(),
                detail,
                kind: SymbolKind::Namespace,
                range: header_start..end_line_end.max(header_end),
                name_range: section.name_start..section.name_end,
                parent: None,
            });
            for entry_index in &section.entries {
                if out.len() >= 2000 {
                    break;
                }
                let Some(entry) = parsed.entries.get(*entry_index) else {
                    continue;
                };
                let (entry_start, entry_end) = line_bounds(text, &starts, entry.line);
                let (_, last_end) = line_bounds(text, &starts, entry.end_line);
                out.push(Symbol {
                    name: entry.key.clone(),
                    detail: Some(truncate(&entry.value, 120)),
                    kind: SymbolKind::Property,
                    range: entry_start..last_end.max(entry_end),
                    name_range: entry.key_start..entry.key_end,
                    parent: Some(section_index),
                });
            }
        }
        out
    }

    fn folding(&mut self, language: &str, text: &str) -> Vec<Fold> {
        if language != "systemd-unit" && language != "systemd-network" {
            return Vec::new();
        }
        let parsed = ParsedUnit::parse(text);
        parsed
            .sections
            .iter()
            .filter(|section| section.end_line > section.line)
            .map(|section| Fold {
                start_line: section.line as u32,
                end_line: section.end_line as u32,
                kind: FoldKind::Region,
            })
            .collect()
    }
}

register_plugin!(
    SystemdPlugin,
    providers,
    language_features,
    indexing,
    diagnostics,
    hover,
    semantic_tokens,
    search,
    run_anything,
    syntax
);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    fn editor(text: &str) -> Document {
        Document {
            path: "/p/demo.service".into(),
            language: "ini".into(),
            version: 1,
            text: text.into(),
        }
    }

    fn position_of(text: &str, needle: &str) -> Position {
        let offset = text.find(needle).expect("needle in text") + needle.len() / 2;
        let starts = util::line_starts(text);
        let line = util::line_of(&starts, offset);
        Position::new(line as u32, (offset - starts[line]) as u32)
    }

    #[test]
    fn parses_and_analyzes_units() {
        let mock = MockHost::install();
        mock.add_project("/p");
        mock.add_file(
            "/p/demo.service",
            "[Unit]\nDescription=Demo\nAfter=db.service\n[Service]\nExecStart=/bin/true\n",
        );
        mock.add_file(
            "/p/db.service",
            "[Unit]\nDescription=Database\n[Service]\nExecStart=/bin/true\n",
        );
        mock.open_editor(
            "/p/demo.service",
            "ini",
            "[Unit]\nDescription=Demo\nAfter=db.service\n[Service]\nExecStart=/bin/true\n",
            &[],
        );
        let mut plugin = SystemdPlugin::default();
        let doc =
            editor("[Unit]\nDescription=Demo\nAfter=db.service\n[Service]\nExecStart=/bin/true\n");
        let locations =
            Providers::definition(&mut plugin, &doc, position_of(&doc.text, "db.service"));
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0].path, "/p/db.service");
    }

    #[test]
    fn diagnostics_flag_invalid_values_but_not_valid_files() {
        let mock = MockHost::install();
        mock.add_project("/p");
        let text = "[Unit]\nDescription=Demo\n[Service]\nType=bogus\nExecStart=/bin/true\n";
        mock.open_editor("/p/demo.service", "ini", text, &[]);
        let mut plugin = SystemdPlugin::default();
        mock.refresh_diagnostics(&mut plugin);
        let diagnostics = mock.provider_diagnostics();
        assert_eq!(diagnostics["/p/demo.service"].len(), 1);
        assert!(diagnostics["/p/demo.service"][0].message.contains("bogus"));
    }

    #[test]
    fn completion_offers_sections_directives_values_and_units() {
        let mock = MockHost::install();
        mock.add_project("/p");
        mock.add_file(
            "/p/db.service",
            "[Unit]\nDescription=Database\n[Service]\nExecStart=/bin/true\n",
        );
        let mut plugin = SystemdPlugin::default();
        let section_doc = editor("[Se");
        let items = Providers::completion(&mut plugin, &section_doc, Position::new(0, 3), None);
        assert!(items.iter().any(|item| item.label == "Service"));
        let key_doc = editor("[Service]\nExec");
        let items = Providers::completion(&mut plugin, &key_doc, Position::new(1, 4), None);
        assert!(items.iter().any(|item| item.label == "ExecStart"));
        let value_doc = editor("[Service]\nType=si");
        let items = Providers::completion(&mut plugin, &value_doc, Position::new(1, 7), None);
        assert!(items.iter().any(|item| item.label == "simple"));
        let unit_doc = editor("[Unit]\nAfter=db");
        let items = Providers::completion(&mut plugin, &unit_doc, Position::new(1, 8), None);
        assert!(items.iter().any(|item| item.label == "db.service"));
        let spec_doc = editor("[Service]\nExecStart=/bin/echo %");
        let items = Providers::completion(&mut plugin, &spec_doc, Position::new(1, 23), None);
        assert!(items.iter().any(|item| item.label == "%i"));
    }

    #[test]
    fn hover_documents_directives_sections_specifiers_and_units() {
        let mock = MockHost::install();
        mock.add_project("/p");
        mock.add_file(
            "/p/db.service",
            "[Unit]\nDescription=Database\n[Service]\nExecStart=/bin/true\n",
        );
        let mut plugin = SystemdPlugin::default();
        let text =
            "[Unit]\nDescription=Demo\nAfter=db.service\n[Service]\nExecStart=/bin/echo %i\n";
        let doc = editor(text);
        let hover =
            HoverProvider::hover(&mut plugin, &doc, position_of(text, "ExecStart")).unwrap();
        assert!(hover.markdown.contains("Commands that are executed"));
        let hover = HoverProvider::hover(&mut plugin, &doc, position_of(text, "Unit")).unwrap();
        assert!(hover.markdown.contains("Generic unit settings"));
        let hover = HoverProvider::hover(&mut plugin, &doc, position_of(text, "%i")).unwrap();
        assert!(hover.markdown.contains("Instance name"));
        let hover =
            HoverProvider::hover(&mut plugin, &doc, position_of(text, "db.service")).unwrap();
        assert!(hover.markdown.contains("Database"));
    }

    #[test]
    fn hover_does_not_report_url_percent_escapes_as_unknown_specifiers() {
        let mock = MockHost::install();
        mock.add_project("/p");
        let mut plugin = SystemdPlugin::default();
        // The validator skips specifier checks for these keys; hover must not
        // claim that a URL percent-escape or calendar expression is a bad
        // specifier.
        let text = "[Unit]\nDocumentation=https://example.com/a%20b\n";
        let doc = editor(text);
        let hover = HoverProvider::hover(&mut plugin, &doc, position_of(text, "%20"))
            .expect("directive hover");
        assert!(hover.markdown.contains("Documentation="));
        assert!(!hover.markdown.contains("Unknown systemd specifier"));
        // Real specifiers elsewhere keep their documentation.
        let text = "[Service]\nExecStart=/bin/echo %i\n";
        let doc = editor(text);
        let hover = HoverProvider::hover(&mut plugin, &doc, position_of(text, "%i")).unwrap();
        assert!(hover.markdown.contains("Instance name"));
    }

    #[test]
    fn semantic_tokens_cover_sections_keys_values_and_specifiers() {
        let mock = MockHost::install();
        mock.add_project("/p");
        let mut plugin = SystemdPlugin::default();
        let text = "[Service]\nType=simple\nExecStart=/bin/echo %i\n";
        let doc = editor(text);
        let tokens = SemanticTokens::semantic_tokens(&mut plugin, &doc);
        let starts = util::line_starts(text);
        let kind_of = |needle: &str| {
            tokens.iter().find_map(|token| {
                let start = util::offset(text, &starts, token.range.start);
                let end = util::offset(text, &starts, token.range.end);
                (&text[start..end] == needle).then_some(token.kind)
            })
        };
        assert_eq!(kind_of("Service"), Some(TokenKind::Namespace));
        assert_eq!(kind_of("Type"), Some(TokenKind::Property));
        assert_eq!(kind_of("simple"), Some(TokenKind::EnumMember));
        assert_eq!(kind_of("%i"), Some(TokenKind::Macro));
    }

    #[test]
    fn structure_and_dependencies_commands_work() {
        let mock = MockHost::install();
        mock.add_project("/p");
        mock.set_project_root(Some("/p"));
        mock.add_file(
            "/p/db.service",
            "[Unit]\nDescription=Database\n[Service]\nExecStart=/bin/true\n[Install]\nWantedBy=multi-user.target\n",
        );
        mock.add_file(
            "/p/app.service",
            "[Unit]\nDescription=App\nRequires=db.service\nAfter=db.service\n[Service]\nExecStart=/bin/true\n",
        );
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        let result = plugin
            .run_command("systemd.structure", &ctx, None)
            .unwrap()
            .unwrap();
        assert!(result.contains("service"));
        let report = plugin
            .run_command("systemd.dependencies", &ctx, Some("app.service"))
            .unwrap()
            .unwrap();
        assert!(report.contains("app.service"));
        let refreshed = plugin
            .run_command("systemd.refresh-index", &ctx, None)
            .unwrap()
            .unwrap();
        assert!(refreshed.contains("unit(s)"));
        let opened = plugin
            .run_command("systemd.open-unit", &ctx, Some("db.service"))
            .unwrap()
            .unwrap();
        assert_eq!(opened, "/p/db.service");
        let docs = plugin
            .run_command("systemd.docs", &ctx, Some("ExecStart"))
            .unwrap()
            .unwrap();
        assert!(docs.contains("ExecStart"));
    }

    #[test]
    fn verify_publishes_diagnostics_from_systemd_analyze() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "process:systemd-analyze",
        ]);
        mock.add_project("/p");
        mock.set_project_root(Some("/p"));
        mock.add_file("/p/demo.service", "[Service]\nExecStart=/bin/true\n");
        mock.on_process("systemd-analyze", |args, _| {
            assert!(args.iter().any(|arg| arg == "verify"));
            Ok(openidea_plugin::ProcessOutput {
                status: Some(1),
                stdout: String::new(),
                stderr: "demo.service:1: Unknown key name 'Foo' in section 'Service', ignoring.\n"
                    .into(),
            })
        });
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        let summary = plugin
            .run_command("systemd.verify", &ctx, None)
            .unwrap()
            .unwrap();
        assert!(summary.contains("1 issue"));
        let published = mock.diagnostics();
        assert_eq!(published["/p/demo.service"].len(), 1);
        assert_eq!(
            published["/p/demo.service"][0].source.as_deref(),
            Some("systemd-analyze")
        );
        assert!(
            mock.terminals()
                .iter()
                .any(|t| t.program == "systemd-analyze" && t.args.iter().any(|a| a == "verify"))
        );
    }

    #[test]
    fn verify_falls_back_to_systemd_lsp_when_analyze_is_unavailable() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "process:systemd-lsp",
        ]);
        mock.add_project("/p");
        mock.set_project_root(Some("/p"));
        mock.add_file(
            "/p/demo.service",
            "[Service]\nExecStart=/bin/true\nFoo=bar\n",
        );
        mock.on_process("systemd-lsp", |args, _| {
            assert!(!args.iter().any(|arg| arg == "verify"));
            assert!(args.iter().any(|arg| arg.ends_with("/demo.service")));
            Ok(openidea_plugin::ProcessOutput {
                status: Some(0),
                stdout: "/p/demo.service:\n  /p/demo.service:3:1: warning: Unknown directive 'Foo' in [Service] section\n\n\u{26a0} Found 1 warning(s) in 1 file(s) out of 1 total\n"
                    .into(),
                stderr: String::new(),
            })
        });
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        let summary = plugin
            .run_command("systemd.verify", &ctx, None)
            .unwrap()
            .unwrap();
        assert!(summary.contains("systemd-lsp"));
        assert!(summary.contains("1 issue"));
        let published = mock.diagnostics();
        assert_eq!(published["/p/demo.service"].len(), 1);
        assert_eq!(
            published["/p/demo.service"][0].source.as_deref(),
            Some("systemd-lsp")
        );
        assert_eq!(
            published["/p/demo.service"][0].message,
            "Unknown directive 'Foo' in [Service] section"
        );
    }

    #[test]
    fn verify_tools_only_use_declared_program_names() {
        let tools = verify_tools("systemd-analyze");
        assert_eq!(
            tools.iter().map(|t| t.program.as_str()).collect::<Vec<_>>(),
            vec!["systemd-analyze", "systemd-lsp"]
        );
        let tools = verify_tools("systemd-lsp");
        assert_eq!(
            tools.iter().map(|t| t.program.as_str()).collect::<Vec<_>>(),
            vec!["systemd-lsp"]
        );
        assert_eq!(tools[0].kind, VerifyKind::Lsp);
        for configured in [
            "",
            "my-verify",
            "/opt/homebrew/bin/systemd-lsp",
            "/usr/bin/systemd-analyze",
        ] {
            let tools = verify_tools(configured);
            assert_eq!(
                tools.iter().map(|t| t.program.as_str()).collect::<Vec<_>>(),
                vec!["systemd-analyze", "systemd-lsp"],
                "unexpected tools for {configured:?}"
            );
        }
    }

    #[test]
    fn search_and_run_anything_find_units_directives_and_commands() {
        let mock = MockHost::install();
        mock.add_project("/p");
        mock.set_project_root(Some("/p"));
        mock.add_file(
            "/p/db.service",
            "[Unit]\nDescription=Database\n[Service]\nExecStart=/bin/true\n",
        );
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        let page = plugin.search("systemd-units", "db", 10, &ctx).unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].title, "db.service");
        let page = plugin
            .search("systemd-directives", "ExecStart", 10, &ctx)
            .unwrap();
        assert!(page.items.iter().any(|item| item.title == "ExecStart="));
        let page = plugin
            .search("systemd-commands", "verify", 10, &ctx)
            .unwrap();
        assert_eq!(page.items.len(), 1);
        let suggestions = mock.run_anything_suggest(&mut plugin, "systemd", "systemd st");
        assert!(
            suggestions
                .iter()
                .any(|item| item.label == "systemd structure")
        );
    }

    #[test]
    fn search_only_serves_units_of_the_invoking_project() {
        let mock = MockHost::install();
        mock.add_project("/a");
        mock.set_project_root(Some("/a"));
        mock.add_file("/a/app.service", "[Service]\nExecStart=/bin/true\n");
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        let page = plugin.search("systemd-units", "", 10, &ctx).unwrap();
        assert_eq!(page.items.len(), 1);
        // The same plugin instance serves every window: a window without a
        // project must not be shown the units of the project indexed before.
        mock.set_project_root(None);
        let ctx = mock.invocation();
        let page = plugin.search("systemd-units", "", 10, &ctx).unwrap();
        assert!(
            page.items.is_empty(),
            "stale units served: {:?}",
            page.items
        );
    }

    #[test]
    fn syntax_provider_highlights_and_outlines_plugin_languages() {
        let mut plugin = SystemdPlugin::default();
        let text = "[Unit]\nDescription=Demo\n[Service]\nExecStart=/bin/true\n";
        let tokens = plugin.highlights("systemd-unit", text);
        assert!(tokens.iter().any(|t| t.kind == Highlight::Namespace));
        assert!(tokens.iter().any(|t| t.kind == Highlight::Property));
        let outline = plugin.outline("systemd-unit", text);
        assert!(outline.iter().any(|s| s.name == "Unit"));
        assert!(
            outline
                .iter()
                .any(|s| s.name == "ExecStart" && s.parent.is_some())
        );
        let folds = SyntaxProvider::folding(&mut plugin, "systemd-unit", text);
        assert_eq!(folds.len(), 2);
    }

    #[test]
    fn document_links_and_symbols_cover_unit_references_and_paths() {
        let mock = MockHost::install();
        mock.add_project("/p");
        mock.add_file("/p/db.service", "[Service]\nExecStart=/bin/true\n");
        mock.add_file("/p/env.conf", "FOO=bar\n");
        let mut plugin = SystemdPlugin::default();
        let text = "[Unit]\nAfter=db.service\n[Service]\nEnvironmentFile=/p/env.conf\nExecStart=/bin/true\n";
        let doc = editor(text);
        let links = LanguageFeatures::document_links(&mut plugin, &doc);
        assert!(links.iter().any(|link| link.target == "/p/db.service"));
        assert!(links.iter().any(|link| link.target == "/p/env.conf"));
        let symbols = LanguageFeatures::document_symbols(&mut plugin, &doc);
        assert!(symbols.iter().any(|symbol| symbol.name == "Unit"));
        assert!(
            symbols
                .iter()
                .any(|symbol| symbol.name == "After" && symbol.parent.is_some())
        );
        let highlights = LanguageFeatures::document_highlights(
            &mut plugin,
            &doc,
            position_of(text, "db.service"),
        );
        assert!(!highlights.is_empty());
    }

    #[test]
    fn jinja_templates_get_systemd_highlighting_and_clean_diagnostics() {
        let mock = MockHost::install();
        mock.add_project("/p");
        let text = "[Unit]\nDescription=\"Forgejo Runner\"\nDocumentation=https://forgejo.org/docs/latest/admin/actions/\nAfter=docker.service\n\n[Service]\nEnvironment=\"SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt\"\nExecStart={{ runner_bin }} daemon -c {{ runner_config }}\nRestart=on-failure\nTimeoutSec=0\n\n[Install]\nWantedBy=multi-user.target\n";
        let doc = Document {
            path: "/p/roles/runner/templates/etc_systemd_system_forgejo-runner.service.j2".into(),
            language: "jinja".into(),
            version: 1,
            text: text.into(),
        };
        let mut plugin = SystemdPlugin::default();
        assert!(DiagnosticsProvider::diagnostics(&mut plugin, &doc).is_empty());
        let tokens = SemanticTokens::semantic_tokens(&mut plugin, &doc);
        let starts = util::line_starts(text);
        let kind_of = |needle: &str| {
            tokens.iter().find_map(|token| {
                let start = util::offset(text, &starts, token.range.start);
                let end = util::offset(text, &starts, token.range.end);
                (&text[start..end] == needle).then_some(token.kind)
            })
        };
        assert_eq!(kind_of("Service"), Some(TokenKind::Namespace));
        assert_eq!(kind_of("Description"), Some(TokenKind::Property));
        assert_eq!(kind_of("on-failure"), Some(TokenKind::EnumMember));
        assert_eq!(kind_of("runner_bin"), None);
        let injected = Document {
            language: "ini".into(),
            ..doc
        };
        assert!(SemanticTokens::semantic_tokens(&mut plugin, &injected).is_empty());
        assert!(DiagnosticsProvider::diagnostics(&mut plugin, &injected).is_empty());
    }

    #[test]
    fn document_indexer_indexes_unit_definitions_aliases_and_references() {
        let mock = MockHost::install();
        mock.add_project("/p");
        let mut plugin = SystemdPlugin::default();
        let doc = IndexDocument {
            path: "/p/app.service".into(),
            text: "[Unit]\nAfter=db.service\n[Install]\nAlias=demo.service\n".into(),
            symbols: Vec::new(),
        };
        let edges = plugin.index(&doc);
        assert!(
            edges
                .definitions
                .iter()
                .any(|a| a.key == "systemd:unit:app.service")
        );
        assert!(
            edges
                .definitions
                .iter()
                .any(|a| a.key == "systemd:unit:demo.service")
        );
        assert!(
            edges
                .references
                .iter()
                .any(|a| a.key == "systemd:unit:db.service")
        );
    }

    #[test]
    fn unit_completion_documents_project_units_from_the_index_root() {
        let mock = MockHost::install();
        mock.add_project("/p");
        mock.add_file(
            "/p/units/db.service",
            "[Unit]\nDescription=Database\n[Service]\nExecStart=/bin/true\n",
        );
        let mut plugin = SystemdPlugin::default();
        let doc = editor("[Unit]\nAfter=");
        let items = Providers::completion(&mut plugin, &doc, Position::new(1, 6), None);
        let db = items
            .iter()
            .find(|item| item.label == "db.service")
            .expect("project unit offered");
        let documentation = db.documentation.clone().unwrap_or_default();
        assert!(
            documentation.contains("`units/db.service`"),
            "documentation should show the path relative to the project root: {documentation}"
        );
    }

    #[test]
    fn completion_only_offers_directives_valid_for_the_file_kind() {
        let mock = MockHost::install();
        mock.add_project("/p");
        let mut plugin = SystemdPlugin::default();
        let link_section = |path: &str| Document {
            path: path.into(),
            language: "systemd-network".into(),
            version: 1,
            text: "[Link]\n".into(),
        };
        // `[Link]` is shared by .network and .link files with different keys;
        // completion must agree with the validator, which rejects
        // `Description=` in a .network file and `ActivationPolicy=` in a .link
        // file as `directive-wrong-section`.
        let items = Providers::completion(
            &mut plugin,
            &link_section("/p/10-eth.network"),
            Position::new(1, 0),
            None,
        );
        assert!(items.iter().any(|item| item.label == "ActivationPolicy"));
        assert!(
            !items.iter().any(|item| item.label == "Description"),
            "link-only Description= offered in a .network file"
        );
        let items = Providers::completion(
            &mut plugin,
            &link_section("/p/10-eth.link"),
            Position::new(1, 0),
            None,
        );
        assert!(items.iter().any(|item| item.label == "Description"));
        assert!(
            !items.iter().any(|item| item.label == "ActivationPolicy"),
            "network-only ActivationPolicy= offered in a .link file"
        );
        // Typed prefixes on a new line and before an existing `=` are
        // narrowed the same way.
        for (text, column) in [
            ("[Link]\nDesc".to_string(), 4),
            ("[Link]\nDesc=".to_string(), 4),
        ] {
            let items = Providers::completion(
                &mut plugin,
                &Document {
                    text,
                    ..link_section("/p/10-eth.network")
                },
                Position::new(1, column),
                None,
            );
            assert!(
                items.is_empty(),
                "link-only Description= offered in a .network file"
            );
        }
    }

    #[test]
    fn completion_handles_cursor_inside_leading_whitespace() {
        let mock = MockHost::install();
        mock.add_project("/p");
        let mut plugin = SystemdPlugin::default();
        for column in [0, 1] {
            let doc = editor("[Service]\n  Type=simple");
            let items = Providers::completion(&mut plugin, &doc, Position::new(1, column), None);
            assert!(
                items.iter().any(|item| item.label == "Type"),
                "missing directive completion at column {column}"
            );

            let doc = editor("[Service]\n  ");
            let items = Providers::completion(&mut plugin, &doc, Position::new(1, column), None);
            assert!(
                items.iter().any(|item| item.label == "ExecStart"),
                "missing new-line completion at column {column}"
            );
        }
    }

    #[test]
    fn verify_errors_when_tool_fails_without_stderr_or_parsed_issues() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "process:systemd-analyze",
        ]);
        mock.add_project("/p");
        mock.set_project_root(Some("/p"));
        mock.add_file("/p/demo.service", "[Service]\nExecStart=/bin/true\n");
        mock.on_process("systemd-analyze", |_, _| {
            Ok(openidea_plugin::ProcessOutput {
                status: Some(1),
                stdout: String::new(),
                stderr: String::new(),
            })
        });
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        let error = plugin
            .run_command("systemd.verify", &ctx, None)
            .expect_err("nonzero exit without output must be an error");
        assert!(matches!(error, Error::Failed(_)));
        assert!(error.to_string().contains("systemd-analyze"));
    }

    #[test]
    fn verify_rejects_dropins_templates_and_non_unit_targets() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "process:systemd-analyze",
        ]);
        mock.add_project("/p");
        mock.set_project_root(Some("/p"));
        mock.add_file("/p/demo.service.d/10-x.conf", "[Service]\nType=simple\n");
        mock.add_file("/p/eth.network", "[Match]\nName=eth0\n");
        mock.add_file("/p/app.service.j2", "[Service]\nExecStart=/bin/true\n");
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        for target in [
            "/p/demo.service.d/10-x.conf",
            "/p/eth.network",
            "/p/app.service.j2",
        ] {
            mock.select_paths(&[target]);
            let error = plugin
                .run_command("systemd.verify", &ctx, None)
                .expect_err("non-unit verify target must be rejected");
            assert!(matches!(error, Error::Invalid(_)), "{target}: {error:?}");
        }
    }

    #[test]
    fn verify_passes_all_indexed_units() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "process:systemd-analyze",
        ]);
        mock.add_project("/p");
        mock.set_project_root(Some("/p"));
        for index in 0..101 {
            mock.add_file(
                &format!("/p/u{index}.service"),
                "[Service]\nExecStart=/bin/true\n",
            );
        }
        mock.on_process("systemd-analyze", |args, _| {
            assert_eq!(args.len(), 102, "expected verify plus 101 unit paths");
            Ok(openidea_plugin::ProcessOutput {
                status: Some(0),
                stdout: String::new(),
                stderr: String::new(),
            })
        });
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        let summary = plugin
            .run_command("systemd.verify", &ctx, None)
            .unwrap()
            .unwrap();
        assert!(summary.contains("found no issues"));
    }

    #[test]
    fn deactivate_clears_published_verify_diagnostics() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "process:systemd-analyze",
        ]);
        mock.add_project("/p");
        mock.set_project_root(Some("/p"));
        mock.add_file("/p/demo.service", "[Service]\nExecStart=/bin/true\n");
        mock.on_process("systemd-analyze", |_, _| {
            Ok(openidea_plugin::ProcessOutput {
                status: Some(1),
                stdout: String::new(),
                stderr: "demo.service:1: Unknown key name 'Foo' in section 'Service', ignoring.\n"
                    .into(),
            })
        });
        let mut plugin = SystemdPlugin::default();
        let ctx = mock.invocation();
        plugin
            .run_command("systemd.verify", &ctx, None)
            .unwrap()
            .unwrap();
        assert_eq!(mock.diagnostics()["/p/demo.service"].len(), 1);
        Plugin::deactivate(&mut plugin);
        assert!(!mock.diagnostics().contains_key("/p/demo.service"));
    }

    #[test]
    fn document_indexer_skips_network_aliases_and_caps_total_edges() {
        let mock = MockHost::install();
        mock.add_project("/p");
        let mut plugin = SystemdPlugin::default();
        let network = IndexDocument {
            path: "/p/eth.network".into(),
            text: "[Match]\nName=eth0\n[Link]\nAlias=demo.service\n".into(),
            symbols: Vec::new(),
        };
        let edges = plugin.index(&network);
        assert!(edges.definitions.is_empty());
        assert!(edges.references.is_empty());

        let mut text = String::from("[Unit]\n");
        for index in 0..5000 {
            text.push_str(&format!("After=u{index}.service\n"));
        }
        text.push_str("[Install]\n");
        for index in 0..10 {
            text.push_str(&format!("Alias=a{index}.service\n"));
        }
        let unit = IndexDocument {
            path: "/p/app.service".into(),
            text,
            symbols: Vec::new(),
        };
        let edges = plugin.index(&unit);
        assert_eq!(edges.definitions.len(), 11);
        assert_eq!(edges.references.len(), 4085);
        assert!(edges.definitions.len() + edges.references.len() <= 4096);
    }

    #[test]
    fn outline_uses_network_file_kind_for_section_details() {
        let mut plugin = SystemdPlugin::default();
        let netdev = plugin.outline(
            "systemd-network",
            "[NetDev]\nName=br0\n[Match]\nDriver=bridge\n",
        );
        assert_eq!(
            netdev
                .iter()
                .find(|symbol| symbol.name == "NetDev")
                .and_then(|symbol| symbol.detail.as_deref()),
            Some("systemd.netdev(5)")
        );

        let link = plugin.outline(
            "systemd-network",
            "[Match]\nOriginalName=en*\n[Link]\nNamePolicy=keep\n",
        );
        assert_eq!(
            link.iter()
                .find(|symbol| symbol.name == "Link")
                .and_then(|symbol| symbol.detail.as_deref()),
            Some("systemd.link(5)")
        );

        let network = plugin.outline(
            "systemd-network",
            "[Match]\nName=eth0\n[Network]\nDHCP=yes\n",
        );
        assert_eq!(
            network
                .iter()
                .find(|symbol| symbol.name == "Network")
                .and_then(|symbol| symbol.detail.as_deref()),
            Some("systemd.network(5)")
        );
    }
}
