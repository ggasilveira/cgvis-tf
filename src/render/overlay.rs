use glam::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    Play,
    Return,
    Victory,
    Defeat,
    Pages(u8),
    Exit,
    Pause,
    CollectPage,
}

impl Label {
    fn row(self) -> f32 {
        match self {
            Self::Play => 0.,
            Self::Return => 1.,
            Self::Victory => 2.,
            Self::Defeat => 3.,
            Self::Pages(n) => 4. + f32::from(n),
            Self::Exit => 12.,
            Self::Pause => 13.,
            Self::CollectPage => 14.,
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Overlay {
    pub button: Option<Label>,
    pub second_button: Option<Label>,
    pub caption: Option<Label>,
    pub noise: f32,
    pub pickup_prompt: bool,
}

impl Overlay {
    fn scale(size: Vec2) -> f32 {
        (size.x / 480.).min(size.y / 320.).min(1.)
    }

    fn button_rect(size: Vec2, index: usize) -> (Vec2, Vec2) {
        let extent = Vec2::new(240., 40.) * Self::scale(size);
        let offset = Vec2::Y * (index as f32 * 50. * Self::scale(size));
        (size * Vec2::new(0.5, 0.6) - extent * 0.5 + offset, extent)
    }

    pub fn clicked(&self, size: Vec2, cursor: Vec2) -> Option<Label> {
        [self.button, self.second_button]
            .into_iter()
            .enumerate()
            .find_map(|(index, label)| {
                let (origin, extent) = Self::button_rect(size, index);
                label.filter(|_| cursor.cmpge(origin).all() && cursor.cmplt(origin + extent).all())
            })
    }

    pub fn uniform(&self, size: Vec2, time: f32) -> [f32; 16] {
        let (pos, extent) = Self::button_rect(size, 0);
        let (second_pos, _) = Self::button_rect(size, 1);
        let scale = Self::scale(size);
        let (center, caption_size) = match self.caption {
            Some(Label::Pages(_)) => (Vec2::new(54., 32.) * scale, Vec2::new(192., 32.) * scale),
            _ => (size * Vec2::new(0.5, 0.44), Vec2::new(384., 64.) * scale),
        };
        let origin = center - caption_size * 0.5;
        [
            pos.x,
            pos.y,
            extent.x,
            extent.y,
            origin.x,
            origin.y,
            caption_size.x,
            caption_size.y,
            self.button.map_or(-1., Label::row),
            self.caption.map_or(-1., Label::row),
            self.noise,
            time,
            self.second_button.map_or(-1., Label::row),
            second_pos.y,
            if self.caption == Some(Label::Pause) {
                0.5
            } else {
                1.
            },
            if self.pickup_prompt {
                Label::CollectPage.row()
            } else {
                -1.
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_area_follows_the_rendered_button_after_resize() {
        let overlay = Overlay {
            button: Some(Label::Play),
            second_button: Some(Label::Exit),
            ..Default::default()
        };
        for size in [Vec2::new(900., 480.), Vec2::new(260., 340.)] {
            let [x, y, w, h, _, _, _, _, _, _, _, _, _, second_y, ..] = overlay.uniform(size, 0.);
            assert_eq!(
                overlay.clicked(size, Vec2::new(x + w * 0.5, y + h * 0.5)),
                Some(Label::Play)
            );
            assert_eq!(
                overlay.clicked(size, Vec2::new(x + w * 0.5, second_y + h * 0.5)),
                Some(Label::Exit)
            );
            assert_eq!(
                overlay.clicked(size, Vec2::new(x + w + 1., y + h * 0.5)),
                None
            );
        }
    }
}
