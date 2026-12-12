//! Typed view of the `editor` block that solids, entities and groups carry.

use crate::tree::Block;
use crate::values::{FieldError, invalid, parse_bool, parse_color, parse_number, parse_optional};

/// Hammer editor data of an object: color, visgroups, group membership.
#[derive(Debug, Clone, Copy)]
pub struct Editor<'a> {
    block: &'a Block,
}

impl<'a> Editor<'a> {
    /// Wraps an `editor` block.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Display color in Hammer.
    pub fn color(&self) -> Result<Option<[u8; 3]>, FieldError> {
        parse_optional(self.block, "color", parse_color)
    }

    /// Ids of the visgroups the object belongs to. An object can be in
    /// several visgroups, one `visgroupid` key each.
    pub fn visgroup_ids(&self) -> Result<Vec<u64>, FieldError> {
        self.block
            .get_all("visgroupid")
            .map(|value| parse_number(value).ok_or_else(|| invalid("visgroupid", value)))
            .collect()
    }

    /// Id of the Hammer group the object belongs to.
    pub fn group_id(&self) -> Result<Option<u64>, FieldError> {
        parse_optional(self.block, "groupid", parse_number)
    }

    /// Whether the object is shown by its visgroups.
    pub fn visgroup_shown(&self) -> Result<Option<bool>, FieldError> {
        parse_optional(self.block, "visgroupshown", parse_bool)
    }

    /// Free text comments entered in Hammer.
    pub fn comments(&self) -> Option<&'a str> {
        self.block.get("comments")
    }
}
