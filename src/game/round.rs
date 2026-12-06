use super::{
    door::Door,
    player::{EYE_HEIGHT, Player, PlayerBody},
    slenderman::Slenderman,
};
use crate::engine::prelude::*;
use crate::render::overlay::{Label, Overlay};
use glam::Vec3Swizzles;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Menu,
    Jogando,
    Pausado,
    Vitoria,
    Derrota,
}

#[derive(Default)]
pub struct Round {
    pub state: State,
    collected: [bool; 7],
}

impl Round {
    pub fn count(&self) -> u8 {
        self.collected.iter().filter(|&&taken| taken).count() as u8
    }

    pub fn active_threat(&self) -> Option<u8> {
        let pages = self.count();
        (self.state == State::Jogando && pages > 0).then_some(pages)
    }

    fn collect(&mut self, index: usize) -> bool {
        if self.state != State::Jogando || self.collected[index] {
            return false;
        }
        self.collected[index] = true;
        if self.count() == 7 {
            self.state = State::Vitoria;
        }
        true
    }
}

pub struct Controller {
    pub round: Round,
    pages: [(GameObjectId, GameObjectId); 7],
    player: GameObjectId,
    doors: Vec<GameObjectId>,
    house: Vec3,
    menu_light: Option<LightId>,
}

impl Controller {
    pub(super) fn menu_overlay() -> Overlay {
        Overlay {
            button: Some(Label::Play),
            second_button: Some(Label::Exit),
            ..Default::default()
        }
    }

    pub fn new(ctx: &mut Context, player: GameObjectId) -> anyhow::Result<Self> {
        // Local mounting points on the outward face of each landmark mesh.
        let mounts = [
            ("house", Vec3::new(-7., 1.6, 24.22), 0.),
            ("truck", Vec3::new(0., 1.6, -4.55), 180.),
            ("silo", Vec3::new(0., 1.6, 4.80), 0.),
            ("concrete_tube", Vec3::new(6.99, 1.6, 0.), 90.),
            ("brick_cross", Vec3::new(0., 1.6, 10.20), 0.),
            ("oil_tank", Vec3::new(0., 1.6, 2.46), 0.),
            ("spooky_tree", Vec3::new(0., 1.6, 2.85), 0.),
        ];
        let mut pages = Vec::new();
        for (index, (name, offset, degrees)) in mounts.into_iter().enumerate() {
            let landmark = ctx
                .find(name)
                .ok_or_else(|| anyhow::anyhow!("missing landmark {name}"))?;
            let mount = ctx.object(landmark).unwrap().transform;
            let id = ctx
                .spawn("page")
                .with_position(mount.mat4().transform_point3(offset))
                .with_rotation(mount.rotation * Quat::from_rotation_y(f32::to_radians(degrees)))
                .with_model(&format!("models/page_{}.glb", index + 1), Mobility::Dynamic)?
                .with_visibility(Visibility::Hidden)
                .id();
            pages.push((id, landmark));
        }
        let house = ctx
            .object(ctx.find("house").unwrap())
            .unwrap()
            .transform
            .position;
        Ok(Self {
            round: Round::default(),
            pages: pages.try_into().unwrap(),
            player,
            doors: ctx.find_all("door"),
            house,
            menu_light: Some(Self::add_menu_light(ctx)),
        })
    }

    fn add_menu_light(ctx: &mut Context) -> LightId {
        ctx.add_light(Light::Directional(DirectionalLight {
            direction: Vec3::new(0.45, -0.85, -0.35).normalize(),
            color: Vec3::new(0.6, 0.72, 1.),
            intensity: 0.32,
        }))
    }

    fn menu_camera(&self, ctx: &mut Context) {
        let angle = 2.05 + ctx.time().elapsed * 0.10;
        let camera = ctx.camera_mut();
        camera.target = self.house + Vec3::Y * 3.;
        camera.eye = self.house + Vec3::new(46. * angle.cos(), 17., 46. * angle.sin());
    }

    fn begin(&mut self, ctx: &mut Context) {
        if let Some(light) = self.menu_light.take() {
            ctx.remove_light(light);
        }
        self.round = Round {
            state: State::Jogando,
            ..Default::default()
        };
        for (id, _) in self.pages {
            ctx.set_visibility(id, Visibility::All);
        }
        for &id in &self.doors {
            let rotation = ctx.get_behaviour_mut::<Door>(id).unwrap().reset();
            ctx.object_mut(id).unwrap().transform.rotation = rotation;
        }
        let spawn = Vec3::Y * ctx.ground_height(Vec2::ZERO).unwrap_or(0.);
        ctx.object_mut(self.player).unwrap().transform = Transform::from_position(spawn);
        let body = ctx.find("player_body").unwrap();
        *ctx.get_behaviour_mut::<PlayerBody>(body).unwrap() = PlayerBody::default();
        ctx.object_mut(body).unwrap().transform = Transform::from_position(spawn);
        ctx.reset_pose(body);
        ctx.set_visibility(body, Visibility::ReflectionsOnly);
        let light = ctx
            .get_behaviour_mut::<Player>(self.player)
            .unwrap()
            .reset();
        let eye = spawn + Vec3::Y * EYE_HEIGHT;
        if let Some(Light::Spot(l)) = light.and_then(|id| ctx.light_mut(id)) {
            l.intensity = Player::LIGHT_INTENSITY;
            l.position = eye;
            l.direction = Vec3::Z;
        }
        ctx.camera_mut().eye = eye;
        ctx.camera_mut().target = eye + Vec3::Z;
        let id = ctx.this();
        *ctx.get_behaviour_mut::<Slenderman>(id).unwrap() = Default::default();
        ctx.set_visibility(id, Visibility::Hidden);
        ctx.capture_cursor(true);
        ctx.pause_simulation(false);
        *ctx.overlay() = Overlay {
            caption: Some(Label::Pages(0)),
            ..Default::default()
        };
    }

