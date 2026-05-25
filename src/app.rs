use crate::db::Db;
use crate::p2p_bridge::{P2pEvent, p2p_subscription};
use crate::theme::get_custom_theme;
use ceky_node::api::ApiCommand;
use ceky_node::node::NodeHandle;
use chrono::Utc;
use iced::widget::container::{Appearance, StyleSheet};
use iced::widget::{
    Space, button, column, container, horizontal_rule, row, scrollable, text, text_input,
};
use iced::{Application, Command, Element, Length, Theme, executor};
use iced::{Background, Border, Color, Shadow};
use std::sync::Arc;

pub struct Flags {
    pub db: Arc<Db>,
    pub node_handle: Arc<NodeHandle>,
}

pub struct CekyChatApp {
    db: Arc<Db>,
    node_handle: Arc<NodeHandle>,
    is_dark_theme: bool,
    my_peer_id: String, // Shortened for display
    my_peer_id_full: String, // Full hex for copying

    contacts: Vec<(String, String)>, // (IP, Alias)
    new_contact_alias: String,
    new_contact_ip: String,

    active_peer: Option<String>,
    messages: Vec<(u64, String)>,
    input_value: String,
}

#[derive(Debug, Clone)]
pub enum Message {
    InputChanged(String),
    NewContactAliasChanged(String),
    NewContactIpChanged(String),
    AddContactPressed,
    SelectContact(String),
    SendPressed,
    ToggleTheme,
    CopyToClipboard(String),
    P2pEventReceived(P2pEvent),
}

impl Application for CekyChatApp {
    type Executor = executor::Default;
    type Message = Message;
    type Theme = Theme;
    type Flags = Flags;

    fn new(flags: Flags) -> (Self, Command<Message>) {
        let contacts = flags.db.get_all_contacts().unwrap_or_default();
        let (my_peer_id_short, my_peer_id_full) = if let Ok(id) = ceky_crypto::Identity::load_from_file(std::path::Path::new("identity.key")) {
            let full = id.peer_id.as_bytes().iter().map(|b| format!("{:02x}", b)).collect::<String>();
            (id.peer_id.to_string(), full)
        } else {
            ("Unknown".to_string(), "Unknown".to_string())
        };

        (
            CekyChatApp {
                db: flags.db,
                node_handle: flags.node_handle,
                is_dark_theme: true,
                my_peer_id: my_peer_id_short,
                my_peer_id_full,
                contacts,
                new_contact_alias: String::new(),
                new_contact_ip: String::new(),
                active_peer: None,
                messages: Vec::new(),
                input_value: String::new(),
            },
            Command::none(),
        )
    }

    fn title(&self) -> String {
        String::from("CekyChat")
    }

