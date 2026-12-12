//! Reading and changing single settings in a TOML file while keeping its
//! comments and layout, for `gitvmf config ... get/set/unset`.

use thiserror::Error;
use toml_edit::{DocumentMut, Item, Table, Value};

/// A setting cannot be read or changed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EditError {
    /// The key is not a dotted name such as `compile.final.vrad`.
    #[error(
        "\"{key}\" is not a setting name; use names such as project.title or compile.final.vrad"
    )]
    BadKey {
        /// The key as given.
        key: String,
    },
    /// The key names a group of settings, or a value where a group is
    /// expected.
    #[error("\"{key}\" is a group of settings, not a single value")]
    NotAValue {
        /// The key that names a group.
        key: String,
    },
    /// A part of the key is a value, so it cannot hold more settings.
    #[error("\"{key}\" is a single value and cannot hold other settings")]
    NotAGroup {
        /// The part of the key that is a value.
        key: String,
    },
    /// The file itself is not valid TOML.
    #[error("the file is not valid: {0}")]
    Syntax(String),
    /// The change would make the configuration invalid.
    #[error("{0}")]
    Rejected(String),
}

fn split_key(key: &str) -> Result<Vec<&str>, EditError> {
    let parts: Vec<&str> = key.split('.').collect();
    if parts
        .iter()
        .any(|part| part.trim().is_empty() || part.contains(char::is_whitespace))
    {
        return Err(EditError::BadKey {
            key: key.to_owned(),
        });
    }
    Ok(parts)
}

fn parse_document(text: &str) -> Result<DocumentMut, EditError> {
    text.parse::<DocumentMut>()
        .map_err(|error| EditError::Syntax(error.to_string().trim().to_owned()))
}

/// The value of a setting, or `None` if it is not set. Text values are
/// returned without quotes; other values and groups as TOML.
pub fn get_value(text: &str, key: &str) -> Result<Option<String>, EditError> {
    let parts = split_key(key)?;
    let document = parse_document(text)?;
    let mut item = document.as_item();
    for part in &parts {
        match item.get(part) {
            Some(child) => item = child,
            None => return Ok(None),
        }
    }
    Ok(Some(match item {
        Item::Value(Value::String(text)) => text.value().clone(),
        Item::Value(value) => value.to_string().trim().to_owned(),
        other => other.to_string().trim().to_owned(),
    }))
}

/// Sets a setting and returns the new file text.
///
/// The value is read as TOML when possible (`true`, `16`, `["a.vmf"]`,
/// `"text"`) and as plain text otherwise, so paths need no quotes. `check`
/// receives the new text and can reject it; when it rejects a value that
/// was read as TOML but not as text, the value is tried again as text,
/// so `set project.title 2024` stores the text "2024".
pub fn set_value(
    text: &str,
    key: &str,
    raw: &str,
    check: impl Fn(&str) -> Result<(), String>,
) -> Result<String, EditError> {
    let parts = split_key(key)?;
    let parsed = raw.trim().parse::<Value>().ok();
    let candidates: Vec<Value> = match parsed {
        Some(Value::String(_)) | None => vec![Value::from(raw)],
        Some(value) => vec![value, Value::from(raw)],
    };
    let mut last_error = None;
    for value in candidates {
        let mut document = parse_document(text)?;
        set_in(document.as_table_mut(), &parts, value)?;
        let new_text = document.to_string();
        match check(&new_text) {
            Ok(()) => return Ok(new_text),
            Err(message) => last_error = Some(message),
        }
    }
    Err(EditError::Rejected(last_error.unwrap_or_default()))
}

/// Removes a setting. Returns the new text and whether anything was
/// removed.
pub fn unset_value(text: &str, key: &str) -> Result<(String, bool), EditError> {
    let parts = split_key(key)?;
    let mut document = parse_document(text)?;
    let (last, parents) = parts
        .split_last()
        .expect("split_key returns at least one part");
    let mut table = document.as_table_mut();
    for part in parents {
        match table.get_mut(part) {
            Some(Item::Table(child)) => table = child,
            _ => return Ok((text.to_owned(), false)),
        }
    }
    let removed = table.remove(last).is_some();
    Ok((document.to_string(), removed))
}

