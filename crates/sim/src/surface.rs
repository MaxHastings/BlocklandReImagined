//! Where a body of any size can stand in the fixed world, worked out from
//! the collision faces of a [`StaticWorld`]: no ray or shape probes, so it
//! runs off the tick and at whatever spacing the asker samples.
//!
//! Every solid is a few flat faces: a brick's box or wedge, a map hull, or
//! one triangle of a mesh or of the terrain. A question about a footprint
//! (the square under a body) clips the faces near it to that square, which
//! gives each solid's exact lowest and highest point over it. A floor is a
//! top a body can rest on with nothing else in the room it takes.
//!
//! Faces are gathered per [`TILE`] on first use and kept until
//! [`Surfaces::update`] says their tile changed. Openings and the rules of
//! moving between floors (step, jump, drop) are the asker's.
use crate::static_world::StaticWorld;
use glam::{Vec2, Vec3};
use rapier3d::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::{ops::RangeInclusive, sync::Arc};

/// Side of a tile, in world units.
pub const TILE: f32 = 8.0;
/// Touching is not overlapping.
const TOUCH: f32 = 1e-4;
/// Bins along a tile's side: a footprint looks only in the ones it covers.
const BINS: usize = 8;

/// The room a body takes.
#[derive(Clone, Copy, Debug)]
pub struct Clearance {
    /// Half the side of its square footprint.
    pub half_width: f32,
    pub height: f32,
    /// What stands less than this over a floor is stepped or driven over: it
    /// takes neither width nor headroom. A body on such a lip stands on it.
    pub lift: f32,
    /// Cosine of the steepest top it rests on.
    pub max_slope_cos: f32,
}

/// What a floor is made of. [`Surfaces::kind`] names it as the wheel rays do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Brick,
    Terrain,
    /// A map collider, and the triangle of it when it is a mesh.
    Map {
        collider: u32,
        triangle: u32,
    },
    Other,
}

/// A place a body can rest.
#[derive(Clone, Copy, Debug)]
pub struct Floor {
    /// Height of the body's underside.
    pub y: f32,
    /// Of the top it rests on.
    pub normal: Vec3,
    /// Room over the floor, at least the body's height (infinite outdoors).
    pub headroom: f32,
    pub surface: Surface,
    /// The level of the water over this floor, if it is under water.
    pub water: Option<f32>,
}

/// One convex solid, or one triangle: faces `first..first + count`.
struct Solid {
    min: Vec3,
    max: Vec3,
    first: u32,
    count: u32,
    /// A lone triangle is met from either side.
    sheet: bool,
    /// It fills its box (an unturned or quarter-turned cuboid): the box
    /// answers for it without clipping.
    boxed: bool,
    surface: Surface,
}

struct Face {
    first: u32,
    count: u32,
    normal: Vec3,
}

#[derive(Default)]
struct Tile {
    solids: Vec<Solid>,
    faces: Vec<Face>,
    points: Vec<Vec3>,
    /// The solids over each square of the tile.
    bins: Vec<Vec<u32>>,
}

/// How one solid stands over a footprint.
#[derive(Clone, Copy)]
struct Extent {
    low: f32,
    high: f32,
    /// The flattest face reaching `high`.
    top: Vec3,
    surface: Surface,
}

pub struct Surfaces {
    world: Arc<StaticWorld>,
    /// Which colliders reach into which tile.
    near: FxHashMap<(i32, i32), Vec<u32>>,
    tiles: FxHashMap<(i32, i32), Tile>,
    /// Scratch for clipping.
    ring: [Vec<Vec3>; 2],
}

fn tile_of(v: f32) -> i32 {
    (v / TILE).floor() as i32
}

/// The bins of tile `key` that the square `min..max` covers.
fn bins(key: (i32, i32), min: Vec2, max: Vec2) -> impl Iterator<Item = usize> {
    let low = Vec2::new(key.0 as f32, key.1 as f32) * TILE;
    let bin = |v: f32| ((v / TILE * BINS as f32).floor().max(0.0) as usize).min(BINS - 1);
    let (from, to) = (min - low, max - low);
    let z = bin(from.y)..=bin(to.y);
    (bin(from.x)..=bin(to.x)).flat_map(move |x| z.clone().map(move |z| x * BINS + z))
}

fn tiles(min: Vec2, max: Vec2) -> impl Iterator<Item = (i32, i32)> {
    let (x, z): (RangeInclusive<i32>, RangeInclusive<i32>) = (
        tile_of(min.x)..=tile_of(max.x),
        tile_of(min.y)..=tile_of(max.y),
    );
    x.flat_map(move |x| z.clone().map(move |z| (x, z)))
}

