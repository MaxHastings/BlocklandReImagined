//! Seats and riders: driven-vehicle prediction and mount poses.
use super::*;

/// Seats and riders: what the local player sits on and how riders are posed.
pub(super) struct Mounts {
    /// The vehicle seat the local player sat in last frame.
    pub(super) seated_on: Option<(u64, u8)>,
    /// Sat down in a gunner's seat and not yet looking along its turret:
    /// done on the first frame the seat's view is known, which a seat
    /// change's own frame may not be.
    pub(super) takes_turret: bool,
    /// The seat this client's moves are shaped for, sent with them: set once
    /// a new seat's view is in place, so the host reads moves made for the
    /// old seat as the old seat's.
    pub(super) seat_report: Option<bri_sim::session::SeatSince>,
    /// This frame's seat rotation for every mounted player.
    pub(super) rider_rotations: BTreeMap<bri_world::OwnerId, glam::Quat>,
    /// Rebuilt every frame in the seat frame, never the passenger-turn frame.
    pub(super) rider_fallback_hips: BTreeMap<bri_world::OwnerId, Vec3>,
    /// This frame's seat hand holds for every vehicle rider whose seat has
    /// them, right then left.
    pub(super) rider_hands:
        BTreeMap<bri_world::OwnerId, [Option<bri_content::body_pose::HandHold>; 2]>,
    /// This frame's aim across its range for every gunner, 0 aiming
    /// highest to 1 lowest (`ClientVehicles::seat_aim`).
    pub(super) rider_aims: BTreeMap<bri_world::OwnerId, f32>,
    /// This frame's seat overlays (Halo's acceleration poses) for every
    /// rider whose seat authors them (`ClientVehicles::seat_overlays`).
    pub(super) rider_overlays: BTreeMap<bri_world::OwnerId, Vec<(String, f32)>>,
    /// This frame's first-person eye while the local player rides a vehicle
    /// or another player, or sits, from their posed `eye` node.
    pub(super) posed_eye: Option<Vec3>,
    /// The tumble vehicle the local player last started riding.
    pub(super) tumble: Option<u64>,
    /// Every tumble rider's seat rotation this frame, refreshed while they
    /// ride. The one a tumble leaves behind moves to `tumble_releases`.
    pub(super) tumble_seats: BTreeMap<bri_world::OwnerId, glam::Quat>,
    /// The seat rotation and the time of each rider whose tumble has just
    /// stopped carrying them: their body eases back to standing out of that
    /// rotation over [`TUMBLE_STAND_TIME`] instead of snapping upright.
    pub(super) tumble_releases: BTreeMap<bri_world::OwnerId, (glam::Quat, f64)>,
}

/// How long a body eases out of its tumble's last seat rotation into
/// standing once the tumble stops carrying it: the avatar's own action
/// transition, so the rotation eases out with the sit-up.
pub(super) const TUMBLE_STAND_TIME: f64 = 0.25;

/// The riders whose tumble has just stopped carrying them (`last` without
/// the rider among this frame's `riding`) start easing out of the seat
/// rotation they last had; `running` holds the eases already under way.
/// Every ease turns the body from its rotation back to standing —
/// `yaw_of` its heading — over [`TUMBLE_STAND_TIME`], fed through
/// `rotations` until it is through. A rider mounted again on any seat
/// keeps its live rotation, and a body whose `alive_of` says no, or
/// `yaw_of` no longer shows, leaves the map. Returns the eases to keep.
pub(super) fn ease_tumble_releases(
    last: BTreeMap<bri_world::OwnerId, glam::Quat>,
    riding: &BTreeMap<bri_world::OwnerId, glam::Quat>,
    running: BTreeMap<bri_world::OwnerId, (glam::Quat, f64)>,
    alive_of: impl Fn(bri_world::OwnerId) -> bool,
    yaw_of: impl Fn(bri_world::OwnerId) -> Option<f32>,
    rotations: &mut BTreeMap<bri_world::OwnerId, glam::Quat>,
    now: f64,
) -> BTreeMap<bri_world::OwnerId, (glam::Quat, f64)> {
    let mut easing = running;
    for (owner, rotation) in last {
        if !riding.contains_key(&owner) && alive_of(owner) {
            easing.insert(owner, (rotation, now));
        }
    }
    let mut keeps = BTreeMap::new();
    for (owner, (rotation, started)) in easing {
        // A rider mounted again on any seat keeps its live rotation, and
        // a body gone from the view has nothing left to ease.
        if rotations.contains_key(&owner) || riding.contains_key(&owner) {
            continue;
        }
        let Some(yaw) = yaw_of(owner) else {
            continue;
        };
        let progress = ((now - started) / TUMBLE_STAND_TIME) as f32;
        if progress >= 1.0 {
            continue;
        }
        let upright = glam::Quat::from_rotation_y(-yaw);
        rotations.insert(owner, rotation.slerp(upright, progress));
        keeps.insert(owner, (rotation, started));
    }
    keeps
}

