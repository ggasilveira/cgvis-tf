//! Render pipelines for the three glTF alpha modes, each in a single-sided
//! (back-face culled) and a double-sided (no culling) variant, each of those
//! for static and skinned meshes, and each of those for normal and mirrored
//! (negative scale) instances: 24 in total, all built from one shader module.
//!
//! Mirroring reverses a mesh's triangle winding, so mirrored pipelines treat
//! clockwise triangles as front faces. That keeps both back-face culling and
//! the shader's `front_facing` (double-sided lighting) correct.
//!
//! Shader entry points expected in the module:
//!   vs_main     - vertex shader for static meshes
//!   vs_skinned  - vertex shader for skinned meshes (skin vertex buffer in slot 1)
//!   fs_main  - opaque
//!   fs_mask  - alpha test with `discard`
//!   fs_blend - premultiplied alpha (specular not scaled by alpha)
//!
//! Written against wgpu 24/25. In other versions some field names differ
//! (e.g. entry_point was a plain &str before 22, `cache` was added in 22).
//!
use crate::render::bindgroup::{
    GlobalBindGroupLayout, InstanceBufferBindGroupLayout, MaterialBindGroupLayout,
};
use crate::render::material::AlphaMode;
use crate::render::vertex::{SkinVertex, Vertex};

pub struct MaterialPipelineLayout {
    layout: wgpu::PipelineLayout,
}
impl MaterialPipelineLayout {
    pub fn new(
        device: &wgpu::Device,
        global_layout: &GlobalBindGroupLayout,
        material_layout: &MaterialBindGroupLayout,
        instance_buffer_layout: &InstanceBufferBindGroupLayout,
    ) -> Self {
        let mut bind_groups = [None; 3];
        bind_groups[GlobalBindGroupLayout::GROUP as usize] = Some(global_layout.layout());
        bind_groups[InstanceBufferBindGroupLayout::GROUP as usize] =
            Some(instance_buffer_layout.layout());
        bind_groups[MaterialBindGroupLayout::GROUP as usize] = Some(material_layout.layout());

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Material pipeline layout"),
            bind_group_layouts: &bind_groups,
            immediate_size: 0,
        });
        Self { layout }
    }
    pub fn layout(&self) -> &wgpu::PipelineLayout {
        &self.layout
    }
}

pub struct MaterialPipelines {
    // [mirrored as usize][skinned as usize][alpha_mode][double_sided as usize]
    pipelines: [[[[wgpu::RenderPipeline; 2]; 3]; 2]; 2],
}

impl MaterialPipelines {
    pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

    pub fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &MaterialPipelineLayout,
        vertex_layouts: &[Option<wgpu::VertexBufferLayout>],
        color_format: wgpu::TextureFormat,
    ) -> Self {
        let mut skinned_layouts = vertex_layouts.to_vec();
        skinned_layouts.push(Some(SkinVertex::desc()));
        let make = |skinned: bool, mirrored: bool| {
            let (vertex_entry, layouts) = if skinned {
                ("vs_skinned", &skinned_layouts[..])
            } else {
                ("vs_main", vertex_layouts)
            };
            let make = |mode: AlphaMode, double_sided: bool| {
                Self::create(
                    device,
                    shader,
                    layout,
                    vertex_entry,
                    layouts,
                    color_format,
                    mode,
                    double_sided,
                    mirrored,
                )
            };
            [
                [
                    make(AlphaMode::Opaque, false),
                    make(AlphaMode::Opaque, true),
                ],
                [make(AlphaMode::Mask, false), make(AlphaMode::Mask, true)],
                [make(AlphaMode::Blend, false), make(AlphaMode::Blend, true)],
            ]
        };
        Self {
            pipelines: [
                [make(false, false), make(true, false)],
                [make(false, true), make(true, true)],
            ],
        }
    }

    pub fn get(
        &self,
        mode: AlphaMode,
        double_sided: bool,
        skinned: bool,
        mirrored: bool,
    ) -> &wgpu::RenderPipeline {
        &self.pipelines[mirrored as usize][skinned as usize][mode as usize][double_sided as usize]
    }

    fn create(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &MaterialPipelineLayout,
        vertex_entry: &str,
        vertex_layouts: &[Option<wgpu::VertexBufferLayout>],
        color_format: wgpu::TextureFormat,
        mode: AlphaMode,
        double_sided: bool,
        mirrored: bool,
    ) -> wgpu::RenderPipeline {
        // Everything that differs between the alpha modes is in this match.
        let (fragment_entry, blend, depth_write) = match mode {
            AlphaMode::Opaque => ("fs_main", None, true),
            AlphaMode::Mask => ("fs_mask", None, true),
            AlphaMode::Blend => (
                "fs_blend",
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                false,
            ),
        };

        let label = format!(
            "material {:?}{}{}{}",
            mode,
            if double_sided { " double-sided" } else { "" },
            if vertex_entry == "vs_skinned" { " skinned" } else { "" },
            if mirrored { " mirrored" } else { "" }
        );

        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(&label),
            layout: Some(layout.layout()),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vertex_entry),
                compilation_options: Default::default(),
                buffers: vertex_layouts,
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fragment_entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // glTF uses counter-clockwise front faces, same as wgpu's
                // default; mirroring turns them clockwise.
                front_face: if mirrored {
                    wgpu::FrontFace::Cw
                } else {
                    wgpu::FrontFace::Ccw
                },
                cull_mode: if double_sided {
                    None
                } else {
                    Some(wgpu::Face::Back)
                },
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: Self::DEPTH_FORMAT,
                depth_write_enabled: Some(depth_write),
                // Blend still tests against opaque depth, it just doesn't write.
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }
}

// ---------------------------------------------------------------------------
// Draw loop: batches sorted by (alpha_mode, double_sided, material, mesh),
// so the pipeline only changes a handful of times per pass.
//
// let mut current: Option<(AlphaMode, bool)> = None;
// for batch in &batches {
//     let material = &materials[batch.material.0 as usize];
//     let key = (material.alpha_mode, material.double_sided);
//     if current != Some(key) {
//         pass.set_pipeline(pipelines.get(key.0, key.1));
//         current = Some(key);
//     }
//     // material bind group, vertex/index buffers, draw_indexed ...
// }
// ---------------------------------------------------------------------------
