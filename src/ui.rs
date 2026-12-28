//! Building blocks shared by all views.

pub mod conversation;
pub mod dialog;
pub mod sidebar;
pub mod welcome;

use crate::theme::{self, Tint};
use iced::font::{Family, Weight};
use iced::widget::{Space, button, container, row, space, stack, svg, text, tooltip};
use iced::{Alignment, Color, Element, Font, Length};

pub const FONT: Font = Font::with_name("Inter");
pub const BOLD: Font =
    Font { family: Family::Name("Inter"), weight: Weight::Semibold, ..Font::DEFAULT };

pub const FONT_FILES: [&[u8]; 2] = [
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
];

/// Text sizes.
pub const SMALL: f32 = 12.0;
pub const DETAIL: f32 = 13.0;
pub const BODY: f32 = 15.0;
pub const TITLE: f32 = 20.0;

/// Declares the icons once and loads their files at compile time.
macro_rules! icons {
    ($($name:ident = $file:literal,)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon { $($name,)+ }

        impl Icon {
            fn bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$name => include_bytes!(concat!("../assets/icons/", $file, ".svg")),)+
                }
            }
        }
    };
}

icons! {
    AddFriend = "user-plus",
    Alert = "circle-alert",
    Attach = "paperclip",
    Chat = "message-circle",
    Close = "x",
    Copy = "copy",
    Delivered = "check-check",
    File = "file",
    Info = "info",
    Pending = "clock",
    Secure = "shield-check",
    Send = "send-horizontal",
    Settings = "settings",
}

pub fn icon<'a, M: 'a>(icon: Icon, size: f32, tint: Tint) -> Element<'a, M> {
    svg(svg::Handle::from_memory(icon.bytes()))
        .width(size)
        .height(size)
        .style(theme::icon(tint))
        .into()
}

pub const MUTED: Tint = |colors| colors.muted;
pub const ACCENT: Tint = |colors| colors.accent_text;
pub const DANGER: Tint = |colors| colors.danger;
pub const WHITE: Tint = |_| Color::WHITE;

/// A square button with only an icon. The label is shown as a tooltip.
pub fn icon_button<'a, M: Clone + 'a>(
    which: Icon,
    label: &'a str,
    on_press: Option<M>,
) -> Element<'a, M> {
    let tint = if on_press.is_some() { |c: &theme::Colors| c.text } else { MUTED };
    let button = button(container(icon(which, 20.0, tint)).center(Length::Fill))
        .width(40)
        .height(40)
        .padding(0)
        .style(theme::ghost)
        .on_press_maybe(on_press);
    with_tooltip(button, label)
}

pub fn with_tooltip<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    label: &'a str,
) -> Element<'a, M> {
    let hint = container(text(label).size(SMALL)).padding([5, 9]).style(theme::toast);
    tooltip(content, hint, tooltip::Position::Bottom).gap(4).into()
}

/// A button with a text label.
pub fn label<'a, M: 'a>(content: &'a str) -> button::Button<'a, M> {
    button(text(content).size(14).font(BOLD).center()).padding([9, 16])
}

/// Like [`label`], but as wide as possible.
pub fn wide_label<'a, M: 'a>(content: &'a str) -> button::Button<'a, M> {
    button(text(content).size(14).font(BOLD).width(Length::Fill).center())
        .width(Length::Fill)
        .padding(12)
}

/// Initials on a colored disc, with a dot for people who are online.
pub fn avatar<'a, M: 'a>(name: &str, seed: u8, size: f32, online: bool) -> Element<'a, M> {
    let disc = container(text(initials(name)).size(size * 0.38).font(BOLD).color(Color::WHITE))
        .center(size)
        .style(move |_| theme::filled(theme::avatar_color(seed), size / 2.0));
    if !online {
        return disc.into();
    }
    let dot = size * 0.3;
    let dot = container(space()).width(dot).height(dot).style(move |theme| {
        let colors = theme::colors(theme);
        let mut style = theme::filled(colors.online, dot / 2.0);
        (style.border.color, style.border.width) = (colors.sidebar, 2.0);
        style
    });
    stack![disc, container(dot).align_right(size).align_bottom(size)].into()
}

fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter_map(|word| word.chars().next());
    let first = words.next().unwrap_or('?');
    let last = words.next_back();
    first.to_uppercase().chain(last.into_iter().flat_map(char::to_uppercase)).collect()
}

/// A small colored dot in front of a status text.
pub fn status<'a, M: 'a>(online: bool, description: impl text::IntoFragment<'a>) -> Element<'a, M> {
    let dot = container(space()).width(8).height(8).style(move |theme| {
        let colors = theme::colors(theme);
        theme::filled(if online { colors.online } else { colors.muted }, 4)
    });
    let description =
        text(description).size(DETAIL).style(theme::muted).wrapping(text::Wrapping::None);
    row![dot, description].spacing(6).align_y(Alignment::Center).into()
}

pub fn horizontal_line<'a, M: 'a>() -> Element<'a, M> {
    container(Space::new().width(Length::Fill).height(1)).style(theme::line).into()
}

pub fn vertical_line<'a, M: 'a>() -> Element<'a, M> {
    container(Space::new().height(Length::Fill).width(1)).style(theme::line).into()
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn initials_of_names() {
        assert_eq!(initials("Eray Çiçek"), "EÇ");
        assert_eq!(initials("ayşe nur yılmaz"), "AY");
        assert_eq!(initials("burak"), "B");
        assert_eq!(initials("  "), "?");
    }
}
