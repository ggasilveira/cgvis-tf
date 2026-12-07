//! Planar reflections for `MIRROR_` nodes: mirrors, windows, water.
//!
//! Each frame, the closest mirrors facing the camera (up to `MAX_SLOTS`) get a
//! reflection: the scene rendered again from the camera mirrored across the
//! mirror's plane, into a half-resolution texture. Geometry behind the plane
//! is cut away with a hardware clip distance (`CameraUniform::clip_plane`),
//! and since a mirrored view reverses every triangle's winding, the pass draws
//! with the opposite-winding pipelines.
//!
//! The mirror surfaces themselves are drawn in the main pass, sorted in among
//! the transparent geometry (`draw_with_transparent`), with `fs_mirror`, which reads the reflection at its own screen position. A
//! mirror without a slot shows no reflection (a black texture): only its
//! material.
//!
//! Reflection passes skip grass and other mirrors (a mirror can't see a
//! reflection in another mirror).
//!
//! Frame order:
//!   prepare()             pick mirrors, write their cameras
//!   render_reflections()  one pass per reflection, before the main pass
//!   draw_with_transparent()  in the main pass, with transparent geometry

use glam::{Mat3, Mat4, Vec3, Vec4};

use super::asset_id::MeshId;
use super::asset_manager::AssetManager;
use super::bindgroup::{
    GlobalBindGroup, GlobalBindGroupLayout, InstanceBufferBindGroup, InstanceBufferBindGroupLayout,
    MaterialBindGroupLayout,
};
use super::bloom::Bloom;
use super::buffer::Buffer;
use super::camera::Camera;
use super::context::RenderContext;
use super::frustum::Frustum;
use super::instance_buffer::{InstanceData, View};
use super::model::NodeKind;
use super::pipeline::MaterialPipelines;
use super::scene::{Scene, VIEW_MAIN, VIEW_REFLECTION, Visibility};
use super::scene_renderer::{MAIN_VIEW, SceneRenderer};
use super::skybox::Skybox;
use super::uniform::{CameraUniform, LightsUniform};
use super::vertex::{ModelVertex, Vertex};

/// Reflections rendered per frame. Each costs about one scene render at half
/// resolution (without grass).
const MAX_SLOTS: usize = 1;
/// Mirror surfaces drawn per frame, with or without a reflection.
const MAX_DRAWN: usize = 64;
/// Mirrors farther than this (from their nearest edge) get no reflection.
const MAX_DISTANCE: f32 = 20.0;
/// Geometry this close in front of the plane is also clipped, so the wall a
/// mirror hangs on (coplanar with it) isn't drawn over the reflection. Keep
/// mirror meshes at least this far in front of their wall.
const CLIP_BIAS: f32 = 0.01;

const REFLECTION_GROUP: u32 = 3;

/// One reflection: its render target, camera and the bind group the mirror
/// surface reads it through.
struct Slot {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    camera: Buffer<CameraUniform>,
    global: GlobalBindGroup,
    reflection: wgpu::BindGroup,
}

/// A mirror surface to draw this frame.
struct Drawn {
    meshes: Vec<MeshId>,
    slot: Option<usize>,
    /// The mirror's plane, `dot(normal, p) + offset = 0`, with the normal
    /// turned toward the camera.
    normal: Vec3,
    offset: f32,
    /// From the camera to its center, to order mirrors drawn at the same point.
    center_distance: f32,
}

/// A transparent object whose origin is less than this behind a mirror's
/// plane still counts as in front of it, so something standing on a puddle
/// (origin at its feet, at or just under the water) isn't drawn under it.
const BEHIND_MARGIN: f32 = 0.1;

pub struct Mirrors {
    pipeline: wgpu::RenderPipeline,
    reflection_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    slots: Vec<Slot>,
    /// Slots used this frame (the first `used` of `slots`).
    used: usize,
    /// Each used slot's view-projection and clip plane, for culling.
    views: Vec<(Mat4, Vec4)>,
    /// For mirrors without a slot: a black 1x1 texture.
    no_reflection: wgpu::BindGroup,
    instances: wgpu::Buffer,
    instance_bind_group: InstanceBufferBindGroup,
    drawn: Vec<Drawn>,
}

