//! The players a page shows a file in: a video in Omnix's player (the
//! TMP sorter's and the outside material's), with ▶/⏸, a bar to drag and
//! the time; a sound as its waveform, a press or a drag on it seeking,
//! with the same ▶/⏸ and time.

use super::Message;
use crate::ui;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::widget::{column, container, row, slider, text};
use iced::{Alignment, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use omnix::viewer::{Sound, Viewer};

/// What a player's controls send: play or pause, scrub to a time, let go.
pub struct Controls {
    pub toggle: Message,
    pub scrub: fn(f64) -> Message,
    pub done: Message,
}

/// `▶`/`⏸`, the bar and «at / length», `w` wide at least 360.
fn bar<'a>(playing: bool, at: f64, length: f64, c: Controls, w: f32) -> Element<'a, Message> {
    row![
        ui::small(if playing { "⏸" } else { "▶" }, ui::Kind::Secondary).on_press(c.toggle),
        slider(0.0..=length.max(0.01), at, c.scrub).step(0.01).on_release(c.done),
        text(format!("{} / {}", dailix_sheet::clock(at, 1), dailix_sheet::clock(length, 1))).size(13).style(text::secondary),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(w.max(360.0))
    .into()
}

/// A video `tall` high in its own shape, its bar under it.
pub fn video<'a>(v: &'a Viewer, tall: f32, c: Controls) -> Element<'a, Message> {
    let (h, w) = (tall, tall * v.aspect());
    let picture: Element<'a, Message> = match v.picture() {
        Some(p) => iced::widget::shader(p).width(w).height(h).into(),
        None => container(text("…")).width(w).height(h).center_x(w).center_y(h).into(),
    };
    column![container(picture).center_x(Length::Fill), container(bar(v.playing(), v.position(), v.duration(), c, w)).center_x(Length::Fill)].spacing(6).into()
}

/// A sound: its waveform `tall` high and `w` wide, the bar under it.
pub fn sound<'a>(s: &'a Sound, tall: f32, w: f32, c: Controls) -> Element<'a, Message> {
    let wave = canvas::Canvas::new(Wave { peaks: s.peaks(), at: s.position(), length: s.duration(), seek: c.scrub, done: c.done.clone() }).width(w).height(tall);
    column![container(wave).center_x(Length::Fill), container(bar(s.playing(), s.position(), s.duration(), c, w)).center_x(Length::Fill)].spacing(6).into()
}

/// A sound's loudness drawn along its length, what's played in the
/// accent, the playhead a line; pressed or dragged, it seeks there.
struct Wave<'a> {
    peaks: &'a [f32],
    at: f64,
    length: f64,
    seek: fn(f64) -> Message,
    done: Message,
}

/// The time at `x` of a `width`-wide picture of a sound `length` long.
pub fn time_at(x: f32, width: f32, length: f64) -> f64 {
    (x / width.max(1.0)).clamp(0.0, 1.0) as f64 * length.max(0.0)
}

impl canvas::Program<Message> for Wave<'_> {
    /// Whether the left button is held on it.
    type State = bool;

    fn update(&self, held: &mut bool, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let at = |x: f32| (self.seek)(time_at(x - bounds.x, bounds.width, self.length));
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_over(bounds)?;
                *held = true;
                Some(canvas::Action::publish(at(p.x)).and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) if *held => Some(canvas::Action::publish(at(position.x)).and_capture()),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if *held => {
                *held = false;
                Some(canvas::Action::publish(self.done.clone()).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &bool, renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let p = theme.extended_palette();
        let (w, h) = (bounds.width, bounds.height);
        frame.fill(&Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 6.0.into()), p.background.weak.color);
        let played = (self.at / self.length.max(1e-9)) as f32 * w;
        let n = self.peaks.len().max(1);
        // A bar every 2 px, its height the loudest peak under it.
        let mut x = 0.0;
        while x < w {
            let (a, b) = ((x / w * n as f32) as usize, (((x + 2.0) / w * n as f32) as usize).max((x / w * n as f32) as usize + 1));
            let peak = self.peaks.get(a..b.min(self.peaks.len())).map_or(0.0, |s| s.iter().copied().fold(0.0, f32::max));
            let bh = (peak.clamp(0.0, 1.0) * (h - 8.0)).max(1.0);
            // Played bright, to come dim: the theme's accent read too dark
            // on the waveform's ground.
            let colour = if x < played { p.background.base.text } else { p.background.base.text.scale_alpha(0.35) };
            frame.fill(&Path::rectangle(Point::new(x, (h - bh) / 2.0), Size::new(1.5, bh)), colour);
            x += 2.0;
        }
        frame.fill(&Path::rectangle(Point::new(played - 1.0, 0.0), Size::new(2.0, h)), p.primary.strong.color);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &bool, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_press_on_the_wave_is_its_time_there() {
        assert_eq!(super::time_at(50.0, 200.0, 8.0), 2.0);
        assert_eq!(super::time_at(-5.0, 200.0, 8.0), 0.0);
        assert_eq!(super::time_at(400.0, 200.0, 8.0), 8.0);
    }
}
