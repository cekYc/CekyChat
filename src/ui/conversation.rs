//! The open conversation.

use super::{
    ACCENT, BODY, BOLD, DANGER, DETAIL, Icon, MUTED, SMALL, TITLE, WHITE, avatar, horizontal_line,
    icon, icon_button, label, status,
};
use crate::app::{App, Conversation, Message};
use crate::format;
use crate::model::{self, Contact, Content, FileState, Standing};
use crate::theme;
use ceky_node::Path;
use iced::keyboard::{Key, key::Named};
use iced::widget::{
    button, center, column, container, hover, progress_bar, row, scrollable, space, text,
    text_editor,
};
use iced::{Center, Element, Fill, Shrink};

pub const COMPOSER: &str = "composer";
pub const HISTORY: &str = "history";

/// Lines longer than this are hard to read.
const MAX_BUBBLE: f32 = 520.0;
const MAX_COLUMN: f32 = 860.0;

/// Messages closer together than this are shown as one group.
const GROUP_GAP: model::Timestamp = 5 * 60 * 1000;

/// Shown while no conversation is open.
pub fn nothing_open(app: &App) -> Element<'_, Message> {
    let has_contacts = !app.contacts.is_empty();
    let hint = if has_contacts {
        "Choose a conversation on the left, or add another friend."
    } else {
        "Exchange addresses with a friend and start chatting."
    };
    let content = column![
        icon(Icon::Chat, 48.0, ACCENT),
        text(format!("Hello, {}", app.settings.name)).size(TITLE).font(BOLD),
        text(hint).size(BODY).style(theme::muted).align_x(Center),
        row![
            label("Add a friend").style(theme::primary).on_press(Message::AddFriend),
            label("Copy my address").style(theme::secondary).on_press(Message::CopyAddress),
        ]
        .spacing(10),
    ];
    center(content.spacing(14).align_x(Center)).padding(24).into()
}

pub fn view<'a>(
    app: &'a App,
    open: &'a Conversation,
    contact: &'a Contact,
) -> Element<'a, Message> {
    column![
        header(app, contact),
        horizontal_line(),
        history(app, open, contact),
        match contact.standing {
            Standing::Friend => composer(app, open, contact),
            Standing::Request => decision(contact),
            Standing::Blocked => blocked(contact),
        },
    ]
    .into()
}

fn header<'a>(app: &'a App, contact: &'a Contact) -> Element<'a, Message> {
    let path = app.presence.get(&contact.peer);
    let state = match path {
        Some(Path::Direct { .. }) => "Online",
        Some(Path::Relayed { .. }) => "Online, connected through a relay",
        None if contact.standing == Standing::Friend => {
            "Offline. Messages are delivered when both of you are online"
        }
        None => "Offline",
    };
    let name = contact.name();
    let title = text(format::shorten(&name, 40)).size(16).font(BOLD);
    container(
        row![
            avatar(&name, contact.peer.as_bytes()[0], 40.0, false),
            column![title, status(path.is_some(), state)].spacing(2).width(Fill).clip(true),
            icon_button(Icon::Info, "Details", Some(Message::OpenDetails(contact.peer))),
        ]
        .spacing(12)
        .align_y(Center),
    )
    .padding([14, 20])
    .into()
}