impl Mirrors {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        context: &RenderContext,
        shader: &wgpu::ShaderModule,
        global_layout: &GlobalBindGroupLayout,
        material_layout: &MaterialBindGroupLayout,
        instance_layout: &InstanceBufferBindGroupLayout,
        lights: &Buffer<LightsUniform>,
    ) -> Self {
        let device = &context.device;
        let reflection_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("reflection layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let mut groups = [None; 4];
        groups[GlobalBindGroupLayout::GROUP as usize] = Some(global_layout.layout());
        groups[InstanceBufferBindGroupLayout::GROUP as usize] = Some(instance_layout.layout());
        groups[MaterialBindGroupLayout::GROUP as usize] = Some(material_layout.layout());
        groups[REFLECTION_GROUP as usize] = Some(&reflection_layout);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mirror pipeline layout"),
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mirror surface"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(ModelVertex::desc())],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_mirror"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: Bloom::HDR_FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                // seen from both sides: a window from inside shows the room
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: MaterialPipelines::DEPTH_FORMAT,
                // drawn last and may be see-through, like blended geometry
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("reflection sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // new textures start zeroed: black
        let black = Self::texture(device, "no reflection", 1, 1, Bloom::HDR_FORMAT);
        let no_reflection =
            Self::reflection_bind_group(device, &reflection_layout, &sampler, &black);

        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mirror instances"),
            size: (MAX_DRAWN * std::mem::size_of::<InstanceData>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // mirrors aren't skinned, but the binding needs a buffer
        let joints = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mirror joints (unused)"),
            size: std::mem::size_of::<[[f32; 4]; 4]>() as u64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        // mirrors aren't culled: instance i draws mirror i
        let identity: Vec<u32> = (0..MAX_DRAWN as u32).collect();
        let visible = wgpu::util::DeviceExt::create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("mirror visible (identity)"),
                contents: bytemuck::cast_slice(&identity),
                usage: wgpu::BufferUsages::STORAGE,
            },
        );
        let instance_bind_group =
            InstanceBufferBindGroup::new(device, instance_layout, &instances, &joints, &visible);

        let mut out = Self {
            pipeline,
            reflection_layout,
            sampler,
            slots: Vec::new(),
            used: 0,
            views: Vec::new(),
            no_reflection,
            instances,
            instance_bind_group,
            drawn: Vec::new(),
        };
        out.create_slots(context, global_layout, lights);
        out
    }

    /// Recreates the reflection targets at the new screen size.
    pub fn resize(
        &mut self,
        context: &RenderContext,
        global_layout: &GlobalBindGroupLayout,
        lights: &Buffer<LightsUniform>,
    ) {
        self.create_slots(context, global_layout, lights);
    }

    fn create_slots(
        &mut self,
        context: &RenderContext,
        global_layout: &GlobalBindGroupLayout,
        lights: &Buffer<LightsUniform>,
    ) {
        let device = &context.device;
        let width = (context.config.width / 2).max(1);
        let height = (context.config.height / 2).max(1);
        self.slots = (0..MAX_SLOTS)
            .map(|_| {
                let color = Self::texture(device, "reflection", width, height, Bloom::HDR_FORMAT);
                let depth = Self::texture(
                    device,
                    "reflection depth",
                    width,
                    height,
                    MaterialPipelines::DEPTH_FORMAT,
                );
                let camera = Buffer::new(device, &CameraUniform::new());
                let global = GlobalBindGroup::new(device, global_layout, &camera, lights);
                let reflection = Self::reflection_bind_group(
                    device,
                    &self.reflection_layout,
                    &self.sampler,
                    &color,
                );
                Slot {
                    color,
                    depth,
                    camera,
                    global,
                    reflection,
                }
            })
            .collect();
        self.used = 0;
    }

    fn texture(
        device: &wgpu::Device,
        label: &str,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> wgpu::TextureView {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn reflection_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("reflection"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    /// Picks this frame's mirrors and reflections and uploads their data.
    pub fn prepare(
        &mut self,
        context: &RenderContext,
        assets: &AssetManager,
        scene: &Scene,
        camera: &Camera,
    ) {
        struct Candidate {
            world: Mat4,
            meshes: Vec<MeshId>,
            normal: Vec3,
            center: Vec3,
            /// from the camera to the mirror's nearest edge (roughly)
            distance: f32,
            /// the camera is far enough from the plane and could see it
            reflectable: bool,
        }

        let eye = camera.eye;
        let forward = camera.forward();
        let mut candidates = Vec::new();
        for instance in scene.instances.values() {
            if instance.visibility.mask() & VIEW_MAIN == 0 {
                continue;
            }
            let model = assets.get_model(instance.model);
            for &node_index in &model.mirrors {
                let NodeKind::Mirror {
                    meshes,
                    normal,
                    center,
                    radius,
                } = &model.nodes[node_index].kind
                else {
                    continue;
                };
                let model_space = match &instance.pose {
                    Some(pose) => pose.model_space[node_index],
                    None => model.nodes[node_index].model_space,
                };
                let world = instance.transform * model_space;
                let normal = (Mat3::from_mat4(world).inverse().transpose() * *normal).normalize();
                let center = world.transform_point3(*center);
                // largest axis scale, so the radius stays conservative
                let scale = crate::math::matrix::to_scale_rotation_translation(world)
                    .0
                    .abs()
                    .max_element();
                let radius = radius * scale;

                let to_center = center - eye;
                let distance = (to_center.length() - radius).max(0.0);
                let reflectable = distance < MAX_DISTANCE
                    // not edge-on (the reflection would be degenerate)
                    && normal.dot(eye - center).abs() > 1e-3
                    // not entirely behind the camera
                    && to_center.dot(forward) > -radius;
                candidates.push(Candidate {
                    world,
                    meshes: meshes.clone(),
                    normal,
                    center,
                    distance,
                    reflectable,
                });
            }
        }
        candidates.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        candidates.truncate(MAX_DRAWN);

        let projection = camera.projection();
        let view = camera.view();
        let (width, height) = (context.config.width, context.config.height);
        self.used = 0;
        self.views.clear();
        self.drawn.clear();
        let mut data = Vec::with_capacity(candidates.len());
        for c in candidates {
            let slot = (c.reflectable && self.used < self.slots.len()).then(|| {
                let slot = self.used;
                self.used += 1;
                // plane: dot(normal, p) + offset = 0
                let offset = -c.normal.dot(c.center);
                let reflect = reflection(c.normal, offset);
                // keep the side the camera is on, minus the bias
                let side = (c.normal.dot(eye) + offset).signum();
                let clip = (c.normal * side).extend(offset * side - CLIP_BIAS);
                let uniform = CameraUniform::from_view(
                    reflect.transform_point3(eye),
                    projection * view * reflect,
                    clip,
                    VIEW_REFLECTION,
                    width,
                    height,
                );
                self.slots[slot].camera.update(&context.queue, &uniform);
                self.views.push((projection * view * reflect, clip));
                slot
            });
            data.push(InstanceData::new(c.world, 0, Visibility::All.mask()));
            let side = if c.normal.dot(eye - c.center) < 0.0 {
                -1.0
            } else {
                1.0
            };
            let normal = c.normal * side;
            self.drawn.push(Drawn {
                meshes: c.meshes,
                slot,
                normal,
                offset: -normal.dot(c.center),
                center_distance: (c.center - eye).length(),
            });
        }
        if !data.is_empty() {
            context
                .queue
                .write_buffer(&self.instances, 0, bytemuck::cast_slice(&data));
        }
    }

    /// The views to cull for this frame's reflections, in slot order; they go
    /// after the main view (see `reflection_view`).
    pub fn cull_views(&self) -> impl Iterator<Item = View> + '_ {
        self.views.iter().map(|&(view_proj, clip)| View {
            // the clip plane also cuts away everything behind the mirror
            frustum: Frustum::new(view_proj).with_plane(clip),
            kind: VIEW_REFLECTION,
        })
    }

    /// The view index (for `SceneRenderer::cull`) of reflection slot `slot`.
    fn reflection_view(slot: usize) -> usize {
        MAIN_VIEW + 1 + slot
    }

    /// Renders this frame's reflections. Call before the main pass, after
    /// `SceneRenderer::update`.
    pub fn render_reflections(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &SceneRenderer,
        skybox: &Skybox,
        assets: &AssetManager,
    ) {
        for (i, slot) in self.slots[..self.used].iter().enumerate() {
            let view = Self::reflection_view(i);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("reflection"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &slot.color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &slot.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_bind_group(GlobalBindGroup::GROUP, slot.global.bind_group(), &[]);
            scene.draw_solid(&mut pass, assets, view);
            skybox.draw(&mut pass);
            scene.draw_transparent(&mut pass, assets, view);
        }
    }

    /// Draws the scene's transparent geometry and the mirror surfaces,
    /// interleaved back to front. Call in the main pass, in place of
    /// `SceneRenderer::draw_transparent`, with the main camera's global bind
    /// group set.
    ///
    /// Nothing on the camera's side of a mirror's plane can be behind the
    /// mirror, so each mirror is drawn right after the last transparent batch
    /// behind its plane (or first, if none is). Sorting mirrors by distance
    /// alone would get a large one wrong: a puddle covering the map has its
    /// center far away but is under everything standing on it.
    pub fn draw_with_transparent(
        &self,
        pass: &mut wgpu::RenderPass,
        assets: &AssetManager,
        scene: &SceneRenderer,
    ) {
        let positions: Vec<Vec3> = scene.transparent_positions().collect();
        // (draw after this many batches, -distance, index), so mirrors at the
        // same point go far to near
        let mut order: Vec<(usize, f32, usize)> = self
            .drawn
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let after = positions
                    .iter()
                    .rposition(|&p| m.normal.dot(p) + m.offset < -BEHIND_MARGIN)
                    .map_or(0, |last| last + 1);
                (after, -m.center_distance, i)
            })
            .collect();
        order.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));

        let mut drawn_up_to = 0;
        for (after, _, i) in order {
            scene.draw_transparent_range(pass, assets, drawn_up_to..after);
            drawn_up_to = after;
            self.draw_one(pass, assets, i);
        }
        scene.draw_transparent_range(pass, assets, drawn_up_to..positions.len());
    }

    /// Draws mirror surface `i` of `drawn`. Sets everything it uses, since
    /// transparent batches may have been drawn in between.
    fn draw_one(&self, pass: &mut wgpu::RenderPass, assets: &AssetManager, i: usize) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(
            InstanceBufferBindGroup::GROUP,
            self.instance_bind_group.bind_group(),
            &[],
        );
        let mirror = &self.drawn[i];
        let reflection = match mirror.slot {
            Some(slot) => &self.slots[slot].reflection,
            None => &self.no_reflection,
        };
        pass.set_bind_group(REFLECTION_GROUP, reflection, &[]);
        for &mesh in &mirror.meshes {
            let mesh = assets.get_mesh(mesh);
            pass.set_bind_group(
                MaterialBindGroupLayout::GROUP,
                assets.get_material(mesh.material).bind_group.bind_group(),
                &[],
            );
            pass.set_vertex_buffer(0, mesh.vertex_buffer.buffer().slice(..));
            pass.set_index_buffer(
                mesh.index_buffer.buffer().slice(..),
                wgpu::IndexFormat::Uint32,
            );
            let i = i as u32;
            pass.draw_indexed(0..mesh.num_elements, 0, i..i + 1);
        }
    }
}

