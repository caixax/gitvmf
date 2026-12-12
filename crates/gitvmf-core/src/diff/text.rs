//! Readable text for map differences, one line per object.

use std::fmt;

use super::{
    Bounds, ChangeType, ConnectionInfo, Detail, KeyChange, MapDiff, ObjectChange, ObjectKind,
    VisgroupRef,
};

/// What a line reports, so frontends can color it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Something new (`+`).
    Added,
    /// Something gone (`-`).
    Removed,
    /// Something changed (`~`).
    Modified,
}

impl LineKind {
    /// The marker printed at the start of the line.
    pub fn marker(self) -> char {
        match self {
            LineKind::Added => '+',
            LineKind::Removed => '-',
            LineKind::Modified => '~',
        }
    }
}

impl From<ChangeType> for LineKind {
    fn from(change: ChangeType) -> Self {
        match change {
            ChangeType::Added => LineKind::Added,
            ChangeType::Removed => LineKind::Removed,
            ChangeType::Modified => LineKind::Modified,
        }
    }
}

/// One line of a rendered difference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// What the line reports.
    pub kind: LineKind,
    /// Nesting level: 1 for the solids of a brush entity.
    pub indent: usize,
    /// The text, without marker or indentation.
    pub text: String,
}

impl fmt::Display for DiffLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{} {}",
            "    ".repeat(self.indent),
            self.kind.marker(),
            self.text
        )
    }
}

/// Renders a difference as lines such as `~ solid 12: moved +64 X`.
pub fn render(diff: &MapDiff) -> Vec<DiffLine> {
    let mut lines = Vec::new();
    if !diff.world.is_empty() {
        let changes: Vec<String> = diff.world.iter().map(key_change).collect();
        lines.push(DiffLine {
            kind: LineKind::Modified,
            indent: 0,
            text: format!("map settings: {}", changes.join("; ")),
        });
    }
    for object in &diff.objects {
        lines.push(DiffLine {
            kind: object.change.into(),
            indent: usize::from(object.entity.is_some()),
            text: object_text(object),
        });
    }
    for visgroup in &diff.visgroups {
        let label = format!("visgroup {} '{}'", visgroup.id, visgroup.name);
        let text = if visgroup.details.is_empty() {
            label
        } else {
            let changes: Vec<String> = visgroup.details.iter().map(key_change).collect();
            format!("{label}: {}", changes.join("; "))
        };
        lines.push(DiffLine {
            kind: visgroup.change.into(),
            indent: 0,
            text,
        });
    }
    for name in &diff.other {
        lines.push(DiffLine {
            kind: LineKind::Modified,
            indent: 0,
            text: format!("{name} changed"),
        });
    }
    lines
}

fn object_text(object: &ObjectChange) -> String {
    let mut label = match object.kind {
        ObjectKind::Solid => format!("solid {}", object.id),
        ObjectKind::Group => format!("group {}", object.id),
        ObjectKind::Entity => {
            let mut label = format!(
                "entity {} {}",
                object.id,
                object.classname.as_deref().unwrap_or("(no class)")
            );
            if let Some(name) = &object.targetname {
                label.push_str(&format!(" '{name}'"));
            }
            label
        }
    };
    if object.change != ChangeType::Modified {
        if let Some(origin) = object.origin {
            label.push_str(&format!(" at ({})", format_point(origin)));
        } else if let Some(bounds) = object.bounds {
            label.push_str(&format!(", {}", format_bounds(bounds)));
        }
        return label;
    }
    if object.details.is_empty() {
        return label;
    }
    let details: Vec<String> = object.details.iter().map(detail_text).collect();
    format!("{label}: {}", details.join("; "))
}

fn detail_text(detail: &Detail) -> String {
    match detail {
        Detail::Moved { offset } => format!("moved {}", format_offset(*offset)),
        Detail::Reshaped { new, .. } => match new {
            Some(bounds) => format!("shape changed, now {}", format_bounds(*bounds)),
            None => "shape changed".to_owned(),
        },
        Detail::Material { sides, old, new } => {
            format!("material {old} -> {new} on {}", sides_text(sides))
        }
        Detail::TextureAlignment { sides } => {
            format!("texture alignment changed on {}", sides_text(sides))
        }
        Detail::Displacement { sides } => {
            format!("displacement changed on {}", sides_text(sides))
        }
        Detail::KeyValue { key, old, new } => key_change(&KeyChange {
            key: key.clone(),
            old: old.clone(),
            new: new.clone(),
        }),
        Detail::ConnectionAdded { connection } => {
            format!("new output {}", connection_text(connection))
        }
        Detail::ConnectionRemoved { connection } => {
            format!("removed output {}", connection_text(connection))
        }
        Detail::Visgroups { added, removed } => {
            let mut parts = Vec::new();
            for visgroup in added {
                parts.push(format!("added to {}", visgroup_text(visgroup)));
            }
            for visgroup in removed {
                parts.push(format!("removed from {}", visgroup_text(visgroup)));
            }
            parts.join(", ")
        }
        Detail::Group { old, new } => match (old, new) {
            (None, Some(new)) => format!("added to group {new}"),
            (Some(old), None) => format!("removed from group {old}"),
            (Some(old), Some(new)) => format!("moved from group {old} to group {new}"),
            (None, None) => "group changed".to_owned(),
        },
        Detail::Color { old, new } => format!(
            "editor color {} -> {}",
            old.as_deref().unwrap_or("none"),
            new.as_deref().unwrap_or("none")
        ),
        Detail::Comments { .. } => "comments changed".to_owned(),
        Detail::Hidden { hidden: true } => "hidden in Hammer".to_owned(),
        Detail::Hidden { hidden: false } => "unhidden in Hammer".to_owned(),
        Detail::Other { what } => what.clone(),
    }
}

