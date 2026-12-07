use glam::Vec3;

use super::pipeline::MaterialPipelines;
use super::vertex::*;
use crate::render::asset_manager::AssetManager;
use crate::render::bindgroup::{
    GlobalBindGroup, GlobalBindGroupLayout, InstanceBufferBindGroupLayout, MaterialBindGroupLayout,
};
use crate::render::bloom::Bloom;
use crate::render::buffer::Buffer;
use crate::render::camera::Camera;
use crate::render::context::RenderContext;
use crate::render::frustum::Frustum;
use crate::render::scene::VIEW_MAIN;
use crate::render::grass::{Grass, GrassGround};
use crate::render::light::Light;
use crate::render::mirror::Mirrors;
use crate::render::model;
use crate::render::pipeline::MaterialPipelineLayout;
use crate::render::scene::Scene;
use crate::render::scene_renderer::SceneRenderer;
use crate::render::skybox::Skybox;
use crate::render::texture;
use crate::render::uniform::{CameraUniform, LightsUniform};
use crate::render::{instance_buffer::*, scene_renderer};

pub struct RenderManager {
    /// The surface is configured only once the window has a nonzero size
    /// (learn-wgpu, "The Surface": skip rendering until then).
    is_surface_configured: bool,
    pub scene_render: SceneRenderer,
    skybox: Skybox,
    grass: Grass,
    bloom: Bloom,
    mirrors: Mirrors,
    global_bind_group_layout: GlobalBindGroupLayout,
    /// Last camera from `update_camera`, for the mirrors.
    camera: Option<Camera>,
    camera_buffer: Buffer<CameraUniform>,
    depth_texture: texture::Texture,
    lights_uniform: LightsUniform,
    lights_buffer: Buffer<LightsUniform>,
    global_bg: GlobalBindGroup,
    instance_buffer_bind_group_layout: InstanceBufferBindGroupLayout,
}

