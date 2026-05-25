mod app;
mod db;
mod p2p_bridge;
mod theme;

use iced::{Application, Settings};
use std::sync::Arc;
use app::{CekyChatApp, Flags};

#[tokio::main]
async fn main() -> iced::Result {
    // Basic argument parsing for local testing
    let args: Vec<String> = std::env::args().collect();
    let mut db_path = "ceky_chat.redb".to_string();
    let mut port = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--db" => {
                if i + 1 < args.len() {
                    db_path = args[i + 1].clone();
                    i += 1;
                }
            }
            "--port" => {
                if i + 1 < args.len() {
                    if let Ok(p) = args[i + 1].parse::<u16>() {
                        port = Some(p);
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    // 1. Initialize local DB
    let db = match db::Db::new(&db_path) {
        Ok(db) => Arc::new(db),
        Err(e) => panic!("Failed to initialize redb at {}: {}", db_path, e),
    };

    // 2. Start P2P node
    let node_handle = Arc::new(p2p_bridge::init_engine(port).await);

    // 3. Start Iced application
    let flags = Flags {
        db,
        node_handle,
    };

    CekyChatApp::run(Settings::with_flags(flags))
}