fn key_change(change: &KeyChange) -> String {
    let value = |text: &str| {
        if text.is_empty() {
            "\"\"".to_owned()
        } else {
            text.to_owned()
        }
    };
    match (&change.old, &change.new) {
        (Some(old), Some(new)) => format!("{} {} -> {}", change.key, value(old), value(new)),
        (None, Some(new)) => format!("{} set to {}", change.key, value(new)),
        (Some(old), None) => format!("{} removed (was {})", change.key, value(old)),
        (None, None) => format!("{} changed", change.key),
    }
}

fn connection_text(connection: &ConnectionInfo) -> String {
    let mut text = format!(
        "{} > {}.{}",
        connection.output, connection.target, connection.input
    );
    if !connection.parameter.is_empty() {
        text.push_str(&format!("({})", connection.parameter));
    }
    let delay: f64 = connection.delay.trim().parse().unwrap_or(0.0);
    if delay != 0.0 {
        text.push_str(&format!(" after {}s", format_number(delay)));
    }
    match connection.times.trim() {
        "" | "-1" => {}
        "1" => text.push_str(", once"),
        times => text.push_str(&format!(", {times} times")),
    }
    text
}

fn visgroup_text(visgroup: &VisgroupRef) -> String {
    match &visgroup.name {
        Some(name) => format!("visgroup '{name}'"),
        None => format!("visgroup {}", visgroup.id),
    }
}

fn sides_text(sides: &[u64]) -> String {
    match sides {
        [side] => format!("side {side}"),
        _ => format!("{} sides", sides.len()),
    }
}

/// A number with at most three decimals and no trailing zeros.
pub(crate) fn format_number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        format!("{rounded}")
    }
}

fn format_point(point: [f64; 3]) -> String {
    point
        .iter()
        .map(|value| format_number(*value))
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_bounds(bounds: Bounds) -> String {
    format!(
        "({}) to ({})",
        format_point(bounds.min),
        format_point(bounds.max)
    )
}

/// A movement such as `+64 X -32 Z`.
pub fn format_offset(offset: [f64; 3]) -> String {
    let parts: Vec<String> = offset
        .iter()
        .zip(["X", "Y", "Z"])
        .filter(|(value, _)| format_number(**value) != "0")
        .map(|(value, axis)| {
            let sign = if *value < 0.0 { '-' } else { '+' };
            format!("{sign}{} {axis}", format_number(value.abs()))
        })
        .collect();
    if parts.is_empty() {
        "0".to_owned()
    } else {
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_offsets() {
        assert_eq!(format_number(64.0), "64");
        assert_eq!(format_number(-0.0001), "0");
        assert_eq!(format_number(0.5), "0.5");
        assert_eq!(format_number(1.23456), "1.235");
        assert_eq!(format_offset([64.0, 0.0, 0.0]), "+64 X");
        assert_eq!(format_offset([-16.0, 0.0, 8.5]), "-16 X +8.5 Z");
        assert_eq!(format_offset([0.0, 0.0, 0.0]), "0");
    }

    #[test]
    fn connections_read_naturally() {
        let connection = |delay: &str, times: &str, parameter: &str| ConnectionInfo {
            output: "OnPressed".into(),
            target: "door".into(),
            input: "Open".into(),
            parameter: parameter.into(),
            delay: delay.into(),
            times: times.into(),
        };
        assert_eq!(
            connection_text(&connection("0", "-1", "")),
            "OnPressed > door.Open"
        );
        assert_eq!(
            connection_text(&connection("0.5", "1", "")),
            "OnPressed > door.Open after 0.5s, once"
        );
        assert_eq!(
            connection_text(&connection("2", "3", "say hi")),
            "OnPressed > door.Open(say hi) after 2s, 3 times"
        );
    }
}
