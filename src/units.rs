//! Unit file detection and the project-wide unit index.

use std::collections::{HashMap, HashSet};

use openidea_plugin::Error;
use openidea_plugin::host::{self, Project};

use crate::directives::{ValueKind, find_directive, value_kind_for};
use crate::parser::ParsedUnit;
use crate::util;

pub const UNIT_EXTENSIONS: &[&str] = &[
    "service",
    "socket",
    "timer",
    "mount",
    "automount",
    "swap",
    "path",
    "slice",
    "target",
    "device",
    "scope",
];

pub const NETWORK_EXTENSIONS: &[&str] = &["network", "link", "netdev"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitType {
    Service,
    Socket,
    Timer,
    Mount,
    Automount,
    Swap,
    Path,
    Slice,
    Target,
    Device,
    Scope,
}

impl UnitType {
    pub fn type_name(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Socket => "socket",
            Self::Timer => "timer",
            Self::Mount => "mount",
            Self::Automount => "automount",
            Self::Swap => "swap",
            Self::Path => "path",
            Self::Slice => "slice",
            Self::Target => "target",
            Self::Device => "device",
            Self::Scope => "scope",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Service => "Service unit",
            Self::Socket => "Socket unit",
            Self::Timer => "Timer unit",
            Self::Mount => "Mount unit",
            Self::Automount => "Automount unit",
            Self::Swap => "Swap unit",
            Self::Path => "Path unit",
            Self::Slice => "Slice unit",
            Self::Target => "Target unit",
            Self::Device => "Device unit",
            Self::Scope => "Scope unit",
        }
    }

    pub fn man(self) -> &'static str {
        match self {
            Self::Service => "systemd.service",
            Self::Socket => "systemd.socket",
            Self::Timer => "systemd.timer",
            Self::Mount => "systemd.mount",
            Self::Automount => "systemd.automount",
            Self::Swap => "systemd.swap",
            Self::Path => "systemd.path",
            Self::Slice => "systemd.slice",
            Self::Target => "systemd.target",
            Self::Device => "systemd.device",
            Self::Scope => "systemd.scope",
        }
    }

    pub fn section(self) -> &'static str {
        match self {
            Self::Service => "Service",
            Self::Socket => "Socket",
            Self::Timer => "Timer",
            Self::Mount => "Mount",
            Self::Automount => "Automount",
            Self::Swap => "Swap",
            Self::Path => "Path",
            Self::Slice => "Slice",
            Self::Target => "Target",
            Self::Device => "Device",
            Self::Scope => "Scope",
        }
    }

    pub fn from_suffix(suffix: &str) -> Option<Self> {
        let suffix = suffix.trim_start_matches('.').to_ascii_lowercase();
        match suffix.as_str() {
            "service" => Some(Self::Service),
            "socket" => Some(Self::Socket),
            "timer" => Some(Self::Timer),
            "mount" => Some(Self::Mount),
            "automount" => Some(Self::Automount),
            "swap" => Some(Self::Swap),
            "path" => Some(Self::Path),
            "slice" => Some(Self::Slice),
            "target" => Some(Self::Target),
            "device" => Some(Self::Device),
            "scope" => Some(Self::Scope),
            _ => None,
        }
    }

    pub fn from_filename(name: &str) -> Option<Self> {
        let base = strip_template_suffix(name);
        let lower = base.to_ascii_lowercase();
        Self::from_suffix(lower.rsplit_once('.')?.1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Unit(Option<UnitType>),
    Network,
    Link,
    NetDev,
    Unknown,
}

impl FileKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unit(_) => "unit",
            Self::Network => "network",
            Self::Link => "link",
            Self::NetDev => "netdev",
            Self::Unknown => "unknown",
        }
    }
}

pub fn is_systemd_language(language: &str) -> bool {
    language.eq_ignore_ascii_case("systemd-unit")
        || language.eq_ignore_ascii_case("systemd-network")
}

pub fn is_jinja_language(language: &str) -> bool {
    language.eq_ignore_ascii_case("jinja")
        || language.eq_ignore_ascii_case("jinja2")
        || language.eq_ignore_ascii_case("j2")
}

/// Strips a Jinja/Ansible template suffix from a file name, if present.
pub fn strip_template_suffix(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for suffix in [".jinja2", ".jinja", ".j2"] {
        if lower.ends_with(suffix) {
            return &name[..name.len() - suffix.len()];
        }
    }
    name
}

