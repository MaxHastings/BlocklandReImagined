//! Openings that carry what crosses them somewhere else: the sides of
//! linked bricks ([`crate::brick::Link`]) as they stand in a world. Players,
//! vehicles, items and projectiles all move through them with these same
//! rules, on the host and in each player's prediction alike.
use bri_console::Clamp;
use glam::{Affine3A, Quat, Vec2, Vec3};

/// One opening in world space. Something crossing it from the front
/// (`normal` side) to the back inside its rectangle is carried by `carry`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    /// The linked brick the opening belongs to.
    pub brick: u64,
    pub centre: Vec3,
    /// Unit, out of the front.
    pub normal: Vec3,
    /// Unit in-plane axes and the half size along each.
    pub u: Vec3,
    pub v: Vec3,
    pub half: Vec2,
    /// How far the opening's face stands from its plane, in world units:
    /// where a floor or ceiling opening's mouth reaches, ground set flush
    /// with the slab resting at that distance above the plane.
    pub depth: f32,
    /// Takes a point behind this opening to where it is behind the
    /// partner's: quarter turns, as bricks turn, and the offset from one
    /// opening's centre scaled along each world axis onto the other's,
    /// so a big opening's edge meets a small partner's inside it. The
    /// scale maps points; a direction is the carry's turn of it, which
    /// `to_scale_rotation_translation` gives as its rotation.
    pub carry: Affine3A,
}
impl Passage {
    /// Signed distance in front of the opening's plane.
    pub fn side(&self, p: Vec3) -> f32 {
        self.normal.dot(p - self.centre)
    }
    /// Whether `p`, projected onto the plane, lies within the opening
    /// grown by `margin`.
    pub fn within(&self, p: Vec3, margin: f32) -> bool {
        let d = p - self.centre;
        d.dot(self.u).abs() <= self.half.x + margin && d.dot(self.v).abs() <= self.half.y + margin
    }
    /// The fraction of the way from `a` to `b` where it goes in through
    /// the opening, front to back.
    pub fn crossing(&self, a: Vec3, b: Vec3) -> Option<f32> {
        let (sa, sb) = (self.side(a), self.side(b));
        if !(sa > 0.0 && sb <= 0.0) {
            return None;
        }
        let t = sa / (sa - sb);
        self.within(a.lerp(b, t), 0.0).then_some(t)
    }
    /// The four corners, counterclockwise seen from the front.
    pub fn corners(&self) -> [Vec3; 4] {
        let (du, dv) = (self.u * self.half.x, self.v * self.half.y);
        [
            self.centre - du - dv,
            self.centre + du - dv,
            self.centre + du + dv,
            self.centre - du + dv,
        ]
    }
    /// World box of the opening, grown by `margin` every way.
    pub fn bounds(&self, margin: f32) -> (Vec3, Vec3) {
        let reach = self.u.abs() * self.half.x + self.v.abs() * self.half.y + Vec3::splat(margin);
        (self.centre - reach, self.centre + reach)
    }
    /// Whether a floor or ceiling opening's mouth commits a body whose
    /// centre is at `centre`, whose closest point toward the plane is
    /// `closest_side` in front of it, and whose velocity is `velocity`:
    /// the centre still in front, within the rectangle, the closest point
    /// at or within the opening's face (plus a hair) so the body is
    /// resting in or entering the mouth's column rather than flying over
    /// it, and the body at rest or moving toward the opening, never away
    /// from it (a body leaving a mouth keeps leaving). A slab set flush
    /// with the ground leaves that ground above its plane, where a
    /// falling body comes to rest without ever crossing; the mouth
    /// commits it anyway, so ragdolls, debris and items travel where
    /// players do. Wall openings commit only by crossing, so they answer
    /// `false`.
    pub fn at_mouth(&self, centre: Vec3, closest_side: f32, velocity: Vec3) -> bool {
        self.normal.abs().dot(Vec3::Y) > 0.9
            && velocity.dot(self.normal) <= 0.0
            && self.side(centre) > 0.0
            && closest_side <= self.depth + MOUTH
            && self.within(centre, 0.0)
    }
    /// The rigid move that carries a body out of this opening's mouth: one
    /// [`at_mouth`] commits — its centre at `centre`, reaching `extent`
    /// toward the plane along its lowest/highest reach, moving with
    /// `velocity` — lands out of the partner's opening, on the side the
    /// partner opens to and clear of its slab, turned as the carry turns and
    /// laid where it went in across the opening. This is not the carry
    /// itself: the carry takes what crosses to the partner's *back*, which
    /// would stand a body that never crossed in the solid behind the partner
    /// slab. The mouth instead sets it out the partner's *front*, far enough
    /// along the partner's normal that the body's own reach does not stand
    /// back in the mouth — which would carry it straight through again.
    /// `None` for a wall opening (which commits only by crossing) or a body
    /// the mouth does not hold.
    pub fn mouth_carry(&self, centre: Vec3, extent: f32, velocity: Vec3) -> Option<Affine3A> {
        let side = self.side(centre);
        if !self.at_mouth(centre, side - extent, velocity) {
            return None;
        }
        // The partner's opening: this one's carry sets its centre there, and
        // its normal is the carry's turn of this one's, flipped — what goes
        // in one's front comes out of the partner's front.
        let (_, turn, _) = self.carry.to_scale_rotation_translation();
        let there = self.carry.transform_point3(self.centre);
        let out = -self.carry.transform_vector3(self.normal);
        // The body's reach across this opening, turned onto the partner's
        // plane, so it comes out where it went in.
        let across = self
            .carry
            .transform_vector3(centre - self.centre - self.normal * side);
        // Stood off this opening's own face-to-plane distance — the carry
        // reads the partner's opening at this link's depth, so the pair's
        // slabs stand alike — twice the mouth's hair, clear of the
        // partner's own mouth band, plus the body's reach.
        let stand_off = self.depth + 2.0 * MOUTH + extent;
        let moved = there + out * stand_off + across;
        Some(Affine3A::from_rotation_translation(turn, moved - turn * centre))
    }
}

