//! HDR scene target, bloom and the final composite to the screen.
//!
//! The scene renders into `hdr` (Rgba16Float), so light brighter than 1.0
//! (strong emission, glints) keeps its value instead of clipping. Then:
//!
//!   prefilter:  hdr     -> mips[0]   (half size; only light above the threshold)
//!   downsample: mips[i] -> mips[i+1] (each half the size of the last)
//!   upsample:   mips[i+1] -> mips[i], added on top (back up to mips[0])
//!   composite:  hdr + mips[0] -> screen, tonemapped
//!
//! The small mips give the wide halo, the large ones the tight glow. Every
//! pass after the first runs at half resolution or less, so the whole chain
//! costs about as much as one or two fullscreen passes.

const SHADER: &str = include_str!("bloom.wgsl");

/// Mip count: the smallest is 1/64 of the screen, a halo of roughly a tenth
/// of the screen width around a bright pixel.
const MAX_MIPS: u32 = 6;

pub struct Bloom {
    hdr: wgpu::TextureView,
    mips: Vec<wgpu::TextureView>,
    // read hdr, read mips[i]
    hdr_source: wgpu::BindGroup,
    mip_sources: Vec<wgpu::BindGroup>,
    composite_source: wgpu::BindGroup,

    params: wgpu::Buffer,
    labels: wgpu::TextureView,
    sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    prefilter: wgpu::RenderPipeline,
    downsample: wgpu::RenderPipeline,
    upsample: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
}

impl Bloom {
    /// Color format the scene renders in.
    pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom layout"),
            entries: &[texture_entry(0), sampler_entry],
        });
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom composite layout"),
            entries: &[
                texture_entry(0),
                sampler_entry,
                texture_entry(2),
                texture_entry(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline = |label: &str,
                        layout: &wgpu::BindGroupLayout,
                        fragment: &str,
                        format: wgpu::TextureFormat,
                        blend: Option<wgpu::BlendState>| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let prefilter = pipeline(
            "bloom prefilter",
            &layout,
            "fs_prefilter",
            Self::HDR_FORMAT,
            None,
        );
        let downsample = pipeline(
            "bloom downsample",
            &layout,
            "fs_downsample",
            Self::HDR_FORMAT,
            None,
        );
        let upsample = pipeline(
            "bloom upsample",
            &layout,
            "fs_upsample",
            Self::HDR_FORMAT,
            Some(additive),
        );
        let composite = pipeline(
            "bloom composite",
            &composite_layout,
            "fs_composite",
            surface_format,
            None,
        );

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bloom sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        use wgpu::util::DeviceExt;
        let atlas = image::load_from_memory(include_bytes!("game_labels.png"))
            .unwrap()
            .to_rgba8();
        let labels = device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("menu and page counter"),
                    size: wgpu::Extent3d {
                        width: atlas.width(),
                        height: atlas.height(),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                atlas.as_raw(),
            )
            .create_view(&Default::default());
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("composite parameters"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (hdr, mips, hdr_source, mip_sources, composite_source) = Self::targets(
            device,
            &layout,
            &composite_layout,
            &sampler,
            &labels,
            &params,
            width,
            height,
        );
        Self {
            hdr,
            mips,
            hdr_source,
            mip_sources,
            composite_source,
            sampler,
            labels,
            params,
            layout,
            composite_layout,
            prefilter,
            downsample,
            upsample,
            composite,
        }
    }

    /// Recreates the screen-sized textures. Call when the window resizes.
    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        (
            self.hdr,
            self.mips,
            self.hdr_source,
            self.mip_sources,
            self.composite_source,
        ) = Self::targets(
            device,
            &self.layout,
            &self.composite_layout,
            &self.sampler,
            &self.labels,
            &self.params,
            width,
            height,
        );
    }

    pub fn update_overlay(&self, queue: &wgpu::Queue, data: [f32; 16]) {
        queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&data));
    }

    /// Where the scene renders to.
    pub fn hdr_view(&self) -> &wgpu::TextureView {
        &self.hdr
    }

    #[allow(clippy::type_complexity)]
    fn targets(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        composite_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        labels: &wgpu::TextureView,
        params: &wgpu::Buffer,
        width: u32,
        height: u32,
    ) -> (
        wgpu::TextureView,
        Vec<wgpu::TextureView>,
        wgpu::BindGroup,
        Vec<wgpu::BindGroup>,
        wgpu::BindGroup,
    ) {
        let texture = |label: &str, width: u32, height: u32| {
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
                    format: Self::HDR_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let width = width.max(1);
        let height = height.max(1);
        let hdr = texture("hdr scene", width, height);

        // Halve until MAX_MIPS or until a side would drop below 2 pixels.
        let mut mips = Vec::new();
        let (mut w, mut h) = (width / 2, height / 2);
        while mips.len() < MAX_MIPS as usize && w >= 2 && h >= 2 {
            mips.push(texture("bloom mip", w, h));
            w /= 2;
            h /= 2;
        }
        // A window smaller than 4 pixels still needs one mip to composite.
        if mips.is_empty() {
            mips.push(texture("bloom mip", 1, 1));
        }

        let source = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom source"),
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
        };
        let hdr_source = source(&hdr);
        let mip_sources = mips.iter().map(source).collect();
        let composite_source = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom composite source"),
            layout: composite_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&hdr),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(labels),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&mips[0]),
                },
            ],
        });
        (hdr, mips, hdr_source, mip_sources, composite_source)
    }

    /// Runs the bloom chain on the rendered HDR scene and writes the final
    /// image to `output` (the surface).
    pub fn render(&self, encoder: &mut wgpu::CommandEncoder, output: &wgpu::TextureView) {
        let pass = |encoder: &mut wgpu::CommandEncoder,
                    label: &str,
                    target: &wgpu::TextureView,
                    load: wgpu::LoadOp<wgpu::Color>,
                    pipeline: &wgpu::RenderPipeline,
                    source: &wgpu::BindGroup| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, source, &[]);
            pass.draw(0..3, 0..1);
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);

        pass(
            encoder,
            "bloom prefilter",
            &self.mips[0],
            clear,
            &self.prefilter,
            &self.hdr_source,
        );
        for i in 1..self.mips.len() {
            pass(
                encoder,
                "bloom downsample",
                &self.mips[i],
                clear,
                &self.downsample,
                &self.mip_sources[i - 1],
            );
        }
        for i in (0..self.mips.len() - 1).rev() {
            pass(
                encoder,
                "bloom upsample",
                &self.mips[i],
                wgpu::LoadOp::Load,
                &self.upsample,
                &self.mip_sources[i + 1],
            );
        }
        pass(
            encoder,
            "bloom composite",
            output,
            clear,
            &self.composite,
            &self.composite_source,
        );
    }
}
