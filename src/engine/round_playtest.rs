//! Opt-in smoke test using the actual level, behaviours, colliders and renderer.
//! Move between landmarks directly, then use the ordinary camera and E input.
use super::*;
use crate::engine::prelude::{KeyCode, MouseButton};
use crate::math::Transform;
use crate::render::overlay::Label;
use winit::{dpi::PhysicalSize, event_loop::EventLoop, window::Window};

impl Engine {
    fn test_context(&mut self) -> Context<'_> {
        Context {
            world: &mut self.world,
            assets: &mut self.assets,
            gpu: &self.context,
            input: &self.input,
            time: self.time,
            this: None,
            quit: &mut self.quit,
        }
    }

    fn click_button(&mut self, label: Label) {
        let size = self.test_context().window_size();
        let overlay = self.world.overlay;
        let [x, y, w, h, _, _, _, _, _, _, _, _, _, second_y, ..] = overlay.uniform(size, 0.);
        let y = if overlay.button == Some(label) {
            y
        } else {
            assert_eq!(overlay.second_button, Some(label));
            second_y
        };
        self.input.cursor = Some(Vec2::new(x, y) + Vec2::new(w, h) * 0.5);
        self.input.press_mouse(MouseButton::Left);
        self.input.release_mouse(MouseButton::Left);
        self.update(0.);
    }

    fn press_escape(&mut self) {
        self.input.press_key(KeyCode::Escape);
        self.input.release_key(KeyCode::Escape);
        self.update(0.);
    }

    fn aim_from(&mut self, eye: Vec3, target: Vec3) {
        let old = self.world.camera.forward();
        let look = (target - eye).normalize();
        let yaw = |v: Vec3| v.x.atan2(v.z);
        let delta = Vec2::new(yaw(old) - yaw(look), old.y.asin() - look.y.asin()) / 0.005;
        let camera_y = self.world.camera.eye.y;
        let mut ctx = self.test_context();
        let id = ctx.find("player").unwrap();
        let position = &mut ctx.object_mut(id).unwrap().transform.position;
        let eye_height = camera_y - position.y;
        *position = eye - Vec3::Y * eye_height;
        self.input.set_mouse_delta(delta);
        self.update(0.);
        self.input.set_mouse_delta(Vec2::ZERO);
    }

    fn page(&mut self, page: GameObjectId) {
        let transform = self.test_context().object(page).unwrap().transform;
        let toward = -transform.forward();
        let eye = (transform.position - toward * 1.95).with_y(self.world.camera.eye.y);
        // Look level and to the side of the page, without aiming at its quad.
        let look = glam::Quat::from_rotation_y(40f32.to_radians()) * toward;
        self.aim_from(eye, eye + look);
        assert!(self.world.overlay.pickup_prompt);
        self.press_interact();
        assert!(!self.world.overlay.pickup_prompt);
    }

    fn press_interact(&mut self) {
        self.input.press_key(KeyCode::KeyE);
        self.input.release_key(KeyCode::KeyE);
        self.update(0.);
    }

    /// Inspect the composite before desktop presentation. A bad HDR sample once
    /// spread through every bloom mip, blacking out both the scene and the HUD.
    fn check_rendered_frame(&mut self, name: &str) {
        let ctx = &self.context;
        let (width, height) = (ctx.config.width, ctx.config.height);
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("playtest composite"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: ctx.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let pitch = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("playtest pixels"),
            size: u64::from(pitch) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.render.render_scene(
            ctx,
            &self.assets,
            &self.world.scene,
            self.world.camera.eye,
            self.world
                .overlay
                .uniform(Vec2::new(width as f32, height as f32), self.time.elapsed),
            &texture.create_view(&Default::default()),
        );
        let mut encoder = ctx.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: None,
                },
            },
            extent,
        );
        ctx.queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        ctx.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let image = image::RgbImage::from_fn(width, height, |x, y| {
            let i = (y * pitch + x * 4) as usize;
            let mut rgb = [data[i], data[i + 1], data[i + 2]];
            if matches!(
                ctx.config.format,
                wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
            ) {
                rgb.swap(0, 2);
            }
            image::Rgb(rgb)
        });
        assert!(
            image
                .pixels()
                .filter(|p| p.0.iter().any(|&v| v > 24))
                .count()
                > 1000,
            "black {name} frame"
        );
        if let Some(dir) = std::env::var_os("SLENDER_PLAYTEST_FRAMES") {
            image
                .save(std::path::Path::new(&dir).join(format!("slender-{name}.png")))
                .unwrap();
        }
    }

    fn draw_frame(&mut self) {
        let size = self.test_context().window_size();
        self.render
            .render(
                &self.context,
                &self.assets,
                &self.world.scene,
                self.world.camera.eye,
                self.world.overlay.uniform(size, self.time.elapsed),
            )
            .unwrap();
    }
}