    fn update(&mut self, message: Message) -> Command<Message> {
        match message {
            Message::InputChanged(val) => self.input_value = val,
            Message::NewContactAliasChanged(val) => self.new_contact_alias = val,
            Message::NewContactIpChanged(val) => self.new_contact_ip = val,
            Message::AddContactPressed => {
                let ip = self.new_contact_ip.trim();
                let alias = self.new_contact_alias.trim();
                if !ip.is_empty() && !alias.is_empty() {
                    let _ = self.db.save_contact(ip, alias);
                    self.contacts = self.db.get_all_contacts().unwrap_or_default();
                    self.new_contact_ip.clear();
                    self.new_contact_alias.clear();
                }
            }
            Message::SelectContact(ip_or_id) => {
                self.active_peer = Some(ip_or_id.clone());
                if let Ok(msgs) = self.db.get_messages(&ip_or_id) {
                    self.messages = msgs;
                }
                if let Ok(addr) = ip_or_id.parse::<std::net::SocketAddr>() {
                    let _ = self.node_handle.command_tx.send(ApiCommand::Connect(addr));
                } else {
                    let _ = self.node_handle.command_tx.send(ApiCommand::ConnectPeerId(ip_or_id));
                }
            }
            Message::SendPressed => {
                if let Some(ref peer) = self.active_peer {
                    if !self.input_value.is_empty() {
                        let msg = self.input_value.clone();
                        let ts = Utc::now().timestamp() as u64;

                        let json_msg = serde_json::json!({
                            "sender": "me",
                            "text": msg
                        })
                        .to_string();

                        let _ = self.db.save_message(peer, ts, &json_msg);
                        self.messages.push((ts, json_msg));

                        if let Ok(addr) = peer.parse() {
                            let _ = self.node_handle.command_tx.send(ApiCommand::SendMessage {
                                target: addr,
                                message: msg,
                            });
                        } else {
                            let _ = self.node_handle.command_tx.send(ApiCommand::SendMessagePeerId {
                                target: peer.clone(),
                                message: msg,
                            });
                        }

                        self.input_value.clear();
                    }
                }
            }
            Message::ToggleTheme => self.is_dark_theme = !self.is_dark_theme,
            Message::CopyToClipboard(text) => {
                return iced::clipboard::write(text);
            }
            Message::P2pEventReceived(event) => match event {
                P2pEvent::MessageReceived { peer, message } => {
                    let ts = Utc::now().timestamp() as u64;
                    let json_msg = serde_json::json!({
                        "sender": "them",
                        "text": message
                    })
                    .to_string();
                    let _ = self.db.save_message(&peer, ts, &json_msg);

                    if self.active_peer.as_ref() == Some(&peer) {
                        self.messages.push((ts, json_msg));
                    }
                }
                P2pEvent::FileOfferReceived {
                    peer,
                    file_name,
                    size,
                } => {
                    let ts = Utc::now().timestamp() as u64;
                    let msg = format!(
                        "Incoming file from {}: {} ({} bytes)",
                        peer, file_name, size
                    );
                    let json_msg = serde_json::json!({
                        "sender": "system",
                        "text": msg
                    })
                    .to_string();
                    let _ = self.db.save_message(&peer, ts, &json_msg);
                    if self.active_peer.as_ref() == Some(&peer) {
                        self.messages.push((ts, json_msg));
                    }
                }
                _ => {}
            },
        }
        Command::none()
    }

