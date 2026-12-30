//! Project structure and dependency reports for systemd units.

use std::collections::{HashMap, HashSet};

use crate::units::{UnitIndex, UnitInfo, UnitType, common_unit};

const TYPE_ORDER: &[UnitType] = &[
    UnitType::Service,
    UnitType::Socket,
    UnitType::Timer,
    UnitType::Mount,
    UnitType::Automount,
    UnitType::Swap,
    UnitType::Path,
    UnitType::Slice,
    UnitType::Target,
    UnitType::Device,
    UnitType::Scope,
];

pub fn render_structure(index: &UnitIndex) -> String {
    let mut out = String::new();
    out.push_str(&format!("systemd project: {}\n", index.root));
    out.push_str(&format!(
        "{} unit file(s), {} drop-in(s), {} network file(s)\n",
        index.units.len(),
        index.drop_ins.len(),
        index.network_files.len()
    ));
    for kind in TYPE_ORDER {
        let mut units = index.units_of_type(*kind);
        if units.is_empty() {
            continue;
        }
        units.sort_by(|a, b| a.name.cmp(&b.name));
        out.push_str(&format!("\n{}s ({})\n", kind.label(), units.len()));
        for unit in units {
            out.push_str(&format!(
                "  {}{}\n",
                unit.name,
                unit_description_suffix(index, unit)
            ));
            for drop_in in &unit.drop_ins {
                out.push_str(&format!(
                    "    drop-in: {}\n",
                    crate::util::display_path(&index.root, drop_in)
                ));
            }
        }
    }
    let attached: HashSet<&str> = index
        .units
        .iter()
        .flat_map(|unit| unit.drop_ins.iter().map(String::as_str))
        .collect();
    let mut unattached: Vec<_> = index
        .drop_ins
        .iter()
        .filter(|drop_in| !attached.contains(drop_in.path.as_str()))
        .collect();
    unattached.sort_by(|a, b| a.path.cmp(&b.path));
    if !unattached.is_empty() {
        out.push_str(&format!("\nOther drop-ins ({})\n", unattached.len()));
        for drop_in in unattached {
            out.push_str(&format!(
                "  {} -> {}\n",
                crate::util::display_path(&index.root, &drop_in.path),
                drop_in.target
            ));
        }
    }
    if !index.network_files.is_empty() {
        let mut files = index.network_files.clone();
        files.sort();
        out.push_str(&format!(
            "\nNetwork configuration files ({})\n",
            files.len()
        ));
        for file in files {
            out.push_str(&format!(
                "  {}\n",
                crate::util::display_path(&index.root, &file)
            ));
        }
    }
    out
}

fn unit_description_suffix(index: &UnitIndex, unit: &UnitInfo) -> String {
    let mut suffix = format!("  ({})", crate::util::display_path(&index.root, &unit.path));
    if let Some(description) = &unit.description {
        suffix.push_str(&format!("  — {description}"));
    }
    if !unit.aliases.is_empty() {
        suffix.push_str(&format!("  [alias: {}]", unit.aliases.join(", ")));
    }
    if !unit.install_targets.is_empty() {
        suffix.push_str(&format!(
            "  [WantedBy: {}]",
            unit.install_targets.join(", ")
        ));
    }
    suffix
}