/// Whether `owner` is held in the `sit` pose: `/sit`, or a vehicle seat or
/// a body's mount point whose pose is `sit` (`mountThread`). The host gives
/// such a body the sit's eye, so its rays and name tag start at the drawn head.
pub(crate) fn sit_posed(
    view: &network::View,
    vehicle_assets: &crate::vehicles::VehicleAssets,
    presented: &BTreeMap<bri_world::OwnerId, bri_sim::player::PlayerState>,
    owner: bri_world::OwnerId,
) -> bool {
    let Some(vitals) = view.vitals.get(&owner) else {
        return false;
    };
    vitals.sitting
        || vitals
            .mounted
            .and_then(|(vehicle, seat)| {
                let info = view.vehicles.get(&vehicle)?;
                let d = vehicle_assets.definition(&info.definition)?;
                Some(d.seats.get(usize::from(seat))?.pose == "sit")
            })
            .unwrap_or(false)
        || vitals
            .ride
            .and_then(|ride| {
                let mount = presented.get(&ride.mount)?;
                let kind = view.archetypes.resolve(mount.archetype);
                Some(kind.mount_points.get(usize::from(ride.seat))?.pose == "sit")
            })
            .unwrap_or(false)
}

impl App {
    /// Predict the vehicle this client drives, as Torque runs the moves of
    /// the object a client controls on that client: the host's own vehicle
    /// code against the collision mirror, corrected from each newer pose.
    /// Player-type mounts the rider controls are predicted the same way.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn predict_driven(
        motion: &mut crate::motion::Motion,
        vehicles: &mut crate::vehicles::ClientVehicles,
        assets: &crate::vehicles::VehicleAssets,
        prefs: &bri_ui::prefs::Prefs,
        faults: &mut crate::cosmetic::CosmeticFaults,
        view: &network::View,
        driven: Option<u64>,
    ) {
        // The host's copy of this driver's steering prefs, which it steers
        // their moves by: predicting with it keeps the two agreeing even
        // before (or without) the host hearing the client's own.
        let wanted = driven.and_then(|id| {
            let info = view.vehicles.get(&id)?;
            let pose = view.vehicle_poses.get(&id)?;
            // Seated before the host's crew list says so: its pose carries
            // nothing to predict from yet, so the next one is waited for.
            (!view.viewed_vehicles.contains(&id)).then_some(())?;
            motion
                .drive_anchor_ready(id, pose.tick, pose.driver_input, pose.passage_frame)
                .then_some(())?;
            let d = assets.definition(&info.definition)?;
            let target = drive_target(info, d, pose.driver_steering.0)?;
            (motion.drive_state.refused.as_ref() != Some(&target)).then_some(())?;
            Some((target, info, pose))
        });
        let steering = steering_in_use(wanted.as_ref().map(|(_, _, pose)| *pose), prefs);
        let prefs = (!steering.0, !steering.1);
        // A new vehicle, a respawn under a new id, a changed definition or
        // scale, or leaving the seat: start again or stop.
        let target = wanted.as_ref().map(|(t, ..)| t.clone());
        if target != motion.drive_state.target
            || target
                .as_ref()
                .is_some_and(|t| motion.driving() != Some(t.id))
        {
            motion.drive_state.target = target;
            let request = wanted.as_ref().map(|(target, info, pose)| {
                let owner = view.owner;
                (
                    target.id,
                    assets.pack().clone(),
                    bri_sim::prediction::DriveSpawn {
                        spawn: bri_vehicles::Spawn {
                            id: bri_vehicles::VehicleId(target.id),
                            owner: bri_vehicles::OwnerId(owner),
                            definition: info.definition.clone(),
                            transform: Default::default(),
                            spawn_id: None,
                            respawn_ticks: None,
                            scale: info.scale,
                        },
                        seat: 0,
                        prefs,
                        powered_off: info.powered_off,
                    },
                    pose.motion(),
                )
            });
            if faults
                .absorb("vehicle prediction", motion.drive(request))
                .is_none()
            {
                // Show the host's poses for this vehicle instead.
                motion.drive_state.refused = motion.drive_state.target.take();
                let _ = motion.drive(None);
            }
        }
        motion.set_drive_prefs(prefs);
        if let Some((_, info, pose)) = wanted {
            // The engine may switch while seated (the SpeedKart gate):
            // the host's power state steers the prediction too.
            motion.set_drive_power(info.powered_off);
            let corrected = motion.observe_vehicle(pose);
            if faults.absorb("vehicle prediction", corrected).is_none() {
                motion.drive_state.refused = motion.drive_state.target.take();
                let _ = motion.drive(None);
            }
        }
        if driven.is_none() {
            motion.drive_state.refused = None;
        }
        vehicles.set_predicted(motion.driven_frame());
    }
    /// Pose each spawned horse with the horse rig from its interpolated
    /// frame: body in the brick's colour, dead ones in `death1`.
    pub(super) fn pose_mounts(
        mount_meshes: &mut BTreeMap<u64, crate::avatar::AvatarMesh>,
        avatar_assets: &crate::avatar::AvatarAssets,
        vehicle_assets: &crate::vehicles::VehicleAssets,
        vehicles: &crate::vehicles::ClientVehicles,
        animation_time: f64,
        view: &network::View,
    ) -> Result<()> {
        let horses: Vec<_> = view
            .vehicles
            .values()
            .filter(|info| {
                vehicle_assets
                    .definition(&info.definition)
                    .is_some_and(|d| d.family == bri_vehicles::Family::Horse)
            })
            .cloned()
            .collect();
        mount_meshes.retain(|id, _| horses.iter().any(|h| h.id == *id));
        for info in horses {
            let Some(frame) = vehicles.frame(info.id).cloned() else {
                continue;
            };
            let color = info.color.map_or([1.0; 4], |[r, g, b, _]| [r, g, b, 1.0]);
            if mount_meshes
                .get(&info.id)
                .is_none_or(|m| m.appearance.colors.get("chest") != Some(&color))
            {
                let mut appearance = avatar_assets.package.defaults.clone();
                appearance.colors.insert("chest".into(), color);
                let mut mesh = avatar_assets.horse_mesh(appearance)?;
                // Built at render time, only where it can show.
                mesh.defer_mesh = true;
                mount_meshes.insert(info.id, mesh);
            }
            let forward = frame.rotation * Vec3::NEG_Z;
            let state = bri_sim::player::PlayerState {
                owner: 1,
                feet: frame.position.to_array(),
                velocity: frame.velocity.to_array(),
                yaw: forward.x.atan2(-forward.z),
                pitch: 0.0,
                head_yaw: 0.0,
                grounded: frame.velocity.y.abs() < 0.5,
                crouched: false,
                jetting: false,
                jump: Default::default(),
                archetype: bri_sim::player_types::PlayerType::Horse.archetype(),
                scale: info.scale,
                energy: 0.0,
                speed_scale: 1.0,
                walking: false,
                jump_locked: false,
                tick: Default::default(),
                tether: None,
                controller: None,
                pass_group: 0,
                posture: Default::default(),
            };
            let input = crate::avatar::AvatarAnimationInput {
                voice_talking: false,
                dead: info.destroyed,
                ..Default::default()
            };
            let mesh = mount_meshes.get_mut(&info.id).unwrap();
            mesh.instanced = true;
            mesh.straddle = vehicles.straddle(info.id).copied();
            mesh.pose_with_animation(avatar_assets, &state, animation_time, &input)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tumble's last seat rotation: spun well away from standing.
    fn spun() -> glam::Quat {
        (glam::Quat::from_rotation_y(2.5) * glam::Quat::from_rotation_x(1.0)).normalize()
    }

    /// The standing rotation an ease turns to: facing `yaw`.
    fn standing(yaw: f32) -> glam::Quat {
        glam::Quat::from_rotation_y(-yaw)
    }

    fn alive(_: bri_world::OwnerId) -> bool {
        true
    }

    fn facing(yaw: f32) -> impl Fn(bri_world::OwnerId) -> Option<f32> {
        move |_: bri_world::OwnerId| Some(yaw)
    }

    #[test]
    fn a_released_tumble_rider_eases_from_the_seat_rotation_back_to_standing() {
        let rider = 3;
        let spin = spun();
        let yaw = 0.7;
        let none = BTreeMap::new();
        let mut rotations = BTreeMap::new();
        // The frame the tumble stops carrying them: the seat rotation
        // holds, and the ease starts.
        rotations.clear();
        let mut releases = ease_tumble_releases(
            BTreeMap::from([(rider, spin)]),
            &none,
            BTreeMap::new(),
            alive,
            facing(yaw),
            &mut rotations,
            10.0,
        );
        assert!(rotations[&rider].abs_diff_eq(spin, 1e-6));
        assert_eq!(releases.len(), 1);
        // Halfway through the quarter second: halfway between the two.
        rotations.clear();
        let running = std::mem::take(&mut releases);
        releases = ease_tumble_releases(
            BTreeMap::new(),
            &none,
            running,
            alive,
            facing(yaw),
            &mut rotations,
            10.0 + TUMBLE_STAND_TIME / 2.0,
        );
        let halfway = spin.slerp(standing(yaw), 0.5);
        assert!(
            rotations[&rider].abs_diff_eq(halfway, 1e-6),
            "{:?} of {:?}",
            rotations[&rider],
            halfway
        );
        assert_eq!(releases.len(), 1, "the ease is still running");
        // The quarter second is up: the body stands on its own yaw, and
        // the ease is done with.
        rotations.clear();
        let running = std::mem::take(&mut releases);
        let releases = ease_tumble_releases(
            BTreeMap::new(),
            &none,
            running,
            alive,
            facing(yaw),
            &mut rotations,
            10.0 + TUMBLE_STAND_TIME,
        );
        assert!(!rotations.contains_key(&rider), "no seat rotation any more");
        assert!(releases.is_empty());
    }

    #[test]
    fn a_dead_rider_or_one_gone_from_the_view_does_not_ease() {
        let rider = 3;
        let spin = spun();
        let none = BTreeMap::new();
        let mut rotations = BTreeMap::new();
        let releases = ease_tumble_releases(
            BTreeMap::from([(rider, spin)]),
            &none,
            BTreeMap::new(),
            |_| false,
            facing(0.0),
            &mut rotations,
            10.0,
        );
        assert!(releases.is_empty(), "a corpse does not stand back up");
        assert!(rotations.is_empty());
        let releases = ease_tumble_releases(
            BTreeMap::from([(rider, spin)]),
            &none,
            BTreeMap::new(),
            alive,
            |_| None,
            &mut rotations,
            10.0,
        );
        assert!(
            releases.is_empty(),
            "a body gone from the view does not ease"
        );
        assert!(rotations.is_empty());
    }

    #[test]
    fn a_rider_back_on_a_seat_keeps_its_live_rotation() {
        let rider = 3;
        let spin = spun();
        let car = glam::Quat::from_rotation_y(0.3);
        let none = BTreeMap::new();
        // Eased out of a tumble a moment, then mounted again on a seat:
        // the rider loop seats them, and the seat's rotation draws them.
        let mut rotations = BTreeMap::from([(rider, car)]);
        let releases = ease_tumble_releases(
            BTreeMap::new(),
            &none,
            BTreeMap::from([(rider, (spin, 10.0))]),
            alive,
            facing(0.0),
            &mut rotations,
            10.1,
        );
        assert!(releases.is_empty());
        assert!(rotations[&rider].abs_diff_eq(car, 1e-6));
    }

    #[test]
    fn a_second_tumble_eases_from_the_rotation_it_last_had() {
        let rider = 3;
        let first = spun();
        let none = BTreeMap::new();
        let mut rotations = BTreeMap::new();
        // Released, then riding its tumble again: the old ease drops.
        rotations.clear();
        let releases = ease_tumble_releases(
            BTreeMap::from([(rider, first)]),
            &none,
            BTreeMap::new(),
            alive,
            facing(0.0),
            &mut rotations,
            10.0,
        );
        assert_eq!(releases.len(), 1);
        let riding = BTreeMap::from([(rider, first)]);
        rotations.clear();
        rotations.insert(rider, first);
        let releases = ease_tumble_releases(
            BTreeMap::new(),
            &riding,
            releases,
            alive,
            facing(0.0),
            &mut rotations,
            10.1,
        );
        assert!(releases.is_empty(), "riding again clears the ease");
        // ... and out again: the ease starts fresh from the newest spin.
        let again = (glam::Quat::from_rotation_z(1.4) * first).normalize();
        rotations.clear();
        let releases = ease_tumble_releases(
            BTreeMap::from([(rider, again)]),
            &none,
            releases,
            alive,
            facing(0.0),
            &mut rotations,
            10.2,
        );
        assert_eq!(releases[&rider], (again, 10.2));
        assert!(rotations[&rider].abs_diff_eq(again, 1e-6));
    }
}