fn history<'a>(app: &'a App, open: &'a Conversation, contact: &'a Contact) -> Element<'a, Message> {
    if open.loaded && open.messages.is_empty() {
        let hint = column![
            icon(Icon::Secure, 36.0, ACCENT),
            text(format!("This is the start of your conversation with {}", contact.name()))
                .size(BODY)
                .font(BOLD)
                .align_x(Center),
            text("Only the two of you can read it.").size(DETAIL).style(theme::muted),
        ];
        return center(hint.spacing(10).align_x(Center)).padding(24).into();
    }

    let mut list = column![].spacing(2).padding([16, 20]);
    if open.loaded && !open.complete {
        let button = label("Show earlier messages").style(theme::secondary);
        list = list.push(container(button.on_press(Message::LoadOlder)).center_x(Fill).padding(8));
    }

    let messages: Vec<_> = open.messages.values().collect();
    let belong_together = |a: &model::Message, b: &model::Message| {
        a.from_me == b.from_me
            && (b.sent_at - a.sent_at).abs() < GROUP_GAP
            && format::date(a.sent_at) == format::date(b.sent_at)
    };
    for (i, message) in messages.iter().enumerate() {
        let previous = i.checked_sub(1).map(|i| messages[i]);
        let next = messages.get(i + 1);
        let day = format::date(message.sent_at);
        if previous.is_none_or(|previous| format::date(previous.sent_at) != day) {
            let day = text(format::day(day, app.today())).size(SMALL).style(theme::muted);
            let pill = container(day).padding([4, 12]).style(theme::pill);
            list = list.push(container(pill).center_x(Fill).padding([12, 0]));
        }
        let joins_previous = previous.is_some_and(|previous| belong_together(previous, message));
        let joins_next = next.is_some_and(|next| belong_together(message, next));
        if !joins_previous {
            list = list.push(space().height(6));
        }

        let content = match &message.content {
            Content::Text(body) => text_message(message, body),
            Content::File { name, size, state } => file_message(app, message, name, *size, state),
        };
        let bubble = container(content)
            .padding([9, 14])
            .max_width(MAX_BUBBLE)
            .style(theme::bubble(message.from_me, joins_previous, joins_next));
        let line = container(bubble).width(Fill);
        list = list.push(if message.from_me { line.align_right(Fill) } else { line });
    }

    scrollable(container(list.max_width(MAX_COLUMN)).center_x(Fill))
        .id(HISTORY)
        .anchor_bottom()
        .height(Fill)
        .style(theme::scroll)
        .into()
}

/// Time and delivery state in the corner of a message.
fn footer<'a>(message: &model::Message) -> Element<'a, Message> {
    let clock = text(format::clock(message.sent_at)).size(11);
    if !message.from_me {
        return clock.style(theme::muted).into();
    }
    let clock = clock.style(theme::on_accent_muted);
    if !matches!(message.content, Content::Text(_)) {
        return clock.into();
    }
    let state = if message.delivered { Icon::Delivered } else { Icon::Pending };
    row![clock, icon(state, 13.0, |c| c.on_accent_muted)].spacing(4).align_y(Center).into()
}

fn text_message<'a>(message: &'a model::Message, body: &'a str) -> Element<'a, Message> {
    let content = column![text(body).size(BODY).line_height(1.4), footer(message)]
        .spacing(2)
        .align_x(iced::Right);
    let copy = button(icon(Icon::Copy, 14.0, |c| c.text))
        .padding(6)
        .style(theme::secondary)
        .on_press(Message::Copy(body.to_owned(), "Message copied"));
    hover(content, container(copy).align_right(Fill))
}

fn file_message<'a>(
    app: &'a App,
    message: &'a model::Message,
    name: &'a str,
    size: u64,
    state: &'a FileState,
) -> Element<'a, Message> {
    let mine = message.from_me;
    let (tint, detail_style): (theme::Tint, fn(&iced::Theme) -> text::Style) =
        if mine { (WHITE, theme::on_accent_muted) } else { (ACCENT, theme::muted) };
    let progress = app.progress_of(message.id);

    let detail = match (state, progress) {
        (FileState::Offered, _) if mine => {
            format!("{} · waiting for an answer", format::size(size))
        }
        (FileState::Transferring, Some((done, total))) => {
            format!("{} of {}", format::size(done), format::size(total))
        }
        (FileState::Failed { reason }, _) => format!("{} · {reason}", format::size(size)),
        _ => format::size(size),
    };
    let title = row![
        icon(Icon::File, 28.0, tint),
        column![
            text(format::shorten_file_name(name, 34)).size(BODY).font(BOLD),
            text(detail).size(DETAIL).style(detail_style),
        ]
        .spacing(2),
    ]
    .spacing(12)
    .align_y(Center);

    let mut content = column![title].spacing(10).width(320);
    if let (FileState::Transferring, Some((done, total))) = (state, progress) {
        let bar = progress_bar(0.0..=1.0, done as f32 / total.max(1) as f32);
        content = content.push(bar.girth(6).style(theme::progress(mine)));
    }

    let id = message.id;
    let quiet = if mine { theme::on_accent } else { theme::on_surface };
    let actions = match state {
        FileState::Offered if !mine => Some(row![
            label("Save").style(theme::primary).on_press(Message::AcceptFile(id)),
            label("Decline").style(quiet).on_press(Message::CancelFile(id)),
        ]),
        FileState::Offered | FileState::Transferring => {
            Some(row![label("Cancel").style(quiet).on_press(Message::CancelFile(id))])
        }
        FileState::Done { path } if !mine => Some(row![
            label("Show in folder").style(quiet).on_press(Message::ShowInFolder(path.clone()))
        ]),
        _ => None,
    };
    let bottom = row![actions.map(|a| a.spacing(8)), space::horizontal(), footer(message)];
    content.push(bottom.align_y(iced::Bottom)).into()
}

