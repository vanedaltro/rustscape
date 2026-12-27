//! Text at a place of a drawing.

use gpui::{
    App, Hsla, Pixels, Point, ShapedLine, SharedString, TextAlign, TextRun, Window, font, point, px,
};

use crate::theme::FONT;

/// Which part of a text is at the given place.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    Left,
    Middle,
    Right,
}

fn shaped(text: &str, letters: f32, ink: Hsla, window: &Window) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font(FONT),
        color: ink,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = SharedString::from(text.to_owned());
    window.text_system().shape_line(text, px(letters), &[run], None)
}

/// How wide a line would be.
pub fn width(text: &str, letters: f32, window: &Window) -> Pixels {
    shaped(text, letters, Hsla::default(), window).width()
}

/// Writes one line, whose height is in the middle of `at`. The result is its width.
pub fn label(
    text: &str,
    at: Point<Pixels>,
    place: Place,
    letters: f32,
    ink: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> Pixels {
    let line = shaped(text, letters, ink, window);
    let width = line.width();
    let high = px((letters * 1.4).round());
    let left = match place {
        Place::Left => px(0.0),
        Place::Middle => width / 2.0,
        Place::Right => width,
    };
    // A text that cannot be drawn is left out, as the rest of the picture is worth more.
    let _ = line.paint(at - point(left, high / 2.0), high, TextAlign::Left, None, window, cx);
    width
}