impl Surfaces {
    pub fn new(world: Arc<StaticWorld>) -> Self {
        let mut surfaces = Self {
            world,
            near: Default::default(),
            tiles: Default::default(),
            ring: Default::default(),
        };
        surfaces.place_colliders();
        surfaces
    }

    /// The snapshot this answers for.
    pub fn version(&self) -> u64 {
        self.world.version()
    }

    /// Move to a newer snapshot, forgetting the tiles `changes` touch
    /// ([`crate::simulation::Simulation::collision_changes_since`] the old
    /// version; None forgets them all).
    pub fn update(&mut self, world: Arc<StaticWorld>, changes: Option<&[(Vec3, Vec3)]>) {
        self.world = world;
        match changes {
            None => self.tiles.clear(),
            Some(changes) => {
                for (min, max) in changes {
                    for key in tiles(Vec2::new(min.x, min.z), Vec2::new(max.x, max.z)) {
                        self.tiles.remove(&key);
                    }
                }
            }
        }
        self.place_colliders();
    }

    fn place_colliders(&mut self) {
        self.near.clear();
        for (index, collider) in self.world.colliders().iter().enumerate() {
            let aabb = collider.compute_aabb();
            for key in tiles(
                Vec2::new(aabb.mins.x, aabb.mins.z),
                Vec2::new(aabb.maxs.x, aabb.maxs.z),
            ) {
                self.near.entry(key).or_default().push(index as u32);
            }
        }
    }

    /// Gather every tile of a box now, so later questions there do not.
    pub fn prepare(&mut self, min: Vec3, max: Vec3) {
        for key in tiles(Vec2::new(min.x, min.z), Vec2::new(max.x, max.z)) {
            self.gather(key);
        }
    }

    /// The name of a surface, as a wheel ray on it would be told.
    pub fn kind(&self, surface: Surface) -> Option<&str> {
        use crate::map::{BRICK_SURFACE, DEFAULT_SURFACE, TERRAIN_SURFACE};
        match surface {
            Surface::Brick => Some(BRICK_SURFACE),
            Surface::Terrain => Some(TERRAIN_SURFACE),
            Surface::Map { collider, triangle } => Some(
                self.world
                    .surfaces
                    .kind(collider as usize, triangle)
                    .unwrap_or(DEFAULT_SURFACE),
            ),
            Surface::Other => None,
        }
    }

    /// The floors with `heights` where `body`, centred over `(x, z)`, rests
    /// with its whole footprint clear, highest first.
    pub fn floors(
        &mut self,
        x: f32,
        z: f32,
        heights: RangeInclusive<f32>,
        body: &Clearance,
    ) -> Vec<Floor> {
        let half = (body.half_width - TOUCH).max(TOUCH);
        let (min, max) = (Vec2::new(x - half, z - half), Vec2::new(x + half, z + half));
        let around: Vec<_> = self.extents(min, max);
        let mut tops: Vec<&Extent> = around
            .iter()
            .filter(|e| e.top.y >= body.max_slope_cos && heights.contains(&e.high))
            .collect();
        tops.sort_by(|a, b| b.high.total_cmp(&a.high));
        let mut floors: Vec<Floor> = Vec::new();
        // The last top met, floor or not: one within `lift` under it rests
        // on it instead.
        let mut above = f32::INFINITY;
        for top in tops {
            let y = top.high;
            let rests_higher = above - y <= body.lift.max(TOUCH);
            above = y;
            if rests_higher {
                continue;
            }
            let mut headroom = f32::INFINITY;
            for other in &around {
                if other.high > y + body.lift + TOUCH {
                    headroom = headroom.min(other.low - y);
                }
            }
            if headroom < body.height - TOUCH {
                continue;
            }
            let water = self
                .world
                .waters()
                .iter()
                .filter(|w| {
                    (w.min[0]..=w.max[0]).contains(&x)
                        && (w.min[2]..=w.max[2]).contains(&z)
                        && w.min[1] < y + body.height
                        && w.max[1] > y
                })
                .map(|w| w.max[1])
                .reduce(f32::max);
            floors.push(Floor {
                y,
                normal: top.top,
                headroom,
                surface: top.surface,
                water,
            });
        }
        floors
    }