fn composer<'a>(
    app: &'a App,
    open: &'a Conversation,
    contact: &'a Contact,
) -> Element<'a, Message> {
    let online = app.presence.contains_key(&contact.peer);
    let ready = !open.draft.text().trim().is_empty();
    let attach_label =
        if online { "Send a file" } else { "Files can be sent while your friend is online" };
    let editor = text_editor(&open.draft)
        .id(COMPOSER)
        .placeholder("Write a message")
        .on_action(Message::Compose)
        .key_binding(|press| {
            let focused = matches!(press.status, text_editor::Status::Focused { .. });
            match press.key {
                Key::Named(Named::Enter) if focused && !press.modifiers.shift() => {
                    Some(text_editor::Binding::Custom(Message::Send))
                }
                _ => text_editor::Binding::from_key_press(press),
            }
        })
        .size(BODY)
        .line_height(1.4)
        .padding([9, 4])
        .height(Shrink)
        .max_height(160)
        .style(theme::composer);
    let send =
        button(container(icon(Icon::Send, 18.0, if ready { WHITE } else { MUTED })).center(Fill))
            .width(40)
            .height(40)
            .padding(0)
            .style(theme::primary)
            .on_press_maybe(ready.then_some(Message::Send));
    let bar = row![
        icon_button(Icon::Attach, attach_label, online.then_some(Message::Attach)),
        editor,
        super::with_tooltip(send, "Send (Enter)"),
    ]
    .spacing(8)
    .align_y(iced::Bottom);
    let bar = container(bar).padding(6).max_width(MAX_COLUMN - 40.0).style(theme::field);
    container(bar).center_x(Fill).padding([12, 20]).into()
}

/// Takes the place of the composer until a stranger has been accepted.
fn decision(contact: &Contact) -> Element<'_, Message> {
    let peer = contact.peer;
    question(
        format!("{} wants to chat with you", contact.name()),
        "They will not know whether you have seen this until you accept.",
        row![
            label("Accept").style(theme::primary).on_press(Message::Accept(peer)),
            label("Delete").style(theme::secondary).on_press(Message::Delete(peer)),
            label("Block").style(theme::dangerous).on_press(Message::Block(peer)),
        ],
    )
}

fn blocked(contact: &Contact) -> Element<'_, Message> {
    let peer = contact.peer;
    question(
        format!("You have blocked {}", contact.name()),
        "Nothing they send will reach you.",
        row![
            label("Unblock").style(theme::secondary).on_press(Message::Accept(peer)),
            label("Delete").style(theme::dangerous).on_press(Message::Delete(peer)),
        ],
    )
}

fn question<'a>(
    title: String,
    detail: &'a str,
    answers: iced::widget::Row<'a, Message>,
) -> Element<'a, Message> {
    let content = column![
        text(title).size(BODY).font(BOLD).align_x(Center),
        text(detail).size(DETAIL).style(theme::muted).align_x(Center),
        answers.spacing(10),
    ];
    let content = container(content.spacing(10).align_x(Center)).padding(20).center_x(Fill);
    column![horizontal_line(), content].into()
}

/// Covers the conversation while a file is dragged over the window.
pub fn drop_hint<'a>(online: bool) -> Element<'a, Message> {
    let (which, tint, hint) = if online {
        (Icon::Attach, ACCENT, "Drop the file to send it")
    } else {
        (Icon::Alert, DANGER, "Files can only be sent while your friend is online")
    };
    let content = column![icon(which, 36.0, tint), text(hint).size(BODY).font(BOLD)];
    container(center(content.spacing(10).align_x(Center)).style(theme::drop_hint))
        .padding(16)
        .into()
}