#[test]
#[ignore = "requires the level assets, a window system and a GPU with clip distances"]
#[allow(deprecated)]
fn play_rounds() {
    use winit::platform::x11::EventLoopBuilderExtX11;
    let event_loop = EventLoop::builder()
        .with_any_thread(true)
        .with_x11()
        .build()
        .unwrap();
    let window = event_loop
        .create_window(
            Window::default_attributes()
                .with_title("Slender · playtest")
                .with_inner_size(PhysicalSize::new(640, 400)),
        )
        .unwrap();
    let mut game = Engine::new(window, crate::game::setup).unwrap();
    let size = PhysicalSize::new(480, 320);
    let _ = game.context.window.request_inner_size(size);
    game.render
        .resize(&mut game.context, size.width, size.height);
    game.world.camera.aspect = size.width as f32 / size.height as f32;
    game.update(0.);
    game.draw_frame();
    game.check_rendered_frame("menu");
    let opening_eye = game.world.camera.eye;
    assert!((-0.55..=-0.35).contains(&game.world.camera.forward().y));
    game.update(5.5);
    assert!(game.world.camera.eye.distance(opening_eye) > 100.);
    assert!((-0.55..=-0.35).contains(&game.world.camera.forward().y));
    game.check_rendered_frame("menu-truck");
    let truck_eye = game.world.camera.eye;
    game.update(11.);
    assert!(game.world.camera.eye.distance(truck_eye) > 200.);
    assert!((-0.55..=-0.35).contains(&game.world.camera.forward().y));
    game.check_rendered_frame("menu-silo");
    game.update(27.5);
    assert!(game.world.camera.eye.distance(opening_eye) < 0.01);
    let pages = game.test_context().find_all("page");
    assert_eq!(pages.len(), 7);
    let threat = game.test_context().find("slenderman").unwrap();

    let door = game.test_context().find("door").unwrap();
    let closed = game.test_context().object(door).unwrap().transform.rotation;
    for ending in [Label::Victory, Label::Defeat, Label::Defeat]
        .into_iter()
        .enumerate()
    {
        game.click_button(Label::Play);
        assert!(matches!(game.world.overlay.caption, Some(Label::Pages(0))));
        assert_eq!(game.world.overlay.noise, 0.);
        let eye = game.world.camera.eye;
        let ctx = game.test_context();
        let body = ctx.find("player_body").unwrap();
        let eye_joint = ctx.bone_transform(body, "CC_Base_L_Eye_046").unwrap();
        assert!((eye.y - eye_joint.w_axis.y).abs() < 0.01);
        if ending.0 == 0 {
            let mirror = Vec3::new(27.51, eye.y, -7.65);
            game.aim_from(mirror - Vec3::Z * 3., mirror);
            game.check_rendered_frame("mirror");
            let page = game.test_context().object(pages[0]).unwrap().transform;
            let distant = (page.position + page.forward() * 4.).with_y(eye.y);
            game.aim_from(distant, page.position);
            assert!(!game.world.overlay.pickup_prompt);
            let lateral = glam::Quat::from_rotation_y(40f32.to_radians()) * -page.forward();
            let nearby = (page.position + page.forward() * 2.75).with_y(eye.y);
            game.aim_from(nearby, nearby + lateral);
            assert!(game.world.overlay.pickup_prompt);
            game.check_rendered_frame("pickup");
            game.aim_from(nearby, nearby + page.forward());
            assert!(!game.world.overlay.pickup_prompt);
        }
        assert_eq!(
            game.test_context().object(door).unwrap().transform.rotation,
            closed
        );
        game.page(pages[0]);
        assert!(matches!(game.world.overlay.caption, Some(Label::Pages(1))));
        game.update(0.1);
        assert_eq!(
            game.test_context().object(door).unwrap().transform.rotation,
            closed
        );
        game.input.press_key(KeyCode::KeyE);
        game.input.release_key(KeyCode::KeyE);
        game.update(0.);
        game.update(0.1);
        assert_ne!(
            game.test_context().object(door).unwrap().transform.rotation,
            closed
        );
        // Set a known open spot near spawn to exercise the face and body tests.
        let floor = game
            .test_context()
            .ground_height(Vec2::new(0., 6.))
            .unwrap()
            + 0.006;
        let feet = Vec3::new(0., floor, 6.);
        game.test_context().object_mut(threat).unwrap().transform = Transform {
            position: feet,
            rotation: glam::Quat::from_rotation_y(std::f32::consts::PI),
            ..Transform::IDENTITY
        };
        match ending.0 {
            0 => {
                for (i, &page) in pages.iter().enumerate().take(6).skip(1) {
                    game.page(page);
                    assert_eq!(game.world.overlay.caption, Some(Label::Pages(i as u8 + 1)));
                }
                let last = game.test_context().object(pages[6]).unwrap().transform;
                let eye = (last.position + last.forward() * 1.95).with_y(game.world.camera.eye.y);
                // Both pickup and lethal contact occur on the same frame.
                let player = game.test_context().find("player").unwrap();
                let player_y = game
                    .test_context()
                    .object(player)
                    .unwrap()
                    .transform
                    .position
                    .y;
                game.test_context()
                    .object_mut(threat)
                    .unwrap()
                    .transform
                    .position = eye.with_y(player_y);
                game.input.press_key(KeyCode::KeyE);
                game.aim_from(eye, last.position);
                game.input.release_key(KeyCode::KeyE);
            }
            1 => {
                game.aim_from(Vec3::new(0., eye.y, -60.), feet);
                game.update(2.);
                assert_eq!(game.world.overlay.noise, 0.);

                let eye = Vec3::new(3., eye.y, -6.);
                game.aim_from(eye, eye - Vec3::Z);
                assert!(game.world.overlay.noise > 0.);
                let facing = game
                    .test_context()
                    .object(threat)
                    .unwrap()
                    .transform
                    .forward();
                assert!(facing.dot(Vec3::new(3., 0., -12.).normalize()) > 0.999);

                game.press_escape();
                assert_eq!(game.world.overlay.caption, Some(Label::Pause));
                let noise = game.world.overlay.noise;
                game.input.press_key(KeyCode::KeyW);
                game.update(4.);
                game.input.release_key(KeyCode::KeyW);
                assert_eq!(game.world.camera.eye, eye);
                assert_eq!(game.world.overlay.noise, noise);
                game.check_rendered_frame("pause");
                game.press_escape();
                assert_eq!(game.world.overlay.caption, Some(Label::Pages(1)));

                game.aim_from(Vec3::new(0., eye.y, -6.), feet + Vec3::Y * 2.6);
                game.draw_frame();
                game.check_rendered_frame("model");
                game.aim_from(Vec3::new(0., eye.y, -6.), feet + Vec3::new(0., 4.55, -0.45));
                game.update(1.5);
                let noise = game.world.overlay.noise;
                assert!((noise - 0.5).abs() < 0.001, "unexpected static: {noise}");
                game.update(1.5);
            }
            _ => {
                let eye = feet.with_y(eye.y);
                game.aim_from(eye, eye + Vec3::Z);
            }
        }
        if ending.0 != 0 {
            assert_eq!(game.world.overlay.noise, 1.);
            game.update(0.49);
            assert_eq!(game.world.overlay.noise, 1.);
            game.update(0.02);
        }
        assert_eq!(game.world.overlay.caption, Some(ending.1));
        game.draw_frame();
        game.click_button(Label::Return);
        assert_eq!(game.world.overlay.button, Some(Label::Play));
        assert_eq!(game.test_context().find_all("slenderman").len(), 1);
        assert_eq!(game.test_context().find_all("page"), pages);
    }
    game.click_button(Label::Play);
    assert_eq!(game.world.overlay.caption, Some(Label::Pages(0)));
    assert_eq!(game.world.overlay.noise, 0.);
    let height = game.world.camera.eye.y;
    for key in [KeyCode::Space, KeyCode::ControlLeft, KeyCode::ControlRight] {
        game.input.press_key(key);
        game.update(0.1);
        game.input.release_key(key);
        assert_eq!(game.world.camera.eye.y, height);
    }
    game.press_escape();
    game.click_button(Label::Return);
    assert_eq!(game.world.overlay.button, Some(Label::Play));
    game.click_button(Label::Exit);
    assert!(game.quit);
    game.quit = false;

    game.click_button(Label::Play);
    game.press_escape();
    game.click_button(Label::Exit);
    assert!(game.quit);
}
