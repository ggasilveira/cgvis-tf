use glam::{Mat4, Vec3};

#[derive(Debug, Clone)]
pub enum Light {
    Point(PointLight),
    Spot(SpotLight),
    Directional(DirectionalLight),
}

#[derive(Debug, Clone)]
pub struct PointLight {
    pub position: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    /// Distance where the light fades to nothing. None: where it gets too dim
    /// to see (see `Light::reach`). A tight range keeps a lamp from lighting
    /// through walls, since there are no shadows.
    pub range: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct SpotLight {
    pub position: Vec3,
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    /// Half-angle in radians where the cone starts fading out.
    pub inner_angle: f32,
    /// Half-angle in radians where the cone ends.
    pub outer_angle: f32,
    /// As `PointLight::range`.
    pub range: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct DirectionalLight {
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
}

/// Light below this (after falloff, brightest color channel) is treated as
/// none: it's where a light without a range ends.
const VISIBLE_CUTOFF: f32 = 0.01;
/// Exponent of the falloff in `sample_light` (common.wgsl):
/// intensity / distance^FALLOFF.
const FALLOFF: f32 = 1.2;

impl Light {
    /// How far the light reaches: its range, or else the distance where it
    /// drops below `VISIBLE_CUTOFF`. Infinite for directional lights.
    pub fn reach(&self) -> f32 {
        let (range, intensity, color) = match self {
            Light::Directional(_) => return f32::INFINITY,
            Light::Point(l) => (l.range, l.intensity, l.color),
            Light::Spot(l) => (l.range, l.intensity, l.color),
        };
        range.unwrap_or_else(|| {
            let peak = intensity * color.max_element();
            (peak.max(0.0) / VISIBLE_CUTOFF).powf(1.0 / FALLOFF)
        })
    }

    /// Where the light is; None for directional lights.
    pub fn position(&self) -> Option<Vec3> {
        match self {
            Light::Directional(_) => None,
            Light::Point(l) => Some(l.position),
            Light::Spot(l) => Some(l.position),
        }
    }

    /// The light moved by `world`, taking its position and direction as
    /// local to it (as for a light node: at the origin, facing -Z).
    pub fn transformed(&self, world: Mat4) -> Light {
        let direction = |d: Vec3| world.transform_vector3(d).normalize_or(Vec3::NEG_Z);
        match self {
            Light::Point(l) => Light::Point(PointLight {
                position: world.transform_point3(l.position),
                ..l.clone()
            }),
            Light::Spot(l) => Light::Spot(SpotLight {
                position: world.transform_point3(l.position),
                direction: direction(l.direction),
                ..l.clone()
            }),
            Light::Directional(l) => Light::Directional(DirectionalLight {
                direction: direction(l.direction),
                ..l.clone()
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reach_is_where_light_hits_the_cutoff() {
        let light = Light::Point(PointLight {
            position: Vec3::ZERO,
            color: Vec3::ONE,
            intensity: 4.0,
            range: None,
        });
        let d = light.reach();
        assert!((4.0 / d.powf(FALLOFF) - VISIBLE_CUTOFF).abs() < 1e-4);

        let ranged = Light::Point(PointLight {
            range: Some(5.0),
            ..match light {
                Light::Point(p) => p,
                _ => unreachable!(),
            }
        });
        assert_eq!(ranged.reach(), 5.0);
    }
}