/// How far past a floor or ceiling opening's face its mouth still
/// commits: a body resting on the face, or a hair into it, is in the
/// opening's column, not above it.
pub const MOUTH: f32 = 0.1;

/// Most openings one move is carried through (two openings facing each
/// other a hair apart could otherwise hand a point back and forth).
pub const MAX_CARRIES: usize = 4;

/// How far past a partner's plane a carried move starts again. A carried
/// point lands on that plane only to within rounding, and a doorway's two
/// openings share one plane back to back, so without this hair the rest of
/// the move could go in through the other one and be carried straight back.
pub const PAST: f32 = 1e-4;

/// Every opening in a world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Passages {
    pub list: Vec<Passage>,
    /// Openings with nowhere to lead: shut panes (their `carry` unused).
    pub closed: Vec<Passage>,
}
impl Passages {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && self.closed.is_empty()
    }
    /// The first opening the move from `a` to `b` goes in through, and how
    /// far along.
    pub fn first(&self, a: Vec3, b: Vec3) -> Option<(&Passage, f32)> {
        self.list
            .iter()
            .filter_map(|p| Some((p, p.crossing(a, b)?)))
            .min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.brick.cmp(&y.0.brick)))
    }
    /// Follow a move from `a` to `b` through the openings it crosses:
    /// where it ends and every carry applied, composed (None when it went
    /// through none).
    pub fn travel(&self, a: Vec3, b: Vec3) -> (Vec3, Option<Affine3A>) {
        let (mut a, mut b, mut total) = (a, b, None::<Affine3A>);
        for _ in 0..MAX_CARRIES {
            let Some((passage, t)) = self.first(a, b) else {
                break;
            };
            let carry = passage.carry;
            // The rest of the move continues from the far side.
            a = carry.transform_point3(a.lerp(b, t));
            b = carry.transform_point3(b);
            total = Some(carry * total.unwrap_or(Affine3A::IDENTITY));
            // Past the plane by a hair, so it is not met again.
            let rest = b - a;
            if rest.length_squared() < 1e-12 {
                break;
            }
            a += rest.normalize() * PAST.min(rest.length());
        }
        (b, total)
    }
    /// The rigid move of the opening whose mouth commits a body: its centre
    /// at `centre`, its reach toward the plane `extent` and its velocity
    /// `velocity` (see [`Passage::mouth_carry`]), or None when no opening's
    /// mouth holds it. Ragdolls, debris and items resting in or entering a
    /// floor or ceiling opening's column — as on ground set flush with the
    /// slab — travel out of the partner this way, where players cross.
    pub fn mouth(&self, centre: Vec3, extent: f32, velocity: Vec3) -> Option<Affine3A> {
        self.list
            .iter()
            .find_map(|passage| passage.mouth_carry(centre, extent, velocity))
    }
    /// A sight (a ray) from `from` along unit `direction` for `length`,
    /// through the openings it goes in by: one straight leg per side, in
    /// order. Where things meet it is up to the caller, leg by leg: a hit
    /// on a leg ends the sight there.
    pub fn sight(&self, from: Vec3, direction: Vec3, length: f32) -> Vec<Leg> {
        let mut legs = Vec::new();
        let (mut from, mut direction, mut start) = (from, direction, 0.0);
        let mut carry = Affine3A::IDENTITY;
        for _ in 0..=MAX_CARRIES {
            let left = length - start;
            if left <= 0.0 {
                break;
            }
            let opening = self.first(from, from + direction * left);
            let span = opening.map_or(left, |(_, t)| left * t);
            legs.push(Leg {
                from,
                direction,
                start,
                length: span,
                carry,
            });
            let Some((passage, _)) = opening else {
                break;
            };
            // On from the partner's side, past its plane by a hair.
            let end = passage.carry.transform_point3(from + direction * span);
            // A direction is the carry's turn of it: the scale maps
            // positions, and would shear the heading off another size.
            direction = (carry_turn(&passage.carry) * direction).normalize();
            from = end + direction * PAST;
            start += span + PAST;
            carry = passage.carry * carry;
        }
        legs
    }
    /// The straight ways from `a` to `b` no longer than `reach`: across,
    /// and in through each one opening that carries a sight from `a` on to
    /// `b`. Each is a sight ([`Self::sight`]) aimed at its `aim` that ends
    /// at `b`, as a shot fired at it would; what stands in its way is the
    /// caller's to find, leg by leg. What a bot sees and aims by.
    pub fn ways(&self, a: Vec3, b: Vec3, reach: f32) -> impl Iterator<Item = Way> + '_ {
        let across = std::iter::once((b, None));
        // `b` as seen from in front of an opening: where it would be if the
        // partner's side stood right behind it.
        let through = self
            .list
            .iter()
            .map(move |p| (p.carry.inverse().transform_point3(b), Some(p.carry)));
        across.chain(through).filter_map(move |(aim, carry)| {
            let length = a.distance(aim);
            if !(1e-3..=reach).contains(&length) {
                return None;
            }
            let legs = self.sight(a, (aim - a) / length, length);
            // Through that one opening, or none, and out at `b`.
            let openings = usize::from(carry.is_some());
            (legs.len() == openings + 1 && legs.last()?.at(length).distance(b) < 1e-3)
                .then_some(Way { aim, carry, length })
        })
    }
    /// A sight ([`Self::sight`]) asking `meet` what it meets on each leg
    /// in turn: the first answer and the leg it came on. Everything that
    /// aims (tools, clicks, the brick in hand) looks through openings this
    /// one way.
    pub fn cast<H, E>(
        &self,
        from: Vec3,
        direction: Vec3,
        length: f32,
        mut meet: impl FnMut(&Leg) -> Result<Option<H>, E>,
    ) -> Result<Option<(H, Leg)>, E> {
        for leg in self.sight(from, direction, length) {
            if let Some(hit) = meet(&leg)? {
                return Ok(Some((hit, leg)));
            }
        }
        Ok(None)
    }
    /// The shortest straight way from `a` to `b`: how long it is, and the
    /// carry of the one opening it goes in through, if it is shorter that
    /// way than straight across. Reaches are measured along it, so
    /// something seen through a portal is as near as it looks.
    pub fn shortest(&self, a: Vec3, b: Vec3) -> (f32, Option<Affine3A>) {
        self.list
            .iter()
            .filter_map(|p| {
                let back = p.carry.inverse().transform_point3(b);
                p.crossing(a, back)?;
                Some((a.distance(back), Some(p.carry)))
            })
            .fold((a.distance(b), None), |best, way| {
                if way.0 < best.0 { way } else { best }
            })
    }
    /// How a replicated body seen at `a` and then at `b` got there: the
    /// carry of the opening it went through in between, when that is a
    /// shorter way than straight across (poses are sent a tick or more
    /// apart, so the crossing itself is never seen).
    pub fn bridge(&self, a: Vec3, b: Vec3) -> Option<Affine3A> {
        self.shortest(a, b).1
    }
    /// The openings whose front `p` is in and whose rectangle, grown by
    /// `reach`, lies within `reach` of it: the ones a body there may be
    /// part way through.
    pub fn near(&self, p: Vec3, reach: f32) -> impl Iterator<Item = &Passage> {
        self.list.iter().filter(move |o| {
            let side = o.side(p);
            side > -1e-4 && side <= reach && o.within(p, reach)
        })
    }
}

