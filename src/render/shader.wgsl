// `common.wgsl` is prepended: camera, lights, sample_light, sky_color, apply_fog.

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) tex_coords: vec2<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) tangent: vec3<f32>,
    @location(4) bitangent: vec3<f32>,
}
// Skinned meshes only (vertex buffer slot 1).
struct SkinInput {
    @location(5) joints: vec4<u32>,
    @location(6) weights: vec4<f32>,
}
struct InstanceData {
    model: mat4x4<f32>,
    normal: mat3x3<f32>,
    // skinned meshes: where this instance's matrices start in `joints`
    joint_offset: u32,
}
struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) tex_coords: vec2<f32>,
    @location(1) world_position: vec3<f32>,
    @location(2) world_normal: vec3<f32>,
    @location(3) world_tangent: vec3<f32>,
    @location(4) world_bitangent: vec3<f32>,
}

struct MaterialUniform {
    base_color: vec4<f32>,
    metallic: f32,
    roughness: f32,
    normal_scale: f32,
    alpha_cutoff: f32,
}

@group(1) @binding(0)
var<storage, read> instances: array<InstanceData>;
// Joint matrices: from a vertex's rest position to its posed one, in model space.
@group(1) @binding(1)
var<storage, read> joints: array<mat4x4<f32>>;

// `skin` moves the vertex in model space before the instance transform.
fn transform_vertex(v: VertexInput, inst: InstanceData, skin: mat4x4<f32>) -> VertexOutput {
    var out: VertexOutput;
    let world_position = inst.model * skin * vec4<f32>(v.position, 1.0);
    // Normals use the skin's rotation part. Exact as long as bones don't
    // scale non-uniformly; the fragment shader normalizes away uniform scale.
    let skin3 = mat3x3<f32>(skin[0].xyz, skin[1].xyz, skin[2].xyz);

    // Lighting happens in world space in the fragment shader, so every light
    // can be evaluated there (a tangent-space light only fits one light).
    out.clip_position = camera.view_proj * world_position;
    out.tex_coords = v.tex_coords;
    out.world_position = world_position.xyz;
    out.world_normal = inst.normal * (skin3 * v.normal);
    out.world_tangent = inst.normal * (skin3 * v.tangent);
    out.world_bitangent = inst.normal * (skin3 * v.bitangent);
    return out;
}

const IDENTITY: mat4x4<f32> = mat4x4<f32>(
    vec4(1.0, 0.0, 0.0, 0.0),
    vec4(0.0, 1.0, 0.0, 0.0),
    vec4(0.0, 0.0, 1.0, 0.0),
    vec4(0.0, 0.0, 0.0, 1.0),
);

@vertex
fn vs_main(v: VertexInput, @builtin(instance_index) i: u32) -> VertexOutput {
    return transform_vertex(v, instances[i], IDENTITY);
}

@vertex
fn vs_skinned(v: VertexInput, s: SkinInput, @builtin(instance_index) i: u32) -> VertexOutput {
    let inst = instances[i];
    let o = inst.joint_offset;
    // weights add up to 1, so the blend is still an affine transform
    let skin = joints[o + s.joints.x] * s.weights.x
        + joints[o + s.joints.y] * s.weights.y
        + joints[o + s.joints.z] * s.weights.z
        + joints[o + s.joints.w] * s.weights.w;
    return transform_vertex(v, inst, skin);
}

@group(2) @binding(0)
var t_diffuse: texture_2d<f32>;
@group(2) @binding(1)
var s_diffuse: sampler;
@group(2) @binding(2)
var t_normal: texture_2d<f32>;
@group(2) @binding(3)
var s_normal: sampler;
@group(2) @binding(4)
var<uniform> mat_settings: MaterialUniform;

const AMBIENT: vec3<f32> = vec3(0.0);

// World-space normal from the vertex frame and the normal map.
fn surface_normal(in: VertexOutput, front_facing: bool) -> vec3<f32> {
    var tangent_normal = textureSample(t_normal, s_normal, in.tex_coords).xyz * 2.0 - 1.0;
    tangent_normal = vec3(tangent_normal.xy * mat_settings.normal_scale, tangent_normal.z);
    let tbn = mat3x3<f32>(
            normalize(in.world_tangent),
            normalize(in.world_bitangent),
            normalize(in.world_normal),
        );
    let n = normalize(tbn * tangent_normal);
    // back faces of double-sided materials (leaves) face the other way
    return select(-n, n, front_facing);
}

// Blinn-Phong driven by the glTF metallic/roughness parameters.
fn shade(in: VertexOutput, front_facing: bool) -> vec4<f32> {
    let albedo = textureSample(t_diffuse, s_diffuse, in.tex_coords) * mat_settings.base_color;
    let n = surface_normal(in, front_facing);
    let view_dir = normalize(camera.view_pos.xyz - in.world_position);

    let metallic = clamp(mat_settings.metallic, 0.0, 1.0);
    let roughness = clamp(mat_settings.roughness, 0.05, 1.0);
    // Metals have no diffuse and tint their reflections; dielectrics reflect ~4%.
    let diffuse_color = albedo.rgb * (1.0 - metallic);
    let specular_color = mix(vec3(0.04), albedo.rgb, metallic);
    // Rough surfaces get a wide, dim highlight; smooth ones a tight, bright one.
    let shininess = 2.0 / (roughness * roughness * roughness * roughness) - 2.0;
    let specular_norm = (shininess + 8.0) / 8.0;

    var color = AMBIENT * albedo.rgb;
    for(var i = 0u; i < min(lights.size, LIGHTS_MAX); i++) {
        let light = sample_light(lights.lights[i], in.world_position);
        let n_dot_l = max(dot(n, light.dir), 0.0);
        let half_dir = normalize(view_dir + light.dir);
        let specular = specular_color * specular_norm * pow(max(dot(n, half_dir), 0.0), shininess);
        color += (diffuse_color + specular) * light.radiance * n_dot_l;
    }
    return vec4<f32>(apply_fog(color, in.world_position), albedo.a);
}

@fragment
fn fs_main(in: VertexOutput, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    return shade(in, front_facing);
}

@fragment
fn fs_mask(in: VertexOutput, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    let color = shade(in, front_facing);
    if color.a < mat_settings.alpha_cutoff {
        discard;
    }
    return vec4<f32>(color.rgb, 1.0);
}