pub fn is_template_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    let name = normalized.rsplit('/').next().unwrap_or(&normalized);
    strip_template_suffix(name).len() != name.len()
}

/// Whether a path is a systemd unit, drop-in or network configuration file.
pub fn is_systemd_path(path: &str) -> bool {
    !is_template_path(path) && file_kind(path) != FileKind::Unknown
}

/// Whether a path is a Jinja template of a systemd unit, drop-in or network file.
pub fn is_systemd_template_path(path: &str) -> bool {
    is_template_path(path) && file_kind(path) != FileKind::Unknown
}

/// Whether this document should be handled by the plugin's providers.
pub fn is_relevant(path: &str, language: &str) -> bool {
    if is_template_path(path) {
        // The host calls providers both for the outer Jinja document and for
        // the virtual document of an injected underlying language. Answer on
        // the outer document only, so diagnostics and completion are not
        // duplicated; the path tells us whether the template is systemd's.
        // Injected `systemd-unit`/`systemd-network` virtual documents for a
        // template path must not answer here.
        return is_systemd_template_path(path) && is_jinja_language(language);
    }
    is_systemd_path(path) || is_systemd_language(language)
}

/// The `.d` drop-in directory target (`foo.service` for `foo.service.d/10.conf`
/// or `service` for `service.d/10.conf`).
pub fn drop_in_parent(path: &str) -> Option<String> {
    let normalized = path.replace('\\', "/");
    let mut parts = normalized.rsplit('/');
    let _file = parts.next()?;
    let parent = parts.next()?;
    let target = parent.strip_suffix(".d")?;
    if target.is_empty() {
        return None;
    }
    let lower = target.to_ascii_lowercase();
    if UnitType::from_filename(target).is_some()
        || UnitType::from_suffix(target).is_some()
        || matches!(lower.as_str(), "network" | "link" | "netdev")
        || lower.ends_with(".network")
        || lower.ends_with(".link")
        || lower.ends_with(".netdev")
    {
        Some(target.to_string())
    } else {
        None
    }
}

pub fn file_kind(path: &str) -> FileKind {
    let normalized = path.replace('\\', "/");
    let raw_name = normalized.rsplit('/').next().unwrap_or(&normalized);
    let file_name = strip_template_suffix(raw_name);
    let lower = file_name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    if let Some(unit_type) = UnitType::from_suffix(ext) {
        return FileKind::Unit(Some(unit_type));
    }
    match ext {
        "network" => return FileKind::Network,
        "link" => return FileKind::Link,
        "netdev" => return FileKind::NetDev,
        "conf" => {
            if let Some(target) = drop_in_parent(&normalized) {
                if let Some(unit_type) = UnitType::from_filename(&target) {
                    return FileKind::Unit(Some(unit_type));
                }
                if let Some(unit_type) = UnitType::from_suffix(&target) {
                    return FileKind::Unit(Some(unit_type));
                }
                let lower = target.to_ascii_lowercase();
                return if lower == "network" || lower.ends_with(".network") {
                    FileKind::Network
                } else if lower == "link" || lower.ends_with(".link") {
                    FileKind::Link
                } else if lower == "netdev" || lower.ends_with(".netdev") {
                    FileKind::NetDev
                } else {
                    FileKind::Unknown
                };
            }
            return FileKind::Unknown;
        }
        _ => {}
    }
    FileKind::Unknown
}

/// The unit name a top-level unit file defines, if any.
pub fn unit_name_from_path(path: &str) -> Option<String> {
    let normalized = path.replace('\\', "/");
    let name = normalized.rsplit('/').next()?;
    UnitType::from_filename(name)?;
    Some(strip_template_suffix(name).to_string())
}

