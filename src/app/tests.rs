//! Uses the window like a person would: by looking for texts, clicking and
//! typing.

use super::*;
use crate::model::FileState;
use iced_test::simulator::{Simulator, simulator};

const ME: PeerId = PeerId::from_bytes([0; 32]);
const AYSE: PeerId = PeerId::from_bytes([1; 32]);
const BURAK: PeerId = PeerId::from_bytes([2; 32]);

struct Window {
    app: App,
    commands: mpsc::UnboundedReceiver<Command>,
}

impl Window {
    fn open(contacts: Vec<Contact>) -> Self {
        let config = Config {
            data_dir: "".into(),
            download_dir: "".into(),
            listen: None,
            detect_nat: false,
        };
        let (mut app, _) = App::new(config);
        let (commands_tx, commands) = mpsc::unbounded_channel();
        let _ = app.update(Message::Backend(Update::Ready {
            commands: commands_tx,
            peer_id: ME,
            settings: Settings { name: "Eray Çiçek".into(), ..Settings::default() },
            contacts: contacts.into_iter().map(|contact| Summary { contact, last: None }).collect(),
        }));
        Self { app, commands }
    }

    /// Do something in the window and let the app process it.
    fn act(&mut self, action: impl FnOnce(&mut Simulator<'_, Message>)) {
        let mut ui = simulator(self.app.view());
        action(&mut ui);
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = self.app.update(message);
        }
    }

    fn click(&mut self, label: &str) {
        self.act(|ui| {
            ui.click(label).unwrap_or_else(|_| panic!("{label:?} cannot be clicked"));
        });
    }

    /// Focus the field showing `placeholder` and type.
    fn fill(&mut self, placeholder: &str, value: &str) {
        self.act(|ui| {
            ui.click(placeholder).unwrap_or_else(|_| panic!("{placeholder:?} not found"));
            ui.typewrite(value);
        });
    }

    fn shows(&self, label: &str) -> bool {
        simulator(self.app.view()).find(label).is_ok()
    }

    fn backend(&mut self, update: Update) {
        let _ = self.app.update(Message::Backend(update));
    }

    fn sent(&mut self) -> Vec<Command> {
        std::iter::from_fn(|| self.commands.try_recv().ok()).collect()
    }

    /// Open the conversation with someone, showing the given messages.
    fn conversation(&mut self, peer: PeerId, messages: Vec<model::Message>) {
        let _ = self.app.update(Message::Select(peer));
        let messages = (0..).zip(messages).collect();
        self.backend(Update::Page { peer, messages, complete: true });
    }

    /// Save pictures of the window for a person to look at.
    /// Does nothing unless `CEKYCHAT_PICTURES` names a directory.
    fn picture(&mut self, name: &str) {
        let Some(dir) = std::env::var_os("CEKYCHAT_PICTURES") else { return };
        for appearance in [Appearance::Light, Appearance::Dark] {
            self.app.settings.appearance = appearance;
            let theme = self.app.theme();
            let settings = iced::Settings {
                fonts: ui::FONT_FILES.map(Into::into).to_vec(),
                default_font: ui::FONT,
                default_text_size: ui::BODY.into(),
                ..iced::Settings::default()
            };
            let mut ui =
                Simulator::with_size(settings, iced::Size::new(1080.0, 720.0), self.app.view());
            let picture = ui.snapshot(&theme).unwrap();
            let path = std::path::Path::new(&dir).join(format!("{name}-{appearance:?}.png"));
            picture.matches_image(path).unwrap();
        }
    }
}

fn composer() -> iced::widget::Id {
    conversation::COMPOSER.into()
}

fn person(peer: PeerId, name: &str, standing: Standing) -> Contact {
    Contact { nickname: name.into(), ..Contact::new(peer, standing) }
}

fn message(from_me: bool, minutes_ago: i64, content: Content) -> model::Message {
    let sent_at = now() - minutes_ago * 60_000;
    model::Message { id: rand::random(), from_me, sent_at, delivered: true, content }
}

fn text(from_me: bool, minutes_ago: i64, text: &str) -> model::Message {
    message(from_me, minutes_ago, Content::Text(text.into()))
}

fn file(from_me: bool, name: &str, state: FileState) -> model::Message {
    message(from_me, 1, Content::File { name: name.into(), size: 48_300_000, state })
}

#[test]
fn first_start_asks_for_a_name() {
    let mut window = Window::open(vec![]);
    window.app.settings.name.clear();
    window.picture("welcome");
    window.click("Start chatting");
    assert!(window.sent().is_empty(), "a name is required");
    window.fill("Your name", "  Eray ");
    window.click("Start chatting");
    assert!(matches!(&window.sent()[..], [Command::SetName(name)] if name == "Eray"));
}

