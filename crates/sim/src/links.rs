//! Linked bricks ([`bri_content::brick::Link`]): which placed brick each
//! leads to, and its open sides in world space. A pure function of the
//! world's bricks, so the host (crossing) and each player's game (views,
//! prediction) agree without anything sent: two bricks of one owner with
//! the same brick name are linked whatever their definitions, and more
//! than two form a ring in brick id order, each leading to the next, as
//! v20 teledoors of one name do. A floor portal therefore pairs with a
//! ceiling portal even though they are different definitions.
use crate::definitions::Definitions;
use bri_content::{
    brick::Face,
    passage::{Passage, Passages},
};
use bri_world::{Brick, BrickId, ContentRef, OwnerId};
use glam::{Affine3A, Quat, Vec3};
use std::collections::{BTreeMap, BTreeSet};

/// What links bricks: their owner and name (ignoring case). The
/// definition is deliberately not part of it, so a floor portal pairs with
/// a ceiling portal of another definition that shares its name.
type Key = (OwnerId, String);

/// None for a brick that does not link; Some(None) for one that could but
/// has no name.
fn key(brick: &Brick, definitions: &Definitions) -> Option<Option<Key>> {
    let ContentRef::Resolved(definition) = &brick.definition else {
        return None;
    };
    definitions.entries.get(definition)?.link.as_ref()?;
    Some(
        brick
            .name
            .as_deref()
            .filter(|n| !n.is_empty())
            .map(|name| (brick.owner, name.to_ascii_lowercase())),
    )
}

/// One open side of a linked brick, in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub brick: BrickId,
    pub partner: BrickId,
    pub face: Face,
    /// Whether it leads somewhere: a partner stands behind it and the
    /// partner's exit opening has this one's footprint — a mismatched
    /// mouth stays shut, as an unlinked one does (`partner` is itself
    /// when not).
    pub linked: bool,
    /// The picture: corners counterclockwise seen from in front.
    pub view: [Vec3; 4],
    /// Where bodies pass (`carry` takes them to the partner).
    pub passage: Passage,
}

/// The open sides of `brick`, linked to `partner`. The two may be
/// definitions apart (a floor portal and a ceiling portal); each side's
/// carry is computed from both meshes and open sides.
pub fn sides(
    definitions: &Definitions,
    id: BrickId,
    brick: &Brick,
    partner_id: BrickId,
    partner: &Brick,
) -> Vec<Side> {
    let Ok(definition) = definitions.get(brick) else {
        return vec![];
    };
    let Some(link) = &definition.link else {
        return vec![];
    };
    let mesh = &definition.mesh;
    // The partner may be a different definition (a floor leading to a
    // ceiling): its own mesh places the exit opening and its own open sides
    // decide whether crossing is a doorway or a turn. Unpaired, the partner
    // is this brick, so this is its own mesh and faces all over.
    let (partner_mesh, partner_faces): (&bri_content::brick::Brick, &[Face]) =
        match definitions.get(partner) {
            Ok(other) => (
                &other.mesh,
                other.link.as_ref().map_or(&[], |l| l.faces.as_slice()),
            ),
            Err(_) => (mesh, link.faces.as_slice()),
        };
    let here = Affine3A::from_mat4(brick.transform());
    let there = Affine3A::from_mat4(partner.transform());
    link.views(mesh)
        .into_iter()
        .zip(link.passages(mesh))
        .map(|(view, pass)| {
            let point = |p: Vec3| here.transform_point3(p);
            let vector = |v: Vec3| here.transform_vector3(v);
            let corners = |o: &bri_content::brick::Opening| {
                let (du, dv) = (o.u * o.half.x, o.v * o.half.y);
                // A millimetre out, so the picture draws over the brick.
                let c = o.centre + o.normal * 0.001;
                [c - du - dv, c + du - dv, c + du + dv, c - du + dv].map(point)
            };
            // Only equal footprints pair: the carry is rigid, so mapping a
            // mouth onto a differently sized or turned one would stretch
            // the world seen through the pair or squash its collision. A
            // side whose mouths do not match stays shut, as an unlinked
            // one does.
            let mouth = link.carry(mesh, view.face, partner_mesh, partner_faces);
            let to = link.passage(partner_mesh, link.exit(view.face, partner_faces));
            let (_, turn, _) = mouth.to_scale_rotation_translation();
            let paired = same_mouth(&pass, &to, turn);
            Side {
                brick: id,
                partner: partner_id,
                face: view.face,
                linked: partner_id != id && paired,
                view: corners(&view),
                passage: Passage {
                    brick: id,
                    centre: point(pass.centre),
                    normal: vector(pass.normal),
                    u: vector(pass.u),
                    v: vector(pass.v),
                    half: pass.half,
                    // The face's distance from the plane in world units —
                    // how deep the mouth reaches into the slab.
                    depth: mesh.half_extent(pass.normal) * 2.0 * link.depth,
                    carry: there * mouth * here.inverse(),
                },
            }
        })
        .collect()
}

