//! Typed views of the world and its brushes.
//!
//! Views borrow a [`Block`] of the generic tree and read fields on demand.
//! They never copy or change data; edit the tree through [`Block`] (each
//! view exposes it with `block()`).

use crate::editor::Editor;
use crate::math::{Plane, Vec3};
use crate::tree::{Block, Item, KeyValue};
use crate::values::{
    FieldError, TextureAxis, invalid, parse_bool, parse_bracketed_vec3, parse_number,
    parse_plane_points, parse_required, parse_texture_axis, required,
};

/// The `world` block: worldspawn keyvalues, world brushes and groups.
#[derive(Debug, Clone, Copy)]
pub struct World<'a> {
    block: &'a Block,
}

impl<'a> World<'a> {
    /// Wraps a `world` block.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// The `id` of the world.
    pub fn id(&self) -> Result<u64, FieldError> {
        parse_required(self.block, "id", parse_number)
    }

    /// The class name, normally `worldspawn`.
    pub fn classname(&self) -> Option<&'a str> {
        self.block.get("classname")
    }

    /// The sky material name without the face suffix.
    pub fn skyname(&self) -> Option<&'a str> {
        self.block.get("skyname")
    }

    /// The value of any worldspawn keyvalue.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.block.get(key)
    }

    /// The worldspawn keyvalues, in file order.
    pub fn key_values(&self) -> impl Iterator<Item = &'a KeyValue> + use<'a> {
        self.block.key_values()
    }

    /// World brushes, including brushes hidden in Hammer.
    pub fn solids(&self) -> impl Iterator<Item = Solid<'a>> + use<'a> {
        with_hidden(&self.block.items, "solid").map(|(block, hidden)| Solid { block, hidden })
    }

    /// Hammer groups (`group` blocks). Members refer to them through the
    /// `groupid` of their editor block.
    pub fn groups(&self) -> impl Iterator<Item = Group<'a>> + use<'a> {
        self.block
            .blocks_named("group")
            .map(|block| Group { block })
    }
}

/// A brush (`solid` block), in the world or in a brush entity.
#[derive(Debug, Clone, Copy)]
pub struct Solid<'a> {
    block: &'a Block,
    hidden: bool,
}

impl<'a> Solid<'a> {
    /// Wraps a `solid` block. `hidden` tells whether it sits in a `hidden`
    /// block.
    pub fn new(block: &'a Block, hidden: bool) -> Self {
        Self { block, hidden }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Whether the brush is hidden in Hammer (stored in a `hidden` block).
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// The solid `id`.
    pub fn id(&self) -> Result<u64, FieldError> {
        parse_required(self.block, "id", parse_number)
    }

    /// The sides, in file order.
    pub fn sides(&self) -> impl Iterator<Item = Side<'a>> + use<'a> {
        self.block.blocks_named("side").map(|block| Side { block })
    }

    /// The editor block (color, visgroups, group).
    pub fn editor(&self) -> Option<Editor<'a>> {
        self.block.block("editor").map(Editor::new)
    }

    /// Whether any side is a displacement.
    pub fn has_displacement(&self) -> bool {
        self.sides().any(|side| side.dispinfo().is_some())
    }

    /// The planes of all sides, in side order.
    pub fn planes(&self) -> Result<Vec<Plane>, FieldError> {
        self.sides().map(|side| side.plane()).collect()
    }
}

/// A brush face (`side` block).
#[derive(Debug, Clone, Copy)]
pub struct Side<'a> {
    block: &'a Block,
}

impl<'a> Side<'a> {
    /// Wraps a `side` block.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// The side `id`.
    pub fn id(&self) -> Result<u64, FieldError> {
        parse_required(self.block, "id", parse_number)
    }

    /// The three points of the `plane` field, as written.
    pub fn plane_points(&self) -> Result<[Vec3; 3], FieldError> {
        parse_required(self.block, "plane", parse_plane_points)
    }

    /// The plane of the side, with the normal pointing out of the brush.
    pub fn plane(&self) -> Result<Plane, FieldError> {
        let points = self.plane_points()?;
        Plane::from_points(points)
            .ok_or_else(|| invalid("plane", self.block.get("plane").unwrap_or_default()))
    }

