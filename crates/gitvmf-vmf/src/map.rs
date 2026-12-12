//! VMF specific accessors on [`Document`].

use crate::entity::Entity;
use crate::settings::{Cameras, Cordon, CordonSet, VersionInfo, ViewSettings, Visgroup};
use crate::tree::Document;
use crate::world::{Solid, World, with_hidden};

impl Document {
    /// The `versioninfo` block.
    pub fn version_info(&self) -> Option<VersionInfo<'_>> {
        self.block("versioninfo").map(VersionInfo::new)
    }

    /// The top level visgroups. Use [`Visgroup::children`] or
    /// [`Document::all_visgroups`] for nested ones.
    pub fn visgroups(&self) -> impl Iterator<Item = Visgroup<'_>> {
        self.blocks_named("visgroups")
            .flat_map(|block| block.blocks_named("visgroup"))
            .map(Visgroup::new)
    }

    /// Every visgroup, nested ones included, depth first in file order.
    pub fn all_visgroups(&self) -> Vec<Visgroup<'_>> {
        let mut out = Vec::new();
        let mut pending: Vec<Visgroup<'_>> = self.visgroups().collect();
        pending.reverse();
        while let Some(visgroup) = pending.pop() {
            out.push(visgroup);
            let children: Vec<_> = visgroup.children().collect();
            pending.extend(children.into_iter().rev());
        }
        out
    }

    /// The `viewsettings` block.
    pub fn view_settings(&self) -> Option<ViewSettings<'_>> {
        self.block("viewsettings").map(ViewSettings::new)
    }

    /// The `world` block.
    pub fn world(&self) -> Option<World<'_>> {
        self.block("world").map(World::new)
    }

    /// All entities, including entities hidden in Hammer, in file order.
    /// The world is not included.
    pub fn entities(&self) -> impl Iterator<Item = Entity<'_>> {
        with_hidden(&self.items, "entity").map(|(block, hidden)| Entity::new(block, hidden))
    }

    /// Every brush in the map: world brushes first, then the brushes of
    /// brush entities.
    pub fn solids(&self) -> impl Iterator<Item = Solid<'_>> {
        let world = self.world().into_iter().flat_map(|world| world.solids());
        world.chain(self.entities().flat_map(|entity| entity.solids()))
    }

    /// The `cameras` block.
    pub fn cameras(&self) -> Option<Cameras<'_>> {
        self.block("cameras").map(Cameras::new)
    }

    /// The old style top level `cordon` block.
    pub fn cordon(&self) -> Option<Cordon<'_>> {
        self.block("cordon").map(Cordon::new)
    }

    /// The new style `cordons` block.
    pub fn cordons(&self) -> Option<CordonSet<'_>> {
        self.block("cordons").map(CordonSet::new)
    }
}
