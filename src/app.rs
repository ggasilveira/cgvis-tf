use crate::engine::{Engine, Setup};
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::Window;

/// The winit application: creates the window and forwards its events to the
/// engine. The `ApplicationHandler` setup follows learn-wgpu, "The Surface":
/// https://sotrh.github.io/learn-wgpu/beginner/tutorial2-surface/
pub struct App {
    engine: Option<Engine>,
    setup: Setup,
}
impl App {
    pub fn new(setup: Setup) -> Self {
        Self {
            engine: None,
            setup,
        }
    }

    /// Opens the window and runs the game. `setup` spawns the initial objects.
    pub fn run(setup: Setup) -> anyhow::Result<()> {
        env_logger::init();
        let event_loop = EventLoop::with_user_event().build()?;
        let mut app = App::new(setup);
        event_loop.run_app(&mut app)?;
        Ok(())
    }
}

impl ApplicationHandler<()> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // `resumed` can come again (e.g. after a suspend): keep the engine.
        if self.engine.is_some() {
            return;
        }
        let window_attributes = Window::default_attributes();

        let window = event_loop.create_window(window_attributes).unwrap();

        self.engine = Some(Engine::new(window, self.setup).unwrap());
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let Some(engine) = &mut self.engine else {
            return;
        };
        engine.window_event(event, event_loop);
    }
    fn device_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        device_id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        let Some(engine) = &mut self.engine else {
            return;
        };
        engine.device_event(device_id, event, event_loop);
    }
}
