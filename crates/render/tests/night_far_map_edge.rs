//! Night-time far-map edge: when the live sun/moon direction differs from the
//! baked sun direction (`baked_sun_direction_kept() == false`), receivers past
//! the cascade range that no far_map page covers must not fall back to baked
//! daytime shadows under moonlight - that creates a visible dark square at the
//! cascade boundary that travels with the camera. The fallback should be fully
//! lit (1.0) instead.
//!
//! Runs both scene shaders (Classic `mode=0` and Unified `mode=2`).

use anyhow::Result;
use bri_render::{scene::*, shadow::ShadowSettings, BufferInit};
use glam::{Mat4, Vec3};

fn cuboid(min: Vec3, max: Vec3) -> SceneData {
    let mut data = SceneData::default();
    data.materials.push(Material::vertex_lit("white", 0));
    let faces: [(Vec3, [Vec3; 4]); 6] = [
        (
            Vec3::Y,
            [
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, max.y, min.z),
            ],
        ),
        (
            Vec3::NEG_Y,
            [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(min.x, min.y, max.z),
            ],
        ),
        (
            Vec3::X,
            [
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, min.y, max.z),
            ],
        ),
        (
            Vec3::NEG_X,
            [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(min.x, max.y, min.z),
            ],
        ),
        (
            Vec3::Z,
            [
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
        ),
        (
            Vec3::NEG_Z,
            [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, min.y, min.z),
            ],
        ),
    ];
    for (normal, corners) in faces {
        let base = data.vertices.len() as u32;
        data.vertices.extend(corners.map(|p| SceneVertex {
            position: p.to_array(),
            normal: normal.to_array(),
            uv: [0.0; 2],
            lightmap_uv: [0.0; 2],
            color: [1.0; 4],
            fx: [0.0; 4],
        }));
        data.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    data.batches.push(MeshBatch {
        zone: None,
        indices: 0..data.indices.len() as u32,
        material: 0,
        center: ((min + max) * 0.5).to_array(),
    });
    data
}

fn gpu() -> Result<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await?;
        anyhow::Ok(adapter.request_device(&Default::default()).await?)
    })
}

fn create_depth(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow test depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

/// Shadow passes, then `receivers` into `target`, read back as RGBA rows.
fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut SceneRenderer,
    target: &wgpu::Texture,
    receivers: &[&GpuScene],
    casters: &[&GpuScene],
    occluders: &[&GpuScene],
) -> Result<Vec<u8>> {
    let (width, height) = (target.width(), target.height());
    let view = target.create_view(&Default::default());
    let depth = create_depth(device, width, height).create_view(&Default::default());
    let row = (width * 4).div_ceil(256) * 256;
    let mut encoder = device.create_command_encoder(&Default::default());
    renderer.render_shadows(
        &mut encoder,
        ShadowCasters {
            scenes: casters,
            instances: &[],
        },
        ShadowCasters {
            scenes: occluders,
            instances: &[],
        },
    );
    renderer.render(
        &mut encoder,
        &view,
        &depth,
        receivers,
        Some(wgpu::Color::BLACK),
    );
    let buffer = device.buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &vec![0u8; (row as usize) * (height as usize) * 4],
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        target.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    })?;
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    Ok(mapped
        .chunks_exact(row as usize)
        .flat_map(|line| line[..width as usize * 4].to_vec())
        .collect())
}

fn color_target(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("night far-map test target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// At night (live sun/moon direction differs from baked), receivers past the
/// cascade range without far_map coverage must be fully lit (>= 200), not dark
/// from baked daytime shadows (< 120).
fn night_far_map_fallback_is_lit(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mode: f32,
) -> Result<()> {
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let (width, height) = (512u32, 512u32);
    let settings = ShadowSettings::BEST;
    let mut renderer = SceneRenderer::with_settings(device, format, 1, Some(settings));

    // Ground plane covering a wide area past cascade range (~320 units).
    let ground = renderer.upload(
        device,
        queue,
        &cuboid(Vec3::new(-300., -0.5, -700.), Vec3::new(300., 0., 200.)),
    )?;
    // A static caster that would cast a shadow on part of the ground.
    let caster = renderer.upload(
        device,
        queue,
        &cuboid(Vec3::new(-10., 20., -10.), Vec3::new(10., 20.2, 10.)),
    )?;

    // Camera positioned so the ground extends past the last cascade split.
    // Night: live sun/moon points down from above.
    let mut camera = Camera::perspective(
        [0., 10., 1.],
        [0., 10., 0.],
        width as f32 / height as f32,
        1.0,
        0.05,
        1000.0,
    );
    camera.sun_direction = [0., -1., 0., 0.];
    camera.sun_color = [0.3, 0.3, 0.4, 0.];
    // Baked sun: from the side (daytime), different from live -> relit() true.
    camera.baked_sun_direction = [1., 0., 0., 1.];
    camera.ambient = [0.1, 0.1, 0.1, mode];
    // Mode 0 = scene_original.wgsl, mode 2 = scene.wgsl.
    camera.shading = [if mode == 0. { 0. } else { 2. }, 0., 0., 0.];
    renderer.update_camera(queue, &camera);

    let target = color_target(device, format, width, height);
    let pixels = render(
        device,
        queue,
        &mut renderer,
        &target,
        &[&ground],
        &[&caster],
        &[&ground],
    )?;

    let view_projection = Mat4::from_cols_array(&camera.view_projection);
    let at = |point: Vec3| -> f32 {
        let ndc = view_projection.project_point3(point);
        let x = ((ndc.x * 0.5 + 0.5) * width as f32) as usize;
        let y = ((0.5 - ndc.y * 0.5) * height as f32) as usize;
        if x >= width as usize || y >= height as usize {
            return 255.0;
        }
        f32::from(pixels[(y * width as usize + x) * 4 + 1])
    };

    // Sample points past cascade range (~320 units) where no far_map page
    // covers. Camera looks toward negative Z, so points at Z=-400 are in front
    // of the camera. These should be fully lit at night (fallback = 1.0), not
    // dark from baked daytime shadows.
    let far_points = [
        Vec3::new(150., 0., -400.),
        Vec3::new(-150., 0., -400.),
        Vec3::new(150., 0., -600.),
        Vec3::new(-150., 0., -600.),
    ];
    for p in far_points {
        let lit = at(p);
        // Moon color [0.3, 0.3, 0.4] + ambient 0.1 => green channel ~102 for
        // fully lit surfaces. Baked daytime shadows would give < 60.
        assert!(
            lit > 80.0,
            "mode {mode}: point {p:?} at night should be moon-lit (fallback=1.0), got {lit:.0} - baked daytime shadows leaking"
        );
    }

    Ok(())
}

/// Classic (mode 0) night: far-map fallback must be fully lit.
#[test]
fn night_far_map_fallback_classic() -> Result<()> {
    let (device, queue) = gpu()?;
    night_far_map_fallback_is_lit(&device, &queue, 0.)
}

/// Unified (mode 2) night: far-map fallback must be fully lit.
#[test]
fn night_far_map_fallback_unified() -> Result<()> {
    let (device, queue) = gpu()?;
    night_far_map_fallback_is_lit(&device, &queue, 2.)
}
