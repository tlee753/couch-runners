//! Draws the track and the tokens on it.

use crate::Message;
use crate::playback::{COLS, ROWS, STEP, Token, spot};
use crate::style::{BLACK, BOLD, DIE, FONT, Pal};
use crate::tracks::{Space, Track};
use iced::alignment::Vertical;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke, Text};
use iced::widget::stack;
use iced::{Color, Element, Fill, Point, Rectangle, Renderer, Size, Theme, Vector, color, mouse};

const WIDTH: f32 = 120.0 + (COLS - 1) as f32 * STEP;
const HEIGHT: f32 = ROWS as f32 * STEP;
const TILE: f32 = 86.0;

pub struct Piece {
    pub token: Token,
    pub emoji: &'static str,
    pub color: Color,
    /// It's this one's turn (or it's what just happened).
    pub lit: bool,
    /// Missing its next turn: darkened, with a 💤.
    pub asleep: bool,
}

/// The track, with the path the last racer took and everyone's tokens on top.
pub fn board<'a>(
    pal: Pal,
    track: &'static Track,
    trail: Option<(Color, i32, i32)>,
    pieces: Vec<Piece>,
) -> Element<'a, Message> {
    let layer = |layer| Canvas::new(layer).width(Fill).height(Fill).into();
    // Canvas text always draws above shapes, so each token needs a layer of its own.
    let mut layers: Vec<Element<'a, Message>> = vec![layer(Layer::Track { pal, track, trail })];
    for p in pieces {
        let nap = p.asleep.then_some(p.token);
        layers.push(layer(Layer::Piece(p, pal.accent)));
        layers.extend(nap.map(|token| layer(Layer::Nap(token))));
    }
    stack(layers).width(Fill).height(Fill).into()
}

enum Layer {
    Track { pal: Pal, track: &'static Track, trail: Option<(Color, i32, i32)> },
    Piece(Piece, Color),
    /// Goes over a sleeping piece.
    Nap(Token),
}

impl canvas::Program<Message> for Layer {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let scale = (bounds.width / WIDTH).min(bounds.height / HEIGHT);
        frame.translate(Vector::new((bounds.width - WIDTH * scale) / 2.0, (bounds.height - HEIGHT * scale) / 2.0));
        frame.scale(scale);
        match self {
            Layer::Track { pal, track, trail } => draw_track(&mut frame, pal, track, *trail, scale),
            Layer::Piece(piece, glow) => draw_piece(&mut frame, piece, *glow, scale),
            Layer::Nap(token) => draw_nap(&mut frame, *token),
        }
        vec![frame.into_geometry()]
    }
}

fn label(content: impl Into<String>, x: f32, y: f32, size: f32, color: Color) -> Text {
    Text {
        content: content.into(),
        position: Point::new(x, y),
        size: size.into(),
        color,
        font: BOLD,
        align_x: iced::widget::text::Alignment::Center,
        align_y: Vertical::Center,
        ..Text::default()
    }
}

fn line(spots: impl Iterator<Item = usize>) -> Path {
    Path::new(|p| {
        for (k, i) in spots.enumerate() {
            let (x, y) = spot(i);
            if k == 0 { p.move_to(Point::new(x, y)) } else { p.line_to(Point::new(x, y)) }
        }
    })
}

/// iced scales a frame's shapes but not its line widths, so that's done here.
fn stroke<'a>(color: Color, width: f32, scale: f32) -> Stroke<'a> {
    Stroke::default().with_color(color).with_width(width * scale).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round)
}

fn draw_track(frame: &mut Frame, pal: &Pal, track: &Track, trail: Option<(Color, i32, i32)>, scale: f32) {
    let end = track.finish as usize;
    frame.stroke(&line(0..=end), stroke(pal.lane, 74.0, scale));
    for i in 0..=end {
        let (x, y) = spot(i);
        let space = track.at(i as i32);
        let fill = match space {
            _ if i == end => pal.accent,
            Some(Space::Star) => color!(0x2f86a8),
            Some(Space::Fan(_)) => color!(0x2f8f4e),
            Some(Space::Spill(_)) => color!(0xb3483a),
            Some(Space::Cushion) => color!(0x7c55a5),
            None => pal.floor,
        };
        let corner = Point::new(x - TILE / 2.0, y - TILE / 2.0);
        let tile = Path::rounded_rectangle(corner, Size::new(TILE, TILE), 16.0.into());
        frame.fill(&tile, fill);
        frame.stroke(&tile, stroke(pal.floor_edge, 3.0, scale));

        // Big faint numbers, as each tile's background.
        let (word, size) = match i {
            0 => ("GO".to_string(), 40.0),
            _ if i == end => ("FIN".to_string(), 32.0),
            _ => (i.to_string(), 48.0),
        };
        let ink = if i == end {
            pal.accent_ink
        } else if space.is_some() {
            Color::WHITE
        } else {
            pal.floor_ink
        };
        frame.fill_text(Text { font: BLACK, ..label(word, x, y, size, ink.scale_alpha(0.24)) });

        let (icon, amount) = match space {
            _ if i == end => ("🏁", None),
            Some(Space::Star) => ("⭐", None),
            Some(Space::Fan(n)) => ("💨", Some(format!("+{n}"))),
            Some(Space::Spill(n)) => ("💦", Some(format!("−{n}"))),
            Some(Space::Cushion) => ("💤", None),
            None => continue,
        };
        let dx = if amount.is_some() { -15.0 } else { 0.0 };
        frame.fill_text(Text { font: FONT, ..label(icon, x + dx, y + 23.0, 25.0, Color::WHITE) });
        if let Some(amount) = amount {
            frame.fill_text(label(amount, x + 20.0, y + 24.0, 20.0, Color::WHITE));
        }
    }
    if let Some((color, from, to)) = trail {
        let (a, b) = (from.min(to) as usize, from.max(to) as usize);
        frame.stroke(&line(a..=b), stroke(color.scale_alpha(0.75), 12.0, scale));
    }
}

fn draw_piece(frame: &mut Frame, piece: &Piece, glow: Color, scale: f32) {
    let (x, y) = piece.token.xy();
    let (at, s) = (Point::new(x, y), piece.token.scale);
    if piece.lit {
        frame.fill(&Path::circle(at, 31.0 * s), glow.scale_alpha(0.55));
    }
    let disc = Path::circle(at, 22.0 * s);
    frame.fill(&disc, DIE);
    frame.stroke(&disc, stroke(piece.color, 5.0 * s, scale));
    frame.fill_text(label(piece.emoji, x, y, 25.0 * s, Color::BLACK));
}

fn draw_nap(frame: &mut Frame, token: Token) {
    let ((x, y), s) = (token.xy(), token.scale);
    frame.fill(&Path::circle(Point::new(x, y), 24.5 * s), color!(0x0b0c11, 0.65));
    frame.fill_text(label("💤", x + 17.0 * s, y - 17.0 * s, 20.0 * s, Color::WHITE));
}