    fn view(&self) -> Element<Message> {
        let theme_toggle = button(if self.is_dark_theme {
            "🌙 Dark"
        } else {
            "☀️ Light"
        })
        .on_press(Message::ToggleTheme)
        .padding(8);

        // Sidebar
        let my_id_row = column![
            text("My Peer ID:").size(14),
            row![
                text(&self.my_peer_id).size(12).width(Length::Fill),
                button("Copy")
                    .on_press(Message::CopyToClipboard(self.my_peer_id_full.clone()))
                    .padding(4)
            ]
            .spacing(5)
        ]
        .spacing(5)
        .padding(10);

        let new_contact_form = column![
            text("Add Contact").size(16),
            text_input("Alias (e.g. Alice)", &self.new_contact_alias)
                .on_input(Message::NewContactAliasChanged),
            text_input("IP or Peer ID (e.g. 192.168.1.15:18180 or hex)", &self.new_contact_ip)
                .on_input(Message::NewContactIpChanged),
            button("Save Contact")
                .on_press(Message::AddContactPressed)
                .width(Length::Fill)
        ]
        .spacing(10)
        .padding(10);

        let mut contacts_col = column![].spacing(5).padding(10);
        for (ip, alias) in &self.contacts {
            let is_active = self.active_peer.as_ref() == Some(ip);
            let btn_text = text(format!("{} ({})", alias, ip));

            let mut btn = button(btn_text)
                .width(Length::Fill)
                .on_press(Message::SelectContact(ip.clone()));
            if is_active {
                btn = btn.style(iced::theme::Button::Primary);
            } else {
                btn = btn.style(iced::theme::Button::Secondary);
            }
            contacts_col = contacts_col.push(btn);
        }
        let contacts_scroll = scrollable(contacts_col).height(Length::Fill);

        let sidebar = container(column![
            row![
                text("CekyChat").size(24),
                Space::with_width(Length::Fill),
                theme_toggle
            ]
            .padding(10)
            .align_items(iced::Alignment::Center),
            my_id_row,
            horizontal_rule(1),
            new_contact_form,
            horizontal_rule(1),
            container(text(" Contacts").size(18)).padding(10),
            contacts_scroll
        ])
        .width(Length::Fixed(320.0))
        .height(Length::Fill)
        .style(iced::theme::Container::Box);

        // Chat Area
        let chat_content = if let Some(peer_ip) = &self.active_peer {
            let alias = self
                .contacts
                .iter()
                .find(|(ip, _)| ip == peer_ip)
                .map(|(_, a)| a.clone())
                .unwrap_or_else(|| peer_ip.clone());

            let chat_header = container(
                row![
                    text(alias).size(22),
                    Space::with_width(Length::Fill),
                    text(peer_ip).size(14)
                ]
                .align_items(iced::Alignment::Center),
            )
            .padding(15)
            .width(Length::Fill)
            .style(iced::theme::Container::Box);

            let mut msgs_col = column![].spacing(10).padding(20);
            for (_, msg) in &self.messages {
                let parsed_msg = serde_json::from_str::<serde_json::Value>(msg);
                let (sender, text_content) = if let Ok(val) = parsed_msg {
                    (
                        val["sender"].as_str().unwrap_or("them").to_string(),
                        val["text"].as_str().unwrap_or("").to_string(),
                    )
                } else {
                    ("them".to_string(), msg.clone())
                };

                let is_me = sender == "me";
                let is_system = sender == "system";

                let msg_text = text(text_content).size(16);
                let msg_bubble =
                    container(msg_text)
                        .padding(12)
                        .style(iced::theme::Container::Custom(Box::new(BubbleStyle(
                            is_me, is_system,
                        ))));

                let row = if is_system {
                    row![
                        Space::with_width(Length::Fill),
                        msg_bubble,
                        Space::with_width(Length::Fill)
                    ]
                } else if is_me {
                    row![Space::with_width(Length::Fill), msg_bubble]
                } else {
                    row![msg_bubble, Space::with_width(Length::Fill)]
                };

                msgs_col = msgs_col.push(row);
            }
            let chat_history = scrollable(msgs_col).height(Length::Fill);

            let input_row = container(
                row![
                    text_input("Type a message...", &self.input_value)
                        .on_input(Message::InputChanged)
                        .on_submit(Message::SendPressed)
                        .padding(12),
                    button("Send").on_press(Message::SendPressed).padding(12)
                ]
                .spacing(10)
                .align_items(iced::Alignment::Center),
            )
            .padding(15)
            .style(iced::theme::Container::Box);

            column![chat_header, chat_history, input_row]
        } else {
            column![
                container(text("Select a contact to start chatting...").size(20))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x()
                    .center_y()
            ]
        };

        let chat_area = container(chat_content)
            .width(Length::Fill)
            .height(Length::Fill);

        row![sidebar, chat_area].into()
    }

    fn theme(&self) -> Theme {
        get_custom_theme(self.is_dark_theme)
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        p2p_subscription(&self.node_handle).map(Message::P2pEventReceived)
    }
}

// Custom Bubble Style
struct BubbleStyle(bool, bool); // (is_me, is_system)

impl StyleSheet for BubbleStyle {
    type Style = Theme;

    fn appearance(&self, theme: &Self::Style) -> Appearance {
        let palette = theme.extended_palette();

        let (bg_color, text_color) = if self.1 {
            // System message
            (
                palette.background.strong.color,
                palette.background.strong.text,
            )
        } else if self.0 {
            // My message
            (palette.primary.strong.color, palette.primary.strong.text)
        } else {
            // Their message
            (palette.background.weak.color, palette.background.weak.text)
        };

        Appearance {
            text_color: Some(text_color),
            background: Some(Background::Color(bg_color)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 12.0.into(),
            },
            shadow: Shadow::default(),
        }
    }
}
