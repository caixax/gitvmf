//! VMF specific accessors on [`Document`].

use crate::entity::Entity;
use crate::tree::Document;
use crate::world::{Solid, World, with_hidden};

impl Document {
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
}
