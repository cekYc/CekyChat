//! Dialogs on top of the chat.

use super::{
    BODY, BOLD, DETAIL, Icon, SMALL, TITLE, avatar, icon, icon_button, label, status, wide_label,
};
use crate::app::{App, Message};
use crate::format;
use crate::model::Standing;
use crate::store::Appearance;
use crate::theme;
use ceky_node::{Path, PeerAddress, PeerId};
use iced::widget::{
    button, center, column, container, mouse_area, opaque, row, scrollable, space, text, text_input,
};
use iced::{Center, Element, Fill, Font};
use std::net::SocketAddr;

pub const FIRST_INPUT: &str = "dialog-input";

#[derive(Debug, Clone)]
pub enum Dialog {
    AddFriend { address: String, alias: String },
    Details { peer: PeerId, alias: String, confirm_delete: bool },
    Settings { name: String, server: String },
}

/// Edits of the fields of the open dialog.
#[derive(Debug, Clone)]
pub enum Edit {
    Address(String),
    Alias(String),
    Name(String),
    Server(String),
    ConfirmDelete,
}

impl Dialog {
    pub fn edit(&mut self, edit: Edit) {
        match (self, edit) {
            (Self::AddFriend { address, .. }, Edit::Address(value)) => *address = value,
            (Self::AddFriend { alias, .. }, Edit::Alias(value)) => *alias = value,
            (Self::Details { alias, .. }, Edit::Alias(value)) => *alias = value,
            (Self::Details { confirm_delete, .. }, Edit::ConfirmDelete) => *confirm_delete = true,
            (Self::Settings { name, .. }, Edit::Name(value)) => *name = value,
            (Self::Settings { server, .. }, Edit::Server(value)) => *server = value,
            _ => {}
        }
    }
}

/// Parse an address as typed or pasted by the user.
pub fn parse_address(input: &str) -> Result<PeerAddress, &'static str> {
    // Mail programs like to break long lines.
    let compact: String = input.split_whitespace().collect();
    compact.parse().map_err(|_| "This is not a complete CekyChat address. Copy all of it.")
}

pub fn parse_server(input: &str) -> Result<SocketAddr, &'static str> {
    input.trim().parse().map_err(|_| "Enter an IP address and port, like 203.0.113.7:9741")
}

/// A dialog and the backdrop that covers the rest of the window.
pub fn view<'a>(app: &'a App, dialog: &'a Dialog) -> Element<'a, Message> {
    let (title, content) = match dialog {
        Dialog::AddFriend { address, alias } => ("Add a friend", add_friend(app, address, alias)),
        Dialog::Details { peer, alias, confirm_delete } => {
            ("Details", details(app, *peer, alias, *confirm_delete))
        }
        Dialog::Settings { name, server } => ("Settings", settings(app, name, server)),
    };
    let header = row![
        text(title).size(TITLE).font(BOLD).width(Fill),
        icon_button(Icon::Close, "Close (Esc)", Some(Message::CloseDialog)),
    ]
    .align_y(Center);
    let body = scrollable(container(content).padding([4, 24])).style(theme::scroll);
    let card = column![container(header).padding([0, 24]), body].spacing(12);
    let card = container(card).padding([18, 0]).width(480).style(theme::card);

    let backdrop = center(opaque(card)).padding(24).style(theme::backdrop);
    opaque(mouse_area(backdrop).on_press(Message::CloseDialog))
}

fn heading<'a>(content: &'a str) -> Element<'a, Message> {
    text(content).size(14).font(BOLD).into()
}

fn note<'a>(content: &'a str) -> Element<'a, Message> {
    text(content).size(DETAIL).line_height(1.45).style(theme::muted).into()
}

fn problem<'a>(content: &'a str) -> Element<'a, Message> {
    text(content).size(DETAIL).style(theme::danger).into()
}

fn input<'a>(
    placeholder: &'a str,
    value: &'a str,
    on_input: fn(String) -> Edit,
) -> text_input::TextInput<'a, Message> {
    text_input(placeholder, value)
        .on_input(move |value| Message::Edit(on_input(value)))
        .size(BODY)
        .padding(11)
        .style(theme::input)
}

/// A long code with a button to copy it.
fn code<'a>(value: &'a str, on_copy: Message) -> Element<'a, Message> {
    let value = text(value).size(SMALL).font(Font::MONOSPACE).wrapping(text::Wrapping::Glyph);
    let copy = button(icon(Icon::Copy, 16.0, |c| c.text)).padding(8).style(theme::ghost);
    let copy = super::with_tooltip(copy.on_press(on_copy), "Copy");
    let content = row![value.width(Fill), copy].spacing(8).align_y(Center);
    container(content).padding([8, 12]).style(theme::field).into()
}

fn own_address(app: &App) -> Element<'_, Message> {
    if app.network.address.is_empty() {
        return note("One moment…");
    }
    code(&app.network.address, Message::CopyAddress)
}

fn add_friend<'a>(app: &'a App, address: &'a str, alias: &'a str) -> Element<'a, Message> {
    let parsed = parse_address(address);
    let submit = parsed.is_ok().then_some(Message::SubmitFriend);
    column![
        heading("1. Send your address to your friend"),
        own_address(app),
        space().height(6),
        heading("2. Enter the address of your friend"),
        input("ceky:…", address, Edit::Address).id(FIRST_INPUT).on_submit_maybe(submit.clone()),
        match &parsed {
            Err(message) if !address.trim().is_empty() => problem(message),
            _ => note("One of you doing this is enough. The other one gets a request."),
        },
        input("Name (optional)", alias, Edit::Alias).on_submit_maybe(submit.clone()),
        space().height(4),
        wide_label("Add friend").style(theme::primary).on_press_maybe(submit),
    ]
    .spacing(10)
    .into()
}

