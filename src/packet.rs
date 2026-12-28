//! What two CekyChat apps say to each other over the engine.
//!
//! Packets are JSON, so that older versions can skip what they do not know.
//! Encryption and delivery are the engine's job.

use crate::model::{MessageId, Timestamp};
use serde::{Deserialize, Serialize};

/// Longest text the app sends or accepts, in bytes.
pub const MAX_TEXT: usize = 32 * 1024;

/// Longest name, in characters.
pub const MAX_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Packet {
    Text {
        #[serde(with = "hex_id")]
        id: MessageId,
        sent_at: Timestamp,
        text: String,
    },
    /// Introduces the sender. Sent whenever two friends connect.
    Profile { name: String },
    /// Something a newer version understands.
    #[serde(other)]
    Unknown,
}

impl Packet {
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Parse what a peer sent. `None` if it makes no sense.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        match serde_json::from_slice(bytes).ok()? {
            Self::Text { text, .. } if text.trim().is_empty() || text.len() > MAX_TEXT => None,
            Self::Profile { name } => Some(Self::Profile { name: clean_name(&name) }),
            packet => Some(packet),
        }
    }
}

/// Ids travel as text, since JSON numbers of this size are not portable.
mod hex_id {
    use super::MessageId;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(id: &MessageId, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{id:032x}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<MessageId, D::Error> {
        MessageId::from_str_radix(&String::deserialize(d)?, 16).map_err(D::Error::custom)
    }
}

/// Make a name fit on one line.
pub fn clean_name(name: &str) -> String {
    let words: Vec<_> = name.split(|c: char| c.is_whitespace() || c.is_control()).collect();
    let joined = words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_NAME).collect::<String>().trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_roundtrip() {
        for packet in [
            Packet::Text { id: u128::MAX, sent_at: 1, text: "çok güzel 🎉\nevet".into() },
            Packet::Profile { name: "Ayşe".into() },
        ] {
            assert_eq!(Packet::decode(&packet.encode()), Some(packet));
        }
    }

    #[test]
    fn unknown_packets_are_recognized_and_nonsense_is_not() {
        assert_eq!(Packet::decode(br#"{"type":"video_call","to":5}"#), Some(Packet::Unknown));
        assert_eq!(Packet::decode(b"hello"), None);
        let text = |text: String| Packet::Text { id: 1, sent_at: 1, text }.encode();
        assert_eq!(Packet::decode(&text(" \n".into())), None);
        assert_eq!(Packet::decode(&text("x".repeat(MAX_TEXT + 1))), None);
    }

    #[test]
    fn names_are_kept_short_and_on_one_line() {
        assert_eq!(clean_name("  Ali\n\u{7} Veli  "), "Ali Veli");
        assert_eq!(clean_name(&"ğ".repeat(100)).chars().count(), MAX_NAME);
    }
}
