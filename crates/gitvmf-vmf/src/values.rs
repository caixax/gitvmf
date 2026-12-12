//! Parsing of VMF value strings, and typed field access for the views.
//!
//! The `parse_*` functions return `None` for malformed text. The views turn
//! that into a [`FieldError`] that names the key and the bad value.

use std::str::FromStr;

use thiserror::Error;

use crate::math::Vec3;
use crate::tree::Block;

/// A field of a map object is missing or cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FieldError {
    /// The key is not present.
    #[error("\"{key}\" is missing")]
    Missing {
        /// The missing key.
        key: String,
    },
    /// The value does not have the expected format.
    #[error("\"{key}\" has an invalid value \"{value}\"")]
    Invalid {
        /// The key.
        key: String,
        /// The value as written in the file.
        value: String,
    },
}

/// A texture axis of a brush side, written as `[x y z shift] scale`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextureAxis {
    /// Direction of the axis in world space.
    pub axis: Vec3,
    /// Texture shift in texels.
    pub shift: f64,
    /// World units per texel.
    pub scale: f64,
}

/// Parses a number, ignoring surrounding whitespace. Non-finite floats are
/// rejected.
pub fn parse_number<T: FromStr>(text: &str) -> Option<T> {
    text.trim().parse().ok()
}

/// Parses `0` or `1` (any other integer counts as true).
pub fn parse_bool(text: &str) -> Option<bool> {
    parse_number::<i64>(text).map(|value| value != 0)
}

/// Parses exactly `N` whitespace separated finite numbers.
pub fn parse_numbers<const N: usize>(text: &str) -> Option<[f64; N]> {
    let mut numbers = [0.0; N];
    let mut parts = text.split_ascii_whitespace();
    for number in &mut numbers {
        *number = parts
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())?;
    }
    parts.next().is_none().then_some(numbers)
}

/// Parses `x y z`.
pub fn parse_vec3(text: &str) -> Option<Vec3> {
    parse_numbers::<3>(text).map(|[x, y, z]| Vec3::new(x, y, z))
}

/// Parses `[x y z]`.
pub fn parse_bracketed_vec3(text: &str) -> Option<Vec3> {
    parse_vec3(delimited(text, '[', ']')?)
}

/// Parses `(x y z)`.
pub fn parse_parenthesized_vec3(text: &str) -> Option<Vec3> {
    parse_vec3(delimited(text, '(', ')')?)
}

/// Parses the three points of a side plane: `(x y z) (x y z) (x y z)`.
pub fn parse_plane_points(text: &str) -> Option<[Vec3; 3]> {
    let mut points = [Vec3::ZERO; 3];
    let mut rest = text.trim_start();
    for point in &mut points {
        let inner = rest.strip_prefix('(')?;
        let end = inner.find(')')?;
        *point = parse_vec3(&inner[..end])?;
        rest = inner[end + 1..].trim_start();
    }
    rest.is_empty().then_some(points)
}

/// Parses a texture axis: `[x y z shift] scale`.
pub fn parse_texture_axis(text: &str) -> Option<TextureAxis> {
    let inner = text.trim_start().strip_prefix('[')?;
    let end = inner.find(']')?;
    let [x, y, z, shift] = parse_numbers::<4>(&inner[..end])?;
    let scale = parse_number::<f64>(&inner[end + 1..]).filter(|n| n.is_finite())?;
    Some(TextureAxis {
        axis: Vec3::new(x, y, z),
        shift,
        scale,
    })
}

/// Parses an `r g b` color.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let mut color = [0u8; 3];
    let mut parts = text.split_ascii_whitespace();
    for channel in &mut color {
        *channel = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(color)
}

fn delimited(text: &str, open: char, close: char) -> Option<&str> {
    text.trim().strip_prefix(open)?.strip_suffix(close)
}

/// The value of a key that must be present.
pub(crate) fn required<'a>(block: &'a Block, key: &str) -> Result<&'a str, FieldError> {
    block.get(key).ok_or_else(|| FieldError::Missing {
        key: key.to_owned(),
    })
}

/// Parses the value of a key that must be present.
pub(crate) fn parse_required<T>(
    block: &Block,
    key: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, FieldError> {
    let value = required(block, key)?;
    parse(value).ok_or_else(|| invalid(key, value))
}

/// Parses the value of a key that may be absent.
pub(crate) fn parse_optional<T>(
    block: &Block,
    key: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<Option<T>, FieldError> {
    block
        .get(key)
        .map(|value| parse(value).ok_or_else(|| invalid(key, value)))
        .transpose()
}

pub(crate) fn invalid(key: &str, value: &str) -> FieldError {
    FieldError::Invalid {
        key: key.to_owned(),
        value: value.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_vectors() {
        assert_eq!(parse_number::<i64>(" 12 "), Some(12));
        assert_eq!(parse_number::<f64>("1e-005"), Some(0.00001));
        assert_eq!(parse_bool("0"), Some(false));
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool("yes"), None);
        assert_eq!(parse_vec3("1 -2.5 3"), Some(Vec3::new(1.0, -2.5, 3.0)));
        assert_eq!(parse_vec3("1 2"), None);
        assert_eq!(parse_vec3("1 2 3 4"), None);
        assert_eq!(parse_vec3("1 nan 3"), None);
        assert_eq!(
            parse_bracketed_vec3("[0 0 64]"),
            Some(Vec3::new(0.0, 0.0, 64.0))
        );
        assert_eq!(
            parse_parenthesized_vec3("(-1024 0 8)"),
            Some(Vec3::new(-1024.0, 0.0, 8.0))
        );
        assert_eq!(parse_parenthesized_vec3("[1 2 3]"), None);
    }

    #[test]
    fn plane_points() {
        assert_eq!(
            parse_plane_points("(-64 64 64) (64 64 64) (64 -64 64)"),
            Some([
                Vec3::new(-64.0, 64.0, 64.0),
                Vec3::new(64.0, 64.0, 64.0),
                Vec3::new(64.0, -64.0, 64.0),
            ])
        );
        assert!(parse_plane_points("(0 0 0)(1 0 0)(0 1 0)").is_some());
        assert_eq!(parse_plane_points("(0 0 0) (1 0 0)"), None);
        assert_eq!(parse_plane_points("(0 0 0) (1 0 0) (0 1 0) x"), None);
    }

    #[test]
    fn texture_axes_and_colors() {
        assert_eq!(
            parse_texture_axis("[0.894427 0 0.447214 16] 0.25"),
            Some(TextureAxis {
                axis: Vec3::new(0.894427, 0.0, 0.447214),
                shift: 16.0,
                scale: 0.25,
            })
        );
        assert_eq!(parse_texture_axis("[1 0 0] 0.25"), None);
        assert_eq!(parse_color("0 180 233"), Some([0, 180, 233]));
        assert_eq!(parse_color("0 180 256"), None);
    }

    #[test]
    fn field_errors_name_the_key() {
        let mut block = Block::new("side");
        block.push_key_value("rotation", "abc");
        assert_eq!(
            parse_required(&block, "rotation", parse_number::<f64>)
                .unwrap_err()
                .to_string(),
            "\"rotation\" has an invalid value \"abc\""
        );
        assert_eq!(
            required(&block, "material").unwrap_err().to_string(),
            "\"material\" is missing"
        );
        assert_eq!(
            parse_optional(&block, "missing", parse_number::<f64>),
            Ok(None)
        );
    }
}
