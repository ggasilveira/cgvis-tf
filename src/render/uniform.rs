use crate::render::camera::Camera;
use crate::render::scene::VIEW_MAIN;
use crate::render::light::{DirectionalLight, Light, PointLight, SpotLight};

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    view_position: [f32; 4],
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    /// World-space plane (normal, offset): geometry where
    /// `dot(normal, p) + offset < 0` is clipped. Mirrors use it to cut away
    /// what's behind them; the main camera keeps everything.
    clip_plane: [f32; 4],
    /// Screen size in pixels: (width, height, 1 / width, 1 / height).
    screen: [f32; 4],
    /// x: which kind of view renders with this camera (`scene::VIEW_MAIN` or
    /// `VIEW_REFLECTION`); instances not visible in it are skipped.
    view: [u32; 4],
}
impl CameraUniform {
    /// A plane that clips nothing.
    pub const NO_CLIP: glam::Vec4 = glam::Vec4::new(0.0, 0.0, 0.0, 1.0);
    pub fn new() -> Self {
        Self {
            view_position: [0.; 4],
            view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
            inv_view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
            clip_plane: Self::NO_CLIP.to_array(),
            screen: [1.0; 4],
            view: [VIEW_MAIN, 0, 0, 0],
        }
    }
    pub fn from_camera(cam: &Camera, width: u32, height: u32) -> Self {
        Self::from_view(cam.eye, cam.build_matrix(), Self::NO_CLIP, VIEW_MAIN, width, height)
    }
    pub fn from_view(
        eye: glam::Vec3,
        view_proj: glam::Mat4,
        clip_plane: glam::Vec4,
        view_kind: u32,
        width: u32,
        height: u32,
    ) -> Self {
        let (w, h) = (width.max(1) as f32, height.max(1) as f32);
        Self {
            view_position: eye.extend(1.).to_array(),
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            clip_plane: clip_plane.to_array(),
            screen: [w, h, 1.0 / w, 1.0 / h],
            view: [view_kind, 0, 0, 0],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Default)]
pub struct LightUniform {
    // 16 bytes
    pub position: [f32; 3],
    pub typ: u32,

    // 16 bytes
    pub direction: [f32; 3],
    padding0: u32,

    // 16 bytes
    pub color: [f32; 3],
    pub intensity: f32,

    // 16 bytes
    pub inner_angle: f32,
    pub outer_angle: f32,
    /// Where the light fades out completely; 0 for none (directional).
    pub range: f32,
    padding2: u32,
}
impl LightUniform {
    pub fn new(light: &Light) -> Self {
        match light {
            Light::Point(pt) => LightUniform {
                position: pt.position.to_array(),
                typ: 1,
                direction: [0.0; 3],
                padding0: 0,
                color: pt.color.to_array(),
                intensity: pt.intensity,
                inner_angle: 0.0,
                outer_angle: 0.0,
                range: light.reach(),
                padding2: 0,
            },
            Light::Directional(dir) => LightUniform {
                position: [0.; 3],
                typ: 0,
                direction: dir.direction.to_array(),
                padding0: 0,
                color: dir.color.to_array(),
                intensity: dir.intensity,
                inner_angle: 0.0,
                outer_angle: 0.0,
                range: 0.0,
                padding2: 0,
            },
            Light::Spot(spot) => LightUniform {
                position: spot.position.to_array(),
                typ: 2,
                direction: spot.direction.to_array(),
                padding0: 0,
                color: spot.color.to_array(),
                intensity: spot.intensity,
                inner_angle: spot.inner_angle,
                outer_angle: spot.outer_angle,
                range: light.reach(),
                padding2: 0,
            },
        }
    }
}

pub const LIGHTS_SIZE: usize = 16;
/// Lights whose reach ends farther than this from the camera aren't
/// uploaded: the fog hides anything they'd light.
const MAX_LIGHT_DISTANCE: f32 = 100.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LightsUniform {
    lights: [LightUniform; LIGHTS_SIZE],
    size: u32,
    // WGSL rounds the struct size up to its 16-byte alignment
    padding: [u32; 3],
}
impl LightsUniform {
    pub fn new() -> Self {
        Self {
            lights: [LightUniform::default(); LIGHTS_SIZE],
            size: 0,
            padding: [0; 3],
        }
    }
    /// Uploads the lights that matter most from `camera`, at most
    /// `LIGHTS_SIZE`: directional lights first, then by how close the edge
    /// of each light's reach is to the camera. Lights whose reach ends
    /// farther than `MAX_LIGHT_DISTANCE` away are dropped. Since each light
    /// fades to zero at its reach, swapping one in or out at the edge of the
    /// limit doesn't pop.
    pub fn update(&mut self, lights: &[Light], camera: glam::Vec3) {
        let mut chosen: Vec<(f32, &Light)> = lights
            .iter()
            .filter_map(|light| match light.position() {
                None => Some((f32::NEG_INFINITY, light)),
                Some(position) => {
                    let gap = (position.distance(camera) - light.reach()).max(0.0);
                    (gap < MAX_LIGHT_DISTANCE).then_some((gap, light))
                }
            })
            .collect();
        chosen.sort_by(|a, b| a.0.total_cmp(&b.0));
        chosen.truncate(LIGHTS_SIZE);
        self.size = chosen.len() as u32;
        for (i, (_, light)) in chosen.iter().enumerate() {
            self.lights[i] = LightUniform::new(light);
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaterialUniform {
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub normal_scale: f32,
    pub alpha_cutoff: f32,
    /// Light the surface gives off, already multiplied by its strength.
    /// `w` is padding.
    pub emissive: [f32; 4],
}
