//! Authored static foliage is placed during background map loading, never per frame.
use crate::building::Building;
use anyhow::{Result, ensure};
use bri_content::water::Water;
use bri_foliage::*;
use glam::Vec3;
use std::{path::Path, time::Instant};

#[derive(Default)]
pub struct PreparedFoliage {
    pub fields: Vec<FoliageField>,
    pub placement: Vec<PlacementStats>,
    pub elapsed_ms: f64,
    /// The map's own pack and images, when its bundle carries one (an
    /// imported map's grass); otherwise the shared pack's plants are drawn.
    pub own: Option<(FoliagePack, Vec<Image>)>,
}
impl PreparedFoliage {
    /// The plants of `map`: from `foliage.json` beside its bundle in
    /// `map_root` when there is one, else from the shared pack in `root`.
    pub fn load_for_map(
        root: &Path,
        map_root: &Path,
        map: &str,
        building: &Building,
        waters: &[Water],
    ) -> Result<Self> {
        let own = map_root.join("foliage.json");
        if !own.is_file() {
            return Self::load(root, map, building, waters);
        }
        let start = Instant::now();
        let pack = FoliagePack::load(&own)?;
        let mut prepared = Self::from_pack(&pack, map, building, waters, start)?;
        let images = pack.images(map_root)?;
        prepared.own = Some((pack, images));
        Ok(prepared)
    }
    pub fn load(root: &Path, map: &str, building: &Building, waters: &[Water]) -> Result<Self> {
        let start = Instant::now();
        let pack = FoliagePack::load(root.join("foliage.json"))?;
        Self::from_pack(&pack, map, building, waters, start)
    }
    fn from_pack(
        pack: &FoliagePack,
        map: &str,
        building: &Building,
        waters: &[Water],
        start: Instant,
    ) -> Result<Self> {
        let mut prepared = Self::default();
        let mut total_queries = 0;
        for definition in pack.definitions.iter().filter(|d| d.scene == map) {
            let mut builder = PlacementBuilder::new(definition.clone())?;
            while !builder.stats().completed {
                let mut error = None;
                let previous = builder.stats().queries;
                builder.advance(1024, |ray| match static_hit(building, waters, ray) {
                    Ok(hit) => hit,
                    Err(e) => {
                        error = Some(e);
                        None
                    }
                })?;
                if let Some(error) = error {
                    return Err(error);
                }
                total_queries += builder.stats().queries - previous;
                ensure!(
                    total_queries <= 16_000_000,
                    "Native foliage placement exceeds total load query budget"
                );
            }
            prepared.placement.push(builder.stats());
            prepared.fields.push(builder.finish()?);
        }
        prepared.elapsed_ms = start.elapsed().as_secs_f64() * 1000.;
        Ok(prepared)
    }
}

pub fn static_hit(
    building: &Building,
    waters: &[Water],
    ray: PlacementRay,
) -> Result<Option<SurfaceHit>> {
    use bri_sim::map::MapSurface;
    let mut nearest = building
        .static_surface(ray.start, ray.end)?
        .map(|(hit, surface)| SurfaceHit {
            position: hit.position,
            normal: hit.normal.normalize_or_zero(),
            kind: match surface {
                MapSurface::Terrain => SurfaceKind::Terrain,
                MapSurface::Interior => SurfaceKind::Interior,
                MapSurface::Static => SurfaceKind::Static,
            },
        });
    let delta = ray.end - ray.start;
    if ray.include_water && delta.y.abs() > 0.00001 {
        for water in waters {
            let t = (water.max[1] - ray.start.y) / delta.y;
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let position = ray.start + delta * t;
            if water.footprint(position.x, position.z).is_some()
                && nearest.as_ref().is_none_or(|hit| {
                    ray.start.distance_squared(position) < ray.start.distance_squared(hit.position)
                })
            {
                nearest = Some(SurfaceHit {
                    position,
                    normal: Vec3::Y,
                    kind: SurfaceKind::Water,
                });
            }
        }
    }
    Ok(nearest)
}

