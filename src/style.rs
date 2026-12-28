//! Colors and widget styles, in dark and light.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Font, Theme, color, font};

/// The weights the UI uses. (iced can't pick weights out of one variable font.)
pub const FONTS: [&[u8]; 3] = [
    include_bytes!("../assets/Lexend-Regular.ttf"),
    include_bytes!("../assets/Lexend-Bold.ttf"),
    include_bytes!("../assets/Lexend-Black.ttf"),
];
pub const FONT: Font = Font::with_name("Lexend");
pub const BOLD: Font = Font { weight: font::Weight::Bold, ..FONT };
pub const BLACK: Font = Font { weight: font::Weight::Black, ..FONT };

const PLAYERS: [Color; crate::game::COLORS] = [
    color!(0xff4d6d), // red
    color!(0xff8c1a), // orange
    color!(0xffd23f), // yellow
    color!(0x7bd84a), // green
    color!(0x3fa7ff), // sky
    color!(0xa45bff), // purple
    color!(0xff5bd1), // pink
    color!(0xf0f0f0), // white
];
pub const STRAY: Color = color!(0x9aa7a2);
pub const DIE: Color = color!(0xfffdf3);
pub const INK: Color = color!(0x1a1a2e);

pub fn player(i: usize) -> Color {
    PLAYERS[i % PLAYERS.len()]
}

#[derive(Clone, Copy)]
pub struct Pal {
    dark: bool,
    pub bg: Color,
    pub card: Color,
    pub card2: Color,
    pub text: Color,
    pub text2: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_ink: Color,
    pub good: Color,
    pub bad: Color,
    pub floor: Color,
    pub floor_edge: Color,
    pub floor_ink: Color,
    pub lane: Color,
}

impl Pal {
    pub fn new(dark: bool) -> Self {
        if dark {
            Pal {
                dark,
                bg: color!(0x0b0c11),
                card: color!(0x191c26),
                card2: color!(0x282d3c),
                text: color!(0xf4f5f8),
                text2: color!(0xc6cad6),
                muted: color!(0x959bad),
                accent: color!(0xffb545),
                accent_ink: color!(0x2a1a05),
                good: color!(0x7be08a),
                bad: color!(0xff5d5d),
                floor: color!(0x262a37),
                floor_edge: color!(0x3a4052),
                floor_ink: color!(0xeef0f6),
                lane: color!(0x171a23),
            }
        } else {
            Pal {
                dark,
                bg: color!(0xeef0f5),
                card: color!(0xffffff),
                card2: color!(0xe4e8f1),
                text: color!(0x1b1f2a),
                text2: color!(0x454c5e),
                muted: color!(0x666e82),
                accent: color!(0xffa51f),
                accent_ink: color!(0x2a1a05),
                good: color!(0x1f8a3b),
                bad: color!(0xd93636),
                floor: color!(0xffffff),
                floor_edge: color!(0xbcc3d2),
                floor_ink: color!(0x1b1f2a),
                lane: color!(0xd0d6e2),
            }
        }
    }

    pub fn theme(self) -> Theme {
        let name = if self.dark { "Dark" } else { "Light" };
        Theme::custom(
            name,
            iced::theme::Palette {
                background: self.bg,
                text: self.text,
                primary: self.accent,
                success: self.good,
                warning: self.accent,
                danger: self.bad,
            },
        )
    }

    /// A player's color as text: the pale ones need darkening on a light card.
    pub fn as_text(self, c: Color) -> Color {
        if self.dark {
            c
        } else {
            Color { r: c.r * 0.6, g: c.g * 0.6, b: c.b * 0.6, a: 1.0 }
        }
    }
}

fn outline(color: Option<Color>, width: f32, radius: f32) -> Border {
    Border { color: color.unwrap_or(Color::TRANSPARENT), width, radius: radius.into() }
}

/// A rounded box, outlined if `edge` is given.
pub fn boxed(bg: Color, edge: Option<Color>, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(bg.into()),
        border: outline(edge, if edge.is_some() { 2.0 } else { 0.0 }, radius),
        ..Default::default()
    }
}

fn pressable(base: Color, ink: Color, off: (Color, Color), radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color) = match status {
            button::Status::Active => (base, ink),
            button::Status::Hovered => (mix(base, ink, 0.12), ink),
            button::Status::Pressed => (mix(base, ink, 0.22), ink),
            button::Status::Disabled => off,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: outline(None, 0.0, radius),
            ..Default::default()
        }
    }
}

pub fn primary(p: Pal) -> impl Fn(&Theme, button::Status) -> button::Style {
    pressable(p.accent, p.accent_ink, (p.card2, p.muted), 12.0)
}

pub fn secondary(p: Pal) -> impl Fn(&Theme, button::Status) -> button::Style {
    pressable(p.card2, p.text, (p.card, p.muted), 12.0)
}

/// A racer card you can click: lights up under the mouse.
pub fn card_button(p: Pal) -> impl Fn(&Theme, button::Status) -> button::Style {
    let normal = pressable(p.card, p.text, (p.card, p.text), 14.0);
    move |theme, status| {
        let mut style = normal(theme, status);
        if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            style.border = outline(Some(p.accent), 2.0, 14.0);
        }
        style
    }
}

pub fn swatch(c: Color, picked: bool, p: Pal) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, _| button::Style {
        background: Some(c.into()),
        border: outline(picked.then_some(p.text), 3.0, 20.0),
        ..Default::default()
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let m = |a: f32, b: f32| a + (b - a) * t;
    Color::from_rgb(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b))
}
