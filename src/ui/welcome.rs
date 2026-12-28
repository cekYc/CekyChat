//! Screens shown before the chat: starting, failed, first start.

use super::{BODY, BOLD, DANGER, Icon, TITLE, icon, wide_label};
use crate::app::Message;
use crate::theme;
use iced::widget::{center, column, container, text, text_input};
use iced::{Center, Element};

pub const NAME_INPUT: &str = "welcome-name";

pub fn starting<'a>() -> Element<'a, Message> {
    center(text("Starting…").size(BODY).style(theme::muted)).into()
}

pub fn failed(reason: &str) -> Element<'_, Message> {
    let content = column![
        icon(Icon::Alert, 40.0, DANGER),
        text("CekyChat could not start").size(TITLE).font(BOLD),
        text(reason).size(BODY).style(theme::muted).align_x(Center),
    ];
    center(content.spacing(12).align_x(Center).max_width(420)).padding(24).into()
}

pub fn first_start(name: &str) -> Element<'_, Message> {
    let ready = !name.trim().is_empty();
    let form = column![
        text("Welcome to CekyChat").size(26).font(BOLD),
        text(
            "Messages go directly from you to your friends, encrypted, without any server \
             storing them. There is no account to create."
        )
        .size(BODY)
        .line_height(1.5)
        .style(theme::muted),
        text("What should your friends call you?").size(BODY).font(BOLD),
        text_input("Your name", name)
            .id(NAME_INPUT)
            .on_input(Message::WelcomeName)
            .on_submit_maybe(ready.then_some(Message::WelcomeDone))
            .size(BODY)
            .padding(12)
            .style(theme::input),
        wide_label("Start chatting")
            .style(theme::primary)
            .on_press_maybe(ready.then_some(Message::WelcomeDone)),
    ];
    center(container(form.spacing(16)).padding(32).max_width(440).style(theme::card))
        .padding(24)
        .into()
}