/// One straight stretch of a sight ([`Passages::sight`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub from: Vec3,
    /// Unit.
    pub direction: Vec3,
    /// How far along the whole sight it begins, and how long it is.
    pub start: f32,
    pub length: f32,
    /// Takes a point where the sight began to where this leg is: the
    /// openings before it, composed (identity on the first).
    pub carry: Affine3A,
}
impl Leg {
    /// Where the sight is `distance` along it, when that is on this leg.
    pub fn at(&self, distance: f32) -> Vec3 {
        self.from + self.direction * (distance - self.start)
    }
    /// How far `p` is from this leg.
    pub fn off(&self, p: Vec3) -> f32 {
        let along = (p - self.from)
            .dot(self.direction)
            .clamped(0.0, self.length);
        p.distance(self.from + self.direction * along)
    }
}

/// One straight way between two points ([`Passages::ways`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// The point to look or shoot at: the far end itself, or it as seen
    /// through the opening.
    pub aim: Vec3,
    /// The opening's carry, for a way through one.
    pub carry: Option<Affine3A>,
    /// How far it goes.
    pub length: f32,
}
impl Way {
    /// A point near the far end as seen along this way (`carry` undone).
    pub fn seen(&self, p: Vec3) -> Vec3 {
        self.carry.map_or(p, |c| c.inverse().transform_point3(p))
    }
    /// A direction at the far end as seen along this way.
    pub fn seen_vector(&self, v: Vec3) -> Vec3 {
        self.carry.map_or(v, |c| {
            // A direction is the carry's turn undone, not its scaled
            // inverse, which would shear it off an opening of another size.
            carry_turn(&c).inverse() * v
        })
    }
}