    pub fn show_result(ctx: &mut Context, state: State) {
        ctx.pause_simulation(true);
        ctx.capture_cursor(false);
        *ctx.overlay() = Overlay {
            button: Some(Label::Return),
            caption: Some(if state == State::Vitoria {
                Label::Victory
            } else {
                Label::Defeat
            }),
            ..Default::default()
        };
    }

    fn return_to_menu(&mut self, ctx: &mut Context) {
        self.round.state = State::Menu;
        self.menu_light = Some(Self::add_menu_light(ctx));
        ctx.set_visibility(ctx.find("player_body").unwrap(), Visibility::Hidden);
        let light = ctx
            .get_behaviour::<Player>(self.player)
            .unwrap()
            .flashlight();
        if let Some(Light::Spot(l)) = light.and_then(|id| ctx.light_mut(id)) {
            l.intensity = 0.;
        }

        for (id, _) in self.pages {
            ctx.set_visibility(id, Visibility::Hidden);
        }
        ctx.set_visibility(ctx.this(), Visibility::Hidden);
        *ctx.overlay() = Self::menu_overlay();
        self.menu_camera(ctx);
    }

    fn nearby_page(&self, ctx: &Context) -> Option<usize> {
        let eye = ctx.camera().eye;
        let forward = ctx.camera().forward().xz().normalize_or_zero();
        self.pages
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !self.round.collected[*i])
            .filter_map(|(i, (id, mount))| {
                let page = ctx.object(id).unwrap().transform;
                let toward = page.position.xz() - eye.xz();
                let distance = toward.length();
                // Use horizontal facing so the player can collect a page below eye level.
                let facing = distance <= 0.85 || forward.dot(toward) >= 0.5 * distance;
                (distance <= 3.
                    && facing
                    && toward.dot(page.forward().xz()) <= 0.
                    && ctx.clear_sight(eye, page.position, Some(mount)))
                .then_some((i, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    fn interact(&mut self, ctx: &mut Context, page: Option<usize>) {
        if let Some(index) = page.filter(|&index| self.round.collect(index)) {
            ctx.set_visibility(self.pages[index].0, Visibility::Hidden);
            ctx.overlay().caption = Some(Label::Pages(self.round.count()));
            ctx.overlay().pickup_prompt = false;
            if self.round.state == State::Vitoria {
                Self::show_result(ctx, State::Vitoria);
            }
            return;
        }
        let eye = ctx.camera().eye;
        let near = self
            .doors
            .iter()
            .map(|&id| (id, ctx.object(id).unwrap().transform.position.distance(eye)))
            .filter(|(_, d)| *d < 6.)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, _)) = near {
            ctx.get_behaviour_mut::<Door>(id).unwrap().toggle();
        }
    }
}

impl Behaviour for Controller {
    fn late_update(&mut self, ctx: &mut Context) {
        let size = ctx.window_size();
        let clicked = ctx
            .input()
            .left_click_position
            .and_then(|pos| ctx.overlay().clicked(size, pos));
        if clicked == Some(Label::Exit) {
            ctx.quit();
            return;
        }
        let escape = ctx.input().is_key_clicked(KeyCode::Escape);
        match self.round.state {
            State::Menu => {
                self.menu_camera(ctx);
                if clicked == Some(Label::Play) {
                    self.begin(ctx);
                }
            }
            State::Jogando => {
                if ctx
                    .get_behaviour::<Slenderman>(ctx.this())
                    .unwrap()
                    .captured()
                {
                    return;
                }
                if escape {
                    self.round.state = State::Pausado;
                    ctx.pause_simulation(true);
                    ctx.capture_cursor(false);
                    let overlay = ctx.overlay();
                    overlay.caption = Some(Label::Pause);
                    overlay.button = Some(Label::Return);
                    overlay.second_button = Some(Label::Exit);
                    overlay.pickup_prompt = false;
                } else {
                    let page = self.nearby_page(ctx);
                    ctx.overlay().pickup_prompt = page.is_some();
                    if ctx.input().is_key_clicked(KeyCode::KeyE) {
                        self.interact(ctx, page);
                    }
                }
            }
            _ if clicked == Some(Label::Return) => self.return_to_menu(ctx),
            State::Pausado if escape => {
                self.round.state = State::Jogando;
                ctx.pause_simulation(false);
                ctx.capture_cursor(true);
                let overlay = ctx.overlay();
                overlay.caption = Some(Label::Pages(self.round.count()));
                overlay.button = None;
                overlay.second_button = None;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_are_unique_and_seventh_ends_play_before_attack() {
        let mut round = Round {
            state: State::Jogando,
            ..Default::default()
        };
        for i in 0..7 {
            assert!(round.collect(i));
            assert!(!round.collect(i));
            assert_eq!(round.count(), i as u8 + 1);
        }
        assert_eq!(round.state, State::Vitoria);
        assert_eq!(round.active_threat(), None);
    }
}
