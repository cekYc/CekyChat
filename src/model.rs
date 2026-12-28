//! What the app knows about people and messages.

use ceky_node::PeerId;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::PathBuf;

/// Milliseconds since 1970.
pub type Timestamp = i64;

/// Position of a message in its conversation. Later messages are larger.
pub type Order = u64;

/// Random id that both sides use for the same text message.
pub type MessageId = u128;

pub fn now() -> Timestamp {
    chrono::Utc::now().timestamp_millis()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Standing {
    /// Added by the user.
    Friend,
    /// Somebody who contacted us and waits for a decision.
    Request,
    /// Everything this person sends is ignored.
    Blocked,
}

/// A person in the contact list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    #[serde(with = "peer_id_text")]
    pub peer: PeerId,
    pub standing: Standing,
    /// Name given by the user, empty if none.
    #[serde(default)]
    pub alias: String,
    /// Name the person chose for themselves, empty if unknown.
    #[serde(default)]
    pub nickname: String,
    /// Where the person was reachable last.
    #[serde(default)]
    pub addrs: Vec<SocketAddr>,
    #[serde(default)]
    pub unread: u32,
    pub added_at: Timestamp,
}

impl Contact {
    pub fn new(peer: PeerId, standing: Standing) -> Self {
        Self {
            peer,
            standing,
            alias: String::new(),
            nickname: String::new(),
            addrs: Vec::new(),
            unread: 0,
            added_at: now(),
        }
    }

    /// The name to show.
    pub fn name(&self) -> String {
        [&self.alias, &self.nickname]
            .into_iter()
            .find(|name| !name.is_empty())
            .cloned()
            .unwrap_or_else(|| self.peer.short())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileState {
    /// Waiting for the receiver's decision.
    Offered,
    Transferring,
    /// `path` is the original or the saved file.
    Done {
        path: PathBuf,
    },
    Failed {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Content {
    Text(String),
    File { name: String, size: u64, state: FileState },
}

/// One entry of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub from_me: bool,
    pub sent_at: Timestamp,
    /// The other side has stored the message. Always true for received ones.
    pub delivered: bool,
    pub content: Content,
}

impl Message {
    /// One line for the contact list.
    pub fn preview(&self) -> String {
        let text = match &self.content {
            Content::Text(text) => text.split_whitespace().collect::<Vec<_>>().join(" "),
            Content::File { name, .. } => format!("File: {name}"),
        };
        let text: String = text.chars().take(80).collect();
        if self.from_me { format!("You: {text}") } else { text }
    }
}

mod peer_id_text {
    use ceky_node::PeerId;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(peer: &PeerId, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(peer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PeerId, D::Error> {
        String::deserialize(deserializer)?.parse().map_err(D::Error::custom)
    }
}
