//! Two complete backends chatting over the real network stack.

use super::*;
use tempfile::TempDir;
use tokio::time::timeout;

struct User {
    dir: TempDir,
    id: PeerId,
    commands: mpsc::UnboundedSender<Command>,
    updates: mpsc::UnboundedReceiver<Update>,
    contacts: Vec<Summary>,
    task: tokio::task::JoinHandle<()>,
}

impl User {
    async fn new(name: &str) -> Self {
        let user = Self::start(tempfile::tempdir().unwrap()).await;
        user.tell(Command::SetName(name.into()));
        user
    }

    async fn start(dir: TempDir) -> Self {
        let config = Config {
            data_dir: dir.path().join("data"),
            download_dir: dir.path().join("downloads"),
            listen: Some("127.0.0.1:0".parse().unwrap()),
            detect_nat: false,
        };
        let (updates_tx, mut updates) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(config, updates_tx));
        match updates.recv().await.unwrap() {
            Update::Ready { commands, peer_id, contacts, .. } => {
                Self { dir, id: peer_id, commands, updates, contacts, task }
            }
            other => panic!("expected Ready, got {other:?}"),
        }
    }

    /// Close the app, returning its data.
    async fn quit(self) -> TempDir {
        drop(self.commands);
        self.task.await.unwrap();
        self.dir
    }

    fn tell(&self, command: Command) {
        self.commands.send(command).unwrap();
    }

    async fn wait<T>(&mut self, mut pick: impl FnMut(Update) -> Option<T>) -> T {
        timeout(Duration::from_secs(20), async {
            loop {
                if let Some(value) = pick(self.updates.recv().await.expect("backend stopped")) {
                    return value;
                }
            }
        })
        .await
        .expect("the expected update did not come")
    }

    async fn address(&mut self) -> PeerAddress {
        self.wait(|update| match update {
            Update::Network(network) => Some(network.address.parse().unwrap()),
            _ => None,
        })
        .await
    }

    async fn contact(&mut self, mut wanted: impl FnMut(&Contact) -> bool) -> Contact {
        self.wait(|update| match update {
            Update::Contact(summary) if wanted(&summary.contact) => Some(summary.contact),
            _ => None,
        })
        .await
    }

    async fn message(&mut self, mut wanted: impl FnMut(&Message) -> bool) -> Message {
        self.wait(|update| match update {
            Update::Message { message, .. } if wanted(&message) => Some(message),
            _ => None,
        })
        .await
    }

    async fn history(&mut self, peer: PeerId) -> Vec<Message> {
        self.tell(Command::Load { peer, before: Order::MAX });
        self.wait(|update| match update {
            Update::Page { messages, .. } => Some(messages.into_iter().map(|m| m.1).collect()),
            _ => None,
        })
        .await
    }

    fn say(&self, peer: PeerId, text: &str) {
        self.tell(Command::SendText { peer, text: text.into() });
    }
}

fn is_text(expected: &str) -> impl FnMut(&Message) -> bool {
    move |message| message.content == Content::Text(expected.into())
}

/// Ayşe has added Burak, who accepted.
async fn friends() -> (User, User) {
    let (mut ayse, mut burak) = (User::new("Ayşe").await, User::new("Burak").await);
    let address = burak.address().await;
    ayse.tell(Command::AddContact { address, alias: String::new() });
    burak.contact(|c| c.standing == Standing::Request && c.nickname == "Ayşe").await;
    burak.tell(Command::Accept(ayse.id));
    ayse.contact(|c| c.standing == Standing::Friend && c.nickname == "Burak").await;
    (ayse, burak)
}

#[tokio::test]
async fn adding_a_friend_and_chatting() {
    let (mut ayse, mut burak) = friends().await;
    ayse.say(burak.id, "Merhaba Burak!");
    let received = burak.message(is_text("Merhaba Burak!")).await;
    assert!(!received.from_me);
    assert_eq!(burak.contact(|c| c.unread == 1).await.peer, ayse.id);
    // The check mark appears only once the message has arrived.
    let sent = ayse.message(|m| m.delivered).await;
    assert_eq!(sent.id, received.id);

    burak.say(ayse.id, "Selam 👋");
    ayse.message(is_text("Selam 👋")).await;
    burak.tell(Command::MarkRead(ayse.id));
    burak.contact(|c| c.unread == 0).await;
}

