//! Colors and widget styles.

use iced::border::{Radius, rounded};
use iced::theme::Palette;
use iced::widget::{
    button, container, progress_bar, scrollable, svg, text, text_editor, text_input,
};
use iced::{Background, Border, Color, Theme, color};
use std::sync::LazyLock;

/// All colors of one appearance.
pub struct Colors {
    pub background: Color,
    pub sidebar: Color,
    /// Input fields, received messages.
    pub surface: Color,
    pub hover: Color,
    pub selected: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    /// Accent color that is readable as text on the background.
    pub accent_text: Color,
    /// Secondary text on the accent color.
    pub on_accent_muted: Color,
    pub online: Color,
    pub danger: Color,
}

static LIGHT: Colors = Colors {
    background: color!(0xFFFFFF),
    sidebar: color!(0xF7F7F9),
    surface: color!(0xF0F0F4),
    hover: color!(0xEDEDF2),
    selected: color!(0xE6DFFA),
    border: color!(0xDCDCE5),
    text: color!(0x18181B),
    muted: color!(0x63636E),
    accent: color!(0x6D3BD9),
    accent_hover: color!(0x5F2FC6),
    accent_text: color!(0x6D3BD9),
    on_accent_muted: color!(0xE0D6F9),
    online: color!(0x16A34A),
    danger: color!(0xC81E3A),
};

static DARK: Colors = Colors {
    background: color!(0x17171B),
    sidebar: color!(0x1D1D22),
    surface: color!(0x28282F),
    hover: color!(0x26262D),
    selected: color!(0x352C52),
    border: color!(0x3A3A45),
    text: color!(0xEDEDF2),
    muted: color!(0xA0A0AD),
    accent: color!(0x7447D8),
    accent_hover: color!(0x8259E2),
    accent_text: color!(0xB59CF5),
    on_accent_muted: color!(0xEFE9FD),
    online: color!(0x34D067),
    danger: color!(0xF4708A),
};

static LIGHT_THEME: LazyLock<Theme> = LazyLock::new(|| theme_of("CekyChat Light", &LIGHT));
static DARK_THEME: LazyLock<Theme> = LazyLock::new(|| theme_of("CekyChat Dark", &DARK));

fn theme_of(name: &str, colors: &Colors) -> Theme {
    let palette = Palette {
        background: colors.background,
        text: colors.text,
        primary: colors.accent,
        success: colors.online,
        warning: colors.accent,
        danger: colors.danger,
    };
    Theme::custom(name.to_owned(), palette)
}

pub fn theme(dark: bool) -> Theme {
    if dark { DARK_THEME.clone() } else { LIGHT_THEME.clone() }
}

pub fn colors(theme: &Theme) -> &'static Colors {
    if theme.extended_palette().is_dark { &DARK } else { &LIGHT }
}

/// White text is readable on all of these.
const AVATAR_COLORS: [Color; 8] = [
    color!(0x6D3BD9),
    color!(0x2563EB),
    color!(0x0E7490),
    color!(0x15803D),
    color!(0xB45309),
    color!(0xBE123C),
    color!(0xA21CAF),
    color!(0x475569),
];

pub fn avatar_color(seed: u8) -> Color {
    AVATAR_COLORS[seed as usize % AVATAR_COLORS.len()]
}

// ------------------------------------------------------------------ text

pub fn muted(theme: &Theme) -> text::Style {
    text::Style { color: Some(colors(theme).muted) }
}

pub fn danger(theme: &Theme) -> text::Style {
    text::Style { color: Some(colors(theme).danger) }
}

pub fn on_accent_muted(theme: &Theme) -> text::Style {
    text::Style { color: Some(colors(theme).on_accent_muted) }
}

// ----------------------------------------------------------------- icons

/// Color of an icon, chosen from the current colors.
pub type Tint = fn(&Colors) -> Color;

pub fn icon(tint: Tint) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |theme, _| svg::Style { color: Some(tint(colors(theme))) }
}

// ------------------------------------------------------------ containers

pub fn filled(fill: Color, radius: impl Into<Radius>) -> container::Style {
    container::Style { border: rounded(radius), ..container::background(fill) }
}

pub fn sidebar(theme: &Theme) -> container::Style {
    container::background(colors(theme).sidebar)
}

pub fn line(theme: &Theme) -> container::Style {
    container::background(colors(theme).border)
}

pub fn field(theme: &Theme) -> container::Style {
    filled(colors(theme).surface, 12)
}

pub fn pill(theme: &Theme) -> container::Style {
    filled(colors(theme).surface, 20)
}

pub fn badge(theme: &Theme) -> container::Style {
    filled(colors(theme).accent, 10).color(Color::WHITE)
}

/// No shadow: the software renderer draws it on top of the content.
pub fn card(theme: &Theme) -> container::Style {
    let colors = colors(theme);
    container::Style {
        border: Border { color: colors.border, width: 1.0, radius: 16.into() },
        ..container::background(colors.background)
    }
}

pub fn backdrop(_: &Theme) -> container::Style {
    container::background(Color::BLACK.scale_alpha(0.45))
}

pub fn toast(theme: &Theme) -> container::Style {
    let colors = colors(theme);
    filled(colors.text, 12).color(colors.background)
}

pub fn drop_hint(theme: &Theme) -> container::Style {
    let colors = colors(theme);
    container::Style {
        border: Border { color: colors.accent, width: 2.0, radius: 16.into() },
        ..container::background(colors.background.scale_alpha(0.92))
    }
}

