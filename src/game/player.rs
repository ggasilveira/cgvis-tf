use std::f32::consts::PI;

use crate::engine::prelude::*;

/// Height of the eye joints in the rest pose of man.glb.
pub(super) const EYE_HEIGHT: f32 = 3.6;

/// The player's body. The camera is inside its head, so it's only drawn in
/// mirror reflections (`Visibility::ReflectionsOnly`).
#[derive(Default)]
pub struct PlayerBody {
    walk_dir: Vec3,
    t: f32,
}
impl Behaviour for PlayerBody {
    fn update(&mut self, ctx: &mut Context) {
        let p_id = ctx.find("player").unwrap();
        let player = ctx.object(p_id).unwrap();
        let pt = player.transform;
        let pb: &Player = ctx.get_behaviour(p_id).unwrap();
        let yaw = pb.yaw;
        let pitch = pb.pitch;

        let t = ctx.transform_mut();
        t.position = pt.position;
        t.rotation = Quat::from_rotation_y(yaw);

        let s = (self.t * 2.0 * PI).sin();
        let id = ctx.this();

        ctx.set_bone_rotation(id, "CC_Base_Head_038", Quat::from_rotation_x(pitch))
            .unwrap();

        ctx.set_bone_rotation(id, "CC_Base_L_Thigh_04", Quat::from_rotation_x(0.5 * s))
            .unwrap();
        ctx.set_bone_rotation(id, "CC_Base_R_Thigh_018", Quat::from_rotation_x(-0.5 * s))
            .unwrap();
        if self.walk_dir.length_squared() < 0.01 {
            self.t = 0.;
        } else {
            self.t += ctx.time().delta;
        }
    }
}

pub struct Player {
    pitch: f32,
    yaw: f32,
    speed: f32,
    /// Size of the player's body for collisions.
    radius: f32,
    /// Radians per pixel of mouse movement.
    sensitivity: f32,
    flashlight: Option<LightId>,
}
impl Player {
    pub(super) const LIGHT_INTENSITY: f32 = 4.0;
    pub fn new() -> Self {
        Self {
            pitch: 0.0,
            yaw: 0.0,
            speed: 10.0,
            radius: 0.3,
            sensitivity: 0.005,
            flashlight: None,
        }
    }
    pub fn flashlight(&self) -> Option<LightId> {
        self.flashlight
    }

    pub fn reset(&mut self) -> Option<LightId> {
        self.pitch = 0.;
        self.yaw = 0.;
        self.flashlight
    }
    pub fn look_direction(&self) -> Vec3 {
        Mat3::from_rotation_y(self.yaw) * Mat3::from_rotation_x(self.pitch) * Vec3::Z
    }
}
impl Behaviour for Player {
    fn start(&mut self, ctx: &mut Context) {
        let t = ctx.transform().clone();
        self.flashlight = Some(ctx.add_light(Light::Spot(SpotLight {
            position: t.position,
            direction: self.look_direction(),
            color: Vec3::ONE,
            intensity: 0.,
            inner_angle: 20f32.to_radians(),
            outer_angle: 30f32.to_radians(),
            range: None,
        })));
        ctx.spawn("player_body")
            .with_behaviour(PlayerBody::default())
            .with_model("models/man.glb", Mobility::Dynamic)
            .unwrap()
            .with_visibility(Visibility::Hidden);
    }
    fn update(&mut self, ctx: &mut Context) {
        let input = ctx.input();
        let delta = ctx.time().delta;
        let toggle_light = input.clicked_mouse.contains(&MouseButton::Right);

        // Mouse deltas are already per frame, so they aren't scaled by delta.
        self.yaw -= input.mouse_delta().x * self.sensitivity;
        self.yaw = self.yaw.rem_euclid(std::f32::consts::TAU);
        self.pitch += input.mouse_delta().y * self.sensitivity;
        self.pitch = self.pitch.clamp(-80f32.to_radians(), 80f32.to_radians());

        let forward = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        let right = forward.cross(Vec3::Y);
        let axis =
            |pos, neg| input.is_key_down(pos) as i8 as f32 - input.is_key_down(neg) as i8 as f32;
        let dir = forward * axis(KeyCode::KeyW, KeyCode::KeyS)
            + right * axis(KeyCode::KeyD, KeyCode::KeyA);

        let dir = dir.normalize_or_zero();

        let speed = if input.is_key_down(KeyCode::ShiftLeft) {
            self.speed * 1.5
        } else {
            self.speed
        };

        let body: &mut PlayerBody = ctx
            .get_behaviour_mut(ctx.find("player_body").unwrap())
            .unwrap();
        body.walk_dir = dir;

        // Collision only pushes the player out of whatever they overlap, so a
        // step longer than the radius could carry them across a wall. Split
        // the motion into steps of at most half the radius, resolving after
        // each, so low frame rates can't tunnel.
        let motion = dir * speed * delta;
        let steps = (motion.length() / (self.radius * 0.5)).ceil().max(1.0) as u32;
        let mut position = ctx.transform().position;
        for _ in 0..steps {
            position += motion / steps as f32;
            let center = ctx.resolve_circle(Circle {
                center: Vec2::new(position.x, position.z),
                radius: self.radius,
            });
            position.x = center.x;
            position.z = center.y;
        }

        let transform = ctx.transform_mut();
        transform.position = position;
        transform.rotation = Quat::from_rotation_y(self.yaw);
        let light_offset = transform.rotation * Vec3::new(-0.2, -0.5, 0.0);

        let look = self.look_direction();
        let camera = ctx.camera_mut();
        let mut cam_pos = position;
        cam_pos.y += EYE_HEIGHT;

        camera.eye = cam_pos;
        camera.target = cam_pos + look;

        if let Some(Light::Spot(l)) = self.flashlight.and_then(|id| ctx.light_mut(id)) {
            if toggle_light {
                if l.intensity < 0.001 {
                    l.intensity = Self::LIGHT_INTENSITY;
                } else {
                    l.intensity = 0.0;
                }
            }
            l.position = cam_pos + light_offset;
            l.direction = look;
        }
    }
}