/// Reflects points across the plane `dot(normal, p) + offset = 0`
/// (`normal` unit length): p - 2 (dot(normal, p) + offset) normal.
fn reflection(normal: Vec3, offset: f32) -> Mat4 {
    let n = normal;
    let col = |axis: Vec3| (axis - 2.0 * n.dot(axis) * n).extend(0.0);
    Mat4::from_cols(
        col(Vec3::X),
        col(Vec3::Y),
        col(Vec3::Z),
        (-2.0 * offset * n).extend(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflection_mirrors_across_the_plane() {
        // the plane y = 2
        let r = reflection(Vec3::Y, -2.0);
        assert!(
            r.transform_point3(Vec3::new(1.0, 5.0, 3.0))
                .abs_diff_eq(Vec3::new(1.0, -1.0, 3.0), 1e-6)
        );
        // points on the plane stay put; reflecting twice is the identity
        assert!(
            r.transform_point3(Vec3::new(4.0, 2.0, -1.0))
                .abs_diff_eq(Vec3::new(4.0, 2.0, -1.0), 1e-6)
        );
        assert!((r * r).abs_diff_eq(Mat4::IDENTITY, 1e-6));
        assert!(r.determinant() < 0.0);

        // a tilted plane through (1, 1, 0)
        let n = Vec3::new(1.0, 1.0, 0.0).normalize();
        let r = reflection(n, -n.dot(Vec3::new(1.0, 1.0, 0.0)));
        let p = Vec3::new(3.0, 0.5, 7.0);
        let q = r.transform_point3(p);
        let plane = |v: Vec3| n.dot(v) - n.dot(Vec3::new(1.0, 1.0, 0.0));
        assert!((plane(p) + plane(q)).abs() < 1e-5);
        assert!((p - q).normalize().abs_diff_eq(n, 1e-5));
    }
}
