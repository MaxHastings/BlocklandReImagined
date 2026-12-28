//! The pictures an Add-On's panels draw (`show_panel` backgrounds, images and
//! buttons): each is an asset of the Add-On that showed the panel, decoded
//! when a panel names it and uploaded for the UI once per GPU.
use bri_package_runtime::Catalog;
use bri_render::scene::SceneImage;
use bri_ui::api::PanelPicture;
use std::collections::{BTreeMap, BTreeSet};

/// Texture keys of panel pictures (`bri_ui::pack::TexKey::External`).
const KEY_BASE: u64 = 0x5041_0000;
/// Most pictures panels draw in a session.
const MAX_TEXTURES: usize = 256;

#[derive(Default)]
pub struct PanelTextures {
    /// Add-On and texture id to its key and size.
    keys: BTreeMap<(String, String), PanelPicture>,
    images: BTreeMap<u64, SceneImage>,
    /// Keys not yet uploaded to the current GPU.
    pending: Vec<u64>,
    /// Previous session keys to release on the GPU before any reuse.
    retired: BTreeSet<u64>,
}

impl PanelTextures {
    /// The picture `texture` names among `package`'s assets, read the first
    /// time. None when the Add-On has no such image (it is reported once, and
    /// the panel draws without it).
    pub fn picture(
        &mut self,
        catalog: Option<&Catalog>,
        package: &str,
        texture: &str,
    ) -> Option<PanelPicture> {
        // A texture id names its own Add-On (`package:texture/name`): a rules Add-On runs on the host only, so
        // its pictures live in a client Add-On the id points at; an id with no owner falls back to the shower.
        let package = texture
            .split_once(':')
            .map(|(owner, _)| owner)
            .filter(|p| !p.is_empty())
            .unwrap_or(package);
        let name = (package.to_owned(), texture.to_owned());
        if let Some(picture) = self.keys.get(&name) {
            return Some(*picture);
        }
        let decoded = (self.keys.len() < MAX_TEXTURES)
            .then_some(catalog)
            .flatten()
            .and_then(|c| c.packages.get(package))
            // Use the package loader's admitted PNG size/type before
            // decoding the asset here, not an arbitrary provided file.
            .filter(|p| p.textures.contains_key(texture))
            .and_then(|p| p.assets.iter().find(|a| a.id == texture))
            .and_then(|a| image::load_from_memory(&a.bytes).ok())
            .map(|i| i.to_rgba8());
        let Some(rgba) = decoded else {
            crate::add_on_health::report(bri_package::health::Problem::new(
                package,
                bri_package::health::Kind::Presentation,
                texture,
                "its panel picture could not be read; the panel is drawn without it",
            ));
            return None;
        };
        let key = KEY_BASE + self.keys.len() as u64;
        let (width, height) = rgba.dimensions();
        let picture = PanelPicture {
            key,
            size: [width, height],
        };
        self.keys.insert(name, picture);
        self.images.insert(
            key,
            SceneImage {
                label: texture.to_owned(),
                width,
                height,
                rgba: rgba.into_raw(),
                srgb: false,
            },
        );
        self.pending.push(key);
        Some(picture)
    }

    pub fn clear(&mut self) {
        self.retired.extend(self.images.keys().copied());
        self.keys.clear();
        self.images.clear();
        self.pending.clear();
    }

    pub fn gpu_stopped(&mut self) {
        self.retired.clear();
        self.pending = self.images.keys().copied().collect();
    }

    /// Upload the pictures read since the last call.
    pub fn register_textures(&mut self, frame: &mut crate::platform::RenderContext<'_>) {
        for key in std::mem::take(&mut self.retired) {
            frame.ui_renderer.remove_external(key);
        }
        for key in std::mem::take(&mut self.pending) {
            let Some(image) = self.images.get(&key) else {
                continue;
            };
            let size = wgpu::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            };
            let texture = frame.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Add-On panel picture"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            frame.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &image.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * image.width),
                    rows_per_image: Some(image.height),
                },
                size,
            );
            frame.ui_renderer.set_external(
                key,
                texture.create_view(&Default::default()),
                (image.width, image.height),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_panel_pictures_retires_gpu_keys_and_releases_session_budget() {
        let mut textures = PanelTextures::default();
        textures.keys.insert(
            ("aa".into(), "aa:texture/image".into()),
            PanelPicture {
                key: KEY_BASE,
                size: [1, 1],
            },
        );
        textures.images.insert(
            KEY_BASE,
            SceneImage {
                label: "image".into(),
                width: 1,
                height: 1,
                rgba: vec![255; 4],
                srgb: false,
            },
        );
        textures.pending.push(KEY_BASE);
        textures.clear();
        assert!(textures.keys.is_empty());
        assert!(textures.images.is_empty());
        assert!(textures.pending.is_empty());
        assert_eq!(textures.retired, BTreeSet::from([KEY_BASE]));
        // A second disconnect before the next render must not lose the retirement.
        textures.clear();
        assert_eq!(textures.retired, BTreeSet::from([KEY_BASE]));
        textures.gpu_stopped();
        assert!(
            textures.retired.is_empty(),
            "old device no longer owns resources"
        );
    }
}
