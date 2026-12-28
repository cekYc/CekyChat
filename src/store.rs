//! Everything the app remembers, in one database file.

use crate::model::{Contact, Content, FileState, Message, MessageId, Order};
use ceky_node::PeerId;
use redb::{Database, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::net::SocketAddr;
use std::path::Path;
use thiserror::Error;

const CONTACTS: TableDefinition<[u8; 32], &[u8]> = TableDefinition::new("contacts");
/// (peer, order) -> message
const MESSAGES: TableDefinition<([u8; 32], Order), &[u8]> = TableDefinition::new("messages");
/// Finds messages by id, to recognize repeated ones.
const MESSAGE_IDS: TableDefinition<([u8; 32], MessageId), Order> =
    TableDefinition::new("message_ids");
const SETTINGS: TableDefinition<&str, &[u8]> = TableDefinition::new("settings");

const SETTINGS_KEY: &str = "settings";

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("CekyChat is already running with this data")]
    InUse,
    #[error("the database cannot be used: {0}")]
    Database(Box<redb::Error>),
    #[error("the database contains damaged data: {0}")]
    Damaged(#[from] serde_json::Error),
}

/// Lets `?` convert every kind of redb error.
macro_rules! from_redb {
    ($($error:ident),+) => {
        $(impl From<redb::$error> for StoreError {
            fn from(e: redb::$error) -> Self {
                Self::Database(Box::new(e.into()))
            }
        })+
    };
}
from_redb!(TransactionError, TableError, StorageError, CommitError);

impl From<redb::DatabaseError> for StoreError {
    fn from(e: redb::DatabaseError) -> Self {
        match e {
            redb::DatabaseError::DatabaseAlreadyOpen => Self::InUse,
            e => Self::Database(Box::new(e.into())),
        }
    }
}

type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The user's own name. Empty until the welcome screen was completed.
    pub name: String,
    pub appearance: Appearance,
    /// Nodes used to find friends who are not on the same network.
    pub servers: Vec<SocketAddr>,
}

