use std::f32::consts::PI;

use crate::engine::prelude::*;

pub struct PlayerMirror {
    walk_dir: Vec3,
    t: f32,
}
impl Behaviour for PlayerMirror {
    fn start(&mut self, ctx: &mut Context) {
        ctx.transform_mut().scale.y = -1.0;
    }
    fn update(&mut self, ctx: &mut Context) {
        let p_id = ctx.find("player").unwrap();
        let player = ctx.object(p_id).unwrap();
        let pt = player.transform;
        let pb: &Player = ctx.get_behaviour(p_id).unwrap();
        let yaw = pb.yaw;
        let pitch = pb.pitch;

        let t = ctx.transform_mut();
        t.position = pt.position;
        t.position.y = 0.;
        t.rotation = Quat::from_rotation_y(yaw);

        let s = (self.t * 2.0 * PI).sin();
        let id = ctx.this();

        ctx.set_bone_rotation(id, "CC_Base_Waist_033", Quat::from_rotation_x(pitch))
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
}
impl Player {
    pub fn new() -> Self {
        Self {
            pitch: 0.0,
            yaw: 0.0,
            speed: 10.0,
            radius: 0.3,
            sensitivity: 0.005,
        }
    }
    pub fn look_direction(&self) -> Vec3 {
        Mat3::from_rotation_y(self.yaw) * Mat3::from_rotation_x(self.pitch) * Vec3::Z
    }
}
impl Behaviour for Player {
    fn start(&mut self, ctx: &mut Context) {
        let t = ctx.transform().clone();
        ctx.lights_mut().push(Light::Spot(SpotLight {
            position: t.position,
            direction: self.look_direction(),
            color: Vec3::ONE,
            intensity: 4.0,
            inner_angle: 20f32.to_radians(),
            outer_angle: 30f32.to_radians(),
        }));
        ctx.spawn("player_mirror")
            .with_behaviour(PlayerMirror {
                walk_dir: Vec3::ZERO,
                t: 0.,
            })
            .with_model("models/man.glb", Mobility::Dynamic)
            .unwrap();
    }
    fn update(&mut self, ctx: &mut Context) {
        let input = ctx.input();
        let delta = ctx.time().delta;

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
            + right * axis(KeyCode::KeyD, KeyCode::KeyA)
            + Vec3::Y * axis(KeyCode::Space, KeyCode::ControlLeft);

        let dir = dir.normalize_or_zero();

        let speed = if input.is_key_down(KeyCode::ShiftLeft) {
            self.speed * 1.5
        } else {
            self.speed
        };

        let mirror: &mut PlayerMirror = ctx
            .get_behaviour_mut(ctx.find("player_mirror").unwrap())
            .unwrap();
        mirror.walk_dir = dir;

        let mut position = ctx.transform().position + dir * speed * delta;
        let center = ctx.resolve_circle(Circle {
            center: Vec2::new(position.x, position.z),
            radius: self.radius,
        });
        position.x = center.x;
        position.z = center.y;

        let transform = ctx.transform_mut();
        transform.position = position;
        transform.rotation = Quat::from_rotation_y(self.yaw);
        let light_offset = transform.rotation * Vec3::new(-0.5, -1.0, 0.0);

        let look = self.look_direction();
        let camera = ctx.camera_mut();
        camera.eye = position;
        camera.target = position + look;

        if let Light::Spot(l) = &mut ctx.lights_mut()[0] {
            l.position = position + light_offset;
            l.direction = look;
        }
    }
}
