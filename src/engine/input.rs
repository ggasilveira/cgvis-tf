use glam::Vec2;
use std::collections::HashSet;
use winit::event::{KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};

#[derive(Debug, Clone)]
pub struct Input {
    pub down_keys: HashSet<KeyCode>,
    pub down_mouse: HashSet<MouseButton>,
    pub clicked_keys: HashSet<KeyCode>,
    pub clicked_mouse: HashSet<MouseButton>,
    pub cursor: Option<Vec2>,
    pub left_click_position: Option<Vec2>,
    pub mouse_delta: Vec2,
}
impl Input {
    pub fn new() -> Self {
        Self {
            down_keys: HashSet::new(),
            down_mouse: HashSet::new(),
            clicked_keys: HashSet::new(),
            clicked_mouse: HashSet::new(),
            cursor: None,
            left_click_position: None,
            mouse_delta: Vec2::ZERO,
        }
    }
    pub fn is_key_down(&self, key: KeyCode) -> bool {
        self.down_keys.contains(&key)
    }
    pub fn is_key_clicked(&self, key: KeyCode) -> bool {
        self.clicked_keys.contains(&key)
    }
    pub fn is_mouse_button_down(&self, button: MouseButton) -> bool {
        self.down_mouse.contains(&button)
    }
    pub fn is_mouse_button_clicked(&self, button: MouseButton) -> bool {
        self.clicked_mouse.contains(&button)
    }
    pub fn mouse_delta(&self) -> Vec2 {
        self.mouse_delta
    }
    pub fn set_mouse_delta(&mut self, delta: Vec2) {
        self.mouse_delta = delta;
    }
    pub fn press_key(&mut self, key: KeyCode) {
        if self.down_keys.insert(key) {
            self.clicked_keys.insert(key);
        }
    }
    pub fn release_key(&mut self, key: KeyCode) {
        self.down_keys.remove(&key);
    }
    pub fn press_mouse(&mut self, button: MouseButton) {
        if self.down_mouse.insert(button) {
            self.clicked_mouse.insert(button);
            if button == MouseButton::Left {
                self.left_click_position = self.cursor;
            }
        }
    }
    pub fn release_mouse(&mut self, button: MouseButton) {
        self.down_mouse.remove(&button);
    }
    /// Clears the per-frame state ("clicked" means "pressed this frame").
    pub fn end_frame(&mut self) {
        self.left_click_position = None;
        self.clicked_keys.clear();
        self.clicked_mouse.clear();
    }
}