#[test]
fn startup_problems_are_shown() {
    let mut window = Window::open(vec![]);
    window.backend(Update::Failed("CekyChat is already running with this data".into()));
    assert!(window.shows("CekyChat is already running with this data"));
    window.picture("failed");
}

#[test]
fn adding_a_friend() {
    let mut window = Window::open(vec![]);
    let network = Network { address: format!("ceky:{ME}@192.168.1.20:9741"), ..Network::default() };
    window.backend(Update::Network(network));
    window.click("Add a friend");
    window.fill("ceky:…", "ceky:1234");
    assert!(window.shows("This is not a complete CekyChat address. Copy all of it."));
    window.picture("add-friend");
    window.click("Add friend");
    assert!(window.sent().is_empty(), "an incomplete address must not be accepted");

    let _ = window.app.update(Message::CloseDialog);
    window.click("Add a friend");
    window.fill("ceky:…", &format!("ceky:{AYSE}@10.0.0.7:9741"));
    window.fill("Name (optional)", "Ayşe");
    window.click("Add friend");
    let sent = window.sent();
    assert!(matches!(&sent[0], Command::AddContact { address, alias }
        if address.peer_id == AYSE && address.addrs.len() == 1 && alias == "Ayşe"));
    assert_eq!(window.app.open.as_ref().unwrap().peer, AYSE, "the conversation opens");
}

#[test]
fn writing_a_message() {
    let mut window = Window::open(vec![person(AYSE, "Ayşe", Standing::Friend)]);
    window.conversation(AYSE, vec![]);
    window.sent();
    window.act(|ui| {
        ui.click(composer()).unwrap();
        ui.typewrite("Merhaba!");
        ui.tap_key(Named::Enter);
    });
    let sent = window.sent();
    assert!(
        matches!(&sent[..], [Command::SendText { peer: AYSE, text }] if text == "Merhaba!"),
        "{sent:?}"
    );
    assert!(window.app.open.as_ref().unwrap().draft.text().trim().is_empty());

    // Nothing but spaces is not a message.
    window.act(|ui| {
        ui.click(composer()).unwrap();
        ui.typewrite("  ");
        ui.tap_key(Named::Enter);
    });
    assert!(window.sent().is_empty());
}

#[test]
fn drafts_stay_with_their_conversation() {
    let contacts =
        [(AYSE, "Ayşe"), (BURAK, "Burak")].map(|(id, name)| person(id, name, Standing::Friend));
    let mut window = Window::open(contacts.into());
    window.click("Ayşe");
    window.act(|ui| {
        ui.click(composer()).unwrap();
        ui.typewrite("yarım kalan");
    });
    window.click("Burak");
    assert_eq!(window.app.open.as_ref().unwrap().draft.text().trim(), "");
    window.click("Ayşe");
    assert_eq!(window.app.open.as_ref().unwrap().draft.text().trim(), "yarım kalan");
}

#[test]
fn strangers_have_to_be_accepted() {
    let mut window = Window::open(vec![
        person(AYSE, "Ayşe Yılmaz", Standing::Request),
        person(BURAK, "Burak Demir", Standing::Friend),
    ]);
    window.conversation(AYSE, vec![text(false, 2, "Merhaba, ben okuldan Ayşe. Hatırladın mı?")]);
    assert!(window.shows("Requests"));
    assert!(simulator(window.app.view()).find(composer()).is_err(), "no answer before that");
    window.picture("request");
    window.sent();
    window.click("Accept");
    assert!(matches!(window.sent()[..], [Command::Accept(AYSE)]));

    let contact = person(AYSE, "Ayşe Yılmaz", Standing::Friend);
    let accepted = Update::Contact(Summary { contact, last: None });
    let next = window.app.update(Message::Backend(accepted.clone()));
    assert_eq!(next.units(), 1, "the composer gets the focus");
    let next = window.app.update(Message::Backend(accepted));
    assert_eq!(next.units(), 0, "but later changes do not steal it");
}