    /// The material path, such as `TOOLS/TOOLSNODRAW`.
    pub fn material(&self) -> Result<&'a str, FieldError> {
        required(self.block, "material")
    }

    /// The horizontal texture axis.
    pub fn uaxis(&self) -> Result<TextureAxis, FieldError> {
        parse_required(self.block, "uaxis", parse_texture_axis)
    }

    /// The vertical texture axis.
    pub fn vaxis(&self) -> Result<TextureAxis, FieldError> {
        parse_required(self.block, "vaxis", parse_texture_axis)
    }

    /// Texture rotation in degrees.
    pub fn rotation(&self) -> Result<f64, FieldError> {
        parse_required(self.block, "rotation", parse_number)
    }

    /// Lightmap scale in world units per luxel.
    pub fn lightmap_scale(&self) -> Result<u32, FieldError> {
        parse_required(self.block, "lightmapscale", parse_number)
    }

    /// Smoothing group bit mask.
    pub fn smoothing_groups(&self) -> Result<u32, FieldError> {
        parse_required(self.block, "smoothing_groups", parse_number)
    }

    /// The displacement data, if the side is a displacement.
    pub fn dispinfo(&self) -> Option<DispInfo<'a>> {
        self.block.block("dispinfo").map(|block| DispInfo { block })
    }
}

/// Displacement data of a side (`dispinfo` block).
///
/// Per-vertex rows (`normals`, `distances`, `offsets`, `offset_normals`,
/// `alphas`, `triangle_tags`) are available through [`DispInfo::rows`].
#[derive(Debug, Clone, Copy)]
pub struct DispInfo<'a> {
    block: &'a Block,
}

impl<'a> DispInfo<'a> {
    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Subdivision power, 2 to 4.
    pub fn power(&self) -> Result<u32, FieldError> {
        parse_required(self.block, "power", parse_number)
    }

    /// Vertices per row and column: `2^power + 1`.
    pub fn vertices_per_row(&self) -> Result<u32, FieldError> {
        let power = self.power()?;
        2u32.checked_pow(power)
            .map(|size| size + 1)
            .ok_or_else(|| invalid("power", self.block.get("power").unwrap_or_default()))
    }

    /// The corner of the face where the displacement starts.
    pub fn start_position(&self) -> Result<Vec3, FieldError> {
        parse_required(self.block, "startposition", parse_bracketed_vec3)
    }

    /// Elevation in world units.
    pub fn elevation(&self) -> Result<f64, FieldError> {
        parse_required(self.block, "elevation", parse_number)
    }

    /// Whether the displacement is subdivided.
    pub fn subdiv(&self) -> Result<bool, FieldError> {
        parse_required(self.block, "subdiv", parse_bool)
    }

    /// Displacement flags.
    pub fn flags(&self) -> Result<u32, FieldError> {
        parse_required(self.block, "flags", parse_number)
    }

    /// The `rowN` values of a per-vertex section such as `distances`, in
    /// row order as written.
    pub fn rows(&self, section: &str) -> Vec<&'a str> {
        self.block
            .block(section)
            .map(|block| block.key_values().map(|row| row.value.as_str()).collect())
            .unwrap_or_default()
    }
}

/// A Hammer group (`group` block in the world).
#[derive(Debug, Clone, Copy)]
pub struct Group<'a> {
    block: &'a Block,
}

impl<'a> Group<'a> {
    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// The group `id`.
    pub fn id(&self) -> Result<u64, FieldError> {
        parse_required(self.block, "id", parse_number)
    }

    /// The editor block of the group.
    pub fn editor(&self) -> Option<Editor<'a>> {
        self.block.block("editor").map(Editor::new)
    }
}

/// Child blocks with the given name, including those inside `hidden`
/// blocks, in file order. The flag tells whether the block was hidden.
pub(crate) fn with_hidden<'a>(
    items: &'a [Item],
    name: &'static str,
) -> impl Iterator<Item = (&'a Block, bool)> + use<'a> {
    items
        .iter()
        .filter_map(Item::as_block)
        .flat_map(move |block| {
            let direct = block.is_named(name).then_some((block, false));
            let hidden = block
                .is_named("hidden")
                .then(|| block.blocks_named(name).map(|child| (child, true)));
            direct.into_iter().chain(hidden.into_iter().flatten())
        })
}