fn details<'a>(
    app: &'a App,
    peer: PeerId,
    alias: &'a str,
    confirm_delete: bool,
) -> Element<'a, Message> {
    let Some(summary) = app.contacts.get(&peer) else { return space().into() };
    let contact = &summary.contact;
    let name = contact.name();
    let connection = match app.presence.get(&peer) {
        Some(Path::Direct { .. }) => "Directly connected",
        Some(Path::Relayed { .. }) => "Connected through a relay, which cannot read anything",
        None => "Offline",
    };
    let person = row![
        avatar(&name, peer.as_bytes()[0], 56.0, false),
        column![
            text(format::shorten(&name, 28)).size(18).font(BOLD),
            status(app.presence.contains_key(&peer), connection),
        ]
        .spacing(3),
    ];
    let changed = alias.trim() != contact.alias;
    let placeholder = if contact.nickname.is_empty() { "Name" } else { contact.nickname.as_str() };
    let rename = row![
        input(placeholder, alias, Edit::Alias)
            .id(FIRST_INPUT)
            .on_submit_maybe(changed.then_some(Message::Rename)),
        label("Save")
            .padding([11, 16])
            .style(theme::primary)
            .on_press_maybe(changed.then_some(Message::Rename)),
    ];
    let block = if contact.standing == Standing::Blocked {
        label("Unblock").style(theme::secondary).on_press(Message::Accept(peer))
    } else {
        label("Block").style(theme::dangerous).on_press(Message::Block(peer))
    };
    let delete: Element<'_, Message> = if confirm_delete {
        label("Really delete everything")
            .style(theme::dangerous)
            .on_press(Message::Delete(peer))
            .into()
    } else {
        label("Delete conversation")
            .style(theme::dangerous)
            .on_press(Message::Edit(Edit::ConfirmDelete))
            .into()
    };
    column![
        person.spacing(14).align_y(Center),
        space().height(6),
        heading("Your name for this person"),
        rename.spacing(8),
        space().height(6),
        heading("Peer ID"),
        code(app.open_peer_id(), Message::Copy(peer.to_string(), "Peer ID copied")),
        note("Compare it over another channel if you want to be sure who this is."),
        space().height(6),
        row![block, delete].spacing(10),
    ]
    .spacing(10)
    .into()
}

fn settings<'a>(app: &'a App, name: &'a str, server: &'a str) -> Element<'a, Message> {
    let name_changed = !name.trim().is_empty() && name.trim() != app.settings.name;
    let name_row = row![
        input("Your name", name, Edit::Name)
            .id(FIRST_INPUT)
            .on_submit_maybe(name_changed.then_some(Message::SaveName)),
        label("Save")
            .padding([11, 16])
            .style(theme::primary)
            .on_press_maybe(name_changed.then_some(Message::SaveName)),
    ];

    let appearances =
        [("System", Appearance::System), ("Light", Appearance::Light), ("Dark", Appearance::Dark)];
    let appearances = appearances.into_iter().map(|(title, appearance)| {
        wide_label(title)
            .padding(9)
            .style(theme::choice(app.settings.appearance == appearance))
            .on_press(Message::SetAppearance(appearance))
            .into()
    });

    let parsed = parse_server(server);
    let submit = parsed.is_ok().then_some(Message::AddServer);
    let mut servers = column![].spacing(6);
    for addr in &app.settings.servers {
        let connected = app.network.servers.contains(addr);
        let state = if connected { format!("{addr} · connected") } else { addr.to_string() };
        let remove = icon_button(Icon::Close, "Remove", Some(Message::RemoveServer(*addr)));
        let line = row![status(connected, state), space::horizontal(), remove].align_y(Center);
        servers = servers.push(line);
    }

    column![
        heading("Your name"),
        name_row.spacing(8),
        space().height(6),
        heading("Your address"),
        own_address(app),
        space().height(6),
        heading("Appearance"),
        container(row(appearances).spacing(4)).padding(4).style(theme::field),
        space().height(6),
        heading("Meeting points"),
        note(
            "Friends on the same network find each other by themselves. Over the internet you \
             both need the same meeting point: a computer with a public address that runs \
             ceky-node. It cannot read your messages."
        ),
        servers,
        row![
            input("203.0.113.7:9741", server, Edit::Server).on_submit_maybe(submit.clone()),
            label("Add").padding([11, 16]).style(theme::primary).on_press_maybe(submit),
        ]
        .spacing(8),
        match parsed {
            Err(message) if !server.trim().is_empty() => problem(message),
            _ => space().into(),
        },
    ]
    .spacing(10)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_may_be_pasted_with_line_breaks() {
        let id = "ab".repeat(32);
        let pasted = format!("  ceky:{}\n{}@10.0.0.1:9741 \n", &id[..40], &id[40..]);
        let address = parse_address(&pasted).unwrap();
        assert_eq!(address.peer_id.to_string(), id);
        assert_eq!(address.addrs.len(), 1);
        assert!(parse_address("ceky:abc").is_err());
    }
}
