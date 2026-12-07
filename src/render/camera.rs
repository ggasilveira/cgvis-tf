//! The camera and its matrices.
//!
//! Conventions (wgpu): right-handed, the camera looks down -Z in view space
//! with +Y up, and clip space has x, y in [-1, 1] and depth in [0, 1] (near
//! plane at 0, far plane at 1).

use glam::{Mat4, Vec3, Vec4};

#[derive(Debug, Clone)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub aspect: f32,
    pub fovy: f32,
    pub znear: f32,
    pub zfar: f32,
}
impl Camera {
    pub fn lookat(pos: Vec3, target: Vec3, aspect: f32, fovy: f32, znear: f32, zfar: f32) -> Self {
        Self {
            eye: pos,
            target,
            aspect,
            fovy,
            znear,
            zfar,
        }
    }
    /// World to view space.
    pub fn view(&self) -> Mat4 {
        look_at(self.eye, self.target, Vec3::Y)
    }
    /// View to clip space (0..1 depth).
    pub fn projection(&self) -> Mat4 {
        perspective(self.fovy, self.aspect, self.znear, self.zfar)
    }
    /// Normalized view direction.
    pub fn forward(&self) -> Vec3 {
        (self.target - self.eye).normalize()
    }
    /// World to clip space.
    pub fn build_matrix(&self) -> Mat4 {
        self.projection() * self.view()
    }
}

/// World to view space for a camera at `eye` looking at `target`.
///
/// The camera's basis: `w` points backwards (the camera looks down -w), `u`
/// right and `v` up. The matrix rotates that basis onto X, Y, Z after moving
/// the eye to the origin, so its rows are u, v, w with translation
/// -dot(axis, eye). `up` must not be parallel to the view direction.
pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    let w = (eye - target).normalize();
    let u = up.cross(w).normalize();
    let v = w.cross(u);
    #[rustfmt::skip]
    let m = Mat4::from_cols_array(&[
        // columns: glam matrices are column-major
        u.x,          v.x,          w.x,          0.0,
        u.y,          v.y,          w.y,          0.0,
        u.z,          v.z,          w.z,          0.0,
        -u.dot(eye),  -v.dot(eye),  -w.dot(eye),  1.0,
    ]);
    m
}

/// Orthographic projection of the view-space box [l, r] x [b, t] x
/// [-far, -near] to clip space: x and y to [-1, 1], -near to depth 0 and -far
/// to depth 1. `near` and `far` are distances in front of the camera.
pub fn orthographic(l: f32, r: f32, b: f32, t: f32, near: f32, far: f32) -> Mat4 {
    #[rustfmt::skip]
    let m = Mat4::from_cols_array(&[
        2.0 / (r - l),       0.0,                 0.0,                  0.0,
        0.0,                 2.0 / (t - b),       0.0,                  0.0,
        0.0,                 0.0,                 -1.0 / (far - near),  0.0,
        -(r + l) / (r - l),  -(t + b) / (t - b),  -near / (far - near), 1.0,
    ]);
    m
}

/// Perspective projection with vertical field of view `fovy` (radians).
///
/// Built as `orthographic * squash`: `squash` moves every point along its
/// line through the eye onto the near plane (x and y scaled by near / -z),
/// keeping points on the near and far planes at their depth, so the
/// orthographic projection of the near plane's rectangle finishes the job.
pub fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let (n, f) = (near, far);
    // After dividing by w = -z: x and y land on the near plane, and z stays
    // put at z = -n and z = -f, since (n + f) z + n f = -z² there.
    #[rustfmt::skip]
    let squash = Mat4::from_cols_array(&[
        n,   0.0, 0.0,     0.0,
        0.0, n,   0.0,     0.0,
        0.0, 0.0, n + f,   -1.0,
        0.0, 0.0, n * f,   0.0,
    ]);
    // the near plane's rectangle
    let t = n * (fovy / 2.0).tan();
    let r = t * aspect;
    orthographic(-r, r, -t, t, n, f) * squash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrices_match_glam() {
        let (eye, target) = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(-4.0, 0.5, 7.0));
        assert!(
            look_at(eye, target, Vec3::Y)
                .abs_diff_eq(glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y), 1e-5)
        );
        let ours = perspective(1.1, 16.0 / 9.0, 0.1, 100.0);
        let theirs = glam::camera::rh::proj::directx::perspective(1.1, 16.0 / 9.0, 0.1, 100.0);
        assert!(ours.abs_diff_eq(theirs, 1e-4), "{ours} != {theirs}");
    }

    #[test]
    fn orthographic_maps_the_box_to_clip_space() {
        let m = orthographic(-2.0, 4.0, -1.0, 3.0, 0.5, 10.0);
        let clip = |p: Vec3| m * p.extend(1.0);
        assert!(clip(Vec3::new(-2.0, -1.0, -0.5)).abs_diff_eq(Vec4::new(-1.0, -1.0, 0.0, 1.0), 1e-6));
        assert!(clip(Vec3::new(4.0, 3.0, -10.0)).abs_diff_eq(Vec4::new(1.0, 1.0, 1.0, 1.0), 1e-6));
    }
}
