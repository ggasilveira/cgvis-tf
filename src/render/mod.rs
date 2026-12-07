pub mod asset_id;
pub mod asset_manager;
pub mod bindgroup;
pub mod bloom;
pub mod buffer;
pub mod camera;
pub mod context;
pub mod frustum;
pub mod grass;
pub mod instance_buffer;
pub mod light;
pub mod manager;
pub mod material;
pub mod mirror;
pub mod model;
pub mod pipeline;
pub mod scene;
pub mod scene_renderer;
pub mod skybox;
pub mod texture;
pub mod uniform;
pub mod vertex;

/// WGSL has no includes: prepends the shared definitions (camera, sky, fog).
/// `enable` directives at the start of `source` are moved above them, since
/// WGSL requires them first.
pub fn shader_source(source: &str) -> wgpu::ShaderSource<'static> {
    let body_start = source
        .lines()
        .take_while(|l| l.trim().is_empty() || l.trim_start().starts_with("enable "))
        .map(|l| l.len() + 1)
        .sum::<usize>()
        .min(source.len());
    let (directives, body) = source.split_at(body_start);
    wgpu::ShaderSource::Wgsl(
        format!("{directives}\n{}\n{body}", include_str!("common.wgsl")).into(),
    )
}

pub mod overlay;
