//! A snapshot of everything fixed that a body can run into, for work that
//! rehearses moves in a physics world of its own (off the tick, or ahead of
//! it) and must meet what the live world would.
use crate::map::{MapSurfaces, TerrainStream, WheelSurfaces};
use bri_content::{passage::Passages, terrain_field::TerrainField};
use rapier3d::prelude::*;
use std::sync::Arc;

/// The fixed world as of one [`version`](Self::version). Cheap to share and
/// safe to hand to another thread.
pub struct StaticWorld {
    pub(crate) version: u64,
    pub(crate) colliders: Vec<Collider>,
    /// Which of `colliders` is which of the map's: (collider, map index).
    pub(crate) map: Vec<(usize, usize)>,
    /// How many colliders the map has, snapshot or not.
    pub(crate) map_len: usize,
    pub(crate) surfaces: Arc<MapSurfaces>,
    pub(crate) terrain: Vec<Arc<TerrainField>>,
    pub(crate) waters: crate::simulation::Liquids,
    pub(crate) openings: Passages,
}

/// A physics world holding a [`StaticWorld`] and nothing else: add bodies
/// of your own to it. The fields are apart so `physics` can step while
/// `ground` is read.
pub struct PrivateWorld {
    pub physics: PhysicsWorld,
    pub ground: Ground,
}

/// What a private world's colliders are made of, and its terrain.
pub struct Ground {
    map_handles: Vec<ColliderHandle>,
    surfaces: Arc<MapSurfaces>,
    /// Stream this around your own bodies (`update`) before stepping them.
    pub terrain: Option<TerrainStream>,
}

impl Ground {
    /// The surface under a wheel, as the live world answers it.
    pub fn surfaces(&self) -> WheelSurfaces<'_> {
        WheelSurfaces {
            map_handles: &self.map_handles,
            map_surfaces: &self.surfaces,
            terrain: self.terrain.as_ref(),
        }
    }
}

impl StaticWorld {
    /// Moves with every change to anything here. Ask
    /// [`crate::simulation::Simulation::collision_changes_since`] where.
    pub fn version(&self) -> u64 {
        self.version
    }
    /// Every solid fixed collider (bricks and map), at its world pose.
    /// Terrain is [`Self::terrain`]: it streams around whoever stands on it.
    pub fn colliders(&self) -> &[Collider] {
        &self.colliders
    }
    pub fn terrain(&self) -> &[Arc<TerrainField>] {
        &self.terrain
    }
    /// Map liquids and water bricks.
    pub fn waters(&self) -> &[bri_content::water::Water] {
        &self.waters
    }
    /// The openings of linked bricks.
    pub fn openings(&self) -> &Passages {
        &self.openings
    }
    /// A new physics world with this scenery in it, inserted in the same
    /// order every time.
    pub fn build(&self) -> anyhow::Result<PrivateWorld> {
        let mut physics = bri_physics::new_world();
        let mut map_handles = vec![ColliderHandle::invalid(); self.map_len];
        let mut map = self.map.iter().peekable();
        for (index, collider) in self.colliders.iter().enumerate() {
            let handle = physics.insert_collider(collider.clone(), None);
            if let Some(&&(at, theirs)) = map.peek()
                && at == index
            {
                map_handles[theirs] = handle;
                map.next();
            }
        }
        let terrain = if self.terrain.is_empty() {
            None
        } else {
            Some(TerrainStream::new(
                self.terrain.clone(),
                crate::simulation::MAP_TAG,
                Vec::new(),
            )?)
        };
        bri_physics::detect_collisions(&mut physics);
        Ok(PrivateWorld {
            physics,
            ground: Ground {
                map_handles,
                surfaces: self.surfaces.clone(),
                terrain,
            },
        })
    }
}
