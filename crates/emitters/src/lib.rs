//! Authored effect properties ([`props`]), particle records ([`particle`]),
//! sprite quads ([`sprite`]), particle projectors ([`particle_projector`],
//! [`projector`], [`projector_geometry`]) and the rotation and draw state
//! ([`rotation`], [`draw::DrawState`]) that `bri-effects-render` builds its
//! batches from and `bri-ue2-import` maps reference-engine names and units
//! into. Pure types and vertex building: no package reader, no GPU, no world.
//!
//! The reference engine's full particle simulation — beams, trails, ropes,
//! coronas, lens flares, lasers, fog and their emitters — was removed on
//! 2026-12-27: no shipping or converted content drives it (the game's effects
//! run on `bri-fx-runtime`), and the modules earned nothing by existing. The
//! code stays in history should a supported authored experience ever need it.

pub mod draw;
pub mod particle;
pub mod particle_projector;
pub mod projector;
pub mod projector_geometry;
pub mod props;
pub mod rotation;
pub mod sprite;
