//! Player graphics options. Each reads v20's own option pref where v20 had
//! one, so the authored Graphics options drive the modern renderer. Brick
//! shadows are always on, soft sun shadows come with the Best shadow
//! quality, and soft shading is permanently disabled for now: ambient
//! ships flat and uniform, with no pref that could resurrect it. Only
//! that ambient layer changes - directional sun shading, the relit
//! lightmaps and the lamps are untouched by the toggle.
use bri_render::{reflection::ReflectionSettings, scene::TextureFiltering, shadow::ShadowSettings};
use bri_ui::{api::Settings, prefs::Prefs};
use std::collections::BTreeMap;

/// Native anti-aliasing pref (v20 had none): world-pass MSAA on or off.
pub const ANTI_ALIASING: &str = "$pref::Video::AntiAliasing";
pub use bri_ui::screens::options::{AMBIENT_OCCLUSION, BLOOM, LIGHTING, REFLECTIONS, RENDER_SCALE};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Graphics {
    pub filtering: TextureFiltering,
    /// World pass samples per pixel: 4 (MSAA) or 1. WebGPU guarantees 4x
    /// for the swapchain formats and depth.
    pub samples: u32,
    /// Sun shadows from v20's Shadow Quality radios (`$pref::ShadowQuality`,
    /// 0 Best .. 4 Minimum, v20 default 0). Minimum turns them off; Best
    /// alone draws them soft (`pcss`).
    pub shadows: Option<ShadowSettings>,
    /// Soft shading - the sky-tinted hemisphere ambient of Unified and
    /// Dynamic lighting, where up-facing surfaces take the sky's colour
    /// and down-facing ones a darker hemisphere tint, damped by how much
    /// sky the surface sees - permanently disabled for now: beyond the
    /// flat uniform ambient it replaces, its only visible effect was
    /// band lighting on lit ground. It is one ambient layer, not the
    /// lighting model: the sun's directional shading, the relit lightmaps
    /// and the lamps draw the same with it off. Nothing reads a pref for
    /// it, so no saved settings key can resurrect it; Classic never
    /// draws it either way.
    pub soft_shading: bool,
    /// Mirrors an Add-On's bricks carry.
    pub reflections: ReflectionSettings,
    /// Native `$pref::Video::Lighting`: 0 Classic (v20's look: baked maps,
    /// sun-lit bricks), 2 Unified (default: bricks and maps share the map's
    /// recovered lights, sun and shadows, with highlights; see
    /// `bri_render::map_lighting`), 3 Dynamic (live illumination of current
    /// geometry, with no legacy lightmap/visibility/residual shading).
    /// A saved 1 (Unified without highlights) reads as 2.
    pub lighting: u8,
    /// Native `$pref::Video::RenderScale`: the world draws at this percent
    /// of the window's width and height (100: every pixel), stretched over
    /// it; the interface always draws at full size.
    pub render_scale: u32,
    /// Native `$pref::Video::AmbientOcclusion` (on unless turned off): the
    /// contact-shading pass, in Unified and Dynamic lighting only.
    pub ambient_occlusion: bool,
    /// Native `$pref::Video::Bloom` (on unless turned off): the brightest
    /// parts of the world glow (`bri_render::bloom`).
    pub bloom: bool,
}
pub fn reflection_settings(level: i64) -> ReflectionSettings {
    match level {
        ..=0 => ReflectionSettings::OFF,
        1 => ReflectionSettings::LOW,
        2 => ReflectionSettings::MEDIUM,
        _ => ReflectionSettings::HIGH,
    }
}
pub fn shadow_settings(level: i64) -> Option<ShadowSettings> {
    match level {
        ..=0 => Some(ShadowSettings::BEST),
        1 => Some(ShadowSettings::HIGH),
        2 => Some(ShadowSettings::MEDIUM),
        3 => Some(ShadowSettings::LOW),
        _ => None,
    }
}
impl Graphics {
    /// Shadow resources follow the mode that can shade the accepted source,
    /// while the stored preference remains the user's requested selection.
    pub fn with_lighting(self, lighting: u8) -> Self {
        Self {
            lighting,
            shadows: self.shadows.map(|s| ShadowSettings {
                light_cubes: lighting == 3,
                ..s
            }),
            ..self
        }
    }
    pub fn from_settings(settings: &Settings) -> Self {
        let prefs = Prefs::new(&BTreeMap::new(), &settings.prefs);
        let default = TextureFiltering::default();
        let anisotropy = prefs
            .str_or("$pref::OpenGL::anisotropy", "")
            .trim()
            .parse::<f32>()
            .unwrap_or((f32::from(default.anisotropy) - 1.0) / 15.0);
        let shadow_quality = prefs.i64_or("$pref::ShadowQuality", 0);
        let shadows = shadow_settings(shadow_quality);
        // Shadow quality never changes the lighting model. Dynamic with
        // shadows disabled is the same live model, explicitly unshadowed.
        let lighting = bri_ui::screens::options::lighting(&prefs) as u8;
        Self {
            filtering: TextureFiltering::from_v20(
                prefs.bool_or("$pref::OpenGL::textureTrilinear", default.trilinear),
                prefs.bool_or("$pref::OpenGL::useGLNearest", default.sharp),
                anisotropy,
            ),
            samples: if prefs.bool_or(ANTI_ALIASING, true) {
                4
            } else {
                1
            },
            shadows: shadows.map(|s| ShadowSettings {
                light_cubes: lighting == 3,
                // Soft sun shadows only at the Best quality.
                pcss: shadow_quality <= 0,
                ..s
            }),
            // Soft shading is permanently disabled for now; see the
            // field doc. A literal, not a pref: no saved key revives it.
            soft_shading: false,
            reflections: reflection_settings(bri_ui::screens::options::reflections(&prefs)),
            lighting,
            render_scale: bri_ui::screens::options::render_scale(&prefs),
            ambient_occlusion: prefs.bool_or(AMBIENT_OCCLUSION, true),
            bloom: prefs.bool_or(BLOOM, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graphics(prefs: &[(&str, &str)]) -> Graphics {
        let mut settings = Settings::default();
        for (key, value) in prefs {
            settings.prefs.insert((*key).into(), (*value).into());
        }
        Graphics::from_settings(&settings)
    }

    #[test]
    fn the_ui_and_the_renderer_agree_on_the_identity_ramp() {
        assert_eq!(
            bri_ui::screens::options::DISPLAY_RAMP_NEUTRAL,
            bri_render::color::RAMP_NEUTRAL
        );
    }

    /// "Brick shadows appear even when disabled" (v0.5.0's report): the
    /// engine then forced bricks to cast in Dynamic lighting - and in its
    /// compatibility fallback - whatever the player chose. Minimum now means
    /// no shadows at all, in every lighting mode, and no mode may resurrect
    /// them; every softer quality keeps drawing them, bricks included (the
    /// client hands the chunks over as casters whenever settings exist).
    #[test]
    fn minimum_shadows_stay_off_in_every_lighting_mode() {
        for mode in ["0", "2", "3"] {
            let g = graphics(&[("$pref::ShadowQuality", "4"), (LIGHTING, mode)]);
            assert_eq!(
                g.shadows, None,
                "lighting {mode} resurrected Minimum's shadows"
            );
            assert_eq!(
                g.with_lighting(mode.parse().unwrap()).shadows,
                None,
                "lighting {mode} resurrected Minimum's shadows"
            );
        }
        for level in ["0", "1", "2", "3"] {
            assert!(
                graphics(&[("$pref::ShadowQuality", level)])
                    .shadows
                    .is_some(),
                "quality {level} draws no shadows"
            );
        }
    }

    /// Soft shading (the sky-tinted ambient) is permanently disabled for
    /// now - the flat ambient like v21's "shaders off" ships, and nothing
    /// may turn it back on: not the Shadow Quality menu, not a lighting
    /// mode, not the `with_lighting` mirror, and not a stale pref key a
    /// toggle-era settings save left behind.
    #[test]
    fn soft_shading_stays_disabled_for_now() {
        assert!(!graphics(&[]).soft_shading, "the flat ambient ships");
        for quality in ["0", "1", "2", "3", "4"] {
            assert!(
                !graphics(&[("$pref::ShadowQuality", quality)]).soft_shading,
                "quality {quality} turned soft shading on"
            );
        }
        // The stale-key trap: settings saved by the toggle era still carry
        // "$pref::Video::SoftShading"; it must stay inert.
        assert!(
            !graphics(&[("$pref::Video::SoftShading", "1")]).soft_shading,
            "a stale toggle-era pref key resurrected soft shading"
        );
        assert!(
            !graphics(&[(LIGHTING, "3"), ("$pref::Video::SoftShading", "1")])
                .with_lighting(3)
                .soft_shading,
            "Dynamic plus a stale key resurrected soft shading"
        );
    }

    #[test]
    fn v20_filtering_prefs_select_sampler_state() {
        assert_eq!(graphics(&[]).filtering, TextureFiltering::default());
        assert_eq!(graphics(&[]).samples, 4);
        assert_eq!(graphics(&[(ANTI_ALIASING, "0")]).samples, 1);
        // The v20 default quality is Best, and Best draws soft sun shadows.
        assert_eq!(
            graphics(&[]).shadows,
            Some(ShadowSettings {
                pcss: true,
                ..ShadowSettings::BEST
            })
        );
        assert_eq!(
            graphics(&[("$pref::ShadowQuality", "3")]).shadows,
            Some(ShadowSettings::LOW)
        );
        assert_eq!(graphics(&[("$pref::ShadowQuality", "4")]).shadows, None);
        // Dynamic lighting keeps a light cube per map light.
        let dynamic = graphics(&[(LIGHTING, "3")]);
        assert_eq!(
            (dynamic.lighting, dynamic.shadows.map(|s| s.light_cubes)),
            (3, Some(true))
        );
        assert_eq!(graphics(&[]).shadows.map(|s| s.light_cubes), Some(false));
        assert_eq!(
            graphics(&[(LIGHTING, "3"), ("$pref::ShadowQuality", "4")]).lighting,
            3
        );
        // The old Unified without highlights is Unified.
        assert_eq!(graphics(&[(LIGHTING, "1")]).lighting, 2);
        // Render Scale: every pixel unless chosen, never below a quarter.
        assert_eq!(graphics(&[]).render_scale, 100);
        assert_eq!(graphics(&[(RENDER_SCALE, "70")]).render_scale, 70);
        assert_eq!(graphics(&[(RENDER_SCALE, "5")]).render_scale, 25);
        assert_eq!(graphics(&[(RENDER_SCALE, "400")]).render_scale, 100);
        // A softer shadow quality keeps hard edges.
        assert!(
            !graphics(&[("$pref::ShadowQuality", "1")])
                .shadows
                .unwrap()
                .pcss
        );
        // Soft sun shadows survive a lighting-mode change.
        assert!(graphics(&[]).with_lighting(3).shadows.unwrap().pcss);
        assert_eq!(graphics(&[]).reflections, ReflectionSettings::MEDIUM);
        assert_eq!(
            graphics(&[(REFLECTIONS, "0")]).reflections,
            ReflectionSettings::OFF
        );
        assert_eq!(
            graphics(&[(REFLECTIONS, "7")]).reflections,
            ReflectionSettings::HIGH
        );
        let chosen = graphics(&[
            ("$pref::OpenGL::textureTrilinear", "0"),
            ("$pref::OpenGL::useGLNearest", "1"),
            ("$pref::OpenGL::anisotropy", "1"),
        ]);
        assert_eq!(
            chosen.filtering,
            TextureFiltering {
                trilinear: false,
                sharp: true,
                anisotropy: 16
            }
        );
        assert_eq!(
            graphics(&[("$pref::OpenGL::anisotropy", "0")])
                .filtering
                .anisotropy,
            1
        );
        assert_eq!(
            graphics(&[("$pref::OpenGL::anisotropy", "0.3")])
                .filtering
                .anisotropy,
            4
        );
    }
}
