//! How much of the sky each place around the eye can see: a world-space
//! voxel field built from the geometry, independent of the sun, Shadow
//! Quality and the view.
//!
//! The sky is a whole hemisphere. Testing it per pixel against a handful of
//! directions makes every occluder cast that handful of faint hard shadows,
//! which shows as bands and halos on open ground, and no receiver-side
//! filter removes them without inventing others. So the integral is taken
//! here, once, over `DIRECTIONS` directions: each is drawn as a depth map
//! and gathered into every voxel by a compute pass. A receiver only
//! interpolates the finished field (`sky_ambient.wgsl`).
//!
//! `CASCADES` boxes of the same voxel count centre on the eye, each four
//! times coarser than the last. Voxels sit on a world-fixed lattice, so a
//! recentre computes the same values where the boxes overlap. Each voxel
//! holds its openness toward up and the four level axes, so a wall in the
//! open reads open rather than half covered by itself.
//!
//! A rebuild is staged: a few directions a frame into the sums, and the
//! field a receiver reads is replaced only when every direction is in. The
//! first field also publishes after each step so a new view is not left
//! unshaded. Only the persistent map and build occlude; players, vehicles
//! and other moving things are too small to change the sky a place sees,
//! and ambient occlusion shades their contact.
use crate::buffer_init::BufferInit;
use glam::{Mat4, Vec3};

/// Directions of the upper hemisphere a finished field integrates.
pub(crate) const DIRECTIONS: usize = 128;
pub(crate) const CASCADES: usize = 3;
/// Voxels of one cascade. Must match both shaders.
const DIMS: [u32; 3] = [128, 64, 128];
const VOXELS: u64 = (DIMS[0] * DIMS[1] * DIMS[2]) as u64;
/// World units between voxels, finest first.
const SPACING: [f32; CASCADES] = [1.0, 4.0, 16.0];
/// The eye moves this many voxels before a cascade recentres: far enough
/// apart that walking does not keep it rebuilding.
const STEP: f32 = 32.0;
/// Where a voxel sits within its cell. Off the halves and wholes brick faces
/// lie on, so a voxel is rarely coplanar with a surface.
const PHASE: f32 = 0.35;
/// Each direction's depth map edge in texels.
const MAP_SIZE: u32 = 1024;
/// Directions of the very first field drawn a frame.
const FIRST_BUDGET: usize = 8;
/// Fixed-point scale of a direction's weight in the sums.
const WEIGHT: f32 = 64.0;
const STRIDE: u64 = 256;
/// Parameter slots: each cascade writes its own, so several rebuild steps in
/// one submission do not overwrite each other's (`Queue::write_buffer` all
/// land before the first command).
const SLOTS: u64 = (CASCADES * DIRECTIONS) as u64;