/// Whether the carry's turn lays `from`'s mouth exactly onto `to`'s: each
/// of its edges lands along one of `to`'s with the same half. The two
/// mouths may name the same rectangle on different axes (a doorway's
/// north and south sides do), so either edge pairing counts. A rigid
/// carry cannot lay one mouth onto a differently sized or turned one
/// without stretching the world seen through the pair or squashing its
/// collision, so mouths that do not match this do not pair.
fn same_mouth(
    from: &bri_content::brick::Opening,
    to: &bri_content::brick::Opening,
    turn: Quat,
) -> bool {
    let aligned = |a: Vec3, ha: f32, b: Vec3, hb: f32| {
        a.dot(b).abs() > 0.999 && (ha - hb).abs() < 1e-4
    };
    let (u, v) = (turn * from.u, turn * from.v);
    (aligned(u, from.half.x, to.u, to.half.x) && aligned(v, from.half.y, to.v, to.half.y))
        || (aligned(u, from.half.x, to.v, to.half.y) && aligned(v, from.half.y, to.u, to.half.x))
}

/// The linked bricks of a world, kept up to date as bricks change.
#[derive(Default)]
pub struct Links {
    /// Every brick of a linking definition, by what links it.
    members: BTreeMap<BrickId, Option<Key>>,
    rings: BTreeMap<Key, BTreeSet<BrickId>>,
    /// Bricks to look at again before the links are next read.
    pending: BTreeSet<BrickId>,
    /// Every side, linked or not, rebuilt after a change.
    sides: Vec<Side>,
    passages: Passages,
    /// Changes whenever the sides do.
    generation: u64,
}
impl Links {
    /// Note that `id` may have changed (placed, removed, renamed, turned).
    /// Cheap: only bricks that are or may become links need noting, and
    /// the caller may filter by [`Self::may_link`].
    pub fn touch(&mut self, id: BrickId) {
        self.pending.insert(id);
    }
    /// Whether a brick could be linked (its definition links), or was.
    pub fn may_link(&self, id: BrickId, brick: Option<&Brick>, definitions: &Definitions) -> bool {
        self.members.contains_key(&id)
            || brick.is_some_and(|b| definitions.get(b).is_ok_and(|d| d.link.is_some()))
    }
    /// Forget everything and read `bricks` whole.
    pub fn reset(&mut self, bricks: &bri_world::Bricks, definitions: &Definitions) {
        self.members.clear();
        self.rings.clear();
        self.pending.clear();
        let has_links = definitions.entries.values().any(|d| d.link.is_some());
        if has_links {
            for (id, brick) in bricks {
                if let Some(key) = key(brick, definitions) {
                    self.join(*id, key);
                }
            }
        }
        self.rebuild(bricks, definitions);
    }
    /// Apply the bricks noted since the last read. Returns whether any
    /// side changed.
    pub fn flush(&mut self, bricks: &bri_world::Bricks, definitions: &Definitions) -> bool {
        if self.pending.is_empty() {
            return false;
        }
        for id in std::mem::take(&mut self.pending) {
            if let Some(Some(old)) = self.members.remove(&id)
                && let Some(ring) = self.rings.get_mut(&old)
            {
                ring.remove(&id);
                if ring.is_empty() {
                    self.rings.remove(&old);
                }
            }
            if let Some(key) = bricks.get(&id).and_then(|b| key(b, definitions)) {
                self.join(id, key);
            }
        }
        let sides = std::mem::take(&mut self.sides);
        self.rebuild(bricks, definitions);
        sides != self.sides
    }
    fn join(&mut self, id: BrickId, key: Option<Key>) {
        if let Some(key) = &key {
            self.rings.entry(key.clone()).or_default().insert(id);
        }
        self.members.insert(id, key);
    }
    fn rebuild(&mut self, bricks: &bri_world::Bricks, definitions: &Definitions) {
        self.sides.clear();
        // Linked bricks show and lead to their partner; the rest show plain
        // glass and, if bodies could pass, are shut panes.
        let ids: Vec<BrickId> = self.members.keys().copied().collect();
        for id in ids {
            let Some(brick) = bricks.get(&id) else {
                continue;
            };
            let partner = self.partner(id).unwrap_or(id);
            let Some(other) = bricks.get(&partner) else {
                continue;
            };
            self.sides
                .extend(sides(definitions, id, brick, partner, other));
        }
        let passes = |s: &&Side| {
            bricks
                .get(&s.brick)
                .and_then(|b| definitions.get(b).ok())
                .and_then(|d| d.link.as_ref())
                .is_some_and(|l| l.pass)
        };
        let (open, shut): (Vec<&Side>, Vec<&Side>) =
            self.sides.iter().filter(passes).partition(|s| s.linked);
        self.passages = Passages {
            list: open.into_iter().map(|s| s.passage).collect(),
            closed: shut.into_iter().map(|s| s.passage).collect(),
        };
        self.generation = self.generation.wrapping_add(1);
    }
    /// The brick `id` leads to, if it is linked.
    pub fn partner(&self, id: BrickId) -> Option<BrickId> {
        let ring = self.rings.get(self.members.get(&id)?.as_ref()?)?;
        if ring.len() < 2 {
            return None;
        }
        ring.range(id + 1..)
            .next()
            .or_else(|| ring.iter().next())
            .copied()
    }
    /// Every side of every brick of a linking definition.
    pub fn sides(&self) -> &[Side] {
        &self.sides
    }
    /// The openings bodies pass through.
    pub fn passages(&self) -> &Passages {
        &self.passages
    }
    /// The openings of passable bricks with no partner, which stay shut.
    pub fn closed(&self) -> &[Passage] {
        &self.passages.closed
    }
    /// Changes whenever the sides do (only after a flush or reset).
    pub fn generation(&self) -> u64 {
        self.generation
    }
    /// Bricks of linking definitions, linked or not.
    pub fn members(&self) -> impl Iterator<Item = BrickId> + '_ {
        self.members.keys().copied()
    }
}