pub fn render_dependencies(index: &UnitIndex, focus: Option<&str>) -> String {
    match focus {
        Some(name) => {
            let Some(unit) = index.find(name) else {
                let mut out = format!("Unit `{name}` was not found in the project.\n");
                let mut names: Vec<_> = index.units.iter().map(|u| u.name.as_str()).collect();
                names.sort();
                if !names.is_empty() {
                    out.push_str("\nKnown units:\n");
                    for name in names {
                        out.push_str(&format!("  {name}\n"));
                    }
                }
                return out;
            };
            let mut out = String::new();
            let mut visited = HashSet::new();
            render_unit_tree(index, unit, "", 0, &mut visited, &mut out);
            out
        }
        None => {
            let mut out = String::new();
            let mut units: Vec<_> = index.units.iter().collect();
            units.sort_by(|a, b| a.name.cmp(&b.name));
            if units.is_empty() {
                return "No systemd unit files found in the project.\n".into();
            }
            for unit in units {
                out.push_str(&format!(
                    "{} ({})\n",
                    unit.name,
                    crate::util::display_path(&index.root, &unit.path)
                ));
                if unit.refs.is_empty() && unit.install_targets.is_empty() {
                    out.push_str("  (no unit references)\n");
                }
                for (directive, targets) in grouped_refs(unit) {
                    out.push_str(&format!(
                        "  {directive}: {}\n",
                        targets
                            .iter()
                            .map(|target| describe_target(index, target))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                if !unit.install_targets.is_empty() {
                    out.push_str(&format!(
                        "  WantedBy: {}\n",
                        unit.install_targets.join(", ")
                    ));
                }
            }
            out
        }
    }
}

fn grouped_refs(unit: &UnitInfo) -> Vec<(String, Vec<String>)> {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for reference in &unit.refs {
        if !map.contains_key(&reference.directive) {
            order.push(reference.directive.clone());
        }
        let list = map.entry(reference.directive.clone()).or_default();
        if !list.contains(&reference.name) {
            list.push(reference.name.clone());
        }
    }
    order
        .into_iter()
        .map(|directive| {
            let targets = map.remove(&directive).unwrap_or_default();
            (directive, targets)
        })
        .collect()
}

fn describe_target(index: &UnitIndex, target: &str) -> String {
    if let Some(unit) = index.find(target) {
        format!(
            "{target} ({})",
            crate::util::display_path(&index.root, &unit.path)
        )
    } else if common_unit(target).is_some() {
        format!("{target} (system)")
    } else {
        format!("{target} (not in project)")
    }
}

fn recurse_directive(directive: &str) -> bool {
    matches!(
        directive,
        "Requires"
            | "Requisite"
            | "Wants"
            | "BindsTo"
            | "PartOf"
            | "Upholds"
            | "OnFailure"
            | "OnSuccess"
            | "Unit"
            | "Service"
            | "Sockets"
            | "Triggers"
    )
}

fn render_unit_tree(
    index: &UnitIndex,
    unit: &UnitInfo,
    indent: &str,
    depth: usize,
    visited: &mut HashSet<String>,
    out: &mut String,
) {
    out.push_str(&format!(
        "{}{} ({}){}\n",
        indent,
        unit.name,
        crate::util::display_path(&index.root, &unit.path),
        unit.description
            .as_ref()
            .map(|d| format!(" — {d}"))
            .unwrap_or_default()
    ));
    if depth >= 8 {
        out.push_str(&format!("{indent}  … depth limit reached\n"));
        return;
    }
    if !visited.insert(unit.name.clone()) {
        out.push_str(&format!("{indent}  (cycle)\n"));
        return;
    }
    for (directive, targets) in grouped_refs(unit) {
        let child_indent = format!("{indent}  ");
        out.push_str(&format!("{child_indent}{directive}:\n"));
        for target in targets {
            if let Some(child) = index.find(&target) {
                if recurse_directive(&directive) {
                    out.push_str(&format!("{child_indent}  -> "));
                    render_unit_tree(
                        index,
                        child,
                        &format!("{child_indent}  "),
                        depth + 1,
                        visited,
                        out,
                    );
                } else {
                    out.push_str(&format!(
                        "{child_indent}  -> {target} ({})\n",
                        crate::util::display_path(&index.root, &child.path)
                    ));
                }
            } else if common_unit(&target).is_some() {
                out.push_str(&format!("{child_indent}  -> {target} (system)\n"));
            } else {
                out.push_str(&format!("{child_indent}  -> {target} (not in project)\n"));
            }
        }
    }
    if !unit.install_targets.is_empty() {
        out.push_str(&format!(
            "{indent}  WantedBy: {}\n",
            unit.install_targets.join(", ")
        ));
    }
    visited.remove(&unit.name);
}

/// A compact summary of the available unit types for the status message.
pub fn structure_summary(index: &UnitIndex) -> String {
    let mut parts = Vec::new();
    for kind in TYPE_ORDER {
        let count = index.units_of_type(*kind).len();
        if count > 0 {
            parts.push(format!("{count} {}", kind.type_name()));
        }
    }
    if parts.is_empty() {
        parts.push("no units".into());
    }
    if !index.drop_ins.is_empty() {
        parts.push(format!("{} drop-in(s)", index.drop_ins.len()));
    }
    if !index.network_files.is_empty() {
        parts.push(format!("{} network file(s)", index.network_files.len()));
    }
    format!(
        "detected {} unit(s): {}",
        index.units.len(),
        parts.join(", ")
    )
}