fn slot(cascade: usize, direction: usize) -> u64 {
    (cascade * DIRECTIONS + direction) as u64 * STRIDE
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Gather {
    clip_from_voxel: [f32; 16],
    add: [u32; 4],
    bias: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Resolve {
    totals: [f32; 4],
    rest: [f32; 4],
    first: [u32; 4],
}

/// What the scene shaders read: per cascade the position of voxel zero and
/// the spacing, zero while that cascade has nothing to read.
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Info {
    cascades: [[f32; 4]; CASCADES],
}

/// What a cascade's field is, or is being, built from.
#[derive(Clone, PartialEq)]
struct Target {
    /// Position of voxel zero.
    origin: Vec3,
    /// The occluding geometry, sorted.
    key: Vec<u64>,
}

struct Pending {
    cascade: usize,
    target: Target,
    matrices: Vec<Mat4>,
    done: usize,
    /// Publish after every step: nothing stands in for this cascade yet.
    first: bool,
}

#[derive(Default)]
struct State {
    built: [Option<Target>; CASCADES],
    info: Info,
    pending: Option<Pending>,
    /// The cascade built last; the next dirty one after it goes first, so a
    /// build that never stops changing still reaches the coarse cascades.
    last: usize,
}

/// One direction to draw: its projector's offset in the caster buffer and
/// the matrix, for culling.
pub(crate) struct Step {
    pub direction: usize,
    pub offset: u32,
    pub matrix: Mat4,
}

pub(crate) struct SkyVisibility {
    pub enabled: bool,
    /// The finished field, and the uniform that places it: bindings 19 and
    /// 20 of every view's bind group.
    pub field: wgpu::Buffer,
    pub info: wgpu::Buffer,
    pub depth: wgpu::TextureView,
    caster: wgpu::Buffer,
    pub group: wgpu::BindGroup,
    gather: wgpu::Buffer,
    resolve: wgpu::Buffer,
    compute_group: wgpu::BindGroup,
    clear_pipeline: wgpu::ComputePipeline,
    gather_pipeline: wgpu::ComputePipeline,
    resolve_pipeline: wgpu::ComputePipeline,
    state: std::cell::RefCell<State>,
}

/// The i-th direction of a progressive sequence over the upper hemisphere:
/// any prefix covers it evenly. Heights are uniform, which is uniform area.
fn direction(i: usize) -> Vec3 {
    let height = (i as u32).reverse_bits() as f32 / 4_294_967_296.0 + 0.5 / DIRECTIONS as f32;
    let angle = i as f32 * 2.399_963_2;
    let level = (1.0 - height * height).sqrt();
    Vec3::new(angle.cos() * level, height, angle.sin() * level)
}

/// The five weights of a direction: up, +x, -x, +z, -z.
fn weights(d: Vec3) -> [u32; 5] {
    [d.y, d.x, -d.x, d.z, -d.z].map(|w| (w.max(0.0) * WEIGHT).round() as u32)
}

fn lattice_origin(eye: Vec3, spacing: f32) -> Vec3 {
    let step = STEP * spacing;
    let centre = (eye / step).round() * step;
    let half = Vec3::new(DIMS[0] as f32, DIMS[1] as f32, DIMS[2] as f32) * 0.5;
    centre - half * spacing + Vec3::splat(PHASE * spacing)
}

fn extent(spacing: f32) -> Vec3 {
    Vec3::new(
        (DIMS[0] - 1) as f32,
        (DIMS[1] - 1) as f32,
        (DIMS[2] - 1) as f32,
    ) * spacing
}

/// The depth projection that covers the box at `origin` along `toward`,
/// reaching past `bounds` toward the sky, and its depth range.
fn projector(
    origin: Vec3,
    spacing: f32,
    toward: Vec3,
    bounds: Option<(Vec3, Vec3)>,
) -> (Mat4, f32) {
    let half = extent(spacing) * 0.5;
    let centre = origin + half;
    let up = if toward.y > 0.99 { Vec3::Z } else { Vec3::Y };
    let right = up.cross(toward).normalize();
    let above = toward.cross(right);
    let reach_of = |axis: Vec3| half.dot(axis.abs()) + spacing;
    let (x, y, z) = (reach_of(right), reach_of(above), reach_of(toward));
    // Whole texels from the world origin, so a recentre rasterizes the same
    // surfaces into the same texels.
    let snap = |axis: Vec3, size: f32| {
        let texel = 2.0 * size / MAP_SIZE as f32;
        axis * ((centre.dot(axis) / texel).round() * texel - centre.dot(axis))
    };
    let centre = centre + snap(right, x) + snap(above, y);
    let sky = bounds
        .map_or(0.0, |(a, b)| {
            let farthest = Vec3::select(toward.cmpge(Vec3::ZERO), b, a);
            (farthest - centre).dot(toward)
        })
        .max(z);
    let view = glam::camera::rh::view::look_at_mat4(centre + toward * sky, centre, up);
    let range = sky + z;
    let projection = glam::camera::rh::proj::directx::orthographic(-x, x, -y, y, 0.0, range);
    (projection * view, range)
}

impl SkyVisibility {
    pub fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, enabled: bool) -> Self {
        let voxels = if enabled { VOXELS } else { 1 };
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let field = buffer(
            "sky visibility field",
            voxels * CASCADES as u64 * 8,
            wgpu::BufferUsages::STORAGE,
        );
        let sums = buffer(
            "sky visibility sums",
            voxels * 12,
            wgpu::BufferUsages::STORAGE,
        );
        let info = device.buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sky visibility placement"),
            contents: bytemuck::bytes_of(&Info::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let caster = buffer("sky visibility projectors", STRIDE * SLOTS, uniform);
        let gather = buffer("sky visibility gather", STRIDE * SLOTS, uniform);
        let resolve = buffer("sky visibility resolve", STRIDE * CASCADES as u64, uniform);
        let size = if enabled { MAP_SIZE } else { 1 };
        let depth = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("sky visibility depth"),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky visibility caster"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &caster,
                        offset: 0,
                        size: wgpu::BufferSize::new(80),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let uniform_entry = |dynamic, size| wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: wgpu::BufferSize::new(size),
        };
        let storage_entry = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let compute_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky visibility"),
            entries: &[
                entry(0, uniform_entry(true, std::mem::size_of::<Gather>() as u64)),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, storage_entry),
                entry(
                    3,
                    uniform_entry(true, std::mem::size_of::<Resolve>() as u64),
                ),
                entry(4, storage_entry),
            ],
        });
        // The field is read by the scene shaders and written here, never both
        // in one pass.
        let compute_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky visibility"),
            layout: &compute_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &gather,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<Gather>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&depth),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: sums.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &resolve,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<Resolve>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: field.as_entire_binding(),
                },
            ],
        });
        let module = device.create_shader_module(wgpu::include_wgsl!("sky_visibility.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky visibility"),
            bind_group_layouts: &[Some(&compute_layout)],
            immediate_size: 0,
        });
        let pipeline = |entry_point| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            enabled,
            field,
            info,
            depth,
            caster,
            group,
            gather,
            resolve,
            compute_group,
            clear_pipeline: pipeline("clear"),
            gather_pipeline: pipeline("gather"),
            resolve_pipeline: pipeline("resolve"),
            state: Default::default(),
        }
    }

    /// The directions to draw this frame, each into `depth` and then
    /// `gather`ed: none while every cascade matches the eye and the
    /// geometry. At most `budget`, more for the very first field.
    pub fn plan(
        &self,
        queue: &wgpu::Queue,
        eye: Vec3,
        mut key: Vec<u64>,
        bounds: Option<(Vec3, Vec3)>,
        budget: usize,
    ) -> Vec<Step> {
        if !self.enabled {
            return Vec::new();
        }
        key.sort_unstable();
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let wanted: [Vec3; CASCADES] = std::array::from_fn(|c| lattice_origin(eye, SPACING[c]));
        // A rebuild runs to the end even as the geometry keeps changing, so
        // constant building still updates. Only a jump out of its reach
        // abandons it.
        if state.pending.as_ref().is_some_and(|p| {
            let moved = (p.target.origin - wanted[p.cascade]).abs();
            moved.cmpgt(extent(SPACING[p.cascade]) * 0.5).any()
        }) {
            state.pending = None;
        }
        if state.pending.is_none() {
            let dirty = |c: &usize| {
                state.built[*c]
                    .as_ref()
                    .is_none_or(|b| b.origin != wanted[*c] || b.key != key)
            };
            // Cascades with nothing to show first, then in turn.
            let next = (0..CASCADES)
                .find(|c| state.built[*c].is_none())
                .or_else(|| {
                    (1..=CASCADES)
                        .map(|k| (state.last + k) % CASCADES)
                        .find(dirty)
                });
            let Some(cascade) = next else {
                return Vec::new();
            };
            let target = Target {
                origin: wanted[cascade],
                key,
            };
            let matrices = self.upload(queue, cascade, target.origin, bounds);
            state.pending = Some(Pending {
                cascade,
                target,
                matrices,
                done: 0,
                first: state.built[cascade].is_none(),
            });
        }
        let pending = state.pending.as_ref().expect("set above");
        let budget = if pending.first {
            budget.max(FIRST_BUDGET)
        } else {
            budget
        };
        let end = (pending.done + budget.max(1)).min(DIRECTIONS);
        (pending.done..end)
            .map(|i| Step {
                direction: i,
                offset: slot(pending.cascade, i) as u32,
                matrix: pending.matrices[i],
            })
            .collect()
    }

    fn upload(
        &self,
        queue: &wgpu::Queue,
        cascade: usize,
        origin: Vec3,
        bounds: Option<(Vec3, Vec3)>,
    ) -> Vec<Mat4> {
        let spacing = SPACING[cascade];
        (0..DIRECTIONS)
            .map(|i| {
                let d = direction(i);
                let (matrix, range) = projector(origin, spacing, d, bounds);
                let at = slot(cascade, i);
                let mut caster = [0.0f32; 20];
                caster[..16].copy_from_slice(&matrix.to_cols_array());
                queue.write_buffer(&self.caster, at, bytemuck::cast_slice(&caster));
                let [up, px, nx, pz, nz] = weights(d);
                let step = Gather {
                    clip_from_voxel: (matrix
                        * Mat4::from_translation(origin)
                        * Mat4::from_scale(Vec3::splat(spacing)))
                    .to_cols_array(),
                    add: [up | px << 16, nx | pz << 16, nz, 0],
                    // A twentieth of a unit: voxels are in open air, so
                    // there is no surface of their own to clear.
                    bias: [0.05 / range, 0.0, 0.0, 0.0],
                };
                queue.write_buffer(&self.gather, at, bytemuck::bytes_of(&step));
                matrix
            })
            .collect()
    }

    fn dispatch(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        gather: u32,
        resolve: u32,
    ) {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.compute_group, &[gather, resolve]);
        pass.dispatch_workgroups(DIMS[0] / 4, DIMS[1] / 4, DIMS[2] / 4);
    }

    /// Before the step of `direction` zero is drawn: empty the sums.
    pub fn begin(&self, encoder: &mut wgpu::CommandEncoder, step: &Step) {
        if step.direction == 0 {
            self.dispatch(encoder, &self.clear_pipeline, 0, 0);
        }
    }

    /// After a step's direction is drawn into `depth`.
    pub fn gather(&self, encoder: &mut wgpu::CommandEncoder, step: &Step) {
        self.dispatch(encoder, &self.gather_pipeline, step.offset, 0);
    }

    /// After the frame's steps: publish the field if it is complete, or if
    /// nothing stands in for it yet.
    pub fn finish(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, drawn: usize) {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let Some(pending) = state.pending.as_mut() else {
            return;
        };
        pending.done += drawn;
        let complete = pending.done >= DIRECTIONS;
        if !complete && !pending.first {
            return;
        }
        let mut totals = [0u32; 5];
        for i in 0..pending.done {
            for (total, w) in totals.iter_mut().zip(weights(direction(i))) {
                *total += w;
            }
        }
        let totals = totals.map(|t| t as f32);
        let step = Resolve {
            totals: [totals[0], totals[1], totals[2], totals[3]],
            rest: [totals[4], 0.0, 0.0, 0.0],
            first: [pending.cascade as u32 * VOXELS as u32, 0, 0, 0],
        };
        let at = pending.cascade as u64 * STRIDE;
        queue.write_buffer(&self.resolve, at, bytemuck::bytes_of(&step));
        self.dispatch(encoder, &self.resolve_pipeline, 0, at as u32);
        let origin = pending.target.origin;
        state.info.cascades[pending.cascade] =
            [origin.x, origin.y, origin.z, SPACING[pending.cascade]];
        queue.write_buffer(&self.info, 0, bytemuck::bytes_of(&state.info));
        if complete {
            let done = state.pending.take().expect("borrowed above");
            state.built[done.cascade] = Some(done.target);
            state.last = done.cascade;
        }
    }

    /// Volumes whose contents can reach the field, so geometry inside them
    /// is kept ready to draw even when the camera does not see it.
    pub fn reach(&self) -> Vec<Mat4> {
        let state = self.state.borrow();
        state
            .pending
            .as_ref()
            .map_or_else(Vec::new, |p| p.matrices.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any early part of the sequence already covers the hemisphere, so a
    /// first field published after a few directions is not lopsided.
    #[test]
    fn the_sky_directions_are_even_from_the_start() {
        for count in [FIRST_BUDGET, DIRECTIONS] {
            let mean: Vec3 = (0..count).map(direction).sum::<Vec3>() / count as f32;
            assert!((mean.y - 0.5).abs() < 0.07, "{count}: {mean}");
            assert!(mean.x.abs() < 0.1 && mean.z.abs() < 0.1, "{count}: {mean}");
        }
        for i in 0..DIRECTIONS {
            let d = direction(i);
            assert!(d.y > 0.0 && (d.length() - 1.0).abs() < 1e-4);
        }
    }

    /// Every sum fits its sixteen bits with all directions in.
    #[test]
    fn the_sums_do_not_overflow() {
        let mut totals = [0u32; 5];
        for i in 0..DIRECTIONS {
            for (total, w) in totals.iter_mut().zip(weights(direction(i))) {
                *total += w;
            }
        }
        assert!(
            totals.iter().all(|t| (1..=0xffff).contains(t)),
            "{totals:?}"
        );
    }
}