/// A message. The corner next to the previous or next message of the same
/// person is smaller, which ties them together.
pub fn bubble(
    mine: bool,
    joins_previous: bool,
    joins_next: bool,
) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let colors = colors(theme);
        let (top, bottom) = (if joins_previous { 6 } else { 18 }, if joins_next { 6 } else { 18 });
        let radius = if mine {
            Radius::new(18).top_right(top).bottom_right(bottom)
        } else {
            Radius::new(18).top_left(top).bottom_left(bottom)
        };
        let (fill, text) =
            if mine { (colors.accent, Color::WHITE) } else { (colors.surface, colors.text) };
        filled(fill, radius).color(text)
    }
}

// --------------------------------------------------------------- buttons

fn button_style(fill: Option<Color>, text_color: Color, radius: f32) -> button::Style {
    button::Style {
        background: fill.map(Background::Color),
        text_color,
        border: rounded(radius),
        ..button::Style::default()
    }
}

pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    match status {
        button::Status::Disabled => button_style(Some(colors.surface), colors.muted, 10.0),
        button::Status::Active => button_style(Some(colors.accent), Color::WHITE, 10.0),
        _ => button_style(Some(colors.accent_hover), Color::WHITE, 10.0),
    }
}

pub fn secondary(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let fill = match status {
        button::Status::Active | button::Status::Disabled => colors.surface,
        _ => colors.border,
    };
    button_style(Some(fill), colors.text, 10.0)
}

pub fn dangerous(theme: &Theme, status: button::Status) -> button::Style {
    button::Style { text_color: colors(theme).danger, ..secondary(theme, status) }
}

/// Without background until hovered.
pub fn ghost(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let fill = match status {
        button::Status::Active | button::Status::Disabled => None,
        _ => Some(colors.surface),
    };
    button_style(fill, colors.text, 10.0)
}

/// Like [`secondary`], for use on top of a received message.
pub fn on_surface(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let fill = match status {
        button::Status::Active | button::Status::Disabled => colors.border,
        _ => colors.selected,
    };
    button_style(Some(fill), colors.text, 10.0)
}

/// Like [`secondary`], for use on top of an own message.
pub fn on_accent(_: &Theme, status: button::Status) -> button::Style {
    let alpha = if status == button::Status::Active { 0.18 } else { 0.28 };
    button_style(Some(Color::WHITE.scale_alpha(alpha)), Color::WHITE, 10.0)
}

/// Entry of a list or of a group of choices.
pub fn choice(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let colors = colors(theme);
        let fill = match status {
            _ if selected => Some(colors.selected),
            button::Status::Hovered | button::Status::Pressed => Some(colors.hover),
            _ => None,
        };
        button_style(fill, colors.text, 12.0)
    }
}

// ----------------------------------------------------------------- input

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let colors = colors(theme);
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: colors.surface.into(),
        border: Border {
            color: if focused { colors.accent } else { Color::TRANSPARENT },
            width: 1.5,
            radius: 10.into(),
        },
        icon: colors.muted,
        placeholder: colors.muted,
        value: colors.text,
        selection: colors.accent.scale_alpha(0.35),
    }
}

/// The composer draws its own box.
pub fn composer(theme: &Theme, _: text_editor::Status) -> text_editor::Style {
    let colors = colors(theme);
    text_editor::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        placeholder: colors.muted,
        value: colors.text,
        selection: colors.accent.scale_alpha(0.35),
    }
}

pub fn progress(mine: bool) -> impl Fn(&Theme) -> progress_bar::Style {
    move |theme| {
        let colors = colors(theme);
        let (background, bar) = if mine {
            (Color::WHITE.scale_alpha(0.25), Color::WHITE)
        } else {
            (colors.border, colors.accent)
        };
        progress_bar::Style { background: background.into(), bar: bar.into(), border: rounded(4) }
    }
}

/// A slim scrollbar that only shows while it is of use.
pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let colors = colors(theme);
    let mut style = scrollable::default(theme, status);
    let scroller = match status {
        scrollable::Status::Active { .. } => Color::TRANSPARENT,
        scrollable::Status::Hovered { .. } => colors.muted.scale_alpha(0.35),
        scrollable::Status::Dragged { .. } => colors.muted.scale_alpha(0.6),
    };
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.scroller.background = scroller.into();
        rail.scroller.border = rounded(4);
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio.
    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (a.relative_luminance(), b.relative_luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_is_readable_everywhere() {
        for (name, c) in [("light", &LIGHT), ("dark", &DARK)] {
            let pairs = [
                ("text", c.text, c.background),
                ("text on surface", c.text, c.surface),
                ("text on selection", c.text, c.selected),
                ("muted", c.muted, c.background),
                ("muted on sidebar", c.muted, c.sidebar),
                ("muted on surface", c.muted, c.surface),
                ("muted on selection", c.muted, c.selected),
                ("own message", Color::WHITE, c.accent),
                ("own message details", c.on_accent_muted, c.accent),
                ("button", Color::WHITE, c.accent_hover),
                ("link", c.accent_text, c.background),
                ("error", c.danger, c.background),
                ("dangerous button", c.danger, c.surface),
                ("button on a message", c.text, c.border),
            ];
            for (what, front, back) in pairs {
                let ratio = contrast(front, back);
                assert!(ratio >= 4.5, "{name}: {what} has a contrast of only {ratio:.2}");
            }
        }
        for color in AVATAR_COLORS {
            assert!(contrast(Color::WHITE, color) >= 4.5);
        }
    }
}