    /// Every solid and terrain triangle over the square `min..max`.
    fn extents(&mut self, min: Vec2, max: Vec2) -> Vec<Extent> {
        let mut found = Vec::new();
        // A solid met twice (two bins, or two tiles) changes no answer.
        for key in tiles(min, max) {
            self.gather(key);
            let tile = &self.tiles[&key];
            for &index in bins(key, min, max).flat_map(|bin| &tile.bins[bin]) {
                let solid = &tile.solids[index as usize];
                if solid.min.x >= max.x
                    || solid.max.x <= min.x
                    || solid.min.z >= max.y
                    || solid.max.z <= min.y
                {
                    continue;
                }
                if solid.boxed {
                    found.push(Extent {
                        low: solid.min.y,
                        high: solid.max.y,
                        top: Vec3::Y,
                        surface: solid.surface,
                    });
                    continue;
                }
                let mut extent = Extent::new(solid.surface);
                let faces = solid.first as usize..(solid.first + solid.count) as usize;
                for face in &tile.faces[faces] {
                    let points = face.first as usize..(face.first + face.count) as usize;
                    let normal = if solid.sheet && face.normal.y < 0.0 {
                        -face.normal
                    } else {
                        face.normal
                    };
                    clip(&tile.points[points], min, max, &mut self.ring, |p| {
                        extent.take(p.y, normal);
                    });
                }
                if extent.low <= extent.high {
                    found.push(extent);
                }
            }
        }
        for field in self.world.terrain() {
            let a = field.grid(min.x, min.y);
            let b = field.grid(max.x, max.y);
            for gx in a[0].min(b[0]).floor() as i32..=a[0].max(b[0]).floor() as i32 {
                for gy in a[1].min(b[1]).floor() as i32..=a[1].max(b[1]).floor() as i32 {
                    if !field.square_exists(gx, gy) {
                        continue;
                    }
                    for triangle in field.square_triangles(gx, gy) {
                        let normal = (triangle[1] - triangle[0])
                            .cross(triangle[2] - triangle[0])
                            .normalize_or_zero();
                        let mut extent = Extent::new(Surface::Terrain);
                        clip(&triangle, min, max, &mut self.ring, |p| {
                            extent.take(p.y, normal);
                        });
                        if extent.low <= extent.high {
                            found.push(extent);
                        }
                    }
                }
            }
        }
        found
    }

    fn gather(&mut self, key: (i32, i32)) {
        if self.tiles.contains_key(&key) {
            return;
        }
        let mut tile = Tile::default();
        let low = Vec2::new(key.0 as f32, key.1 as f32) * TILE;
        let bounds = (low, low + Vec2::splat(TILE));
        let map: FxHashMap<usize, usize> = self.world.map.iter().copied().collect();
        let mut seen = FxHashSet::default();
        for &index in self.near.get(&key).into_iter().flatten() {
            if !seen.insert(index) {
                continue;
            }
            let collider = &self.world.colliders()[index as usize];
            let surface = match map.get(&(index as usize)) {
                Some(&theirs) => Surface::Map {
                    collider: theirs as u32,
                    triangle: 0,
                },
                None if crate::chunks::is_chunk(collider.user_data) => Surface::Brick,
                None => Surface::Other,
            };
            tile.add(collider.shape(), collider.position(), surface, bounds);
        }
        tile.bins = vec![Vec::new(); BINS * BINS];
        for (index, solid) in tile.solids.iter().enumerate() {
            let (min, max) = (
                Vec2::new(solid.min.x, solid.min.z),
                Vec2::new(solid.max.x, solid.max.z),
            );
            for bin in bins(key, min, max) {
                tile.bins[bin].push(index as u32);
            }
        }
        self.tiles.insert(key, tile);
    }
}

impl Extent {
    fn new(surface: Surface) -> Self {
        Self {
            low: f32::INFINITY,
            high: f32::NEG_INFINITY,
            top: Vec3::NEG_Y,
            surface,
        }
    }
    fn take(&mut self, y: f32, normal: Vec3) {
        self.low = self.low.min(y);
        if y > self.high + TOUCH || (y > self.high - TOUCH && normal.y > self.top.y) {
            self.top = normal;
        }
        self.high = self.high.max(y);
    }
}

/// Call `each` with the corners of `polygon` cut to the square `min..max`
/// in x and z.
fn clip(polygon: &[Vec3], min: Vec2, max: Vec2, ring: &mut [Vec<Vec3>; 2], each: impl FnMut(Vec3)) {
    let [from, to] = ring;
    from.clear();
    from.extend_from_slice(polygon);
    for (axis, sign, limit) in [
        (0, 1.0, max.x),
        (0, -1.0, -min.x),
        (2, 1.0, max.y),
        (2, -1.0, -min.y),
    ] {
        to.clear();
        for (i, &a) in from.iter().enumerate() {
            let b = from[(i + 1) % from.len()];
            let (da, db) = (a[axis] * sign - limit, b[axis] * sign - limit);
            if da <= 0.0 {
                to.push(a);
            }
            if (da < 0.0) != (db < 0.0) && da != db && da != 0.0 && db != 0.0 {
                to.push(a.lerp(b, da / (da - db)));
            }
        }
        std::mem::swap(from, to);
        if from.is_empty() {
            return;
        }
    }
    from.iter().copied().for_each(each);
}