pub struct Store {
    db: Database,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Database::create(path)?;
        let txn = db.begin_write()?;
        txn.open_table(CONTACTS)?;
        txn.open_table(MESSAGES)?;
        txn.open_table(MESSAGE_IDS)?;
        txn.open_table(SETTINGS)?;
        txn.commit()?;
        Ok(Self { db })
    }

    pub fn settings(&self) -> Result<Settings> {
        let table = self.db.begin_read()?.open_table(SETTINGS)?;
        Ok(match table.get(SETTINGS_KEY)? {
            Some(value) => from_json(value.value())?,
            None => Settings::default(),
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        let txn = self.db.begin_write()?;
        txn.open_table(SETTINGS)?.insert(SETTINGS_KEY, to_json(settings)?.as_slice())?;
        txn.commit()?;
        Ok(())
    }

    pub fn contacts(&self) -> Result<Vec<Contact>> {
        let table = self.db.begin_read()?.open_table(CONTACTS)?;
        table.iter()?.map(|entry| from_json(entry?.1.value())).collect()
    }

    pub fn save_contact(&self, contact: &Contact) -> Result<()> {
        let txn = self.db.begin_write()?;
        txn.open_table(CONTACTS)?.insert(contact.peer.as_bytes(), to_json(contact)?.as_slice())?;
        txn.commit()?;
        Ok(())
    }

    /// Delete a contact and the whole conversation.
    pub fn delete_contact(&self, peer: PeerId) -> Result<()> {
        let key = *peer.as_bytes();
        let txn = self.db.begin_write()?;
        txn.open_table(CONTACTS)?.remove(key)?;
        txn.open_table(MESSAGES)?.retain_in((key, 0)..=(key, Order::MAX), |_, _| false)?;
        txn.open_table(MESSAGE_IDS)?.retain_in((key, 0)..=(key, MessageId::MAX), |_, _| false)?;
        txn.commit()?;
        Ok(())
    }

    /// Append a message to a conversation. Returns `None` if a message with
    /// the same id is already there.
    pub fn add_message(&self, peer: PeerId, message: &Message) -> Result<Option<Order>> {
        let key = *peer.as_bytes();
        let txn = self.db.begin_write()?;
        let order = {
            let mut ids = txn.open_table(MESSAGE_IDS)?;
            if ids.get((key, message.id))?.is_some() {
                return Ok(None);
            }
            let mut messages = txn.open_table(MESSAGES)?;
            let last = messages
                .range((key, 0)..=(key, Order::MAX))?
                .next_back()
                .transpose()?
                .map(|(last, _)| last.value().1);
            let order = last.map_or(0, |last| last + 1);
            messages.insert((key, order), to_json(message)?.as_slice())?;
            ids.insert((key, message.id), order)?;
            order
        };
        txn.commit()?;
        Ok(Some(order))
    }

    /// Change a stored message. Returns the new version, or `None` if the
    /// message no longer exists.
    pub fn update_message(
        &self,
        peer: PeerId,
        order: Order,
        change: impl FnOnce(&mut Message),
    ) -> Result<Option<Message>> {
        let key = (*peer.as_bytes(), order);
        let txn = self.db.begin_write()?;
        let message = {
            let mut table = txn.open_table(MESSAGES)?;
            let stored = table.get(key)?.map(|value| from_json::<Message>(value.value()));
            let Some(mut message) = stored.transpose()? else { return Ok(None) };
            change(&mut message);
            table.insert(key, to_json(&message)?.as_slice())?;
            message
        };
        txn.commit()?;
        Ok(Some(message))
    }

    /// The last `count` messages before `before`, oldest first.
    pub fn messages(
        &self,
        peer: PeerId,
        before: Order,
        count: usize,
    ) -> Result<Vec<(Order, Message)>> {
        let key = *peer.as_bytes();
        let table = self.db.begin_read()?.open_table(MESSAGES)?;
        let mut messages = table
            .range((key, 0)..(key, before))?
            .rev()
            .take(count)
            .map(|entry| {
                let (position, message) = entry?;
                Ok((position.value().1, from_json(message.value())?))
            })
            .collect::<Result<Vec<_>>>()?;
        messages.reverse();
        Ok(messages)
    }

    /// The oldest text message the peer has not received yet.
    pub fn next_undelivered(&self, peer: PeerId) -> Result<Option<(Order, Message)>> {
        let key = *peer.as_bytes();
        let table = self.db.begin_read()?.open_table(MESSAGES)?;
        // Messages are delivered in order, so the open ones are at the end.
        let mut found = None;
        for entry in table.range((key, 0)..=(key, Order::MAX))?.rev() {
            let (position, message) = entry?;
            let message: Message = from_json(message.value())?;
            if !message.from_me || !matches!(message.content, Content::Text(_)) {
                continue;
            }
            if message.delivered {
                break;
            }
            found = Some((position.value().1, message));
        }
        Ok(found)
    }

    /// Transfers do not survive a restart. Mark the ones that were still open.
    pub fn close_interrupted_transfers(&self) -> Result<()> {
        let txn = self.db.begin_write()?;
        {
            let mut table = txn.open_table(MESSAGES)?;
            let mut open = Vec::new();
            for entry in table.iter()? {
                let (key, value) = entry?;
                let message: Message = from_json(value.value())?;
                if let Content::File { state, .. } = &message.content
                    && matches!(state, FileState::Offered | FileState::Transferring)
                {
                    open.push((key.value(), message));
                }
            }
            for (key, mut message) in open {
                if let Content::File { state, .. } = &mut message.content {
                    *state = FileState::Failed { reason: "interrupted".into() };
                }
                table.insert(key, to_json(&message)?.as_slice())?;
            }
        }
        txn.commit()?;
        Ok(())
    }
}

fn to_json(value: &impl Serialize) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(value)?)
}

