//! State of the window and how it reacts to the user and the backend.

use crate::backend::{self, Command, Config, Network, Summary, Update};
use crate::model::{self, Contact, Content, MessageId, Order, Standing, now};
use crate::packet::{MAX_TEXT, clean_name};
use crate::store::{Appearance, Settings};
use crate::theme;
use crate::ui::dialog::{self, Dialog, Edit};
use crate::ui::{self, conversation, sidebar, welcome};
use ceky_node::{Path, PeerId};
use iced::futures::{SinkExt, Stream};
use iced::keyboard::{self, Key, key::Named};
use iced::theme::Mode;
use iced::widget::{column, container, operation, row, stack, text, text_editor};
use iced::{Center, Element, Event, Fill, Subscription, Task, Theme};
use iced::{clipboard, event, system, window};
use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc;

const TOAST_TIME: Duration = Duration::from_secs(4);

#[derive(Debug, Clone)]
pub enum Message {
    Backend(Update),

    WelcomeName(String),
    WelcomeDone,

    Search(String),
    Select(PeerId),
    LoadOlder,
    Compose(text_editor::Action),
    Send,
    Attach,
    SendFiles(Vec<PathBuf>),
    AcceptFile(MessageId),
    CancelFile(MessageId),
    ShowInFolder(PathBuf),

    Accept(PeerId),
    Block(PeerId),
    Delete(PeerId),

    AddFriend,
    OpenDetails(PeerId),
    OpenSettings,
    Edit(Edit),
    SubmitFriend,
    Rename,
    SaveName,
    SetAppearance(Appearance),
    AddServer,
    RemoveServer(SocketAddr),
    CloseDialog,

    Copy(String, &'static str),
    CopyAddress,
    ToastExpired(u64),
    SystemMode(Mode),
    Window(window::Event),
}

/// How far the app has come up.
pub enum Phase {
    Starting,
    Failed(String),
    Running { commands: mpsc::UnboundedSender<Command>, peer_id: PeerId },
}

/// The conversation on the right.
pub struct Conversation {
    pub peer: PeerId,
    peer_text: String,
    pub messages: BTreeMap<Order, model::Message>,
    pub loaded: bool,
    /// There are no older messages than the ones shown.
    pub complete: bool,
    pub draft: text_editor::Content,
}

struct Toast {
    id: u64,
    text: String,
}

pub struct App {
    phase: Phase,
    pub settings: Settings,
    pub network: Network,
    pub contacts: HashMap<PeerId, Summary>,
    pub presence: HashMap<PeerId, Path>,
    progress: HashMap<MessageId, (u64, u64)>,

    pub open: Option<Conversation>,
    /// Unsent texts of the other conversations.
    drafts: HashMap<PeerId, String>,
    pub search: String,
    welcome_name: String,
    dialog: Option<Dialog>,
    toast: Option<Toast>,
    toasts: u64,

    system_dark: bool,
    focused: bool,
    /// A file is being dragged over the window.
    dropping: bool,
}

impl App {
    pub fn new(config: Config) -> (Self, Task<Message>) {
        let app = Self {
            phase: Phase::Starting,
            settings: Settings::default(),
            network: Network::default(),
            contacts: HashMap::new(),
            presence: HashMap::new(),
            progress: HashMap::new(),
            open: None,
            drafts: HashMap::new(),
            search: String::new(),
            welcome_name: String::new(),
            dialog: None,
            toast: None,
            toasts: 0,
            system_dark: false,
            focused: true,
            dropping: false,
        };
        let tasks = [
            Task::run(updates(config), Message::Backend),
            system::theme().map(Message::SystemMode),
        ];
        (app, Task::batch(tasks))
    }

    pub fn title(&self) -> String {
        match self.contacts.values().map(|summary| summary.contact.unread).sum::<u32>() {
            0 => "CekyChat".into(),
            unread => format!("({unread}) CekyChat"),
        }
    }

    pub fn theme(&self) -> Theme {
        theme::theme(match self.settings.appearance {
            Appearance::System => self.system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        })
    }

