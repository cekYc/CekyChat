//! The part of the app that works without a window.
//!
//! The backend owns the database and the network node. The user interface
//! sends [`Command`]s and displays the [`Update`]s that come back, so it
//! never waits for a disk or a peer.

use crate::model::{
    Contact, Content, FileState, Message, MessageId, Order, Standing, Timestamp, now,
};
use crate::packet::{MAX_NAME, Packet, clean_name};
use crate::store::{Appearance, Settings, Store, StoreError};
use ceky_node::{
    Direction, NodeConfig, NodeError, NodeEvent, NodeHandle, Path, PeerAddress, PeerId,
    TransferEvent, TransferId,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, warn};

/// Messages loaded at a time.
pub const PAGE: usize = 100;

/// Strangers that may wait for a decision. More are ignored.
const MAX_REQUESTS: usize = 50;

/// Remembered addresses per contact.
const MAX_ADDRS: usize = 5;

#[derive(Debug, Clone)]
pub struct Config {
    pub data_dir: PathBuf,
    pub download_dir: PathBuf,
    /// Address to listen on. By default the usual port, or a free one if it
    /// is taken.
    pub listen: Option<SocketAddr>,
    pub detect_nat: bool,
}

#[derive(Debug, Clone)]
pub enum Command {
    SetName(String),
    SetAppearance(Appearance),
    AddServer(SocketAddr),
    RemoveServer(SocketAddr),

    AddContact {
        address: PeerAddress,
        alias: String,
    },
    Rename {
        peer: PeerId,
        alias: String,
    },
    /// Turn a request or a blocked contact into a friend.
    Accept(PeerId),
    Block(PeerId),
    Delete(PeerId),

    /// Answered with a [`Update::Page`].
    Load {
        peer: PeerId,
        before: Order,
    },
    MarkRead(PeerId),
    SendText {
        peer: PeerId,
        text: String,
    },
    SendFile {
        peer: PeerId,
        path: PathBuf,
    },
    AcceptFile {
        peer: PeerId,
        id: MessageId,
    },
    CancelFile {
        peer: PeerId,
        id: MessageId,
    },
}

/// A contact as shown in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub contact: Contact,
    /// Time and preview of the last message.
    pub last: Option<(Timestamp, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    /// Our own address, to give to friends.
    pub address: String,
    /// Nodes we are connected to, friends or not.
    pub connections: usize,
    /// The configured servers that are connected.
    pub servers: Vec<SocketAddr>,
}

#[derive(Debug, Clone)]
pub enum Update {
    Ready {
        commands: mpsc::UnboundedSender<Command>,
        peer_id: PeerId,
        settings: Settings,
        contacts: Vec<Summary>,
    },
    /// The app cannot start.
    Failed(String),
    Network(Network),
    Settings(Settings),
    Contact(Summary),
    ContactDeleted(PeerId),
    /// `None` means offline.
    Presence {
        peer: PeerId,
        path: Option<Path>,
    },
    /// `complete` if there are no older messages.
    Page {
        peer: PeerId,
        messages: Vec<(Order, Message)>,
        complete: bool,
    },
    /// A message is new or has changed.
    Message {
        peer: PeerId,
        order: Order,
        message: Message,
    },
    Progress {
        id: MessageId,
        done: u64,
        total: u64,
    },
    /// Something the user should be told.
    Notice(String),
}

/// Run the backend until the command sender given out in
/// [`Update::Ready`] is dropped.
pub async fn run(config: Config, updates: mpsc::UnboundedSender<Update>) {
    match Backend::start(config, updates.clone()).await {
        Ok((backend, events)) => backend.run(events).await,
        Err(e) => {
            let _ = updates.send(Update::Failed(e));
        }
    }
}

/// Outcome of sending the message at a position to a peer.
type Sent = (PeerId, Order, Result<(), NodeError>);

