use super::round::{Controller, State};
use crate::engine::prelude::*;
use glam::Vec3Swizzles;

const FACE: Vec3 = Vec3::new(0., 4.55, 0.45);
const STATIC_RANGE: f32 = 30.;
#[derive(Default)]
pub struct Slenderman {
    visible: bool,
    pages: u8,
    timer: f32,
    exposure: f64,
    capture_time: Option<f32>,
}

fn difficulty(pages: u8) -> (f32, f32) {
    let step = 3. * f32::from(pages.clamp(1, 6) - 1);
    (20. - step, 24. - step)
}

// Include the model's width and height so a visible shoulder or foot can't pop away.
fn in_view(camera: &Camera, feet: Vec3) -> bool {
    let forward = camera.forward();
    let right = forward.cross(Vec3::Y).normalize_or_zero();
    let up = right.cross(forward);
    let center = feet + Vec3::Y * 2.38 - camera.eye;
    let depth = center.dot(forward);
    let slope = (camera.fovy * 0.5).tan();
    let radius = 2.6;
    depth + radius >= camera.znear
        && center.dot(right).abs() <= (depth + radius) * slope * camera.aspect + radius
        && center.dot(up).abs() <= (depth + radius) * slope + radius
}

impl Slenderman {
    pub fn new() -> Self {
        Self {
            visible: false,
            pages: 0,
            timer: 20.0,
            exposure: 0.0,
            capture_time: None,
        }
    }
    pub fn captured(&self) -> bool {
        self.capture_time.is_some()
    }

    fn expose(&mut self, delta: f32, nearby: bool, looking: bool) -> bool {
        let rate = if looking {
            1. / 3.
        } else if nearby {
            1. / 6.
        } else {
            -0.5
        };
        self.exposure = (self.exposure + f64::from(delta) * rate).clamp(0., 1.);
        self.exposure >= 1. - 1e-7
    }

    fn attack(
        &mut self,
        delta: f32,
        camera: &Camera,
        player: Vec3,
        model: Transform,
        clear: impl Fn(Vec3, Vec3) -> bool,
    ) -> (bool, f32) {
        let face = model.position + model.rotation * FACE;
        let to = face - camera.eye;
        let nearby = player.xz().distance_squared(model.position.xz()) <= STATIC_RANGE.powi(2)
            && clear(camera.eye, face);
        let gaze =
            nearby && camera.forward().dot(to.normalize_or_zero()) >= 15f32.to_radians().cos();
        let contact = player.distance(model.position) <= 1. && clear(player, model.position);
        let captured = self.expose(delta, nearby, gaze) || contact;
        let noise = self.exposure as f32;
        (captured, noise)
    }

    fn face_player(model: &mut Transform, player: Vec3) {
        let toward = player.xz() - model.position.xz();
        if toward.length_squared() > 0. {
            model.rotation = Quat::from_rotation_y(toward.x.atan2(toward.y));
        }
    }

    fn relocate(&mut self, ctx: &mut Context, distance: f32) -> bool {
        let camera = ctx.camera();
        let current = ctx.transform().position;
        if self.visible && in_view(camera, current) {
            // The map's collision shapes are vertical on XZ. Sample both
            // shoulders as well as the centre before treating a wall as cover.
            let side = (current - camera.eye).cross(Vec3::Y).normalize_or_zero() * 0.9;
            if [current - side, current, current + side]
                .into_iter()
                .any(|p| ctx.clear_sight(camera.eye, p, None))
            {
                return false;
            }
        }
        let start = rand::random::<f32>() * std::f32::consts::TAU;
        for i in 0..24 {
            let a = start + std::f32::consts::TAU * i as f32 / 24.;
            let p = camera.eye.xz() + Vec2::new(a.sin(), a.cos()) * distance;
            let Some(y) = ctx.ground_height(p) else {
                continue;
            };
            let feet = Vec3::new(p.x, y + 0.006, p.y);
            if in_view(camera, feet)
                || !ctx
                    .overlapping(Circle {
                        center: p,
                        radius: 0.95,
                    })
                    .is_empty()
                || !ctx.clear_sight(camera.eye, feet, None)
            {
                continue;
            }
            let player = camera.eye;
            let model = ctx.transform_mut();
            model.position = feet;
            Self::face_player(model, player);
            ctx.set_visibility(ctx.this(), Visibility::All);
            self.visible = true;
            return true;
        }
        false
    }
}

