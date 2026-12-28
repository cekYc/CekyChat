//! The list of people on the left.

use super::{BODY, BOLD, DETAIL, Icon, SMALL, avatar, icon_button, label, status};
use crate::app::{App, Message};
use crate::backend::Summary;
use crate::format;
use crate::model::Standing;
use crate::theme;
use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Center, Element, Fill, Shrink};

pub const WIDTH: f32 = 320.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let search = text_input("Search", &app.search)
        .on_input(Message::Search)
        .size(14)
        .padding([10, 14])
        .style(theme::input);
    let toolbar =
        row![search, icon_button(Icon::AddFriend, "Add a friend", Some(Message::AddFriend))]
            .spacing(8)
            .align_y(Center);

    let content = column![
        container(profile(app)).padding([14, 16]),
        container(toolbar).padding([0, 16]),
        people(app),
    ];
    container(content.spacing(4)).width(WIDTH).height(Fill).style(theme::sidebar).into()
}

fn profile(app: &App) -> Element<'_, Message> {
    let connections = app.network.connections;
    let state = match connections {
        0 => "Waiting for friends".to_owned(),
        1 => "Connected to 1 node".to_owned(),
        n => format!("Connected to {n} nodes"),
    };
    let name = text(format::shorten(&app.settings.name, 20)).size(BODY).font(BOLD);
    row![
        avatar(&app.settings.name, app.avatar_seed(), 40.0, false),
        column![name, status(connections > 0, state)].spacing(2).width(Fill),
        icon_button(Icon::Settings, "Settings", Some(Message::OpenSettings)),
    ]
    .spacing(12)
    .align_y(Center)
    .into()
}

fn people(app: &App) -> Element<'_, Message> {
    let (requests, chats): (Vec<_>, Vec<_>) = app
        .visible_contacts()
        .into_iter()
        .partition(|summary| summary.contact.standing == Standing::Request);

    if requests.is_empty() && chats.is_empty() {
        let hint: Element<'_, Message> = if app.search.is_empty() {
            column![
                text("Nobody here yet").size(BODY).font(BOLD),
                text("Add a friend to start chatting.").size(DETAIL).style(theme::muted),
                label("Add a friend").style(theme::primary).on_press(Message::AddFriend),
            ]
            .spacing(10)
            .align_x(Center)
            .into()
        } else {
            text("No matches").size(BODY).style(theme::muted).into()
        };
        return container(hint).center_x(Fill).height(Fill).padding([48, 16]).into();
    }

    let mut list = column![].spacing(2).padding([8, 8]);
    let both = !requests.is_empty() && !chats.is_empty();
    for (title, group) in [("Requests", requests), ("Chats", chats)] {
        if !group.is_empty() && (both || title == "Requests") {
            let title = text(title).size(SMALL).font(BOLD).style(theme::muted);
            list = list.push(container(title).padding([8, 10]));
        }
        list = group.into_iter().fold(list, |list, summary| list.push(person(app, summary)));
    }
    scrollable(list).height(Fill).style(theme::scroll).into()
}

fn person<'a>(app: &'a App, summary: &'a Summary) -> Element<'a, Message> {
    let contact = &summary.contact;
    let peer = contact.peer;
    let name = contact.name();
    let online = app.presence.contains_key(&peer);

    let (time, preview) = match (&summary.last, contact.standing) {
        (_, Standing::Blocked) => (String::new(), "Blocked".to_owned()),
        (Some((time, preview)), _) => (format::recent(*time, app.today()), preview.clone()),
        (None, Standing::Request) => (String::new(), "Wants to chat with you".to_owned()),
        (None, Standing::Friend) => (String::new(), "Say hello".to_owned()),
    };
    let unread = contact.unread;
    let preview_font = if unread > 0 { BOLD } else { super::FONT };
    let name_length = if time.len() > 5 { 18 } else { 22 };

    let first = row![
        text(format::shorten(&name, name_length)).size(BODY).font(BOLD).width(Fill),
        text(time).size(SMALL).style(theme::muted),
    ];
    let mut second = row![
        container(
            text(format::shorten(&preview, if unread > 0 { 26 } else { 32 }))
                .size(DETAIL)
                .font(preview_font)
                .style(theme::muted)
                .wrapping(text::Wrapping::None)
        )
        .width(Fill)
        .clip(true)
    ]
    .spacing(8);
    if unread > 0 {
        let count = if unread > 99 { "99+".to_owned() } else { unread.to_string() };
        let badge = container(text(count).size(11).font(BOLD)).padding([2, 7]);
        second = second.push(badge.style(theme::badge));
    }

    let lines = column![first.align_y(Center), second.align_y(Center).height(Shrink)].spacing(3);
    let content =
        row![avatar(&name, peer.as_bytes()[0], 44.0, online), lines.width(Fill), space().width(0)];
    let selected = app.open.as_ref().is_some_and(|open| open.peer == peer);
    button(content.spacing(12).align_y(Center))
        .padding([9, 10])
        .width(Fill)
        .style(theme::choice(selected))
        .on_press(Message::Select(peer))
        .into()
}
