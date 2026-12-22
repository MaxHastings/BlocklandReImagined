//! What a bot fights with: the reach and range band of one weapon.

/// What the held weapon wants: how far it reaches and how its shots fly.
#[derive(Clone, Copy, Debug)]
pub(super) struct Weapon {
    pub(super) melee: bool,
    /// Its trigger is held down on target rather than tapped (`BotUse`).
    pub(super) hold: bool,
    /// It fires on letting go after holding (`Image::charges`): held down
    /// while it charges, let go once letting go fires.
    pub(super) charge: bool,
    /// Closest it is used from, when its data says (`BotUse::near`).
    pub(super) near: Option<f32>,
    pub(super) reach: f32,
    pub(super) speed: f32,
    /// Downward acceleration of its projectile, units per second squared.
    pub(super) fall: f32,
    /// Its explosion's radius, kept clear of.
    pub(super) splash: f32,
    /// How far each of its projectiles may turn off the aim, in radians
    /// (`Shot::spread`): a scattering weapon closes in to land them.
    pub(super) spread: f32,
}
/// Half the width a scattering weapon's spread may cover where it fights:
/// a little over a body's height, so some of its shot lands on a target
/// that strafes and hops, and not every pellet (`fair_hit_rate`).
pub(super) const SPREAD_BODY: f32 = 3.5;
/// The nearest a scattering weapon's band ends, however wide its spread.
pub(super) const SPREAD_MIN_FAR: f32 = 3.0;
/// How far above the feet a splash weapon aims.
pub(super) const FEET_AIM: f32 = 0.2;
/// The share of its reach a melee weapon swings from: inside it, so a
/// step back by the target does not leave the swing short.
pub(super) const MELEE_BAND_SHARE: f32 = 0.8;
/// The farthest a melee weapon swings from however short it reaches: about
/// an arm's length, so a body never presses into its target to swing.
pub(super) const MELEE_BAND_MIN: f32 = 1.2;
/// The share of its reach a ranged weapon fights from: inside it, so its
/// shots still land on a target backing off.
pub(super) const RANGED_BAND_SHARE: f32 = 0.7;
/// The nearest and farthest a ranged weapon's band ends, whatever it
/// reaches: closer is a brawl, farther is past where a player picks a
/// target out to shoot at.
pub(super) const RANGED_BAND_FAR: std::ops::RangeInclusive<f32> = 6.0..=40.0;
/// The share of its band's far end the near end may come out to, so a band
/// always has room to back into.
pub(super) const RANGED_NEAR_SHARE: f32 = 0.75;
/// The least room between a ranged band's ends, wider for a single shot
/// than a scattering one (which needs to close in to land its spread).
pub(super) const BAND_ROOM: f32 = 4.0;
pub(super) const SPREAD_BAND_ROOM: f32 = 2.0;
/// The least standoff for any ranged weapon.
pub(super) const MIN_STANDOFF: f32 = 5.0;
/// An attack that reaches less than this is a swing or a stab, fought up
/// close, whatever its image says.
pub(super) const MELEE_REACH_LIMIT: f32 = 6.0;
/// How far a melee image reaches when neither its data nor a projectile
/// says.
pub(super) const MELEE_DEFAULT_REACH: f32 = 3.0;
impl Weapon {
    /// The nearest a ranged weapon with this blast is fought from, when its
    /// data does not say: outside the blast on its target. Whether a shot
    /// from nearer, or one that goes off short, would hurt its holder is
    /// each shot's own judgement (`harm::shot_harm`).
    pub(super) fn standoff(splash: f32) -> f32 {
        splash.max(MIN_STANDOFF)
    }
    /// Closest and farthest it likes to fight from.
    pub(super) fn band(&self) -> (f32, f32) {
        if self.melee {
            (0.0, (self.reach * MELEE_BAND_SHARE).max(MELEE_BAND_MIN))
        } else {
            let mut far = (self.reach * RANGED_BAND_SHARE)
                .clamp(*RANGED_BAND_FAR.start(), *RANGED_BAND_FAR.end())
                .min(self.reach);
            // A scattering weapon lands its shot where its spread is still
            // about a body wide: farther, most of it flies past.
            if self.spread > 0.0 {
                far = far.min((SPREAD_BODY / self.spread.tan()).max(SPREAD_MIN_FAR));
            }
            let near = self
                .near
                .unwrap_or(Self::standoff(self.splash))
                .min(far * RANGED_NEAR_SHARE);
            let room = if self.spread > 0.0 {
                SPREAD_BAND_ROOM
            } else {
                BAND_ROOM
            };
            (near, far.max(near + room).min(self.reach))
        }
    }
}