struct Backend {
    store: Store,
    node: NodeHandle,
    updates: mpsc::UnboundedSender<Update>,
    commands: mpsc::UnboundedReceiver<Command>,
    settings: Settings,
    contacts: BTreeMap<PeerId, Contact>,
    online: HashMap<PeerId, Path>,
    network: Network,

    /// Peers that may have undelivered messages.
    outbox: HashSet<PeerId>,
    /// Peers a message is being sent to right now.
    sending: HashSet<PeerId>,
    sent_tx: mpsc::UnboundedSender<Sent>,
    sent_rx: mpsc::UnboundedReceiver<Sent>,
    /// Position of each running transfer in its conversation.
    transfers: HashMap<(PeerId, TransferId), Order>,
}

impl Backend {
    async fn start(
        config: Config,
        updates: mpsc::UnboundedSender<Update>,
    ) -> Result<(Self, mpsc::Receiver<NodeEvent>), String> {
        let data_dir = &config.data_dir;
        std::fs::create_dir_all(data_dir)
            .map_err(|e| format!("Cannot create {}: {e}", data_dir.display()))?;
        let store = Store::open(&data_dir.join("chat.redb")).map_err(|e| e.to_string())?;
        let load = || {
            store.close_interrupted_transfers()?;
            let contacts = store.contacts()?;
            let summaries = contacts.iter().map(|contact| summarize(&store, contact));
            let summaries = summaries.collect::<Result<Vec<_>, StoreError>>()?;
            Ok::<_, StoreError>((store.settings()?, contacts, summaries))
        };
        let (settings, contacts, summaries) = load().map_err(|e| e.to_string())?;

        let mut node_config = NodeConfig::new(data_dir.join("identity.key"));
        node_config.download_dir = config.download_dir;
        node_config.detect_nat = config.detect_nat;
        node_config.seeds = settings.servers.clone();
        let (node, events) =
            start_node(node_config, config.listen).await.map_err(|e| e.to_string())?;
        for contact in contacts.iter().filter(|c| c.standing == Standing::Friend) {
            let address = PeerAddress { peer_id: contact.peer, addrs: contact.addrs.clone() };
            let _ = node.track(address).await;
        }

        let (command_tx, commands) = mpsc::unbounded_channel();
        let (sent_tx, sent_rx) = mpsc::unbounded_channel();
        let _ = updates.send(Update::Ready {
            commands: command_tx,
            peer_id: node.peer_id(),
            settings: settings.clone(),
            contacts: summaries,
        });
        let backend = Self {
            store,
            node,
            updates,
            commands,
            settings,
            outbox: contacts.iter().map(|contact| contact.peer).collect(),
            contacts: contacts.into_iter().map(|contact| (contact.peer, contact)).collect(),
            online: HashMap::new(),
            network: Network::default(),
            sending: HashSet::new(),
            sent_tx,
            sent_rx,
            transfers: HashMap::new(),
        };
        Ok((backend, events))
    }