pub fn unit_reference_directive(name: &str) -> bool {
    matches!(
        name,
        "After"
            | "Before"
            | "Requires"
            | "Requisite"
            | "Wants"
            | "BindsTo"
            | "PartOf"
            | "Upholds"
            | "Conflicts"
            | "OnFailure"
            | "OnSuccess"
            | "PropagatesReloadTo"
            | "PropagatesStopTo"
            | "ReloadPropagatedFrom"
            | "StopPropagatedFrom"
            | "JoinsNamespaceOf"
            | "Also"
            | "WantedBy"
            | "RequiredBy"
            | "UpheldBy"
            | "Unit"
            | "Service"
            | "Slice"
            | "Sockets"
            | "Triggers"
            | "TriggeredBy"
            | "Following"
            | "BoundBy"
            | "ConsistsOf"
            | "RequisiteOf"
            | "ConflictedBy"
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitRef {
    pub name: String,
    pub directive: String,
    pub section: String,
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AliasDef {
    pub name: String,
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

fn entry_section_name<'a>(parsed: &'a ParsedUnit, entry: &crate::parser::Entry) -> Option<&'a str> {
    entry
        .section
        .and_then(|index| parsed.sections.get(index))
        .map(|section| section.name.as_str())
}

pub fn unit_references(parsed: &ParsedUnit) -> Vec<UnitRef> {
    let mut out = Vec::new();
    for entry in &parsed.entries {
        if !unit_reference_directive(&entry.key) {
            continue;
        }
        let section = entry_section_name(parsed, entry)
            .unwrap_or_default()
            .to_string();
        for token in entry.tokens() {
            let name = util::strip_quotes(&token.text).to_string();
            if name.is_empty() {
                continue;
            }
            let (start, end) = token.content_range();
            out.push(UnitRef {
                name,
                directive: entry.key.clone(),
                section: section.clone(),
                line: token.line,
                start,
                end,
            });
        }
    }
    out
}

/// Unit aliases declared with `Alias=` in an `[Install]` section.
///
/// `[Link] Alias=` in `.network`/`.link` files names a network link, not a
/// systemd unit alias, so entries outside `[Install]` are ignored. The
/// returned ranges cover the alias name without surrounding quotes.
pub fn unit_aliases(parsed: &ParsedUnit) -> Vec<AliasDef> {
    let mut out = Vec::new();
    for entry in &parsed.entries {
        if entry.key != "Alias" {
            continue;
        }
        let in_install = entry_section_name(parsed, entry)
            .is_some_and(|section| section.eq_ignore_ascii_case("Install"));
        if !in_install {
            continue;
        }
        for token in entry.tokens() {
            let name = util::strip_quotes(&token.text).to_string();
            if !name.is_empty() {
                let (start, end) = token.content_range();
                out.push(AliasDef {
                    name,
                    line: token.line,
                    start,
                    end,
                });
            }
        }
    }
    out
}

pub fn unit_description(parsed: &ParsedUnit) -> Option<String> {
    parsed
        .entries
        .iter()
        .find(|entry| {
            entry.key == "Description"
                && entry
                    .section
                    .and_then(|index| parsed.sections.get(index))
                    .is_some_and(|section| section.name.eq_ignore_ascii_case("Unit"))
        })
        .map(|entry| entry.value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn unit_install_targets(parsed: &ParsedUnit) -> Vec<String> {
    let mut out = Vec::new();
    for entry in &parsed.entries {
        if !matches!(entry.key.as_str(), "WantedBy" | "RequiredBy" | "UpheldBy") {
            continue;
        }
        for token in entry.tokens() {
            let name = util::strip_quotes(&token.text).to_string();
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct UnitInfo {
    pub name: String,
    pub path: String,
    pub kind: Option<UnitType>,
    pub description: Option<String>,
    pub aliases: Vec<String>,
    pub install_targets: Vec<String>,
    pub refs: Vec<UnitRef>,
    pub drop_ins: Vec<String>,
}

impl UnitInfo {
    pub fn detail(&self, root: &str) -> String {
        let mut parts = Vec::new();
        if let Some(kind) = self.kind {
            parts.push(kind.label().to_string());
        }
        parts.push(util::display_path(root, &self.path));
        if let Some(description) = &self.description {
            parts.push(description.clone());
        }
        parts.join(" · ")
    }
}

#[derive(Clone, Debug)]
pub struct DropIn {
    pub path: String,
    pub target: String,
}

#[derive(Clone, Debug, Default)]
pub struct UnitIndex {
    pub root: String,
    pub units: Vec<UnitInfo>,
    pub by_name: HashMap<String, Vec<usize>>,
    pub aliases: HashMap<String, String>,
    pub drop_ins: Vec<DropIn>,
    pub network_files: Vec<String>,
    pub scanned_files: usize,
}

impl UnitIndex {
    pub fn build(project: &Project) -> Result<Self, Error> {
        let root = project.root()?;
        let max = host::setting_number("systemd.index.maxFiles")
            .unwrap_or(2000.0)
            .max(10.0) as usize;
        let mut index = UnitIndex {
            root: root.clone(),
            ..UnitIndex::default()
        };
        let mut paths: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut remaining = max;
        let mut push_paths = |found: Vec<String>, remaining: &mut usize| {
            for path in found {
                if *remaining == 0 {
                    break;
                }
                let normalized = util::normalize_path(&path);
                if seen.insert(normalized.clone()) {
                    paths.push(normalized);
                    *remaining -= 1;
                }
            }
        };
        for ext in UNIT_EXTENSIONS.iter().chain(NETWORK_EXTENSIONS) {
            if remaining == 0 {
                break;
            }
            if let Ok(found) = project.find_files(&format!("**/*.{ext}"), remaining as u32) {
                push_paths(found, &mut remaining);
            }
        }
        if remaining > 0
            && let Ok(found) = project.find_files("**/*.conf", remaining as u32)
        {
            push_paths(found, &mut remaining);
        }
        paths.sort();
        index.scanned_files = paths.len();

        for path in &paths {
            let kind = file_kind(path);
            if matches!(kind, FileKind::Network | FileKind::Link | FileKind::NetDev) {
                index.network_files.push(path.clone());
                continue;
            }
            if let Some(name) = unit_name_from_path(path) {
                let Ok(text) = project.read_file(path) else {
                    continue;
                };
                let parsed = ParsedUnit::parse(&text);
                let aliases: Vec<String> = unit_aliases(&parsed)
                    .into_iter()
                    .map(|alias| alias.name)
                    .collect();
                let info = UnitInfo {
                    name: name.clone(),
                    path: path.clone(),
                    kind: UnitType::from_filename(&name),
                    description: unit_description(&parsed),
                    aliases: aliases.clone(),
                    install_targets: unit_install_targets(&parsed),
                    refs: unit_references(&parsed),
                    drop_ins: Vec::new(),
                };
                let unit_index = index.units.len();
                index.units.push(info);
                index.by_name.entry(name).or_default().push(unit_index);
                for alias in aliases {
                    index
                        .aliases
                        .insert(alias, index.units[unit_index].name.clone());
                }
                continue;
            }
            if let Some(target) = drop_in_parent(path) {
                index.drop_ins.push(DropIn {
                    path: path.clone(),
                    target,
                });
            }
        }
        // Attach exact drop-ins after every unit has been collected so that
        // path sort order (for example `app.service.d` before `units/app.service`)
        // cannot cause a drop-in to be missed. Top-level `service.d` drop-ins
        // stay in the drop-in list for the structure view.
        for drop_in in &index.drop_ins {
            for unit in &mut index.units {
                if unit.name == drop_in.target {
                    unit.drop_ins.push(drop_in.path.clone());
                }
            }
        }
        Ok(index)
    }

    pub fn find(&self, name: &str) -> Option<&UnitInfo> {
        let name = util::strip_quotes(name);
        if let Some(indices) = self.by_name.get(name)
            && let Some(index) = indices.first()
        {
            return self.units.get(*index);
        }
        if let Some(canonical) = self.aliases.get(name)
            && let Some(indices) = self.by_name.get(canonical)
            && let Some(index) = indices.first()
        {
            return self.units.get(*index);
        }
        if let Some(at) = name.find('@')
            && let Some((_, suffix)) = name.rsplit_once('.')
        {
            let template = format!("{}@.{suffix}", &name[..at]);
            if template != name
                && let Some(indices) = self.by_name.get(&template)
                && let Some(index) = indices.first()
            {
                return self.units.get(*index);
            }
        }
        None
    }

    pub fn units_of_type(&self, kind: UnitType) -> Vec<&UnitInfo> {
        self.units
            .iter()
            .filter(|unit| unit.kind == Some(kind))
            .collect()
    }

    /// Unit names for completion: project units and aliases, optionally
    /// narrowed to a unit type.
    pub fn completion_names(&self, kind: Option<UnitType>) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for unit in &self.units {
            if let Some(kind) = kind
                && unit.kind != Some(kind)
            {
                continue;
            }
            if seen.insert(unit.name.clone()) {
                let detail = match &unit.description {
                    Some(description) => format!("{} · {description}", unit.path),
                    None => unit.path.clone(),
                };
                out.push((unit.name.clone(), detail));
            }
        }
        for (alias, canonical) in &self.aliases {
            if let Some(kind) = kind
                && self.find(canonical).and_then(|u| u.kind) != Some(kind)
            {
                continue;
            }
            if seen.insert(alias.clone()) {
                out.push((alias.clone(), format!("alias of {canonical}")));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Common system units for completion and hover
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct CommonUnit {
    pub name: &'static str,
    pub kind: UnitType,
    pub summary: &'static str,
}

pub static COMMON_UNITS: &[CommonUnit] = &[
    CommonUnit {
        name: "local-fs-pre.target",
        kind: UnitType::Target,
        summary: "Preparation before local file system mounts.",
    },
    CommonUnit {
        name: "local-fs.target",
        kind: UnitType::Target,
        summary: "All local file system mounts.",
    },
    CommonUnit {
        name: "remote-fs-pre.target",
        kind: UnitType::Target,
        summary: "Preparation before remote file system mounts.",
    },
    CommonUnit {
        name: "remote-fs.target",
        kind: UnitType::Target,
        summary: "All remote file system mounts.",
    },
    CommonUnit {
        name: "swap.target",
        kind: UnitType::Target,
        summary: "All swap devices.",
    },
    CommonUnit {
        name: "sysinit.target",
        kind: UnitType::Target,
        summary: "Early boot system initialization.",
    },
    CommonUnit {
        name: "basic.target",
        kind: UnitType::Target,
        summary: "Basic system initialization.",
    },
    CommonUnit {
        name: "multi-user.target",
        kind: UnitType::Target,
        summary: "Multi-user command line system.",
    },
    CommonUnit {
        name: "graphical.target",
        kind: UnitType::Target,
        summary: "Graphical login.",
    },
    CommonUnit {
        name: "default.target",
        kind: UnitType::Target,
        summary: "Default boot target (usually an alias).",
    },
    CommonUnit {
        name: "rescue.target",
        kind: UnitType::Target,
        summary: "Single-user rescue mode.",
    },
    CommonUnit {
        name: "emergency.target",
        kind: UnitType::Target,
        summary: "Emergency shell.",
    },
    CommonUnit {
        name: "reboot.target",
        kind: UnitType::Target,
        summary: "System reboot.",
    },
    CommonUnit {
        name: "poweroff.target",
        kind: UnitType::Target,
        summary: "System power off.",
    },
    CommonUnit {
        name: "halt.target",
        kind: UnitType::Target,
        summary: "System halt.",
    },
    CommonUnit {
        name: "shutdown.target",
        kind: UnitType::Target,
        summary: "Shutdown of all units.",
    },
    CommonUnit {
        name: "slices.target",
        kind: UnitType::Target,
        summary: "All slice units.",
    },
    CommonUnit {
        name: "sockets.target",
        kind: UnitType::Target,
        summary: "All socket units.",
    },
    CommonUnit {
        name: "timers.target",
        kind: UnitType::Target,
        summary: "All timer units.",
    },
    CommonUnit {
        name: "paths.target",
        kind: UnitType::Target,
        summary: "All path units.",
    },
    CommonUnit {
        name: "network.target",
        kind: UnitType::Target,
        summary: "Basic network configuration is available.",
    },
    CommonUnit {
        name: "network-online.target",
        kind: UnitType::Target,
        summary: "Network is online and usable.",
    },
    CommonUnit {
        name: "network-pre.target",
        kind: UnitType::Target,
        summary: "Before the network is configured.",
    },
    CommonUnit {
        name: "time-set.target",
        kind: UnitType::Target,
        summary: "System clock has been set.",
    },
    CommonUnit {
        name: "time-sync.target",
        kind: UnitType::Target,
        summary: "System clock has been synchronized.",
    },
    CommonUnit {
        name: "nss-lookup.target",
        kind: UnitType::Target,
        summary: "Host and user name resolution is available.",
    },
    CommonUnit {
        name: "rpcbind.target",
        kind: UnitType::Target,
        summary: "RPC port mapper is available.",
    },
    CommonUnit {
        name: "getty.target",
        kind: UnitType::Target,
        summary: "All getty login prompts.",
    },
    CommonUnit {
        name: "sound.target",
        kind: UnitType::Target,
        summary: "Sound devices are available.",
    },
    CommonUnit {
        name: "bluetooth.target",
        kind: UnitType::Target,
        summary: "Bluetooth devices are available.",
    },
    CommonUnit {
        name: "printer.target",
        kind: UnitType::Target,
        summary: "Printer devices are available.",
    },
    CommonUnit {
        name: "smartcard.target",
        kind: UnitType::Target,
        summary: "Smart card devices are available.",
    },
    CommonUnit {
        name: "cryptsetup.target",
        kind: UnitType::Target,
        summary: "Encrypted block devices are set up.",
    },
    CommonUnit {
        name: "integritysetup.target",
        kind: UnitType::Target,
        summary: "Integrity protected block devices are set up.",
    },
    CommonUnit {
        name: "veritysetup.target",
        kind: UnitType::Target,
        summary: "Verity protected block devices are set up.",
    },
    CommonUnit {
        name: "umount.target",
        kind: UnitType::Target,
        summary: "All file systems are unmounted.",
    },
    CommonUnit {
        name: "systemd-tmpfiles-setup.service",
        kind: UnitType::Service,
        summary: "Create temporary files and directories.",
    },
    CommonUnit {
        name: "systemd-tmpfiles-setup-dev.service",
        kind: UnitType::Service,
        summary: "Create static device nodes.",
    },
    CommonUnit {
        name: "systemd-journald.service",
        kind: UnitType::Service,
        summary: "Journal logging service.",
    },
    CommonUnit {
        name: "systemd-journald.socket",
        kind: UnitType::Socket,
        summary: "Journal logging sockets.",
    },
    CommonUnit {
        name: "systemd-udevd.service",
        kind: UnitType::Service,
        summary: "Device event manager.",
    },
    CommonUnit {
        name: "systemd-networkd.service",
        kind: UnitType::Service,
        summary: "Network configuration service.",
    },
    CommonUnit {
        name: "systemd-resolved.service",
        kind: UnitType::Service,
        summary: "Network name resolution service.",
    },
    CommonUnit {
        name: "systemd-timesyncd.service",
        kind: UnitType::Service,
        summary: "Network time synchronization service.",
    },
    CommonUnit {
        name: "systemd-logind.service",
        kind: UnitType::Service,
        summary: "Login manager.",
    },
    CommonUnit {
        name: "dbus.service",
        kind: UnitType::Service,
        summary: "D-Bus bus daemon.",
    },
    CommonUnit {
        name: "dbus.socket",
        kind: UnitType::Socket,
        summary: "D-Bus bus socket.",
    },
    CommonUnit {
        name: "system.slice",
        kind: UnitType::Slice,
        summary: "Root slice for system services.",
    },
    CommonUnit {
        name: "user.slice",
        kind: UnitType::Slice,
        summary: "Slice for user sessions.",
    },
    CommonUnit {
        name: "user@.service",
        kind: UnitType::Service,
        summary: "Per-user service manager template.",
    },
];

pub fn common_unit(name: &str) -> Option<&'static CommonUnit> {
    COMMON_UNITS.iter().find(|unit| unit.name == name)
}

pub fn common_units_of_type(kind: UnitType) -> Vec<&'static CommonUnit> {
    COMMON_UNITS
        .iter()
        .filter(|unit| unit.kind == kind)
        .collect()
}

pub fn value_kind_of_directive(name: &str, section: Option<&str>) -> ValueKind {
    find_directive(name, section)
        .map(value_kind_for)
        .unwrap_or(ValueKind::String)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_unit_and_drop_in_paths() {
        assert_eq!(
            file_kind("/p/app.service"),
            FileKind::Unit(Some(UnitType::Service))
        );
        assert_eq!(
            file_kind("/p/app.service.d/10-env.conf"),
            FileKind::Unit(Some(UnitType::Service))
        );
        assert_eq!(file_kind("/p/10-eth.network"), FileKind::Network);
        assert_eq!(file_kind("/p/php.conf"), FileKind::Unknown);
        assert!(is_systemd_path("/p/app.timer"));
        assert!(is_systemd_path("/p/app.service.d/override.conf"));
        assert!(!is_systemd_path("/p/app.conf"));
        assert_eq!(
            drop_in_parent("/p/foo.service.d/10-x.conf").as_deref(),
            Some("foo.service")
        );
    }

    #[test]
    fn extracts_references_aliases_and_description() {
        let text = "[Unit]\nDescription=Demo\nAfter=network.target db.service\n[Install]\nWantedBy=multi-user.target\nAlias=demo.service\n";
        let parsed = ParsedUnit::parse(text);
        let refs = unit_references(&parsed);
        let names: Vec<_> = refs.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["network.target", "db.service", "multi-user.target"]);
        assert_eq!(unit_description(&parsed).as_deref(), Some("Demo"));
        assert_eq!(unit_aliases(&parsed)[0].name, "demo.service");
        assert_eq!(unit_install_targets(&parsed), ["multi-user.target"]);
    }

    #[test]
    fn file_kind_uses_parent_directory_for_top_level_dropins() {
        assert_eq!(
            file_kind("/p/service.d/10-all.conf"),
            FileKind::Unit(Some(UnitType::Service))
        );
        assert_eq!(file_kind("/p/foo.network.d/10-x.conf"), FileKind::Network);
    }

    #[test]
    fn detects_jinja_templates_and_ignores_injected_virtual_documents() {
        assert_eq!(
            file_kind("/p/roles/app/templates/app.service.j2"),
            FileKind::Unit(Some(UnitType::Service))
        );
        assert_eq!(
            file_kind("/p/roles/net/templates/10-eth.network.jinja2"),
            FileKind::Network
        );
        assert_eq!(
            unit_name_from_path("/p/app.service.j2").as_deref(),
            Some("app.service")
        );
        assert!(is_template_path("/p/app.service.j2"));
        assert!(!is_systemd_path("/p/app.service.j2"));
        assert!(is_systemd_template_path("/p/app.service.j2"));
        assert!(is_relevant("/p/app.service.j2", "jinja"));
        assert!(!is_relevant("/p/app.service.j2", "ini"));
        assert!(!is_relevant("/p/site.yml.j2", "jinja"));
        assert!(is_relevant("/p/app.mount.j2", "jinja2"));
        assert!(is_relevant("/p/app.mount.j2", "j2"));
        assert!(!is_relevant("/p/app.mount.j2", "systemd-unit"));
        assert!(is_relevant("/p/10-eth.network.j2", "jinja"));
        assert!(!is_relevant("/p/10-eth.network.j2", "systemd-network"));
        assert!(!is_relevant("/p/app.service.j2", "systemd-unit"));
    }

    #[test]
    fn unit_reference_and_alias_ranges_exclude_quotes_and_stay_on_their_line() {
        let text = "[Unit]\nAfter=\"db.service\" 'cache.service'\nWants=foo.service \\\n    \"bar.service\"\n[Install]\nAlias=\"demo.service\"\n";
        let parsed = ParsedUnit::parse(text);
        let refs = unit_references(&parsed);
        let names: Vec<_> = refs.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            ["db.service", "cache.service", "foo.service", "bar.service"]
        );
        for reference in &refs {
            assert_eq!(&text[reference.start..reference.end], reference.name);
        }
        assert_eq!(refs[2].line, 2);
        assert_eq!(refs[3].line, 3);
        let aliases = unit_aliases(&parsed);
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].name, "demo.service");
        assert_eq!(&text[aliases[0].start..aliases[0].end], "demo.service");
    }

    #[test]
    fn network_link_alias_is_not_a_unit_alias() {
        let parsed = ParsedUnit::parse("[Match]\nName=eth0\n[Link]\nAlias=lan0\n");
        assert!(unit_aliases(&parsed).is_empty());
        let install = ParsedUnit::parse("[Install]\nAlias=lan0.service\n");
        assert_eq!(unit_aliases(&install)[0].name, "lan0.service");
    }

    #[test]
    fn attaches_drop_ins_regardless_of_path_order() {
        let mock = openidea_plugin::mock::MockHost::install();
        mock.add_project("/p");
        mock.add_file(
            "/p/app.service.d/10-env.conf",
            "[Service]\nEnvironment=FOO=bar\n",
        );
        mock.add_file(
            "/p/units/app.service",
            "[Unit]\nDescription=Demo\n[Service]\nExecStart=/bin/true\n",
        );
        let project = host::project_of("/p/units/app.service").expect("mock project");
        let index = UnitIndex::build(&project).expect("unit index");
        let unit = index.find("app.service").expect("unit indexed");
        assert_eq!(unit.path, "/p/units/app.service");
        assert_eq!(unit.drop_ins, ["/p/app.service.d/10-env.conf"]);
    }
}