    pub fn subscription(&self) -> Subscription<Message> {
        // Input fields swallow Escape to give up their focus, so listen to all
        // events and not just the ones left over by widgets.
        let escape = event::listen_with(|event, _, _| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape), ..
            }) => Some(Message::CloseDialog),
            _ => None,
        });
        Subscription::batch([
            escape,
            system::theme_changes().map(Message::SystemMode),
            window::events().map(|(_, event)| Message::Window(event)),
        ])
    }

    // ------------------------------------------------- used by the views

    pub fn today(&self) -> chrono::NaiveDate {
        crate::format::date(now())
    }

    pub fn avatar_seed(&self) -> u8 {
        match &self.phase {
            Phase::Running { peer_id, .. } => peer_id.as_bytes()[0],
            _ => 0,
        }
    }

    pub fn progress_of(&self, id: MessageId) -> Option<(u64, u64)> {
        self.progress.get(&id).copied()
    }

    /// Peer id of the open conversation as text.
    pub fn open_peer_id(&self) -> &str {
        self.open.as_ref().map_or("", |open| &open.peer_text)
    }

    /// Contacts matching the search, the most recently active first.
    pub fn visible_contacts(&self) -> Vec<&Summary> {
        let needle = self.search.trim().to_lowercase();
        let matches = |contact: &Contact| {
            [&contact.alias, &contact.nickname].iter().any(|n| n.to_lowercase().contains(&needle))
                || contact.peer.to_string().starts_with(&needle)
        };
        let mut contacts: Vec<_> =
            self.contacts.values().filter(|summary| matches(&summary.contact)).collect();
        contacts.sort_by_key(|summary| {
            let last = summary.last.as_ref().map_or(summary.contact.added_at, |(time, _)| *time);
            (std::cmp::Reverse(last), summary.contact.peer)
        });
        contacts
    }

    // -------------------------------------------------------------- update

    fn command(&self, command: Command) {
        if let Phase::Running { commands, .. } = &self.phase {
            let _ = commands.send(command);
        }
    }

    fn show_toast(&mut self, text: impl Into<String>) -> Task<Message> {
        self.toasts += 1;
        let id = self.toasts;
        self.toast = Some(Toast { id, text: text.into() });
        Task::perform(tokio::time::sleep(TOAST_TIME), move |()| Message::ToastExpired(id))
    }

    fn open_dialog(&mut self, dialog: Dialog) -> Task<Message> {
        self.dialog = Some(dialog);
        operation::focus(dialog::FIRST_INPUT)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Backend(update) => return self.on_backend(update),

            Message::WelcomeName(name) => self.welcome_name = name,
            Message::WelcomeDone => {
                let name = clean_name(&self.welcome_name);
                if !name.is_empty() {
                    self.command(Command::SetName(name));
                }
            }

            Message::Search(search) => self.search = search,
            Message::Select(peer) => return self.select(peer),
            Message::LoadOlder => {
                if let Some(open) = &self.open
                    && let Some((&before, _)) = open.messages.first_key_value()
                {
                    self.command(Command::Load { peer: open.peer, before });
                }
            }
            Message::Compose(action) => {
                if let Some(open) = &mut self.open {
                    open.draft.perform(action);
                }
            }
            Message::Send => return self.send(),
            Message::Attach => {
                return Task::perform(choose_files(), Message::SendFiles);
            }
            Message::SendFiles(paths) => {
                if let Some(open) = &self.open {
                    for path in paths {
                        self.command(Command::SendFile { peer: open.peer, path });
                    }
                }
            }
            Message::AcceptFile(id) => {
                if let Some(open) = &self.open {
                    self.command(Command::AcceptFile { peer: open.peer, id });
                }
            }
            Message::CancelFile(id) => {
                if let Some(open) = &self.open {
                    self.command(Command::CancelFile { peer: open.peer, id });
                }
            }
            Message::ShowInFolder(path) => {
                // Opens the folder and never the file, which came from someone else.
                if let Some(folder) = path.parent()
                    && let Err(e) = open::that_detached(folder)
                {
                    return self.show_toast(format!("Cannot open {}: {e}", folder.display()));
                }
            }

            Message::Accept(peer) => self.command(Command::Accept(peer)),
            Message::Block(peer) => {
                self.dialog = None;
                self.command(Command::Block(peer));
            }
            Message::Delete(peer) => {
                self.dialog = None;
                self.command(Command::Delete(peer));
            }

            Message::AddFriend => {
                let dialog = Dialog::AddFriend { address: String::new(), alias: String::new() };
                return self.open_dialog(dialog);
            }
            Message::OpenDetails(peer) => {
                if let Some(summary) = self.contacts.get(&peer) {
                    let alias = summary.contact.alias.clone();
                    let dialog = Dialog::Details { peer, alias, confirm_delete: false };
                    return self.open_dialog(dialog);
                }
            }
            Message::OpenSettings => {
                let name = self.settings.name.clone();
                return self.open_dialog(Dialog::Settings { name, server: String::new() });
            }
            Message::Edit(edit) => {
                if let Some(dialog) = &mut self.dialog {
                    dialog.edit(edit);
                }
            }
            Message::SubmitFriend => return self.submit_friend(),
            Message::Rename => {
                if let Some(Dialog::Details { peer, alias, .. }) = self.dialog.take() {
                    self.command(Command::Rename { peer, alias });
                }
            }
            Message::SaveName => {
                if let Some(Dialog::Settings { name, .. }) = &self.dialog {
                    self.command(Command::SetName(name.clone()));
                    return self.show_toast("Name saved");
                }
            }
            Message::SetAppearance(appearance) => {
                self.settings.appearance = appearance;
                self.command(Command::SetAppearance(appearance));
            }
            Message::AddServer => {
                if let Some(Dialog::Settings { server, .. }) = &mut self.dialog
                    && let Ok(addr) = dialog::parse_server(server)
                {
                    server.clear();
                    self.command(Command::AddServer(addr));
                }
            }
            Message::RemoveServer(addr) => self.command(Command::RemoveServer(addr)),
            Message::CloseDialog => {
                if self.dialog.take().is_some() && self.open.is_some() {
                    return operation::focus(conversation::COMPOSER);
                }
            }

            Message::Copy(content, confirmation) => {
                return Task::batch([clipboard::write(content), self.show_toast(confirmation)]);
            }
            Message::CopyAddress => {
                if !self.network.address.is_empty() {
                    let address = self.network.address.clone();
                    let toast = self.show_toast("Address copied. Send it to a friend.");
                    return Task::batch([clipboard::write(address), toast]);
                }
            }
            Message::ToastExpired(id) => {
                self.toast.take_if(|toast| toast.id == id);
            }
            Message::SystemMode(mode) => self.system_dark = mode == Mode::Dark,
            Message::Window(event) => return self.on_window(event),
        }
        Task::none()
    }

    fn on_window(&mut self, event: window::Event) -> Task<Message> {
        match event {
            window::Event::Focused => {
                self.focused = true;
                self.mark_read();
            }
            window::Event::Unfocused => self.focused = false,
            window::Event::FileHovered(_) => self.dropping = self.open.is_some(),
            window::Event::FilesHoveredLeft => self.dropping = false,
            window::Event::FileDropped(path) => {
                self.dropping = false;
                return self.update(Message::SendFiles(vec![path]));
            }
            _ => {}
        }
        Task::none()
    }

    fn select(&mut self, peer: PeerId) -> Task<Message> {
        self.dialog = None;
        if self.open.as_ref().is_some_and(|open| open.peer == peer) {
            return operation::focus(conversation::COMPOSER);
        }
        self.close_conversation();
        let draft = self.drafts.remove(&peer).unwrap_or_default();
        self.open = Some(Conversation {
            peer,
            peer_text: peer.to_string(),
            messages: BTreeMap::new(),
            loaded: false,
            complete: false,
            draft: text_editor::Content::with_text(&draft),
        });
        self.command(Command::Load { peer, before: Order::MAX });
        self.mark_read();
        operation::focus(conversation::COMPOSER)
    }

    /// Close the open conversation and keep what was typed.
    fn close_conversation(&mut self) {
        if let Some(open) = self.open.take() {
            let draft = open.draft.text();
            if !draft.trim().is_empty() {
                self.drafts.insert(open.peer, draft);
            }
        }
    }

    /// The user is looking at the open conversation.
    fn mark_read(&self) {
        if let Some(open) = &self.open
            && self.focused
        {
            self.command(Command::MarkRead(open.peer));
        }
    }

    fn send(&mut self) -> Task<Message> {
        let Some(open) = &mut self.open else { return Task::none() };
        let text = open.draft.text().trim().to_owned();
        if text.is_empty() {
            return Task::none();
        }
        if text.len() > MAX_TEXT {
            return self.show_toast("This message is too long. Send it as a file instead.");
        }
        let peer = open.peer;
        open.draft = text_editor::Content::new();
        self.command(Command::SendText { peer, text });
        operation::snap_to_end(conversation::HISTORY)
    }

    fn submit_friend(&mut self) -> Task<Message> {
        let Some(Dialog::AddFriend { address, alias }) = &self.dialog else { return Task::none() };
        let Ok(address) = dialog::parse_address(address) else { return Task::none() };
        let (peer, alias) = (address.peer_id, alias.clone());
        self.dialog = None;
        self.command(Command::AddContact { address, alias });
        match &self.phase {
            // The backend explains that this is the user's own address.
            Phase::Running { peer_id, .. } if *peer_id == peer => Task::none(),
            _ => self.select(peer),
        }
    }

    fn on_backend(&mut self, update: Update) -> Task<Message> {
        match update {
            Update::Ready { commands, peer_id, settings, contacts } => {
                self.phase = Phase::Running { commands, peer_id };
                self.settings = settings;
                self.contacts = contacts.into_iter().map(|s| (s.contact.peer, s)).collect();
                if self.settings.name.is_empty() {
                    return operation::focus(welcome::NAME_INPUT);
                }
            }
            Update::Failed(reason) => self.phase = Phase::Failed(reason),
            Update::Network(network) => self.network = network,
            Update::Settings(settings) => self.settings = settings,
            Update::Contact(summary) => {
                let peer = summary.contact.peer;
                let is_friend = summary.contact.standing == Standing::Friend;
                let before = self.contacts.insert(peer, summary);
                let was_friend = before.is_some_and(|s| s.contact.standing == Standing::Friend);
                // The composer has just appeared, so the user can go on typing.
                let is_open = self.open.as_ref().is_some_and(|open| open.peer == peer);
                if is_open && is_friend && !was_friend && self.dialog.is_none() {
                    return operation::focus(conversation::COMPOSER);
                }
            }
            Update::ContactDeleted(peer) => {
                self.contacts.remove(&peer);
                self.drafts.remove(&peer);
                self.open.take_if(|open| open.peer == peer);
            }
            Update::Presence { peer, path } => {
                match path {
                    Some(path) => self.presence.insert(peer, path),
                    None => self.presence.remove(&peer),
                };
            }
            Update::Page { peer, messages, complete } => {
                if let Some(open) = self.open.as_mut().filter(|open| open.peer == peer) {
                    open.messages.extend(messages);
                    open.complete = complete;
                    open.loaded = true;
                }
            }
            Update::Message { peer, order, message } => {
                return self.on_message(peer, order, message);
            }
            Update::Progress { id, done, total } => {
                self.progress.insert(id, (done, total));
            }
            Update::Notice(text) => return self.show_toast(text),
        }
        Task::none()
    }

    fn on_message(&mut self, peer: PeerId, order: Order, message: model::Message) -> Task<Message> {
        if let Content::File { state, .. } = &message.content
            && !matches!(state, model::FileState::Transferring)
        {
            self.progress.remove(&message.id);
        }
        let from_other = !message.from_me;
        let open = self.open.as_mut().filter(|open| open.peer == peer && open.loaded);
        let is_new = match open {
            Some(open) => {
                let is_new = open.messages.insert(order, message).is_none();
                if is_new && from_other {
                    self.mark_read();
                }
                is_new
            }
            None => true,
        };
        if is_new && from_other && !self.focused {
            return window::latest().and_then(|id| {
                window::request_user_attention(id, Some(window::UserAttention::Informational))
            });
        }
        Task::none()
    }

    // ---------------------------------------------------------------- view

    pub fn view(&self) -> Element<'_, Message> {
        match &self.phase {
            Phase::Starting => return welcome::starting(),
            Phase::Failed(reason) => return welcome::failed(reason),
            Phase::Running { .. } if self.settings.name.is_empty() => {
                return welcome::first_start(&self.welcome_name);
            }
            Phase::Running { .. } => {}
        }

        let open = self
            .open
            .as_ref()
            .and_then(|open| Some((open, &self.contacts.get(&open.peer)?.contact)));
        let main = match open {
            Some((open, contact)) => {
                let online = self.presence.contains_key(&contact.peer);
                let hint = self.dropping.then(|| conversation::drop_hint(online));
                stack![conversation::view(self, open, contact), hint].into()
            }
            None => conversation::nothing_open(self),
        };
        let base = row![sidebar::view(self), ui::vertical_line(), container(main).width(Fill)];
        // Always a stack, so that scroll positions and focus survive when a
        // dialog comes and goes.
        let dialog = self.dialog.as_ref().map(|dialog| dialog::view(self, dialog));
        let toast = self.toast.as_ref().map(|toast| {
            let toast = container(text(&toast.text).size(14)).padding([11, 18]).style(theme::toast);
            let layer = column![iced::widget::space::vertical(), toast].align_x(Center);
            container(layer).center_x(Fill).padding(28)
        });
        stack![base, dialog, toast].into()
    }
}

/// Run the backend in the background and stream its updates.
fn updates(config: Config) -> impl Stream<Item = Update> {
    iced::stream::channel(64, async move |mut output| {
        let (updates, mut inbox) = mpsc::unbounded_channel();
        tokio::spawn(backend::run(config, updates));
        while let Some(update) = inbox.recv().await {
            if output.send(update).await.is_err() {
                break;
            }
        }
    })
}

async fn choose_files() -> Vec<PathBuf> {
    let files = rfd::AsyncFileDialog::new().set_title("Send files").pick_files().await;
    files.unwrap_or_default().iter().map(|file| file.path().to_owned()).collect()
}

#[cfg(test)]
mod tests;