fn set_in(root: &mut Table, parts: &[&str], mut value: Value) -> Result<(), EditError> {
    let (last, parents) = parts
        .split_last()
        .expect("split_key returns at least one part");
    let mut table = root;
    for (index, part) in parents.iter().enumerate() {
        let item = table.entry(part).or_insert_with(|| {
            let mut child = Table::new();
            child.set_implicit(true);
            Item::Table(child)
        });
        table = match item {
            Item::Table(child) => child,
            _ => {
                return Err(EditError::NotAGroup {
                    key: parts[..=index].join("."),
                });
            }
        };
    }
    match table.get_mut(last) {
        Some(Item::Table(_) | Item::ArrayOfTables(_)) => Err(EditError::NotAValue {
            key: parts.join("."),
        }),
        Some(Item::Value(existing)) => {
            // Keep the spacing and any comment written after the old value.
            *value.decor_mut() = existing.decor().clone();
            *existing = value;
            Ok(())
        }
        _ => {
            table.insert(last, Item::Value(value));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProjectConfig;

    const PROJECT: &str = "# Settings\n[project]\ntitle = \"cave\" # shown in releases\ngame = \"hl2mp\"\n\n[compile.final]\nvrad = \"-final\"\n";

    fn project_check(text: &str) -> Result<(), String> {
        ProjectConfig::from_toml(text).map(drop)
    }

    fn accept(_: &str) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn gets_values_and_groups() {
        assert_eq!(
            get_value(PROJECT, "project.title").unwrap().as_deref(),
            Some("cave")
        );
        assert_eq!(
            get_value(PROJECT, "compile.final").unwrap().as_deref(),
            Some("vrad = \"-final\"")
        );
        assert_eq!(get_value(PROJECT, "assets.mode").unwrap(), None);
        assert!(matches!(
            get_value(PROJECT, "project..title"),
            Err(EditError::BadKey { .. })
        ));
    }

    #[test]
    fn set_keeps_comments_and_layout() {
        let text = set_value(PROJECT, "project.title", "deep cave", project_check).unwrap();
        assert_eq!(
            text,
            PROJECT.replace("\"cave\" # shown", "\"deep cave\" # shown")
        );
    }

    #[test]
    fn set_creates_missing_groups() {
        let text = set_value(PROJECT, "compile.fast.vvis", "-fast", project_check).unwrap();
        assert!(
            text.ends_with("[compile.fast]\nvvis = \"-fast\"\n"),
            "{text}"
        );
        assert!(!text.contains("[compile]\n"), "{text}");
        let text = set_value("", "games.tf.hammer", "C:/tf/bin/hammer.exe", accept).unwrap();
        assert_eq!(text, "[games.tf]\nhammer = \"C:/tf/bin/hammer.exe\"\n");
    }

    #[test]
    fn top_level_values_go_before_groups() {
        let text = set_value("[steam]\npath = \"D:/Steam\"\n", "name", "Mapper", accept).unwrap();
        assert_eq!(text, "name = \"Mapper\"\n[steam]\npath = \"D:/Steam\"\n");
    }

    #[test]
    fn values_are_typed_when_the_config_accepts_it() {
        let text = set_value(PROJECT, "compile.final.pack", "true", project_check).unwrap();
        assert!(text.contains("pack = true"));
        let text = set_value(
            PROJECT,
            "project.maps",
            r#"["mapsrc/a.vmf"]"#,
            project_check,
        )
        .unwrap();
        assert!(text.contains(r#"maps = ["mapsrc/a.vmf"]"#));
        // A number is not a valid title, so it is stored as text.
        let text = set_value(PROJECT, "project.title", "2024", project_check).unwrap();
        assert!(text.contains("title = \"2024\""));
        // Paths need no quotes.
        let text = set_value("", "steam.path", "D:\\Steam", accept).unwrap();
        assert_eq!(text, "[steam]\npath = 'D:\\Steam'\n");
    }

    #[test]
    fn invalid_changes_are_rejected() {
        let error = set_value(PROJECT, "compile.final.vbps", "-low", project_check).unwrap_err();
        assert!(
            matches!(&error, EditError::Rejected(message) if message.contains("unknown field `vbps`"))
        );
        assert!(matches!(
            set_value(PROJECT, "compile.final", "x", accept),
            Err(EditError::NotAValue { .. })
        ));
        assert!(matches!(
            set_value(PROJECT, "project.title.x", "x", accept),
            Err(EditError::NotAGroup { .. })
        ));
        assert!(matches!(
            set_value("[broken", "a", "b", accept),
            Err(EditError::Syntax(_))
        ));
    }

    #[test]
    fn unset_removes_values() {
        let (text, removed) = unset_value(PROJECT, "compile.final.vrad").unwrap();
        assert!(removed);
        assert!(!text.contains("vrad"));
        let (same, removed) = unset_value(PROJECT, "assets.mode").unwrap();
        assert!(!removed);
        assert_eq!(same, PROJECT);
    }
}