impl RenderManager {
    pub fn new(context: &RenderContext) -> anyhow::Result<Self> {
        let camera_buffer = Buffer::new(&context.device, &CameraUniform::new());
        let lights_uniform = LightsUniform::new();
        let lights_buffer = Buffer::new(&context.device, &lights_uniform);

        let material_bind_group_layout = MaterialBindGroupLayout::new(&context.device);
        let global_bind_group_layout = GlobalBindGroupLayout::new(&context.device);
        let instance_buffer_bind_group_layout = InstanceBufferBindGroupLayout::new(&context.device);
        let global_bg = GlobalBindGroup::new(
            &context.device,
            &global_bind_group_layout,
            &camera_buffer,
            &lights_buffer,
        );

        let material_pipeline_layout = MaterialPipelineLayout::new(
            &context.device,
            &global_bind_group_layout,
            &material_bind_group_layout,
            &instance_buffer_bind_group_layout,
        );

        let depth_texture = texture::Texture::create_depth_texture(context, "depth_texture");

        let shader = context
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("material shader"),
                source: crate::render::shader_source(include_str!("shader.wgsl")),
            });
        let mirrors = Mirrors::new(
            context,
            &shader,
            &global_bind_group_layout,
            &material_bind_group_layout,
            &instance_buffer_bind_group_layout,
            &lights_buffer,
        );
        let pipelines = {
            MaterialPipelines::new(
                &context.device,
                &shader,
                &material_pipeline_layout,
                &[Some(ModelVertex::desc())],
                Bloom::HDR_FORMAT,
            )
        };
        let scene_render = SceneRenderer::new(context, pipelines);
        let skybox = Skybox::new(
            &context.device,
            &global_bind_group_layout,
            Bloom::HDR_FORMAT,
        );
        let grass = Grass::new(
            &context.device,
            &global_bind_group_layout,
            Bloom::HDR_FORMAT,
        );

        let bloom = Bloom::new(
            &context.device,
            &context.queue,
            context.config.format,
            context.config.width,
            context.config.height,
        );

        let is_surface_configured = context.config.width > 0 && context.config.height > 0;
        if is_surface_configured {
            context.surface.configure(&context.device, &context.config);
        }
        Ok(Self {
            is_surface_configured,
            bloom,
            mirrors,
            global_bind_group_layout,
            camera: None,
            global_bg,
            camera_buffer,
            lights_uniform,
            lights_buffer,
            depth_texture,
            scene_render,
            skybox,
            grass,
            instance_buffer_bind_group_layout,
        })
    }
    pub fn resize(&mut self, context: &mut RenderContext, width: u32, height: u32) {
        if width > 0 && height > 0 {
            context.config.width = width;
            context.config.height = height;
            context.surface.configure(&context.device, &context.config);
            self.is_surface_configured = true;
            self.depth_texture = texture::Texture::create_depth_texture(context, "depth_texture");
            self.bloom.resize(&context.device, width, height);
            self.mirrors
                .resize(context, &self.global_bind_group_layout, &self.lights_buffer);
        }
    }
    pub fn update_camera(&mut self, context: &RenderContext, camera: &Camera) {
        self.camera = Some(camera.clone());
        self.camera_buffer.update(
            &context.queue,
            &CameraUniform::from_camera(camera, context.config.width, context.config.height),
        );
    }
    /// Uploads the lights that matter most around `camera` (at most 16).
    pub fn update_lights(&mut self, context: &RenderContext, lights: &[Light], camera: Vec3) {
        self.lights_uniform.update(lights, camera);
        self.lights_buffer
            .update(&context.queue, &self.lights_uniform);
    }

    /// See `Grass::set_ground`.
    pub fn set_grass_ground(&mut self, context: &RenderContext, ground: &GrassGround) {
        self.grass.set_ground(context, ground);
    }
    pub fn update_grass(&mut self, context: &RenderContext, camera: &Camera, time: f32) {
        self.grass.update(context, camera, time);
    }

    pub fn render(
        &mut self,
        context: &RenderContext,
        assets: &AssetManager,
        scene: &Scene,
        camera_pos: Vec3,
        overlay: [f32; 16],
    ) -> anyhow::Result<()> {
        context.window.request_redraw();

        if !self.is_surface_configured {
            return Ok(());
        }

        let output = match context.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(surface_txt) => surface_txt,
            wgpu::CurrentSurfaceTexture::Suboptimal(surface_txt) => surface_txt,
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                context.surface.configure(&context.device, &context.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                anyhow::bail!("Lost device");
            }
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.render_scene(context, assets, scene, camera_pos, overlay, &view);
        context.queue.present(output);
        Ok(())
    }

    pub(crate) fn render_scene(
        &mut self,
        context: &RenderContext,
        assets: &AssetManager,
        scene: &Scene,
        camera_pos: Vec3,
        overlay: [f32; 16],
        view: &wgpu::TextureView,
    ) {
        self.scene_render.update(context, assets, scene, camera_pos);
        if let Some(camera) = &self.camera {
            self.mirrors.prepare(context, assets, scene, camera);
        }
        // the main camera first (scene_renderer::MAIN_VIEW), then the
        // reflections in slot order
        let main = View {
            frustum: match &self.camera {
                Some(camera) => Frustum::new(camera.build_matrix()),
                None => Frustum::everything(),
            },
            kind: VIEW_MAIN,
        };
        let views: Vec<View> = std::iter::once(main)
            .chain(self.mirrors.cull_views())
            .collect();
        self.scene_render.cull(context, &views);

        let mut encoder = context
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Render Encoder"),
            });
        self.mirrors
            .render_reflections(&mut encoder, &self.scene_render, &self.skybox, assets);
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Render Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                // the scene renders in HDR; bloom composites it to `view`
                view: self.bloom.hdr_view(),
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_texture.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });

        render_pass.set_bind_group(GlobalBindGroup::GROUP, self.global_bg.bind_group(), &[]);
        self.scene_render
            .draw_solid(&mut render_pass, assets, scene_renderer::MAIN_VIEW);
        self.grass.draw(&mut render_pass);
        self.skybox.draw(&mut render_pass);
        self.mirrors
            .draw_with_transparent(&mut render_pass, assets, &self.scene_render);

        drop(render_pass);
        self.bloom.update_overlay(&context.queue, overlay);
        self.bloom.render(&mut encoder, view);

        context.queue.submit(std::iter::once(encoder.finish()));
    }
}
