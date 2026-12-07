use crate::render::{
    asset_manager::AssetManager,
    bindgroup::{InstanceBufferBindGroup, InstanceBufferBindGroupLayout},
    context::RenderContext,
    model::NodeKind,
    pipeline::MaterialPipelines,
};

use super::material::AlphaMode;
use super::scene::{Mobility, Scene};
use crate::render::asset_id::{MaterialId, MeshId};

bitflags::bitflags! {
    #[derive(Clone, Copy)]
    pub struct AlphaModeMask: u8 {
        const OPAQUE = 1 << 0;
        const MASK   = 1 << 1;
        const BLEND  = 1 << 2;
        const SOLID  = Self::OPAQUE.bits() | Self::MASK.bits();
    }
}

use super::frustum::{Aabb, Frustum};
use glam::{Mat3, Mat4, Vec3};

// ---------------------------------------------------------------------------
// Per-entry GPU data. Layout matches the WGSL struct at the bottom.
// mat3x3 in WGSL has 16-byte columns, so the normal matrix is 3 padded vec4s.
// ---------------------------------------------------------------------------
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct InstanceData {
    pub model: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 3],
    /// Skinned meshes: where this instance's joint matrices start.
    pub joint_offset: u32,
    /// `Visibility::mask`: the views that draw this instance.
    pub visibility: u32,
    // WGSL rounds the struct size up to its 16-byte alignment
    _pad: [u32; 2],
}
impl InstanceData {
    pub fn new(world: Mat4, joint_offset: u32, visibility: u32) -> Self {
        let n = Mat3::from_mat4(world).inverse().transpose();
        let c = |v: glam::Vec3| [v.x, v.y, v.z, 0.0];
        Self {
            model: world.to_cols_array_2d(),
            normal: [c(n.x_axis), c(n.y_axis), c(n.z_axis)],
            joint_offset,
            visibility,
            _pad: [0; 2],
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum SortHint {
    Material { material: MaterialId, mesh: MeshId }, // opaque, mask
    Distance(f32),                                   // blend
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SortKey(u64);
impl SortKey {
    const ALPHA_SHIFT: u64 = 62;
    const DS_SHIFT: u64 = 61;
    const SKINNED_SHIFT: u64 = 60;
    const MIRRORED_SHIFT: u64 = 59;
    fn alpha_mode(self) -> AlphaMode {
        match self.0 >> Self::ALPHA_SHIFT {
            0 => AlphaMode::Opaque,
            1 => AlphaMode::Mask,
            _ => AlphaMode::Blend,
        }
    }
    fn double_sided(self) -> bool {
        (self.0 >> Self::DS_SHIFT) & 1 != 0
    }
    fn skinned(self) -> bool {
        (self.0 >> Self::SKINNED_SHIFT) & 1 != 0
    }
    fn mirrored(self) -> bool {
        (self.0 >> Self::MIRRORED_SHIFT) & 1 != 0
    }
    fn new(
        alpha_mode: AlphaMode,
        double_sided: bool,
        skinned: bool,
        mirrored: bool,
        hint: SortHint,
    ) -> Self {
        let high = (alpha_mode as u64) << Self::ALPHA_SHIFT
            | (double_sided as u64) << Self::DS_SHIFT
            | (skinned as u64) << Self::SKINNED_SHIFT
            | (mirrored as u64) << Self::MIRRORED_SHIFT;
        let low = match hint {
            SortHint::Distance(d) => (!d.max(0.0).to_bits()) as u64, // farthest first
            SortHint::Material { material, mesh } => {
                (material.0 as u64 & 0x07FF_FFFF) << 32 | mesh.0 as u64
            }
        };
        Self(high | low)
    }
}

/// One draw call: `draw_indexed(.., 0, first..first + count)` for this mesh.
#[derive(Clone, Copy, Debug)]
pub struct Batch {
    pub key: SortKey,
    pub material: MaterialId,
    pub mesh: MeshId,
    pub first: u32,
    pub count: u32,
    /// World position of the batch's first instance. Blend batches are sorted
    /// by it, and mirrors are ordered among them by it.
    pub position: Vec3,
}

/// One thing to draw, produced by walking instances and their model nodes.
pub struct DrawItem {
    key: SortKey,
    material: MaterialId,
    mesh: MeshId,
    world: Mat4,
    joint_offset: u32,
    visibility: u32,
    /// World-space box for culling; None: always drawn (skinned meshes, whose
    /// joints can move the vertices anywhere).
    bounds: Option<Aabb>,
}

/// A camera to cull for: a draw list is built for each.
pub struct View {
    pub frustum: Frustum,
    /// `VIEW_MAIN` or `VIEW_REFLECTION`: instances not visible in it are skipped.
    pub kind: u32,
}

/// The visible part of a batch in one view: `visible[first..first + count]`.
#[derive(Clone, Copy, Debug)]
struct VisibleBatch {
    batch: usize,
    first: u32,
    count: u32,
}

/// One view's draw list.
#[derive(Default)]
struct ViewDraws {
    batches: Vec<VisibleBatch>,
    // mode m occupies mode_offsets[m]..mode_offsets[m + 1].
    // the 4th entry is a sentinel containing the array length
    mode_offsets: [usize; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferKind {
    Static,
    Dynamic,
}

/// Global instance buffer: one GPU storage buffer holding the transform of every
/// drawn (instance, mesh) pair, sorted so each mesh's entries are contiguous.
/// `batches` is the "map": mesh -> range of entries to draw.
///
/// Assumes glam for math, and handles that are Copy + Ord newtypes over an index:
///     #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
///     pub struct MeshHandle(pub u32);
pub struct InstanceBuffer {
    kind: BufferKind,
    buffer: wgpu::Buffer,
    bind_group: InstanceBufferBindGroup,
    capacity: u64, // in entries
    /// Joint matrices of every skinned instance drawn from this buffer.
    joint_buffer: wgpu::Buffer,
    joint_capacity: u64, // in matrices
    joints: Vec<[[f32; 4]; 4]>,
    draw_items: Vec<DrawItem>,
    batches: Vec<Batch>,
    /// Indices of the visible entries, every view's one after the other. The
    /// shader reads `instances[visible[instance_index]]`.
    visible_buffer: wgpu::Buffer,
    visible_capacity: u64, // in indices
    visible: Vec<u32>,
    views: Vec<ViewDraws>,
    dirty: bool,
}

impl InstanceBuffer {
    const ENTRY_SIZE: u64 = std::mem::size_of::<InstanceData>() as u64;

    pub fn new(
        device: &wgpu::Device,
        layout: &InstanceBufferBindGroupLayout,
        kind: BufferKind,
        capacity: u64,
    ) -> Self {
        let capacity = capacity.max(64);
        let joint_capacity = 64;
        let visible_capacity = capacity;
        let visible_buffer = Self::create_visible(device, visible_capacity);
        let (buffer, joint_buffer, bind_group) =
            Self::create(device, layout, capacity, joint_capacity, &visible_buffer);
        Self {
            buffer,
            bind_group,
            capacity,
            joint_buffer,
            joint_capacity,
            joints: Vec::new(),
            batches: Vec::new(),
            draw_items: Vec::new(),
            visible_buffer,
            visible_capacity,
            visible: Vec::new(),
            views: Vec::new(),
            dirty: true,
            kind,
        }
    }

    fn create_visible(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("visible instances"),
            size: capacity * std::mem::size_of::<u32>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn create(
        device: &wgpu::Device,
        layout: &InstanceBufferBindGroupLayout,
        capacity: u64,
        joint_capacity: u64,
        visible_buffer: &wgpu::Buffer,
    ) -> (wgpu::Buffer, wgpu::Buffer, InstanceBufferBindGroup) {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instance buffer"),
            size: capacity * Self::ENTRY_SIZE,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let joint_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("joint buffer"),
            size: joint_capacity * std::mem::size_of::<Mat4>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group =
            InstanceBufferBindGroup::new(device, layout, &buffer, &joint_buffer, visible_buffer);
        (buffer, joint_buffer, bind_group)
    }

    pub fn bind_group(&self) -> &wgpu::BindGroup {
        self.bind_group.bind_group()
    }
    /// Posed instances change whenever their bones move, so they're always dynamic.
    fn belongs_here(&self, mobility: Mobility, mode: AlphaMode, posed: bool) -> bool {
        let dynamic = mobility == Mobility::Dynamic || mode == AlphaMode::Blend || posed;
        match self.kind {
            BufferKind::Static => !dynamic,
            BufferKind::Dynamic => dynamic,
        }
    }

    /// Sort the draw items, upload them, and rebuild the batch list.
    pub fn update(
        &mut self,
        context: &RenderContext,
        layout: &InstanceBufferBindGroupLayout,
        scene: &Scene,
        camera_pos: Vec3,
        assets: &AssetManager,
    ) {
        self.collect(scene, camera_pos, assets);
        self.upload(context, layout);
    }

    fn upload(&mut self, context: &RenderContext, layout: &InstanceBufferBindGroupLayout) {
        // Material first, then mesh: fewer bind group switches while drawing.
        self.draw_items.sort_unstable_by_key(|i| i.key);

        let mut data = Vec::with_capacity(self.draw_items.len());

        self.batches.clear();

        for (index, item) in self.draw_items.iter().enumerate() {
            data.push(InstanceData::new(
                item.world,
                item.joint_offset,
                item.visibility,
            ));
            // we're creating a new batch if anything needs to be changed in the pipeline
            // Blend keys hold a distance instead of the material and mesh, so
            // different meshes at the same distance can share a key: compare
            // them too.
            let new_batch = match self.batches.last() {
                Some(b) => b.key != item.key || b.mesh != item.mesh || b.material != item.material,
                None => true,
            };
            if new_batch {
                self.batches.push(Batch {
                    key: item.key,
                    material: item.material,
                    mesh: item.mesh,
                    first: index as u32,
                    count: 1,
                    position: item.world.w_axis.truncate(),
                });
            } else {
                self.batches.last_mut().unwrap().count += 1;
            }
        }
        // Grow (doubling) when needed. The bind group must be recreated with it.
        let needed = data.len() as u64;
        let joints_needed = self.joints.len() as u64;
        if needed > self.capacity || joints_needed > self.joint_capacity {
            self.capacity = self.capacity.max(needed.next_power_of_two());
            self.joint_capacity = self.joint_capacity.max(joints_needed.next_power_of_two());
            let (buffer, joint_buffer, bind_group) = Self::create(
                &context.device,
                layout,
                self.capacity,
                self.joint_capacity,
                &self.visible_buffer,
            );
            self.buffer = buffer;
            self.joint_buffer = joint_buffer;
            self.bind_group = bind_group;
        }

        if !data.is_empty() {
            context
                .queue
                .write_buffer(&self.buffer, 0, bytemuck::cast_slice(&data));
        }
        if !self.joints.is_empty() {
            context
                .queue
                .write_buffer(&self.joint_buffer, 0, bytemuck::cast_slice(&self.joints));
        }
        self.dirty = false;
    }

    // only collect the relevant instances from the scene for this type of buffer
    fn collect(&mut self, scene: &Scene, camera_pos: Vec3, assets: &AssetManager) {
        self.draw_items.clear();
        self.joints.clear();
        for instance in scene.instances.values() {
            let model = assets.get_model(instance.model);
            // Posed instances use their own node transforms.
            let model_space = |node: usize| match &instance.pose {
                Some(pose) => pose.model_space[node],
                None => model.nodes[node].model_space,
            };
            // Where each of the model's skins starts in `joints`, once
            // computed for this instance.
            let mut skin_offsets = vec![None; model.skins.len()];

            for (node_index, node) in model.nodes.iter().enumerate() {
                let NodeKind::Mesh(meshes) = &node.kind else {
                    continue;
                };

                for &mesh in meshes {
                    let mesh_data = assets.get_mesh(mesh);
                    let material_handle = mesh_data.material;
                    let material = assets.get_material(material_handle);

                    if !self.belongs_here(
                        instance.mobility,
                        material.alpha_mode,
                        instance.pose.is_some(),
                    ) {
                        continue;
                    }

                    let skin = node.skin.filter(|_| mesh_data.skin_buffer.is_some());
                    // A skinned mesh's vertices are placed by its joints, which
                    // are already in model space: its node's transform is ignored.
                    let (world, joint_offset) = match skin {
                        Some(skin) => {
                            let offset = *skin_offsets[skin].get_or_insert_with(|| {
                                let offset = self.joints.len() as u32;
                                let skin = &model.skins[skin];
                                self.joints.extend(
                                    skin.joints.iter().zip(&skin.inverse_bind).map(
                                        |(&joint, inverse_bind)| {
                                            (model_space(joint) * *inverse_bind)
                                                .to_cols_array_2d()
                                        },
                                    ),
                                );
                                offset
                            });
                            (instance.transform, offset)
                        }
                        None => (instance.transform * model_space(node_index), 0),
                    };

                    let hint = if material.alpha_mode == AlphaMode::Blend {
                        SortHint::Distance((camera_pos - world.w_axis.truncate()).length())
                    } else {
                        SortHint::Material {
                            material: material_handle,
                            mesh,
                        }
                    };

                    self.draw_items.push(DrawItem {
                        key: SortKey::new(
                            material.alpha_mode,
                            material.double_sided,
                            skin.is_some(),
                            // An odd number of negative scale axes mirrors the
                            // mesh and reverses its triangle winding.
                            world.determinant() < 0.0,
                            hint,
                        ),
                        material: material_handle,
                        mesh,
                        world,
                        joint_offset,
                        visibility: instance.visibility.mask(),
                        bounds: skin.is_none().then(|| mesh_data.bounds.transformed(world)),
                    });
                }
            }
        }
    }
    /// Builds each view's draw list: the entries whose box is in its frustum
    /// and that are visible in its kind of view. Call after `update` (and
    /// every frame, since cameras move), before drawing; the views are then
    /// drawn by their index in `views`.
    pub fn cull(
        &mut self,
        context: &RenderContext,
        layout: &InstanceBufferBindGroupLayout,
        views: &[View],
    ) {
        self.visible.clear();
        self.views.resize_with(views.len(), ViewDraws::default);
        for (view, draws) in views.iter().zip(&mut self.views) {
            draws.batches.clear();
            let mut next_mode = 0;
            for (index, batch) in self.batches.iter().enumerate() {
                let first = self.visible.len() as u32;
                for i in batch.first..batch.first + batch.count {
                    let item = &self.draw_items[i as usize];
                    let in_view = item.visibility & view.kind != 0
                        && item.bounds.is_none_or(|b| view.frustum.intersects(&b));
                    if in_view {
                        self.visible.push(i);
                    }
                }
                let count = self.visible.len() as u32 - first;
                if count == 0 {
                    continue;
                }
                let mode = batch.key.alpha_mode() as usize;
                while next_mode <= mode {
                    draws.mode_offsets[next_mode] = draws.batches.len();
                    next_mode += 1;
                }
                draws.batches.push(VisibleBatch {
                    batch: index,
                    first,
                    count,
                });
            }
            // modes after the last batch (and the sentinel) end at its length
            while next_mode <= 3 {
                draws.mode_offsets[next_mode] = draws.batches.len();
                next_mode += 1;
            }
        }

        let needed = self.visible.len() as u64;
        if needed > self.visible_capacity {
            self.visible_capacity = needed.next_power_of_two();
            self.visible_buffer = Self::create_visible(&context.device, self.visible_capacity);
            self.bind_group = InstanceBufferBindGroup::new(
                &context.device,
                layout,
                &self.buffer,
                &self.joint_buffer,
                &self.visible_buffer,
            );
        }
        if !self.visible.is_empty() {
            context.queue.write_buffer(
                &self.visible_buffer,
                0,
                bytemuck::cast_slice(&self.visible),
            );
        }
    }

    /// Draws the entries of one alpha mode visible in `view` (an index into
    /// the views given to `cull`).
    pub fn draw_mode(
        &self,
        pass: &mut wgpu::RenderPass,
        assets: &AssetManager,
        pipelines: &MaterialPipelines,
        mode: AlphaMode,
        view: usize,
        // the view itself is mirrored (a mirror's reflection pass): every
        // mesh's winding is reversed
        flip: bool,
    ) {
        self.draw_batches(pass, assets, pipelines, self.mode_batches(mode, view), flip);
    }

    fn mode_batches(&self, mode: AlphaMode, view: usize) -> &[VisibleBatch] {
        let Some(draws) = self.views.get(view) else {
            return &[];
        };
        let m = mode as usize;
        &draws.batches[draws.mode_offsets[m]..draws.mode_offsets[m + 1]]
    }

    /// Positions of the blend batches visible in `view`, in draw order (back
    /// to front).
    pub fn blend_positions(&self, view: usize) -> impl Iterator<Item = Vec3> + '_ {
        self.mode_batches(AlphaMode::Blend, view)
            .iter()
            .map(|b| self.batches[b.batch].position)
    }

    /// Draws visible blend batches `range` (indices into `blend_positions`),
    /// so other transparent things (mirrors) can be drawn in between.
    pub fn draw_blend_range(
        &self,
        pass: &mut wgpu::RenderPass,
        assets: &AssetManager,
        pipelines: &MaterialPipelines,
        view: usize,
        range: std::ops::Range<usize>,
        flip: bool,
    ) {
        let batches = &self.mode_batches(AlphaMode::Blend, view)[range];
        self.draw_batches(pass, assets, pipelines, batches, flip);
    }

    fn draw_batches(
        &self,
        pass: &mut wgpu::RenderPass,
        assets: &AssetManager,
        pipelines: &MaterialPipelines,
        batches: &[VisibleBatch],
        flip: bool,
    ) {
        use super::bindgroup;
        if batches.is_empty() {
            return;
        }

        pass.set_bind_group(bindgroup::INSTANCES_GROUP, self.bind_group(), &[]);

        let mut current_pipeline: Option<(AlphaMode, bool, bool, bool)> = None;
        let mut current_material: Option<MaterialId> = None;

        for visible in batches {
            let batch = &self.batches[visible.batch];
            // pipeline: change only when batch mode, culling, skinning or
            // mirroring changes.
            let pipeline_key = (
                batch.key.alpha_mode(),
                batch.key.double_sided(),
                batch.key.skinned(),
                batch.key.mirrored() ^ flip,
            );
            if current_pipeline != Some(pipeline_key) {
                let (mode, double_sided, skinned, mirrored) = pipeline_key;
                pass.set_pipeline(pipelines.get(mode, double_sided, skinned, mirrored));
                current_pipeline = Some(pipeline_key);
            }

            if current_material != Some(batch.material) {
                pass.set_bind_group(
                    bindgroup::MATERIAL_GROUP,
                    assets.get_material(batch.material).bind_group.bind_group(),
                    &[],
                );
                current_material = Some(batch.material);
            }

            // a batch hold all instances of this mesh
            let mesh = assets.get_mesh(batch.mesh);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.buffer().slice(..));
            if let (true, Some(skin)) = (batch.key.skinned(), &mesh.skin_buffer) {
                pass.set_vertex_buffer(1, skin.buffer().slice(..));
            }
            pass.set_index_buffer(
                mesh.index_buffer.buffer().slice(..),
                wgpu::IndexFormat::Uint32,
            );
            pass.draw_indexed(
                0..mesh.num_elements,
                0,
                visible.first..visible.first + visible.count,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Matching WGSL:
//
// struct InstanceData {
//     model: mat4x4<f32>,
//     normal: mat3x3<f32>,
// };
// @group(2) @binding(0) var<storage, read> instances: array<InstanceData>;
//
// @vertex
// fn vs_main(v: VertexInput, @builtin(instance_index) i: u32) -> VertexOutput {
//     let inst = instances[i];            // i already includes batch.first
//     let world_pos = inst.model * vec4<f32>(v.position, 1.0);
//     let normal = normalize(inst.normal * v.normal);
//     ...
// }
//
// Bind group layout entry for group 2:
//     visibility: wgpu::ShaderStages::VERTEX,
//     ty: wgpu::BindingType::Buffer {
//         ty: wgpu::BufferBindingType::Storage { read_only: true },
//         has_dynamic_offset: false,
//         min_binding_size: None,
//     },
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_key_flags_and_fields_dont_overlap() {
        let hint = SortHint::Material {
            material: MaterialId(0x07FF_FFFF),
            mesh: MeshId(u32::MAX as usize),
        };
        for mode in [AlphaMode::Opaque, AlphaMode::Mask, AlphaMode::Blend] {
            for flags in 0..8u8 {
                let (ds, skinned, mirrored) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
                let key = SortKey::new(mode, ds, skinned, mirrored, hint);
                assert_eq!(key.alpha_mode(), mode);
                assert_eq!(key.double_sided(), ds);
                assert_eq!(key.skinned(), skinned);
                assert_eq!(key.mirrored(), mirrored);
            }
        }
    }
}
