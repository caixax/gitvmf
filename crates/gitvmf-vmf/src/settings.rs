//! Typed views of the map level blocks that are not geometry: version
//! info, visgroups, view settings, cameras and cordons.

use crate::math::{Aabb, Vec3};
use crate::tree::Block;
use crate::values::{
    FieldError, invalid, parse_bool, parse_bracketed_vec3, parse_color, parse_number,
    parse_optional, parse_parenthesized_vec3, parse_required, required,
};

/// The `versioninfo` block.
#[derive(Debug, Clone, Copy)]
pub struct VersionInfo<'a> {
    block: &'a Block,
}

impl<'a> VersionInfo<'a> {
    /// Wraps a `versioninfo` block.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Version of the editor that saved the file.
    pub fn editor_version(&self) -> Result<i64, FieldError> {
        parse_required(self.block, "editorversion", parse_number)
    }

    /// Build number of the editor that saved the file.
    pub fn editor_build(&self) -> Result<i64, FieldError> {
        parse_required(self.block, "editorbuild", parse_number)
    }

    /// Save counter, increased by Hammer on every save.
    pub fn map_version(&self) -> Result<i64, FieldError> {
        parse_required(self.block, "mapversion", parse_number)
    }

    /// VMF format version.
    pub fn format_version(&self) -> Result<i64, FieldError> {
        parse_required(self.block, "formatversion", parse_number)
    }

    /// Whether the file is a prefab.
    pub fn is_prefab(&self) -> Result<bool, FieldError> {
        parse_required(self.block, "prefab", parse_bool)
    }
}

/// A visgroup (`visgroup` block), possibly holding child visgroups.
#[derive(Debug, Clone, Copy)]
pub struct Visgroup<'a> {
    block: &'a Block,
}

impl<'a> Visgroup<'a> {
    /// Wraps a `visgroup` block.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// The visgroup name.
    pub fn name(&self) -> Result<&'a str, FieldError> {
        required(self.block, "name")
    }

    /// The `visgroupid`.
    pub fn id(&self) -> Result<u64, FieldError> {
        parse_required(self.block, "visgroupid", parse_number)
    }

    /// Display color in Hammer.
    pub fn color(&self) -> Result<Option<[u8; 3]>, FieldError> {
        parse_optional(self.block, "color", parse_color)
    }

    /// Direct child visgroups.
    pub fn children(&self) -> impl Iterator<Item = Visgroup<'a>> + use<'a> {
        self.block.blocks_named("visgroup").map(Visgroup::new)
    }
}

/// The `viewsettings` block: editor grid preferences.
#[derive(Debug, Clone, Copy)]
pub struct ViewSettings<'a> {
    block: &'a Block,
}

impl<'a> ViewSettings<'a> {
    /// Wraps a `viewsettings` block.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Whether snapping to the grid is on.
    pub fn snap_to_grid(&self) -> Result<Option<bool>, FieldError> {
        parse_optional(self.block, "bSnapToGrid", parse_bool)
    }

    /// Whether the 2D grid is shown.
    pub fn show_grid(&self) -> Result<Option<bool>, FieldError> {
        parse_optional(self.block, "bShowGrid", parse_bool)
    }

    /// Whether the logical view grid is shown.
    pub fn show_logical_grid(&self) -> Result<Option<bool>, FieldError> {
        parse_optional(self.block, "bShowLogicalGrid", parse_bool)
    }

    /// Grid size in world units.
    pub fn grid_spacing(&self) -> Result<Option<u32>, FieldError> {
        parse_optional(self.block, "nGridSpacing", parse_number)
    }

    /// Whether the 3D grid is shown.
    pub fn show_3d_grid(&self) -> Result<Option<bool>, FieldError> {
        parse_optional(self.block, "bShow3DGrid", parse_bool)
    }
}

/// The `cameras` block: editor camera positions.
#[derive(Debug, Clone, Copy)]
pub struct Cameras<'a> {
    block: &'a Block,
}

impl<'a> Cameras<'a> {
    /// Wraps a `cameras` block.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Index of the active camera, `-1` when there is none.
    pub fn active_camera(&self) -> Result<Option<i64>, FieldError> {
        parse_optional(self.block, "activecamera", parse_number)
    }

    /// The cameras, in file order.
    pub fn cameras(&self) -> impl Iterator<Item = Camera<'a>> + use<'a> {
        self.block
            .blocks_named("camera")
            .map(|block| Camera { block })
    }
}

/// One editor camera.
#[derive(Debug, Clone, Copy)]
pub struct Camera<'a> {
    block: &'a Block,
}

impl<'a> Camera<'a> {
    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Camera position.
    pub fn position(&self) -> Result<Vec3, FieldError> {
        parse_required(self.block, "position", parse_bracketed_vec3)
    }

    /// The point the camera looks at.
    pub fn look(&self) -> Result<Vec3, FieldError> {
        parse_required(self.block, "look", parse_bracketed_vec3)
    }
}

/// A cordon: one or more boxes that limit compiling to part of the map.
///
/// Older files have a single top level `cordon` block with `mins` and
/// `maxs`. Newer editors write a `cordons` block (see [`CordonSet`]) whose
/// `cordon` children have a name and `box` blocks.
#[derive(Debug, Clone, Copy)]
pub struct Cordon<'a> {
    block: &'a Block,
}

impl<'a> Cordon<'a> {
    /// Wraps a `cordon` block of either style.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// The cordon name. Old style cordons have none.
    pub fn name(&self) -> Option<&'a str> {
        self.block.get("name")
    }

    /// Whether the cordon is active.
    pub fn active(&self) -> Result<Option<bool>, FieldError> {
        parse_optional(self.block, "active", parse_bool)
    }

    /// The cordon boxes: the `mins`/`maxs` of an old style cordon, or the
    /// `box` children of a new style one.
    pub fn boxes(&self) -> Result<Vec<Aabb>, FieldError> {
        let own = self
            .block
            .get("mins")
            .is_some()
            .then(|| cordon_box(self.block));
        own.into_iter()
            .chain(self.block.blocks_named("box").map(cordon_box))
            .collect()
    }
}

/// The new style `cordons` block.
#[derive(Debug, Clone, Copy)]
pub struct CordonSet<'a> {
    block: &'a Block,
}

impl<'a> CordonSet<'a> {
    /// Wraps a `cordons` block.
    pub fn new(block: &'a Block) -> Self {
        Self { block }
    }

    /// The underlying block.
    pub fn block(&self) -> &'a Block {
        self.block
    }

    /// Whether cordoning is turned on.
    pub fn active(&self) -> Result<Option<bool>, FieldError> {
        parse_optional(self.block, "active", parse_bool)
    }

    /// The cordons, in file order.
    pub fn cordons(&self) -> impl Iterator<Item = Cordon<'a>> + use<'a> {
        self.block.blocks_named("cordon").map(Cordon::new)
    }
}

fn cordon_box(block: &Block) -> Result<Aabb, FieldError> {
    let mins = parse_required(block, "mins", parse_parenthesized_vec3)?;
    let maxs = parse_required(block, "maxs", parse_parenthesized_vec3)?;
    if mins.x > maxs.x || mins.y > maxs.y || mins.z > maxs.z {
        return Err(invalid("maxs", block.get("maxs").unwrap_or_default()));
    }
    Ok(Aabb {
        min: mins,
        max: maxs,
    })
}
