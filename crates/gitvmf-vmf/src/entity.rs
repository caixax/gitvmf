//! Typed views of entities and their output connections.

use crate::editor::Editor;
use crate::math::Vec3;
use crate::tree::{Block, KeyValue};
use crate::values::{
    FieldError, invalid, parse_number, parse_optional, parse_required, parse_vec3,
};
use crate::world::{Solid, with_hidden};

/// An `entity` block: a point entity, or a brush entity with solids.
#[derive(Debug, Clone, Copy)]
pub struct Entity<'a> {
    block: &'a Block,
    hidden: bool,
}

impl<'a> Entity<'a> {
    /// Wraps an `entity` block. `hidden` tells whether it sits in a
    /// `hidden` block.
    pub fn new(block: &'a Block, hidden: bool) -> Self {
        Self { block, hidden }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Whether the entity is hidden in Hammer (stored in a `hidden` block).
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// The entity `id`.
    pub fn id(&self) -> Result<u64, FieldError> {
        parse_required(self.block, "id", parse_number)
    }

    /// The class name, such as `func_door`.
    pub fn classname(&self) -> Option<&'a str> {
        self.block.get("classname")
    }

    /// The `targetname`, if the entity has one.
    pub fn targetname(&self) -> Option<&'a str> {
        self.block.get("targetname").filter(|name| !name.is_empty())
    }

    /// The value of any keyvalue.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.block.get(key)
    }

    /// All keyvalues in file order, including `id` and `classname`.
    pub fn key_values(&self) -> impl Iterator<Item = &'a KeyValue> + use<'a> {
        self.block.key_values()
    }

    /// The `origin`, if present.
    pub fn origin(&self) -> Result<Option<Vec3>, FieldError> {
        parse_optional(self.block, "origin", parse_vec3)
    }

    /// The output connections, in file order.
    pub fn connections(
        &self,
    ) -> impl Iterator<Item = Result<Connection<'a>, FieldError>> + use<'a> {
        self.block
            .blocks_named("connections")
            .flat_map(Block::key_values)
            .map(|key_value| Connection::parse(&key_value.key, &key_value.value))
    }

    /// The brushes of a brush entity, including brushes hidden in Hammer.
    pub fn solids(&self) -> impl Iterator<Item = Solid<'a>> + use<'a> {
        with_hidden(&self.block.items, "solid").map(|(block, hidden)| Solid::new(block, hidden))
    }

    /// Whether the entity has brushes.
    pub fn is_brush_entity(&self) -> bool {
        self.solids().next().is_some()
    }

    /// The editor block.
    pub fn editor(&self) -> Option<Editor<'a>> {
        self.block.block("editor").map(Editor::new)
    }
}

/// Field separator of a connection value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Separator {
    /// `,`, used by older games.
    Comma,
    /// The ESC control character (0x1B), used by newer games so that
    /// parameters can contain commas.
    Escape,
}

impl Separator {
    /// The separator character.
    pub fn as_char(self) -> char {
        match self {
            Separator::Comma => ',',
            Separator::Escape => '\u{1b}',
        }
    }
}

/// One output connection: `"Output" "target,Input,parameter,delay,times"`.
///
/// Delay and times are kept as written so that they can be compared and
/// shown without reformatting; use [`Connection::delay_seconds`] and
/// [`Connection::times_to_fire`] for numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection<'a> {
    /// The output that fires, such as `OnTrigger`.
    pub output: &'a str,
    /// The target entity name.
    pub target: &'a str,
    /// The input called on the target, such as `Open`.
    pub input: &'a str,
    /// The parameter passed to the input, possibly empty.
    pub parameter: &'a str,
    /// Delay before firing, in seconds, as written.
    pub delay: &'a str,
    /// How many times the connection fires, `-1` for unlimited, as written.
    pub times: &'a str,
    /// The separator used in the value.
    pub separator: Separator,
}

impl<'a> Connection<'a> {
    /// Parses a connection from its output name and value.
    ///
    /// With comma separators the parameter may itself contain commas: the
    /// first two fields are target and input, the last two are delay and
    /// times, and everything in between is the parameter.
    pub fn parse(output: &'a str, value: &'a str) -> Result<Connection<'a>, FieldError> {
        let separator = if value.contains('\u{1b}') {
            Separator::Escape
        } else {
            Separator::Comma
        };
        let sep = separator.as_char();
        let bad = || invalid(output, value);
        let first = value.find(sep).ok_or_else(bad)?;
        let second = first + 1 + value[first + 1..].find(sep).ok_or_else(bad)?;
        let last = value.rfind(sep).ok_or_else(bad)?;
        let second_last = value[..last].rfind(sep).ok_or_else(bad)?;
        if second >= second_last {
            return Err(bad());
        }
        Ok(Connection {
            output,
            target: &value[..first],
            input: &value[first + 1..second],
            parameter: &value[second + 1..second_last],
            delay: &value[second_last + 1..last],
            times: &value[last + 1..],
            separator,
        })
    }

    /// The delay in seconds, if it is a valid number.
    pub fn delay_seconds(&self) -> Option<f64> {
        parse_number(self.delay)
    }

    /// The number of times to fire (`-1` is unlimited), if valid.
    pub fn times_to_fire(&self) -> Option<i64> {
        parse_number(self.times)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_comma_separated_connections() {
        let connection = Connection::parse("OnPressed", "door_main,Open,,0.5,-1").unwrap();
        assert_eq!(connection.target, "door_main");
        assert_eq!(connection.input, "Open");
        assert_eq!(connection.parameter, "");
        assert_eq!(connection.delay_seconds(), Some(0.5));
        assert_eq!(connection.times_to_fire(), Some(-1));
        assert_eq!(connection.separator, Separator::Comma);
    }

    #[test]
    fn comma_parameters_keep_their_commas() {
        let connection = Connection::parse("OnFullyOpen", "cmd,Command,say a, b, c,0,1").unwrap();
        assert_eq!(connection.parameter, "say a, b, c");
        assert_eq!(connection.delay, "0");
        assert_eq!(connection.times, "1");
    }

    #[test]
    fn parses_escape_separated_connections() {
        let value = "snd\u{1b}PlaySound\u{1b}a,b\u{1b}0\u{1b}-1";
        let connection = Connection::parse("OnTrigger", value).unwrap();
        assert_eq!(connection.target, "snd");
        assert_eq!(connection.parameter, "a,b");
        assert_eq!(connection.separator, Separator::Escape);
    }

    #[test]
    fn rejects_connections_with_too_few_fields() {
        assert!(Connection::parse("OnTrigger", "a,b,c,d").is_err());
        assert!(Connection::parse("OnTrigger", "").is_err());
    }
}