#[test]
fn reading_clears_the_unread_count_only_while_looking() {
    let mut window = Window::open(vec![person(AYSE, "Ayşe", Standing::Friend)]);
    window.conversation(AYSE, vec![]);
    window.sent();
    let _ = window.app.update(Message::Window(window::Event::Unfocused));
    let message = text(false, 0, "orada mısın?");
    window.backend(Update::Message { peer: AYSE, order: 0, message });
    assert!(window.sent().is_empty(), "the window is in the background");
    let _ = window.app.update(Message::Window(window::Event::Focused));
    assert!(matches!(window.sent()[..], [Command::MarkRead(AYSE)]));

    let mut contact = person(AYSE, "Ayşe", Standing::Friend);
    contact.unread = 3;
    window.backend(Update::Contact(Summary { contact, last: Some((now(), "selam".into())) }));
    assert_eq!(window.app.title(), "(3) CekyChat");
}

#[test]
fn files_in_every_state() {
    let mut window = Window::open(vec![person(AYSE, "Ayşe Yılmaz", Standing::Friend)]);
    let addr = "192.168.1.7:9741".parse().unwrap();
    window.backend(Update::Presence { peer: AYSE, path: Some(Path::Direct { addr }) });
    let transferring = file(true, "sunum.pptx", FileState::Transferring);
    let id = transferring.id;
    let offered = file(false, "2026 yaz tatili bütün fotoğraflar.zip", FileState::Offered);
    let offer = offered.id;
    let failed = FileState::Failed { reason: "connection lost".into() };
    window.conversation(
        AYSE,
        vec![
            text(false, 3, "Fotoğrafları gönderiyorum 📷"),
            file(false, "film.mkv", FileState::Done { path: "/tmp/film.mkv".into() }),
            file(true, "rapor.pdf", failed),
            transferring,
            offered,
        ],
    );
    window.backend(Update::Progress { id, done: 30_000_000, total: 48_300_000 });
    window.picture("files");
    window.sent();
    window.click("Save");
    assert!(matches!(window.sent()[..], [Command::AcceptFile { peer: AYSE, id }] if id == offer));
    window.click("Decline");
    assert!(matches!(window.sent()[..], [Command::CancelFile { peer: AYSE, id }] if id == offer));

    let _ = window.app.update(Message::Window(window::Event::FileHovered("a".into())));
    window.picture("drop");
    let _ = window.app.update(Message::Window(window::Event::FileDropped("a".into())));
    assert!(matches!(&window.sent()[..], [Command::SendFile { peer: AYSE, .. }]));
}

#[test]
fn a_long_conversation() {
    let mut window = Window::open(vec![
        person(AYSE, "Ayşe Yılmaz", Standing::Friend),
        person(BURAK, "Burak Demir", Standing::Blocked),
    ]);
    window.backend(Update::Presence { peer: AYSE, path: Some(Path::Relayed { via: BURAK }) });
    let day = 24 * 60;
    window.conversation(
        AYSE,
        vec![
            text(false, 2 * day, "Cumartesi ne yapıyorsun?"),
            text(true, 2 * day - 1, "Boşum sanırım"),
            text(true, 2 * day - 1, "Sahile inelim mi, hava güzel görünüyor"),
            text(false, day, "Olur! Saat kaçta?"),
            text(
                true,
                10,
                "11 gibi iyi olur. Trafik başlamadan yola çıkarsak kahvaltıya da yetişiriz.",
            ),
            text(false, 0, "Tamamdır 👍"),
        ],
    );
    window.picture("conversation");
    assert!(window.shows("Yesterday") && window.shows("Today"));
    assert!(window.shows("Online, connected through a relay"));

    window.sent();
    let _ = window.app.update(Message::OpenDetails(AYSE));
    window.click("Delete conversation");
    assert!(window.sent().is_empty(), "deleting has to be confirmed");
    window.click("Really delete everything");
    assert!(matches!(window.sent()[..], [Command::Delete(AYSE)]));
    window.backend(Update::ContactDeleted(AYSE));
    assert!(window.app.open.is_none());
}

#[test]
fn settings_dialog() {
    let mut window = Window::open(vec![]);
    let server = "203.0.113.7:9741".parse().unwrap();
    window.app.settings.servers = vec![server, "198.51.100.4:9741".parse().unwrap()];
    window.backend(Update::Network(Network {
        address: format!("ceky:{ME}@192.168.1.20:9741"),
        connections: 1,
        servers: vec![server],
    }));
    let _ = window.app.update(Message::OpenSettings);
    window.picture("settings");
    window.click("Dark");
    assert!(matches!(window.sent()[..], [Command::SetAppearance(Appearance::Dark)]));
    window.fill("203.0.113.7:9741", "192.0.2.1:9741");
    window.click("Add");
    assert!(matches!(&window.sent()[..], [Command::AddServer(addr)] if addr.port() == 9741));
}
