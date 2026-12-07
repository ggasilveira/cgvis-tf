//! In-house transform matrices (column vectors: `M * p`, glam's convention).

use glam::{Mat3, Mat4, Quat, Vec3, Vec4};

/// Rotation matrix of a unit quaternion.
///
/// Rotating v by q is q v q*. Expanding that product for each basis vector
/// gives the columns below (each entry is quadratic in x, y, z, w; the
/// diagonal uses w² + x² + y² + z² = 1 to drop w).
pub fn rotation(q: Quat) -> Mat3 {
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);
    Mat3::from_cols(
        // where X ends up
        Vec3::new(1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy)),
        // where Y ends up
        Vec3::new(2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx)),
        // where Z ends up
        Vec3::new(2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy)),
    )
}

/// Scales, then rotates (`rotation` must be a unit quaternion), then
/// translates: `T * R * S`.
///
/// R * S scales each column of R by the matching scale axis, and the
/// translation goes in the last column, so no matrix products are needed.
pub fn scale_rotation_translation(scale: Vec3, rotation: Quat, translation: Vec3) -> Mat4 {
    let r = self::rotation(rotation);
    Mat4::from_cols(
        (r.x_axis * scale.x).extend(0.0),
        (r.y_axis * scale.y).extend(0.0),
        (r.z_axis * scale.z).extend(0.0),
        Vec4::new(translation.x, translation.y, translation.z, 1.0),
    )
}

/// Rotates, then translates: `T * R` (`rotation` must be a unit quaternion).
pub fn rotation_translation(rotation: Quat, translation: Vec3) -> Mat4 {
    scale_rotation_translation(Vec3::ONE, rotation, translation)
}

/// The unit quaternion of a rotation matrix (the inverse of `rotation`).
///
/// From `rotation`'s entries: the diagonal sums to 4w² - 1 (its trace), and
/// each pair of entries mirrored across it differs (or sums) by 4 times a
/// product of two components, e.g. m21 - m12 = 4wx. Dividing those by the
/// largest component, found from the diagonal, avoids dividing by something
/// near zero (Shepperd's method).
pub fn quat_from_rotation(m: Mat3) -> Quat {
    // m<row><col>
    let (m00, m10, m20) = (m.x_axis.x, m.x_axis.y, m.x_axis.z);
    let (m01, m11, m21) = (m.y_axis.x, m.y_axis.y, m.y_axis.z);
    let (m02, m12, m22) = (m.z_axis.x, m.z_axis.y, m.z_axis.z);
    let trace = m00 + m11 + m22;
    let (x, y, z, w) = if trace > 0.0 {
        // w is the largest: s = 4w
        let s = (trace + 1.0).sqrt() * 2.0;
        ((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, s / 4.0)
    } else if m00 > m11 && m00 > m22 {
        // s = 4x
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        (s / 4.0, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s)
    } else if m11 > m22 {
        // s = 4y
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        ((m01 + m10) / s, s / 4.0, (m12 + m21) / s, (m02 - m20) / s)
    } else {
        // s = 4z
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        ((m02 + m20) / s, (m12 + m21) / s, s / 4.0, (m10 - m01) / s)
    };
    Quat::from_xyzw(x, y, z, w).normalize()
}

/// Splits `m` (built as `T * R * S`, no shear) back into scale, rotation and
/// translation.
///
/// The translation is the last column. Each of the other columns is a
/// rotation axis times its scale, so the scales are the column lengths and
/// dividing them out leaves the rotation. A mirroring matrix (negative
/// determinant) can't be a rotation times positive scales, so the X scale
/// takes the sign.
pub fn to_scale_rotation_translation(m: Mat4) -> (Vec3, Quat, Vec3) {
    let (x, y, z) = (m.x_axis.truncate(), m.y_axis.truncate(), m.z_axis.truncate());
    // the 3x3 part's determinant: the signed volume of its columns
    let sign = if x.dot(y.cross(z)) < 0.0 { -1.0 } else { 1.0 };
    let scale = Vec3::new(x.length() * sign, y.length(), z.length());
    let rotation = quat_from_rotation(Mat3::from_cols(x / scale.x, y / scale.y, z / scale.z));
    (scale, rotation, m.w_axis.truncate())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_glam() {
        let q = Quat::from_euler(glam::EulerRot::YXZ, 0.7, -1.2, 2.5);
        assert!(rotation(q).abs_diff_eq(Mat3::from_quat(q), 1e-6));

        let (s, t) = (Vec3::new(2.0, -1.0, 0.5), Vec3::new(5.0, -1.0, 3.0));
        let ours = scale_rotation_translation(s, q, t);
        let theirs = Mat4::from_scale_rotation_translation(s, q, t);
        assert!(ours.abs_diff_eq(theirs, 1e-6), "{ours} != {theirs}");

        let q = Quat::from_rotation_y(0.4);
        let t = Vec3::new(1.0, 2.0, 3.0);
        assert!(rotation_translation(q, t).abs_diff_eq(Mat4::from_rotation_translation(q, t), 1e-6));
    }

    #[test]
    fn decomposes_what_it_composes() {
        // q and -q are the same rotation: compare as matrices
        let same = |a: Quat, b: Quat| rotation(a).abs_diff_eq(rotation(b), 1e-5);
        let rotations = [
            Quat::IDENTITY,
            Quat::from_euler(glam::EulerRot::YXZ, 0.7, -1.2, 2.5),
            // each branch of quat_from_rotation: near-180° turns about x, y, z
            Quat::from_rotation_x(3.1),
            Quat::from_rotation_y(3.1),
            Quat::from_rotation_z(3.1),
        ];
        for q in rotations {
            for s in [Vec3::ONE, Vec3::new(2.0, 0.5, 3.0), Vec3::new(-1.0, 1.0, 1.0)] {
                let t = Vec3::new(5.0, -1.0, 3.0);
                let m = scale_rotation_translation(s, q, t);
                let (s2, q2, t2) = to_scale_rotation_translation(m);
                let (gs, gq, gt) = m.to_scale_rotation_translation();
                assert!(s2.abs_diff_eq(gs, 1e-5) && t2.abs_diff_eq(gt, 1e-6), "{s2} {gs}");
                assert!(same(q2, gq), "{q2} {gq}");
                assert!(scale_rotation_translation(s2, q2, t2).abs_diff_eq(m, 1e-5));
            }
        }
    }
}