pub struct ClientFoliage {
    pack: FoliagePack,
    images: Vec<Image>,
    /// The current map's own pack, in place of the shared one above.
    own: Option<(FoliagePack, Vec<Image>)>,
    pub prepared: PreparedFoliage,
    renderer: Option<FoliageRenderer>,
    illumination: [f32; 3],
    /// Samples per pixel of the world pass the foliage draws into.
    samples: u32,
    seconds: f64,
    pub stats: RenderStats,
}
impl ClientFoliage {
    pub fn load(root: &Path) -> Result<Self> {
        let pack = FoliagePack::load(root.join("foliage.json"))?;
        let images = pack.images(root)?;
        Ok(Self {
            pack,
            images,
            own: None,
            prepared: PreparedFoliage::default(),
            renderer: None,
            illumination: [1.0; 3],
            samples: 1,
            seconds: 0.,
            stats: RenderStats::default(),
        })
    }
    pub fn set_map(&mut self, mut prepared: PreparedFoliage) {
        self.clear();
        self.own = prepared.own.take();
        self.prepared = prepared;
    }
    pub fn clear(&mut self) {
        self.prepared = PreparedFoliage::default();
        self.own = None;
        self.renderer = None;
        self.seconds = 0.;
        self.stats = RenderStats::default();
    }
    pub fn gpu_stopped(&mut self) {
        self.renderer = None;
    }
    /// Match the world pass's samples per pixel; the renderer is rebuilt.
    pub fn set_samples(&mut self, samples: u32) {
        if samples != self.samples {
            self.samples = samples;
            self.renderer = None;
        }
    }
    pub fn advance(&mut self, elapsed: std::time::Duration) {
        self.seconds += elapsed.as_secs_f64();
    }
    pub fn prepare(
        &mut self,
        frame: &crate::platform::RenderContext<'_>,
        camera: &Camera,
        fog_start: f32,
        fog_end: f32,
    ) -> Result<()> {
        if self.prepared.fields.is_empty() {
            return Ok(());
        }
        if self.renderer.is_none() {
            let (pack, images) = self
                .own
                .as_ref()
                .map_or((&self.pack, &self.images), |(p, i)| (p, i));
            self.renderer = Some(FoliageRenderer::new(
                frame.device,
                frame.queue,
                pack,
                images,
                self.prepared.fields.clone(),
                RenderConfig {
                    target: frame.format,
                    depth: bri_render::scene::DEPTH_FORMAT,
                    samples: self.samples.max(1),
                },
            )?);
        }
        self.renderer
            .as_mut()
            .unwrap()
            .set_illumination(self.illumination)?;
        self.stats = self.renderer.as_mut().unwrap().prepare_elapsed(
            frame.queue,
            camera,
            self.seconds,
            fog_start,
            fog_end,
        )?;
        Ok(())
    }
    /// Another view of the plants (a mirror's), after [`Self::prepare`].
    pub fn prepare_view(
        &mut self,
        frame: &crate::platform::RenderContext<'_>,
        view: usize,
        camera: &Camera,
        fog_start: f32,
        fog_end: f32,
    ) -> Result<()> {
        if let Some(renderer) = &mut self.renderer {
            renderer.prepare_view(
                frame.device,
                frame.queue,
                view,
                camera,
                self.seconds,
                fog_start,
                fog_end,
            )?;
        }
        Ok(())
    }
    pub fn set_illumination(&mut self, light: [f32; 3]) -> Result<()> {
        self.illumination = light;
        if let Some(renderer) = &mut self.renderer {
            renderer.set_illumination(light)?;
        }
        Ok(())
    }
    pub fn render(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.render_view(pass, 0);
    }
    pub fn render_view(&self, pass: &mut wgpu::RenderPass<'_>, view: usize) {
        if let Some(renderer) = &self.renderer {
            renderer.render_view(pass, view);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bri_sim::{definitions::Definitions, map::MapSurface};
    use rapier3d::prelude::{ColliderBuilder, Vector};
    use std::collections::BTreeMap;
    #[test]
    fn forbidden_roof_blocks_terrain_instead_of_being_skipped() -> Result<()> {
        let floor = ColliderBuilder::cuboid(10., 0.5, 10.)
            .translation(Vector::new(0., -0.5, 0.))
            .user_data(MapSurface::Terrain as u128);
        let roof = ColliderBuilder::cuboid(2., 0.5, 2.)
            .translation(Vector::new(0., 3., 0.))
            .user_data(MapSurface::Interior as u128);
        let building = Building::new(
            Definitions {
                entries: BTreeMap::new(),
            },
            vec![floor, roof],
        )?;
        let hit = static_hit(
            &building,
            &[],
            PlacementRay {
                start: Vec3::Y * 2000.,
                end: Vec3::Y * -2000.,
                include_water: true,
            },
        )?
        .unwrap();
        assert_eq!(hit.kind, SurfaceKind::Interior);
        assert!((hit.position.y - 3.5).abs() < 0.001);
        Ok(())
    }

    /// A map's collision and its foliage pack: a made-up terrain floor
    /// under `bri_foliage::testing`'s pack, or the converted Bedroom.
    struct Field {
        building: Building,
        waters: Vec<bri_content::water::Water>,
        pack: std::path::PathBuf,
        map_id: String,
        /// Plants placed in all.
        placed: u32,
        _scratch: Option<crate::testing::ScratchDir>,
    }
    impl Field {
        fn synthetic() -> Result<Self> {
            let scratch = crate::testing::ScratchDir::new("foliage")?;
            let pack = bri_foliage::testing::write_pack(scratch.path())?;
            let map_id = pack.definitions[0].scene.clone();
            let floor = ColliderBuilder::cuboid(400., 0.5, 400.)
                .translation(Vector::new(0., 1.5, 0.))
                .user_data(MapSurface::Terrain as u128);
            Ok(Self {
                building: Building::new(
                    Definitions {
                        entries: BTreeMap::new(),
                    },
                    vec![floor],
                )?,
                waters: Vec::new(),
                pack: scratch.path().to_path_buf(),
                placed: pack
                    .definitions
                    .iter()
                    .filter(|d| d.scene == map_id)
                    .map(|d| d.count)
                    .sum(),
                map_id,
                _scratch: Some(scratch),
            })
        }
        fn content() -> Result<Self> {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
            // Every stock map lives in its own Add-On folder now, so the
            // mission id resolves to that folder's bundle — whose scene
            // and foliage definitions carry the canonical map id.
            let (bundle, map_id) =
                bri_package::testing::map_dir(&root, "v20/add-ons/map_bedroom/bedroom.mis");
            let map = bri_sim::map::NativeMap::load(&bundle, &map_id)?;
            let mut building = Building::new(
                Definitions {
                    entries: BTreeMap::new(),
                },
                map.colliders,
            )?;
            building.attach_terrain(map.terrain);
            Ok(Self {
                building,
                waters: map.waters,
                pack: bri_package::testing::pack_dir(&root, "foliage"),
                map_id,
                placed: 41000,
                _scratch: None,
            })
        }
    }
    crate::testing::synthetic_and_content!(
        Field: actual_client_collision_places_original_foliage_on_allowed_surfaces
    );
    #[test]
    fn clearing_a_map_releases_its_own_foliage_images_and_fields() -> Result<()> {
        let fx = Field::synthetic()?;
        let mut foliage = ClientFoliage::load(&fx.pack)?;
        let prepared = PreparedFoliage::load_for_map(
            &fx.pack,
            &fx.pack,
            &fx.map_id,
            &fx.building,
            &fx.waters,
        )?;
        foliage.set_map(prepared);
        assert!(foliage.own.is_some());
        assert!(!foliage.prepared.fields.is_empty());
        foliage.clear();
        assert!(foliage.own.is_none());
        assert!(foliage.prepared.fields.is_empty());
        Ok(())
    }

    fn actual_client_collision_places_original_foliage_on_allowed_surfaces(
        fx: &Field,
    ) -> Result<()> {
        let (building, map) = (&fx.building, fx);
        let prepared = PreparedFoliage::load(&fx.pack, &fx.map_id, building, &map.waters)?;
        assert!(!prepared.fields.is_empty());
        assert_eq!(
            prepared.placement.iter().map(|p| p.placed).sum::<u32>(),
            fx.placed
        );
        assert!(
            prepared
                .placement
                .iter()
                .all(|p| p.completed && p.rejected == 0)
        );
        for field in &prepared.fields {
            for plant in field.plants().iter().step_by(200) {
                let hit = static_hit(
                    building,
                    &map.waters,
                    PlacementRay {
                        start: Vec3::new(plant.position.x, 2000., plant.position.z),
                        end: Vec3::new(plant.position.x, -2000., plant.position.z),
                        include_water: true,
                    },
                )?
                .unwrap();
                assert_eq!(hit.kind, SurfaceKind::Terrain);
                assert!(
                    (plant.position.y - hit.position.y - field.definition().offset).abs() < 0.001
                );
            }
        }
        Ok(())
    }
}