impl Tile {
    fn face(&mut self, corners: impl IntoIterator<Item = Vec3>, normal: Vec3) {
        let first = self.points.len() as u32;
        self.points.extend(corners);
        self.faces.push(Face {
            first,
            count: self.points.len() as u32 - first,
            normal,
        });
    }

    /// Close the faces added since `first` into one solid, if it reaches
    /// into `bounds`.
    fn solid(&mut self, first: usize, sheet: bool, surface: Surface, bounds: (Vec2, Vec2)) {
        let Some(point) = self.faces.get(first).map(|f| f.first as usize) else {
            return;
        };
        let (min, max) = self.points[point..]
            .iter()
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(min, max), &p| {
                (min.min(p), max.max(p))
            });
        if min.x > bounds.1.x || max.x < bounds.0.x || min.z > bounds.1.y || max.z < bounds.0.y {
            self.points.truncate(point);
            self.faces.truncate(first);
            return;
        }
        self.solids.push(Solid {
            min,
            max,
            first: first as u32,
            count: (self.faces.len() - first) as u32,
            sheet,
            boxed: false,
            surface,
        });
    }

    fn add(&mut self, shape: &dyn Shape, pose: &Pose, surface: Surface, bounds: (Vec2, Vec2)) {
        let world = |p: Vector| Vec3::from((*pose * p).to_array());
        let turn = |n: Vector| Vec3::from((pose.rotation * n).to_array());
        if let Some(compound) = shape.as_compound() {
            // A chunk can spread past the tile: skip the parts that do not
            // come near before building them.
            for (part, shape) in compound.shapes() {
                let at = *pose * *part;
                let aabb = shape.compute_aabb(&at);
                if aabb.mins.x <= bounds.1.x
                    && aabb.maxs.x >= bounds.0.x
                    && aabb.mins.z <= bounds.1.y
                    && aabb.maxs.z >= bounds.0.y
                {
                    self.add(shape.as_ref(), &at, surface, bounds);
                }
            }
        } else if let Some(cuboid) = shape.as_cuboid() {
            self.cuboid(cuboid.half_extents, Vector::ZERO, pose, surface, bounds);
        } else if let Some(hull) = shape.as_convex_polyhedron() {
            let first = self.faces.len();
            let points = hull.points();
            for face in hull.faces() {
                let from = face.first_vertex_or_edge as usize;
                let ids =
                    &hull.vertices_adj_to_face()[from..from + face.num_vertices_or_edges as usize];
                self.face(
                    ids.iter().map(|&i| world(points[i as usize])),
                    turn(face.normal),
                );
            }
            self.solid(first, false, surface, bounds);
        } else if let Some(mesh) = shape.as_trimesh() {
            for (index, triangle) in mesh.triangles().enumerate() {
                let corners = [world(triangle.a), world(triangle.b), world(triangle.c)];
                let normal = (corners[1] - corners[0])
                    .cross(corners[2] - corners[0])
                    .normalize_or_zero();
                let surface = match surface {
                    Surface::Map { collider, .. } => Surface::Map {
                        collider,
                        triangle: index as u32,
                    },
                    other => other,
                };
                let first = self.faces.len();
                self.face(corners, normal);
                self.solid(first, true, surface, bounds);
            }
        } else {
            // Round shapes, which no brick or map has so far: their box.
            let aabb = shape.compute_local_aabb();
            self.cuboid(aabb.half_extents(), aabb.center(), pose, surface, bounds);
        }
    }

    fn cuboid(
        &mut self,
        half: Vector,
        centre: Vector,
        pose: &Pose,
        surface: Surface,
        bounds: (Vec2, Vec2),
    ) {
        let first = self.faces.len();
        for axis in 0..3 {
            for sign in [-1.0, 1.0] {
                let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[a, b]| {
                    let mut p = Vector::ZERO;
                    p[axis] = sign * half[axis];
                    p[(axis + 1) % 3] = a * half[(axis + 1) % 3];
                    p[(axis + 2) % 3] = b * half[(axis + 2) % 3];
                    Vec3::from((*pose * (centre + p)).to_array())
                });
                let mut normal = Vector::ZERO;
                normal[axis] = sign;
                self.face(corners, Vec3::from((pose.rotation * normal).to_array()));
            }
        }
        let solids = self.solids.len();
        self.solid(first, false, surface, bounds);
        // Each turned axis lying on a world axis: the cuboid is its box.
        let square = [Vector::X, Vector::Y, Vector::Z]
            .iter()
            .all(|&axis| (pose.rotation * axis).abs().max_element() > 1.0 - 1e-5);
        if square && let Some(solid) = self.solids.get_mut(solids) {
            solid.boxed = true;
        }
    }
}
