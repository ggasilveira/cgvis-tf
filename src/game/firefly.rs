use std::f32::consts::PI;

use glam::Vec3;

use crate::engine::prelude::*;

pub struct Firefly {
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    t: f32,
    speed: f32,
    light: Option<LightId>,
}

impl Behaviour for Firefly {
    fn start(&mut self, ctx: &mut Context) {
        self.light = Some(ctx.add_light(Light::Point(PointLight {
            position: self.p0,
            color: Vec3::new(0., 1., 0.12),
            intensity: 1.0,
            range: Some(3.0),
        })));
        ctx.transform_mut().position = self.p0;
    }
    fn update(&mut self, ctx: &mut Context) {
        let lid = self.light.unwrap();
        let t = self.t;
        let t0 = (1. - t).powi(3);
        let t1 = 3. * (1. - t).powi(2) * t;
        let t2 = 3. * (1. - t) * t.powi(2);
        let t3 = t.powi(3);
        let p = t0 * self.p0 + t1 * self.p1 + t2 * self.p2 + t3 * self.p3;
        ctx.transform_mut().position = p;

        let light = ctx.light_mut(lid).unwrap();
        match light {
            Light::Point(lp) => {
                lp.position = p;
                lp.intensity = (t * PI).sin()
            }
            _ => unreachable!(),
        }

        self.t += ctx.time().delta * self.speed;
        if t >= 1.0 {
            ctx.remove_light(lid).unwrap();
            ctx.destroy(ctx.this());
        }
    }
}

use rand::prelude::*;
pub struct FireflyCreator {
    timer: f32,
    position: Vec3,
    hor_radius: f32,
    vert_radius: f32,
}

impl FireflyCreator {
    pub fn new(position: Vec3, hor_radius: f32, vert_radius: f32) -> Self {
        Self {
            timer: 0.,
            position,
            hor_radius,
            vert_radius,
        }
    }
    fn random_firefly(&mut self) -> Firefly {
        let mut rng = rand::rng();
        let p0 = self.random_p(&mut rng, self.position);
        let p1 = self.random_p(&mut rng, p0);
        let p2 = self.random_p(&mut rng, p1);
        let p3 = self.random_p(&mut rng, p2);
        let speed = rng.random_range(0.1..1.0);
        Firefly {
            p0,
            p1,
            p2,
            p3,
            t: 0.0,
            speed,
            light: None,
        }
    }
    fn random_p(&self, rng: &mut rand::rngs::ThreadRng, reference: Vec3) -> Vec3 {
        let x = reference.x + rng.random_range(-self.hor_radius..self.hor_radius);
        let y = (reference.y + rng.random_range(-self.vert_radius..self.vert_radius)).max(0.1);
        let z = reference.z + rng.random_range(-self.hor_radius..self.hor_radius);

        Vec3::new(x, y, z)
    }
}
impl Behaviour for FireflyCreator {
    fn update(&mut self, ctx: &mut Context) {
        let mut rng = rand::rng();

        if self.timer <= 0.0 {
            self.timer = rng.random_range(0.5..5.0);

            let f = self.random_firefly();
            ctx.spawn("firefly")
                .with_position(Vec3::ZERO)
                .with_model("models/firefly.glb", Mobility::Dynamic)
                .unwrap()
                .with_behaviour(f);
        } else {
            self.timer -= ctx.time().delta;
        }
    }
}
