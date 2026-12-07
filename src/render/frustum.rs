//! View frustum and axis-aligned bounding boxes, for culling.

use glam::{Mat4, Vec3, Vec4};

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    /// The smallest box around `points`; an empty box at the origin if none.
    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Self {
        let mut points = points.into_iter();
        let Some(first) = points.next() else {
            return Self {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
            };
        };
        let (min, max) = points.fold((first, first), |(min, max), p| (min.min(p), max.max(p)));
        Self { min, max }
    }

    /// The box around this one after `transform` (exact for the box's
    /// corners, so a rotated box grows to stay axis-aligned).
    pub fn transformed(&self, transform: Mat4) -> Self {
        // Arvo's method: each output axis is the sum of the extremes of the
        // matrix entries times the box's extent along each input axis.
        let center = (self.min + self.max) * 0.5;
        let half = (self.max - self.min) * 0.5;
        let new_center = transform.transform_point3(center);
        let abs = |v: Vec4| v.truncate().abs();
        let new_half = abs(transform.x_axis) * half.x
            + abs(transform.y_axis) * half.y
            + abs(transform.z_axis) * half.z;
        Self {
            min: new_center - new_half,
            max: new_center + new_half,
        }
    }
}

/// View frustum planes, pointing inwards (`dot(normal, p) + w >= 0` inside),
/// plus an optional extra plane (a mirror's clip plane).
pub struct Frustum {
    planes: [Vec4; 7],
}

impl Frustum {
    /// From a view-projection matrix with depth in [0, 1].
    pub fn new(view_proj: Mat4) -> Self {
        let (r0, r1, r2, r3) = (
            view_proj.row(0),
            view_proj.row(1),
            view_proj.row(2),
            view_proj.row(3),
        );
        Self {
            // the last plane passes everything (0·p + 1 >= 0) until set
            planes: [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2, Vec4::W],
        }
    }

    /// A frustum containing everything (nothing is culled).
    pub fn everything() -> Self {
        Self {
            planes: [Vec4::W; 7],
        }
    }

    /// Also cut away what's behind `plane` (same convention as the others).
    pub fn with_plane(mut self, plane: Vec4) -> Self {
        self.planes[6] = plane;
        self
    }

    pub fn intersects(&self, aabb: &Aabb) -> bool {
        self.planes.iter().all(|plane| {
            // the box corner furthest along the plane's normal
            let normal = plane.truncate();
            let corner = Vec3::select(normal.cmpge(Vec3::ZERO), aabb.max, aabb.min);
            normal.dot(corner) + plane.w >= 0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transformed_box_contains_transformed_corners() {
        let aabb = Aabb {
            min: Vec3::new(-1.0, 0.0, -2.0),
            max: Vec3::new(1.0, 3.0, 2.0),
        };
        let m = Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 1.0, 0.5),
            glam::Quat::from_rotation_y(0.7),
            Vec3::new(5.0, -1.0, 3.0),
        );
        let t = aabb.transformed(m);
        for i in 0..8 {
            let corner = Vec3::select(
                glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0),
                aabb.max,
                aabb.min,
            );
            let p = m.transform_point3(corner);
            assert!(p.cmpge(t.min - 1e-4).all() && p.cmple(t.max + 1e-4).all());
        }
    }

    #[test]
    fn culls_boxes_outside_the_view() {
        let view = glam::camera::rh::view::look_at_mat4(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(1.0, 1.0, 0.1, 100.0);
        let frustum = Frustum::new(proj * view);
        let unit_at = |p: Vec3| Aabb {
            min: p - 0.5,
            max: p + 0.5,
        };
        assert!(frustum.intersects(&unit_at(Vec3::new(0.0, 0.0, -10.0))));
        assert!(!frustum.intersects(&unit_at(Vec3::new(0.0, 0.0, 10.0)))); // behind
        assert!(!frustum.intersects(&unit_at(Vec3::new(50.0, 0.0, -10.0)))); // right
        assert!(!frustum.intersects(&unit_at(Vec3::new(0.0, 0.0, -200.0)))); // too far
        // the extra plane: keep only x >= 0
        let half = Frustum::new(proj * view).with_plane(Vec4::new(1.0, 0.0, 0.0, 0.0));
        assert!(!half.intersects(&unit_at(Vec3::new(-2.0, 0.0, -10.0))));
    }
}