fn from_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    Ok(serde_json::from_slice(bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Standing;

    const ALICE: PeerId = PeerId::from_bytes([1; 32]);
    const BOB: PeerId = PeerId::from_bytes([2; 32]);

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("chat.redb")).unwrap();
        (dir, store)
    }

    fn text(id: MessageId, from_me: bool, delivered: bool) -> Message {
        let content = Content::Text(format!("message {id}"));
        Message { id, from_me, sent_at: 5, delivered, content }
    }

    #[test]
    fn everything_survives_a_restart() {
        let (dir, store) = store();
        assert_eq!(store.settings().unwrap(), Settings::default());
        let settings = Settings {
            name: "Ayşe".into(),
            appearance: Appearance::Dark,
            servers: vec!["203.0.113.7:9741".parse().unwrap()],
        };
        store.save_settings(&settings).unwrap();
        let mut contact = Contact::new(ALICE, Standing::Friend);
        contact.alias = "Ali".into();
        store.save_contact(&contact).unwrap();
        store.add_message(ALICE, &text(1, true, false)).unwrap();

        // A second instance must not touch the same data.
        assert!(matches!(Store::open(&dir.path().join("chat.redb")), Err(StoreError::InUse)));
        drop(store);
        let store = Store::open(&dir.path().join("chat.redb")).unwrap();
        assert_eq!(store.settings().unwrap(), settings);
        assert_eq!(store.contacts().unwrap(), [contact]);
        assert_eq!(store.messages(ALICE, Order::MAX, 10).unwrap(), [(0, text(1, true, false))]);
    }

    #[test]
    fn conversations_are_separate_and_paged() {
        let (_dir, store) = store();
        for id in 0..10 {
            assert_eq!(store.add_message(ALICE, &text(id, false, true)).unwrap(), Some(id as u64));
        }
        store.add_message(BOB, &text(0, false, true)).unwrap();

        let orders = |page: Vec<(Order, Message)>| page.iter().map(|m| m.0).collect::<Vec<_>>();
        assert_eq!(orders(store.messages(ALICE, Order::MAX, 4).unwrap()), [6, 7, 8, 9]);
        assert_eq!(orders(store.messages(ALICE, 2, 4).unwrap()), [0, 1]);
        assert_eq!(store.messages(BOB, Order::MAX, 100).unwrap().len(), 1);
    }

    #[test]
    fn repeated_messages_are_stored_once() {
        let (_dir, store) = store();
        assert!(store.add_message(ALICE, &text(7, false, true)).unwrap().is_some());
        assert!(store.add_message(ALICE, &text(7, false, true)).unwrap().is_none());
        // The same id from someone else is a different message.
        assert!(store.add_message(BOB, &text(7, false, true)).unwrap().is_some());
    }

    #[test]
    fn undelivered_messages_come_out_oldest_first() {
        let (_dir, store) = store();
        store.add_message(ALICE, &text(1, true, true)).unwrap();
        store.add_message(ALICE, &text(2, true, false)).unwrap();
        store.add_message(ALICE, &text(3, false, true)).unwrap();
        store.add_message(ALICE, &text(4, true, false)).unwrap();
        assert_eq!(store.next_undelivered(BOB).unwrap(), None);
        for expected in [1, 3] {
            let (order, _) = store.next_undelivered(ALICE).unwrap().unwrap();
            assert_eq!(order, expected);
            store.update_message(ALICE, order, |m| m.delivered = true).unwrap().unwrap();
        }
        assert_eq!(store.next_undelivered(ALICE).unwrap(), None);
    }

    #[test]
    fn deleting_a_contact_removes_the_conversation() {
        let (_dir, store) = store();
        for peer in [ALICE, BOB] {
            store.save_contact(&Contact::new(peer, Standing::Friend)).unwrap();
            store.add_message(peer, &text(1, false, true)).unwrap();
        }
        store.delete_contact(ALICE).unwrap();
        assert_eq!(store.contacts().unwrap().len(), 1);
        assert!(store.messages(ALICE, Order::MAX, 10).unwrap().is_empty());
        assert_eq!(store.messages(BOB, Order::MAX, 10).unwrap().len(), 1);
        assert!(store.add_message(ALICE, &text(1, false, true)).unwrap().is_some());
        assert!(store.update_message(ALICE, 99, |_| {}).unwrap().is_none());
    }

    #[test]
    fn open_transfers_are_closed_on_start() {
        let (_dir, store) = store();
        let file = |id, state| Message {
            content: Content::File { name: "a".into(), size: 1, state },
            ..text(id, false, true)
        };
        let done = FileState::Done { path: "/a".into() };
        store.add_message(ALICE, &file(1, FileState::Offered)).unwrap();
        store.add_message(ALICE, &file(2, done.clone())).unwrap();
        store.close_interrupted_transfers().unwrap();
        let states: Vec<_> = store
            .messages(ALICE, Order::MAX, 10)
            .unwrap()
            .into_iter()
            .map(|(_, message)| message.content)
            .collect();
        assert!(matches!(&states[0], Content::File { state: FileState::Failed { .. }, .. }));
        assert_eq!(states[1], file(2, done).content);
    }
}