impl Behaviour for Slenderman {
    fn late_update(&mut self, ctx: &mut Context) {
        let controller = ctx.get_behaviour::<Controller>(ctx.this()).unwrap();
        let Some(pages) = controller.round.active_threat() else {
            return;
        };
        let dt = ctx.time().delta;
        if let Some(t) = &mut self.capture_time {
            *t += dt;
            if *t >= 0.5 {
                Controller::show_result(ctx, State::Derrota);
                ctx.get_behaviour_mut::<Controller>(ctx.this())
                    .unwrap()
                    .round
                    .state = State::Derrota;
            }
            return;
        }
        if self.visible {
            let player = ctx
                .object(ctx.find("player").unwrap())
                .unwrap()
                .transform
                .position;
            Self::face_player(ctx.transform_mut(), player);
            let (captured, noise) =
                self.attack(dt, ctx.camera(), player, *ctx.transform(), |a, b| {
                    ctx.clear_sight(a, b, None)
                });
            if captured {
                self.capture_time = Some(0.);
                ctx.pause_simulation(true);
                *ctx.overlay() = crate::render::overlay::Overlay {
                    noise: 1.,
                    ..Default::default()
                };
                return;
            }
            ctx.overlay().noise = noise * noise;
        }
        let (interval, distance) = difficulty(pages);
        if self.pages != pages {
            self.timer = self.timer.min(interval);
            self.pages = pages;
        }
        self.timer -= dt;
        if self.timer <= 0. {
            self.timer = if self.relocate(ctx, distance) {
                interval
            } else {
                1.
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phys::{collision::blocks_sight, hitbox::Segment};
    #[test]
    fn balance_progression() {
        for i in 1..=6 {
            assert_eq!(difficulty(i), ((23 - 3 * i) as f32, (27 - 3 * i) as f32));
        }
    }
    #[test]
    fn exposure_uses_seconds() {
        for fps in [24, 60, 144] {
            let mut threat = Slenderman::default();
            for i in 1..=fps * 3 {
                assert_eq!(threat.expose(1. / fps as f32, true, true), i == fps * 3);
            }
            for _ in 0..fps * 2 {
                threat.expose(1. / fps as f32, false, false);
            }
            assert!(threat.exposure < 1e-6);
        }
    }
    #[test]
    fn static_starts_with_the_threat_behind_the_player() {
        let model = Transform::from_position(Vec3::Z * 24.);
        let eye = Vec3::Y * 1.8;
        let camera = Camera::lookat(eye, eye - Vec3::Z, 1., 0.8, 0.1, 100.);
        let mut threat = Slenderman::default();
        let clear = |_, _| true;
        let (captured, noise) = threat.attack(0., &camera, Vec3::ZERO, model, clear);
        assert!(!captured);
        assert!(noise > 0.);
        assert!(!threat.attack(11., &camera, Vec3::ZERO, model, clear).0);
        assert!(threat.attack(1., &camera, Vec3::ZERO, model, clear).0);
    }
    #[test]
    fn wall_blocks_gaze_and_contact() {
        let wall = Hitbox::Segment(Segment {
            a: Vec2::NEG_Y,
            b: Vec2::Y,
        });
        let player = Vec3::NEG_X * 0.4;
        let model = Transform::from_position(Vec3::X * 0.4);
        let camera = Camera::lookat(
            player + Vec3::Y * 1.8,
            model.position + FACE,
            1.,
            0.8,
            0.1,
            100.,
        );
        let clear = |a: Vec3, b: Vec3| !blocks_sight(&wall, a.xz(), b.xz());
        let mut threat = Slenderman::default();
        assert_eq!(
            threat.attack(4., &camera, player, model, clear),
            (false, 0.)
        );
        assert_eq!(threat.exposure, 0.);
        assert!(threat.attack(0., &camera, player, model, |_, _| true).0);
    }
}