    async fn run(mut self, mut events: mpsc::Receiver<NodeEvent>) {
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            let result = tokio::select! {
                command = self.commands.recv() => match command {
                    Some(command) => self.on_command(command).await,
                    None => break,
                },
                Some(event) = events.recv() => self.on_event(event).await,
                Some((peer, order, result)) = self.sent_rx.recv() => {
                    self.on_sent(peer, order, result)
                }
                _ = tick.tick() => self.on_tick().await,
            };
            if let Err(e) = result {
                warn!(error = %e, "database error");
                self.notice(e.to_string());
            }
        }
        self.node.shutdown().await;
    }

    fn update(&self, update: Update) {
        let _ = self.updates.send(update);
    }

    fn notice(&self, text: impl Into<String>) {
        self.update(Update::Notice(text.into()));
    }

    fn is_friend(&self, peer: PeerId) -> bool {
        self.contacts.get(&peer).is_some_and(|c| c.standing == Standing::Friend)
    }

    async fn on_tick(&mut self) -> Result<(), StoreError> {
        if let Ok(stats) = self.node.stats().await {
            let connected = |server: &&SocketAddr| {
                stats.peers.iter().any(|p| p.path == Path::Direct { addr: **server })
            };
            let network = Network {
                address: self.node.address().await.to_string(),
                connections: stats.peers.len(),
                servers: self.settings.servers.iter().filter(connected).copied().collect(),
            };
            if network != self.network {
                self.network = network.clone();
                self.update(Update::Network(network));
            }
        }
        // Repeat what was not confirmed the first time.
        for peer in self.outbox.clone() {
            self.send_next(peer)?;
        }
        Ok(())
    }

    // ------------------------------------------------------------ commands

    async fn on_command(&mut self, command: Command) -> Result<(), StoreError> {
        match command {
            Command::SetName(name) => {
                self.settings.name = clean_name(&name);
                self.save_settings()?;
                for peer in self.online.keys().copied().collect::<Vec<_>>() {
                    self.introduce_to(peer);
                }
            }
            Command::SetAppearance(appearance) => {
                self.settings.appearance = appearance;
                self.save_settings()?;
            }
            Command::AddServer(addr) => {
                if !self.settings.servers.contains(&addr) {
                    self.settings.servers.push(addr);
                    self.save_settings()?;
                }
                let _ = self.node.add_seed(addr).await;
            }
            Command::RemoveServer(addr) => {
                self.settings.servers.retain(|server| *server != addr);
                self.save_settings()?;
                let _ = self.node.remove_seed(addr).await;
            }
            Command::AddContact { address, alias } => self.add_contact(address, alias).await?,
            Command::Rename { peer, alias } => {
                self.change_contact(peer, |contact| contact.alias = clean_name(&alias))?;
            }
            Command::Accept(peer) => self.befriend(peer).await?,
            Command::Block(peer) => {
                let _ = self.node.untrack(peer).await;
                self.change_contact(peer, |contact| {
                    contact.standing = Standing::Blocked;
                    contact.unread = 0;
                })?;
            }
            Command::Delete(peer) => {
                let _ = self.node.untrack(peer).await;
                self.store.delete_contact(peer)?;
                self.contacts.remove(&peer);
                self.outbox.remove(&peer);
                self.update(Update::ContactDeleted(peer));
            }
            Command::Load { peer, before } => {
                let messages = self.store.messages(peer, before, PAGE)?;
                let complete = messages.len() < PAGE;
                self.update(Update::Page { peer, messages, complete });
            }
            Command::MarkRead(peer) => {
                if self.contacts.get(&peer).is_some_and(|contact| contact.unread > 0) {
                    self.change_contact(peer, |contact| contact.unread = 0)?;
                }
            }
            Command::SendText { peer, text } => {
                if self.is_friend(peer) {
                    self.add_message(
                        peer,
                        Message {
                            id: rand::random(),
                            from_me: true,
                            sent_at: now(),
                            delivered: false,
                            content: Content::Text(text),
                        },
                    )?;
                    self.outbox.insert(peer);
                    self.send_next(peer)?;
                }
            }
            Command::SendFile { peer, path } => self.send_file(peer, path).await?,
            Command::AcceptFile { peer, id } => {
                let transfer = TransferId(id.to_be_bytes());
                if self.node.accept_file(peer, transfer).await.is_ok() {
                    self.set_file_state(peer, transfer, FileState::Transferring)?;
                }
            }
            Command::CancelFile { peer, id } => {
                let transfer = TransferId(id.to_be_bytes());
                let _ = self.node.cancel_file(peer, transfer).await;
                // A declined offer produces no event of its own.
                let reason = "cancelled".to_owned();
                self.set_file_state(peer, transfer, FileState::Failed { reason })?;
                self.transfers.remove(&(peer, transfer));
            }
        }
        Ok(())
    }

    fn save_settings(&self) -> Result<(), StoreError> {
        self.store.save_settings(&self.settings)?;
        self.update(Update::Settings(self.settings.clone()));
        Ok(())
    }

    // ------------------------------------------------------------ contacts

    async fn add_contact(&mut self, address: PeerAddress, alias: String) -> Result<(), StoreError> {
        let peer = address.peer_id;
        if peer == self.node.peer_id() {
            self.notice("This is your own address. Send it to a friend instead.");
            return Ok(());
        }
        let contact =
            self.contacts.entry(peer).or_insert_with(|| Contact::new(peer, Standing::Friend));
        if !alias.trim().is_empty() {
            contact.alias = clean_name(&alias);
        }
        for addr in address.addrs {
            if !contact.addrs.contains(&addr) {
                contact.addrs.push(addr);
            }
        }
        contact.addrs.truncate(MAX_ADDRS);
        self.befriend(peer).await
    }

    async fn befriend(&mut self, peer: PeerId) -> Result<(), StoreError> {
        let Some(contact) = self.contacts.get(&peer) else { return Ok(()) };
        let address = PeerAddress { peer_id: peer, addrs: contact.addrs.clone() };
        let _ = self.node.track(address).await;
        self.change_contact(peer, |contact| contact.standing = Standing::Friend)?;
        self.outbox.insert(peer);
        self.introduce_to(peer);
        self.send_next(peer)
    }

    /// Change a contact, save it and show the new version.
    fn change_contact(
        &mut self,
        peer: PeerId,
        change: impl FnOnce(&mut Contact),
    ) -> Result<(), StoreError> {
        let Some(contact) = self.contacts.get_mut(&peer) else { return Ok(()) };
        change(contact);
        self.store.save_contact(contact)?;
        let summary = summarize(&self.store, contact)?;
        self.update(Update::Contact(summary));
        Ok(())
    }

    /// Tell a connected friend our name.
    fn introduce_to(&self, peer: PeerId) {
        if !self.is_friend(peer) || !self.online.contains_key(&peer) {
            return;
        }
        let packet = Packet::Profile { name: self.settings.name.clone() }.encode();
        let node = self.node.clone();
        tokio::spawn(async move { node.send(peer, packet.into()).await });
    }

    // ------------------------------------------------------------ messages

    fn add_message(&mut self, peer: PeerId, message: Message) -> Result<Option<Order>, StoreError> {
        let Some(order) = self.store.add_message(peer, &message)? else { return Ok(None) };
        let unread = !message.from_me;
        self.update(Update::Message { peer, order, message });
        self.change_contact(peer, |contact| contact.unread += u32::from(unread))?;
        Ok(Some(order))
    }

    /// Send the oldest undelivered message to a peer, if possible now.
    /// One at a time keeps them in order.
    fn send_next(&mut self, peer: PeerId) -> Result<(), StoreError> {
        if !self.is_friend(peer) || !self.online.contains_key(&peer) || self.sending.contains(&peer)
        {
            return Ok(());
        }
        let Some((order, message)) = self.store.next_undelivered(peer)? else {
            self.outbox.remove(&peer);
            return Ok(());
        };
        let Content::Text(text) = message.content else { return Ok(()) };
        let packet = Packet::Text { id: message.id, sent_at: message.sent_at, text }.encode();
        self.sending.insert(peer);
        let (node, sent) = (self.node.clone(), self.sent_tx.clone());
        tokio::spawn(async move {
            let result = node.send(peer, packet.into()).await;
            let _ = sent.send((peer, order, result));
        });
        Ok(())
    }

    fn on_sent(
        &mut self,
        peer: PeerId,
        order: Order,
        result: Result<(), NodeError>,
    ) -> Result<(), StoreError> {
        self.sending.remove(&peer);
        match result {
            Ok(()) => {
                let delivered = |message: &mut Message| message.delivered = true;
                if let Some(message) = self.store.update_message(peer, order, delivered)? {
                    self.update(Update::Message { peer, order, message });
                }
                self.send_next(peer)
            }
            // It stays in the outbox and is repeated.
            Err(e) => {
                debug!(peer = %peer.short(), error = %e, "message not delivered yet");
                Ok(())
            }
        }
    }

    // -------------------------------------------------------------- events

    async fn on_event(&mut self, event: NodeEvent) -> Result<(), StoreError> {
        match event {
            NodeEvent::PeerConnected { peer, path } => {
                self.set_path(peer, path)?;
                self.introduce_to(peer);
                self.send_next(peer)?;
            }
            NodeEvent::PathChanged { peer, path } => self.set_path(peer, path)?,
            NodeEvent::PeerDisconnected { peer } => {
                self.online.remove(&peer);
                self.update(Update::Presence { peer, path: None });
            }
            NodeEvent::Message { peer, id, body } => {
                if self.on_packet(peer, Packet::decode(&body))? {
                    let _ = self.node.acknowledge(peer, id).await;
                }
            }
            NodeEvent::Transfer(event) => self.on_transfer(event).await?,
        }
        Ok(())
    }

    fn set_path(&mut self, peer: PeerId, path: Path) -> Result<(), StoreError> {
        self.online.insert(peer, path);
        self.update(Update::Presence { peer, path: Some(path) });
        // Remember where the friend is, for the next start.
        if let Path::Direct { addr } = path
            && let Some(contact) = self.contacts.get_mut(&peer)
            && contact.addrs.first() != Some(&addr)
        {
            contact.addrs.retain(|known| *known != addr);
            contact.addrs.insert(0, addr);
            contact.addrs.truncate(MAX_ADDRS);
            self.store.save_contact(contact)?;
        }
        Ok(())
    }

    /// Process a packet. Returns whether the sender should stop repeating it.
    fn on_packet(&mut self, peer: PeerId, packet: Option<Packet>) -> Result<bool, StoreError> {
        let Some(packet) = packet else {
            warn!(peer = %peer.short(), "ignoring a malformed packet");
            return Ok(true);
        };
        match self.contacts.get(&peer).map(|contact| contact.standing) {
            Some(Standing::Blocked) => return Ok(true),
            Some(_) => {}
            None => {
                let is_request = |c: &&Contact| c.standing == Standing::Request;
                if packet == Packet::Unknown
                    || self.contacts.values().filter(is_request).count() >= MAX_REQUESTS
                {
                    return Ok(false);
                }
                self.contacts.insert(peer, Contact::new(peer, Standing::Request));
                if let Some(&path) = self.online.get(&peer) {
                    self.set_path(peer, path)?;
                }
            }
        }
        match packet {
            Packet::Text { id, sent_at, text } => {
                self.add_message(
                    peer,
                    Message {
                        id,
                        from_me: false,
                        sent_at: sent_at.clamp(0, now()),
                        delivered: true,
                        content: Content::Text(text),
                    },
                )?;
            }
            Packet::Profile { name } => {
                debug_assert!(name.chars().count() <= MAX_NAME);
                self.change_contact(peer, |contact| contact.nickname = name)?;
            }
            Packet::Unknown => {}
        }
        Ok(true)
    }

    // --------------------------------------------------------------- files

    async fn send_file(&mut self, peer: PeerId, path: PathBuf) -> Result<(), StoreError> {
        let Some(name) = path.file_name().map(|name| name.to_string_lossy().into_owned()) else {
            return Ok(());
        };
        if !self.is_friend(peer) || !self.online.contains_key(&peer) {
            self.notice("Files can only be sent while your friend is online.");
            return Ok(());
        }
        let size = match tokio::fs::metadata(&path).await {
            Ok(metadata) if metadata.is_file() => metadata.len(),
            Ok(_) => {
                self.notice(format!("{name} is a folder. Only files can be sent."));
                return Ok(());
            }
            Err(e) => {
                self.notice(format!("Cannot read {name}: {e}"));
                return Ok(());
            }
        };
        match self.node.send_file(peer, path).await {
            Ok(transfer) => self.add_file(peer, transfer, true, name, size)?,
            Err(e) => self.notice(format!("Cannot send {name}: {e}")),
        }
        Ok(())
    }

    fn add_file(
        &mut self,
        peer: PeerId,
        transfer: TransferId,
        from_me: bool,
        name: String,
        size: u64,
    ) -> Result<(), StoreError> {
        let order = self.add_message(
            peer,
            Message {
                id: MessageId::from_be_bytes(transfer.0),
                from_me,
                sent_at: now(),
                delivered: true,
                content: Content::File { name, size, state: FileState::Offered },
            },
        )?;
        if let Some(order) = order {
            self.transfers.insert((peer, transfer), order);
        }
        Ok(())
    }

    fn set_file_state(
        &mut self,
        peer: PeerId,
        transfer: TransferId,
        new: FileState,
    ) -> Result<(), StoreError> {
        let Some(&order) = self.transfers.get(&(peer, transfer)) else { return Ok(()) };
        let changed = self.store.update_message(peer, order, |message| {
            if let Content::File { state, .. } = &mut message.content {
                *state = new;
            }
        })?;
        if let Some(message) = changed {
            self.update(Update::Message { peer, order, message });
        }
        Ok(())
    }

    async fn on_transfer(&mut self, event: TransferEvent) -> Result<(), StoreError> {
        match event {
            TransferEvent::Offered { peer, id, name, size } => {
                if self.is_friend(peer) {
                    self.add_file(peer, id, false, name, size)?;
                } else {
                    let _ = self.node.cancel_file(peer, id).await;
                }
            }
            TransferEvent::Progress { peer, id, direction, done, total } => {
                if direction == Direction::Outgoing && done < total {
                    // The first progress tells that the offer was accepted.
                    self.mark_transferring(peer, id)?;
                }
                let id = MessageId::from_be_bytes(id.0);
                self.update(Update::Progress { id, done, total });
            }
            TransferEvent::Completed { peer, id, path, .. } => {
                self.set_file_state(peer, id, FileState::Done { path })?;
                self.transfers.remove(&(peer, id));
            }
            TransferEvent::Failed { peer, id, reason, .. } => {
                let reason = reason.to_string();
                self.set_file_state(peer, id, FileState::Failed { reason })?;
                self.transfers.remove(&(peer, id));
            }
        }
        Ok(())
    }

    fn mark_transferring(&mut self, peer: PeerId, id: TransferId) -> Result<(), StoreError> {
        let Some(&order) = self.transfers.get(&(peer, id)) else { return Ok(()) };
        let current = self.store.messages(peer, order + 1, 1)?;
        let offered = current.iter().any(|(_, message)| {
            matches!(message.content, Content::File { state: FileState::Offered, .. })
        });
        if offered { self.set_file_state(peer, id, FileState::Transferring) } else { Ok(()) }
    }
}

fn summarize(store: &Store, contact: &Contact) -> Result<Summary, StoreError> {
    let last = store.messages(contact.peer, Order::MAX, 1)?.pop();
    Ok(Summary {
        contact: contact.clone(),
        last: last.map(|(_, message)| (message.sent_at, message.preview())),
    })
}

/// Start the node on the wanted address. Without one, prefer the well-known
/// port but do not insist on it.
async fn start_node(
    mut config: NodeConfig,
    listen: Option<SocketAddr>,
) -> Result<(NodeHandle, mpsc::Receiver<NodeEvent>), NodeError> {
    config.listen = listen.unwrap_or(config.listen);
    match ceky_node::start(config.clone()).await {
        Err(NodeError::Transport(e)) if listen.is_none() => {
            debug!(error = %e, "the usual port is taken, using another one");
            config.listen = (Ipv4Addr::UNSPECIFIED, 0).into();
            ceky_node::start(config).await
        }
        result => result,
    }
}

#[cfg(test)]
mod tests;
