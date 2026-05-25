use ceky_node::node::{NodeHandle, start_node};
use ceky_node::config::ResolvedConfig;
use ceky_telemetry::{GlobalMetrics, LogMessage};
use std::sync::Arc;
use iced::subscription::{self, Subscription};
// 

pub async fn init_engine(port: Option<u16>) -> NodeHandle {
    let mut config = ResolvedConfig::default();
    if let Some(p) = port {
        let mut tcp = config.tcp_addr;
        tcp.set_port(p);
        config.tcp_addr = tcp;
        
        let mut udp = config.udp_addr;
        udp.set_port(p);
        config.udp_addr = udp;
    }
    let metrics = Arc::new(GlobalMetrics::new());
    
    // We don't necessarily render logs in UI yet, but we need the channel to start the node
    let (_log_tx, log_rx) = crossbeam_channel::unbounded::<LogMessage>();

    start_node(config, metrics, log_rx)
        .await
        .expect("Failed to start P2P node")
}

#[derive(Debug, Clone)]
pub enum P2pEvent {
    PeerConnected(String),
    MessageReceived { peer: String, message: String },
    FileOfferReceived { peer: String, file_name: String, size: u64 },
    Other(()),
}

// Subscribes to the broadcast channel and yields P2pEvent
pub fn p2p_subscription(handle: &NodeHandle) -> Subscription<P2pEvent> {
    struct P2pWorker;
    
    let event_rx = handle.event_rx.resubscribe();
    
    subscription::unfold(
        std::any::TypeId::of::<P2pWorker>(),
        event_rx,
        |mut rx| async move {
            loop {
                if let Ok(event) = rx.recv().await {
                    let p2p_event = match event["event"].as_str().unwrap_or("") {
                        "peer_connected" => {
                            let peer = event["peer"].as_str().unwrap_or("Unknown").to_string();
                            P2pEvent::PeerConnected(peer)
                        },
                        "file_offer_received" => {
                            let peer = event["peer"].as_str().unwrap_or("Unknown").to_string();
                            let file_name = event["file_name"].as_str().unwrap_or("Unknown").to_string();
                            let size = event["total_size"].as_u64().unwrap_or(0);
                            P2pEvent::FileOfferReceived { peer, file_name, size }
                        },
                        "message_received" => {
                            let peer = event["peer"].as_str().unwrap_or("Unknown").to_string();
                            let message = event["message"].as_str().unwrap_or("").to_string();
                            P2pEvent::MessageReceived { peer, message }
                        },
                        _ => P2pEvent::Other(()),
                    };
                    return (p2p_event, rx);
                }
            }
        },
    )
}