#[tokio::test]
async fn messages_written_offline_arrive_later_in_order() {
    let (mut ayse, burak) = friends().await;
    let burak_id = burak.id;
    let burak_dir = burak.quit().await;
    ayse.wait(|update| matches!(update, Update::Presence { path: None, .. }).then_some(())).await;

    for i in 1..=5 {
        ayse.say(burak_id, &format!("mesaj {i}"));
    }
    ayse.message(is_text("mesaj 5")).await;
    // Even closing the app must not lose them.
    let ayse_id = ayse.id;
    let ayse_dir = ayse.quit().await;

    let mut burak = User::start(burak_dir).await;
    assert_eq!(burak.id, burak_id, "the identity is kept");
    assert_eq!(burak.contacts[0].contact.nickname, "Ayşe");
    let mut ayse = User::start(ayse_dir).await;
    // Burak has a new port. Ayşe is found by him, who knows her id only from
    // before, so tell him where she is now.
    let address = ayse.address().await;
    burak.tell(Command::AddContact { address, alias: String::new() });

    burak.message(is_text("mesaj 5")).await;
    ayse.message(|m| m.delivered && is_text("mesaj 5")(m)).await;
    let texts: Vec<_> = burak.history(ayse_id).await.into_iter().map(|m| m.content).collect();
    let expected: Vec<_> = (1..=5).map(|i| Content::Text(format!("mesaj {i}"))).collect();
    assert_eq!(texts, expected);
    assert!(ayse.history(burak_id).await.iter().all(|m| m.delivered));
}

#[tokio::test]
async fn blocked_people_are_not_heard() {
    let (mut ayse, mut burak) = friends().await;
    burak.tell(Command::Block(ayse.id));
    burak.contact(|c| c.standing == Standing::Blocked).await;
    ayse.say(burak.id, "neden?");
    ayse.message(|m| m.delivered).await;
    assert!(burak.history(ayse.id).await.is_empty());
}

#[tokio::test]
async fn a_name_change_reaches_friends() {
    let (mut ayse, burak) = friends().await;
    burak.tell(Command::SetName("  Burak\nK. ".into()));
    ayse.contact(|c| c.nickname == "Burak K.").await;
    ayse.tell(Command::Rename { peer: burak.id, alias: "Abi".into() });
    assert_eq!(ayse.contact(|c| !c.alias.is_empty()).await.name(), "Abi");
}

#[tokio::test]
async fn files_are_offered_accepted_and_declined() {
    let (mut ayse, mut burak) = friends().await;
    let path = ayse.dir.path().join("tatil fotoğrafı.jpg");
    std::fs::write(&path, vec![7; 300_000]).unwrap();

    ayse.tell(Command::SendFile { peer: burak.id, path: path.clone() });
    let is_offer = |m: &Message| {
        matches!(&m.content, Content::File { state: FileState::Offered, size: 300_000, .. })
    };
    let offer = burak.message(is_offer).await;
    burak.tell(Command::AcceptFile { peer: ayse.id, id: offer.id });
    let is_done =
        |m: &Message| matches!(&m.content, Content::File { state: FileState::Done { .. }, .. });
    let done = burak.message(is_done).await;
    ayse.message(is_done).await;
    let Content::File { state: FileState::Done { path: saved }, name, .. } = done.content else {
        unreachable!()
    };
    assert_eq!(name, "tatil fotoğrafı.jpg");
    assert_eq!(std::fs::read(saved).unwrap(), vec![7; 300_000]);

    ayse.tell(Command::SendFile { peer: burak.id, path });
    let offer = burak.message(is_offer).await;
    burak.tell(Command::CancelFile { peer: ayse.id, id: offer.id });
    let failed = ayse
        .message(|m| matches!(&m.content, Content::File { state: FileState::Failed { .. }, .. }))
        .await;
    assert!(matches!(
        failed.content,
        Content::File { state: FileState::Failed { reason }, .. } if reason == "declined"
    ));
}

#[tokio::test]
async fn deleting_a_contact_forgets_the_conversation() {
    let (ayse, mut burak) = friends().await;
    ayse.say(burak.id, "sil beni");
    burak.message(is_text("sil beni")).await;
    burak.tell(Command::Delete(ayse.id));
    burak.wait(|update| matches!(update, Update::ContactDeleted(_)).then_some(())).await;
    assert!(burak.history(ayse.id).await.is_empty());
    // Writing again starts over as a request.
    ayse.say(burak.id, "hey");
    burak.contact(|c| c.standing == Standing::Request).await;
}

#[tokio::test]
async fn own_address_and_second_instance_are_explained() {
    let mut ayse = User::new("Ayşe").await;
    let address = ayse.address().await;
    ayse.tell(Command::AddContact { address, alias: String::new() });
    let notice = ayse
        .wait(|update| match update {
            Update::Notice(text) => Some(text),
            _ => None,
        })
        .await;
    assert!(notice.contains("your own address"));

    let config = Config {
        data_dir: ayse.dir.path().join("data"),
        download_dir: ayse.dir.path().join("downloads"),
        listen: None,
        detect_nat: false,
    };
    let (updates_tx, mut updates) = mpsc::unbounded_channel();
    run(config, updates_tx).await;
    match updates.recv().await.unwrap() {
        Update::Failed(reason) => assert!(reason.contains("already running"), "{reason}"),
        other => panic!("{other:?}"),
    }
}