/// The turn of a carry: its rotation alone. A carry's scale maps points
/// between openings of different sizes; a direction — a velocity, a
/// facing, a normal — takes the turn, which the scale would shear.
pub fn carry_turn(carry: &Affine3A) -> Quat {
    carry.to_scale_rotation_translation().1
}

/// A direction's heading after `carry` turns it: the yaw (native, 0 facing
/// -Z, turning toward +X) that `yaw` becomes.
pub fn carried_yaw(carry: &Affine3A, yaw: f32) -> f32 {
    // A heading is a direction: the carry's turn of it, not its scaled
    // transform, which would shear the yaw off an opening of another size.
    let turn = carry_turn(carry);
    let forward = turn * Vec3::new(yaw.sin(), 0.0, -yaw.cos());
    if forward.x.abs() + forward.z.abs() < 1e-6 {
        return yaw;
    }
    forward.x.atan2(-forward.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2x3 opening in the plane z = 0 facing +z, carried by `carry`.
    fn door(carry: Affine3A) -> Passage {
        Passage {
            brick: 1,
            centre: Vec3::new(0.0, 1.5, 0.0),
            normal: Vec3::Z,
            u: Vec3::X,
            v: Vec3::Y,
            half: Vec2::new(1.0, 1.5),
            depth: 0.1,
            carry,
        }
    }

    /// A 2x2 floor opening in the plane y = 1 facing up, its face a tenth
    /// above the plane: a plate's slab with the opening at its middle, as
    /// the flush portal bricks are.
    fn floor(carry: Affine3A) -> Passage {
        Passage {
            brick: 2,
            centre: Vec3::new(0.0, 1.0, 0.0),
            normal: Vec3::Y,
            u: Vec3::X,
            v: Vec3::Z,
            half: Vec2::new(1.0, 1.0),
            depth: 0.1,
            carry,
        }
    }

    #[test]
    fn a_mouth_commits_what_rests_in_its_column_but_not_what_flies_over() {
        let carry = Affine3A::IDENTITY;
        let opening = floor(carry);
        // A body resting on the slab's top face, flush with the ground
        // above: its closest point sits at the face, the depth above the
        // plane. The mouth commits it.
        assert!(opening.at_mouth(Vec3::new(0.2, 1.3, 0.0), 0.1, Vec3::ZERO));
        // Entering the column from above: committed.
        assert!(
            opening.at_mouth(Vec3::new(0.0, 1.05, 0.0), 0.0, Vec3::NEG_Y * 2.0)
        );
        // Flying over the opening, above the mouth: not committed.
        assert!(!opening.at_mouth(Vec3::new(0.0, 2.0, 0.0), 0.6, Vec3::ZERO));
        // Beside the opening, or behind its plane (crossing's work): not.
        assert!(!opening.at_mouth(Vec3::new(1.5, 1.3, 0.0), 0.1, Vec3::ZERO));
        assert!(!opening.at_mouth(Vec3::new(0.0, 0.5, 0.0), -0.5, Vec3::ZERO));
        // A body leaving the mouth (rising away from a floor's) keeps
        // leaving rather than being committed back.
        assert!(!opening.at_mouth(Vec3::new(0.0, 1.05, 0.0), 0.0, Vec3::Y * 2.0));
    }

    #[test]
    fn a_wall_opening_never_commits_by_mouth() {
        let door = door(Affine3A::IDENTITY);
        // A body resting against a wall opening's face is met by crossing
        // only: the mouth is a wall's, not a floor's.
        assert!(!door.at_mouth(Vec3::new(0.0, 1.5, 0.3), 0.3, Vec3::ZERO));
    }

    #[test]
    fn a_mouth_carries_a_resting_body_out_of_the_partners_front() {
        // A floor opening (y = 1, facing up) paired with a ceiling opening
        // at y = 6 facing down: a doorway, so the carry is a straight move.
        let carry = Affine3A::from_translation(Vec3::new(0.0, 5.0, 0.0));
        let opening = floor(carry);
        // A body resting on the slab's top face, flush with the ground above
        // it: its centre a reach above the plane, at rest, within the rect.
        let centre = Vec3::new(0.2, 1.3, 0.0);
        let moved = opening.mouth_carry(centre, 0.2, Vec3::ZERO).unwrap();
        // Out of the partner's opening (y = 6), on the side it opens to
        // (down), clear of its slab: the centre stands off depth +
        // 2*MOUTH + extent along the partner's normal, laid where it went
        // in across (0.2 in x).
        let landed = moved.transform_point3(centre);
        assert!(landed.abs_diff_eq(Vec3::new(0.2, 5.5, 0.0), 1e-4), "{landed:?}");
        // A doorway does not turn the body it carries.
        assert!(moved.transform_vector3(Vec3::X).abs_diff_eq(Vec3::X, 1e-4));
        // Flying over the mouth, moving away from it, or beside it: no carry.
        assert!(opening.mouth_carry(Vec3::new(0.0, 2.0, 0.0), 0.2, Vec3::ZERO).is_none());
        assert!(opening.mouth_carry(centre, 0.2, Vec3::Y * 2.0).is_none());
        assert!(opening.mouth_carry(Vec3::new(1.5, 1.3, 0.0), 0.2, Vec3::ZERO).is_none());
        // A wall opening never commits by its mouth.
        assert!(door(Affine3A::IDENTITY).mouth_carry(Vec3::new(0.0, 1.5, 0.3), 0.3, Vec3::ZERO).is_none());
    }

    #[test]
    fn the_passages_mouth_finds_the_opening_holding_the_body() {
        let passages = Passages {
            list: vec![
                floor(Affine3A::from_translation(Vec3::new(0.0, 5.0, 0.0))),
                door(Affine3A::IDENTITY),
            ],
            closed: Vec::new(),
        };
        // A body resting in the floor opening's column: out of the
        // ceiling's front, stood off and laid where it went in across.
        let centre = Vec3::new(0.2, 1.3, 0.0);
        let moved = passages.mouth(centre, 0.2, Vec3::ZERO).unwrap();
        assert!(
            moved.transform_point3(centre).abs_diff_eq(Vec3::new(0.2, 5.5, 0.0), 1e-4),
            "{moved:?}"
        );
        // The wall opening never holds a body by its mouth, and a body
        // flying over the floor opening is held by nothing.
        assert!(passages.mouth(Vec3::new(0.0, 2.0, 0.0), 0.2, Vec3::ZERO).is_none());
    }

    #[test]
    fn a_ceiling_opening_commits_what_rises_into_its_column_and_not_what_falls_away() {
        // A ceiling opening in the plane y = 6 facing down, its face a
        // tenth below it.
        let ceiling = Passage {
            brick: 3,
            centre: Vec3::new(0.0, 6.0, 0.0),
            normal: Vec3::NEG_Y,
            u: Vec3::X,
            v: Vec3::Z,
            half: Vec2::new(1.0, 1.0),
            depth: 0.1,
            carry: Affine3A::from_translation(Vec3::new(0.0, -5.0, 0.0)),
        };
        // Rising into the opening's column, its highest point at the face:
        // committed.
        assert!(ceiling.at_mouth(Vec3::new(0.0, 5.7, 0.0), 0.1, Vec3::Y * 2.0));
        // Falling away from it: keeps falling rather than being committed
        // back.
        assert!(!ceiling.at_mouth(Vec3::new(0.0, 5.7, 0.0), 0.0, Vec3::NEG_Y * 2.0));
    }

    #[test]
    fn a_mouth_carried_body_does_not_stand_back_in_the_partners_mouth() {
        // The stand-off keeps the body's own reach from reaching back into
        // the partner's mouth band, where it would be carried through again.
        let carry = Affine3A::from_translation(Vec3::new(0.0, 5.0, 0.0));
        let opening = floor(carry);
        let centre = Vec3::new(0.0, 1.15, 0.0); // its reach down to the plane
        let extent = 0.15;
        let landed = opening.mouth_carry(centre, extent, Vec3::ZERO).unwrap().transform_point3(centre);
        // The partner's opening is at y = 6 facing down; the body's nearest
        // point toward it stands outside the partner's band (depth + MOUTH).
        let nearest = (6.0 - landed.y) - extent;
        assert!(nearest > opening.depth + MOUTH, "{nearest}");
    }

    #[test]
    fn a_move_through_the_opening_comes_out_of_the_partner() {
        let carry = Affine3A::from_translation(Vec3::new(10.0, 0.0, 0.0))
            * Affine3A::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let passages = Passages {
            list: vec![door(carry)],
            closed: vec![],
        };
        let (end, total) = passages.travel(Vec3::new(0.2, 1.0, 0.5), Vec3::new(0.2, 1.0, -0.5));
        let total = total.unwrap();
        assert!(end.abs_diff_eq(carry.transform_point3(Vec3::new(0.2, 1.0, -0.5)), 1e-5));
        assert_eq!(total, carry);
        // Beside the opening, from behind, or along it: no carry.
        for (a, b) in [
            (Vec3::new(1.5, 1.0, 0.5), Vec3::new(1.5, 1.0, -0.5)),
            (Vec3::new(0.0, 1.0, -0.5), Vec3::new(0.0, 1.0, 0.5)),
            (Vec3::new(0.0, 1.0, 0.5), Vec3::new(0.5, 1.0, 0.5)),
        ] {
            assert_eq!(passages.travel(a, b), (b, None));
        }
        // A heading turns with the move it carried.
        let yaw = carried_yaw(&carry, 0.0);
        let moved = carry.transform_vector3(Vec3::NEG_Z);
        assert!(Vec3::new(yaw.sin(), 0.0, -yaw.cos()).abs_diff_eq(moved, 1e-5));
    }

    #[test]
    fn a_sight_through_the_opening_goes_on_from_the_partner() {
        let carry = Affine3A::from_translation(Vec3::new(10.0, 0.0, 0.0))
            * Affine3A::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let passages = Passages {
            list: vec![door(carry)],
            closed: vec![],
        };
        let legs = passages.sight(Vec3::new(0.2, 1.0, 4.0), Vec3::NEG_Z, 10.0);
        assert_eq!(legs.len(), 2);
        assert!((legs[0].length - 4.0).abs() < 1e-5 && legs[0].carry == Affine3A::IDENTITY);
        let (far, total) = (legs[1], 4.0 + PAST);
        assert_eq!(far.carry, carry);
        assert!((far.start - total).abs() < 1e-5 && (far.start + far.length - 10.0).abs() < 1e-5);
        // Each point along it is the straight sight's, carried.
        let straight = Vec3::new(0.2, 1.0, 4.0 - 7.0);
        assert!(
            far.at(7.0)
                .abs_diff_eq(carry.transform_point3(straight), 1e-4)
        );
        assert!(far.off(far.at(7.0)) < 1e-4 && legs[0].off(far.at(7.0)) > 1.0);
        // Beside the opening: one leg, straight on.
        let legs = passages.sight(Vec3::new(1.5, 1.0, 4.0), Vec3::NEG_Z, 10.0);
        assert_eq!(legs.len(), 1);
        assert!((legs[0].length - 10.0).abs() < 1e-5);
    }

    #[test]
    fn two_openings_handing_a_point_back_stop_after_a_few_carries() {
        // Each leads straight back into the other's front.
        let back = Affine3A::from_translation(Vec3::new(0.0, 0.0, 0.2));
        let passages = Passages {
            list: vec![door(back)],
            closed: vec![],
        };
        let (_, total) = passages.travel(Vec3::new(0.0, 1.0, 0.1), Vec3::new(0.0, 1.0, -0.5));
        assert!(total.is_some());
    }

    #[test]
    fn a_point_beyond_the_partner_is_seen_through_the_opening() {
        // In through the door at z = 0 (from +z), out ten units east facing
        // +z again.
        let carry = Affine3A::from_translation(Vec3::new(10.0, 0.0, 0.0));
        let passages = Passages {
            list: vec![door(carry)],
            closed: vec![],
        };
        let (a, b) = (Vec3::new(0.0, 1.0, 4.0), Vec3::new(10.0, 1.0, -3.0));
        let ways: Vec<Way> = passages.ways(a, b, 50.0).collect();
        assert_eq!(ways.len(), 2, "across and through: {ways:?}");
        let through = ways.iter().find(|w| w.carry.is_some()).unwrap();
        assert!(through.aim.abs_diff_eq(Vec3::new(0.0, 1.0, -3.0), 1e-5));
        assert!((through.length - 7.0).abs() < 1e-4);
        // A shot at the aim arrives at `b`.
        assert!(passages.travel(a, through.aim).0.abs_diff_eq(b, 1e-4));
        // Straight across through the opening's own plane is no way: what
        // goes in comes out elsewhere.
        let behind = Vec3::new(0.0, 1.0, -3.0);
        assert!(passages.ways(a, behind, 50.0).all(|w| w.carry.is_some()));
        // Too far either way, or the opening missed: none.
        assert_eq!(passages.ways(a, b, 6.0).count(), 0);
        let wide = Vec3::new(14.0, 1.0, -3.0);
        assert!(passages.ways(a, wide, 50.0).all(|w| w.carry.is_none()));
    }
}

/// A body's passage coordinate frame. The revision records actual trips, while
/// the cumulative rigid transform distinguishes different routes after relinking.
/// It survives removal of the openings that produced it.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PassageFrame {
    pub revision: u64,
    pub rotation: [f32; 4],
    pub translation: [f32; 3],
}
impl Default for PassageFrame {
    fn default() -> Self {
        Self {
            revision: 0,
            rotation: glam::Quat::IDENTITY.to_array(),
            translation: [0.; 3],
        }
    }
}
impl PassageFrame {
    pub fn transform(&self) -> Affine3A {
        Affine3A::from_rotation_translation(
            glam::Quat::from_array(self.rotation),
            Vec3::from(self.translation),
        )
    }
    pub fn advance(&mut self, carry: &Affine3A) {
        let (_, turn, _) = carry.to_scale_rotation_translation();
        self.rotation = (turn * glam::Quat::from_array(self.rotation))
            .normalize()
            .to_array();
        self.translation = carry
            .transform_point3(Vec3::from(self.translation))
            .to_array();
        self.revision = self
            .revision
            .checked_add(1)
            .expect("Passage frame revision exhausted");
    }
    /// A canonical frame correction, not a distance or plane-side inference.
    pub fn difference(&self, before: &Self) -> Option<Affine3A> {
        (*self != *before).then(|| self.transform() * before.transform().inverse())
    }
    /// Express a vehicle's travel since boarding in its rider's body frame.
    pub fn rebased(&self, vehicle: &Self, rider: &Self) -> Option<Self> {
        let trips = self.revision.checked_sub(vehicle.revision)?;
        if self == vehicle {
            return Some(*rider);
        }
        let carry = self.transform() * vehicle.transform().inverse();
        let (_, turn, _) = carry.to_scale_rotation_translation();
        let frame = Self {
            revision: rider.revision.checked_add(trips)?,
            rotation: (turn * glam::Quat::from_array(rider.rotation))
                .normalize()
                .to_array(),
            translation: carry
                .transform_point3(Vec3::from(rider.translation))
                .to_array(),
        };
        frame.valid().then_some(frame)
    }
    pub fn valid(&self) -> bool {
        let rotation = glam::Quat::from_array(self.rotation);
        rotation.is_finite()
            && (rotation.length_squared() - 1.).abs() < 1e-3
            // Leave arithmetic headroom for replay and frame differences.
            && self.revision <= u64::MAX / 2
            && Vec3::from(self.translation).is_finite()
            && Vec3::from(self.translation).abs().max_element() <= f32::MAX / 16.
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;
    #[test]
    fn boarding_rebases_independent_vehicle_history_and_later_carries() {
        let mut vehicle = PassageFrame::default();
        vehicle.advance(&Affine3A::from_translation(Vec3::new(200., 0., 50.)));
        let mut rider = PassageFrame::default();
        rider.advance(&Affine3A::from_translation(Vec3::new(-30., 0., 2.)));
        assert_eq!(vehicle.rebased(&vehicle, &rider), Some(rider));
        let carry = Affine3A::from_rotation_translation(
            glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(0.5, 0., 0.),
        );
        let mut later = vehicle;
        later.advance(&carry);
        let mut actual_rider = rider;
        actual_rider.advance(&carry);
        let mapped = later.rebased(&vehicle, &rider).unwrap();
        assert_eq!(mapped.revision, actual_rider.revision);
        assert!(
            mapped
                .transform()
                .transform_point3(Vec3::new(1., 2., 3.))
                .abs_diff_eq(
                    actual_rider
                        .transform()
                        .transform_point3(Vec3::new(1., 2., 3.)),
                    1e-4
                )
        );
        assert!(vehicle.rebased(&later, &rider).is_none());
    }
    #[test]
    fn an_equal_revision_with_a_changed_route_has_a_real_frame_correction() {
        let a = Affine3A::from_rotation_translation(glam::Quat::IDENTITY, Vec3::new(0.5, 0., 0.));
        let b = Affine3A::from_rotation_translation(
            glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(0.5, 0., 0.),
        );
        let mut predicted = PassageFrame::default();
        predicted.advance(&a);
        let mut actual = PassageFrame::default();
        actual.advance(&b);
        assert_eq!(predicted.revision, actual.revision);
        assert_ne!(
            predicted, actual,
            "revision alone cannot identify the accepted route"
        );
        let correction = actual.difference(&predicted).unwrap();
        let point = Vec3::new(1., 2., 3.);
        assert!(
            correction
                .transform_point3(predicted.transform().transform_point3(point))
                .abs_diff_eq(actual.transform().transform_point3(point), 1e-5)
        );
        assert!(actual.valid() && predicted.valid());
    }
}
