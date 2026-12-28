//! CekyChat, a peer-to-peer messenger.
//!
//! ```text
//! main ── app ── ui            what the user sees
//!          │
//!          │ Command ▲ Update
//!          ▼         │
//!        backend ── store      what is remembered
//!          │
//!        ceky-node             the network
//! ```

// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod format;
mod model;
mod packet;
mod store;
mod theme;
mod ui;

use app::App;
use backend::Config;
use clap::Parser;
use iced::{Settings, Size, window};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

/// A peer-to-peer messenger without servers.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Directory for keys, messages and received files. Use different ones to
    /// run several instances on one computer.
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,

    /// Port to listen on [default: 9741, or a free one if that is taken]
    #[arg(long)]
    port: Option<u16>,
}

fn main() -> iced::Result {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("warn,cekychat=info,ceky_node=info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let config = config(Args::parse());
    let window = window::Settings {
        size: Size::new(1080.0, 720.0),
        min_size: Some(Size::new(760.0, 480.0)),
        ..window::Settings::default()
    };
    iced::application(move || App::new(config.clone()), App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .settings(Settings {
            fonts: ui::FONT_FILES.map(Into::into).to_vec(),
            default_font: ui::FONT,
            default_text_size: ui::BODY.into(),
            antialiasing: true,
            ..Settings::default()
        })
        .window(window)
        .run()
}

fn config(args: Args) -> Config {
    let (data_dir, download_dir) = match args.data_dir {
        // Keep everything together, so instances do not mix.
        Some(dir) => (dir.clone(), dir.join("downloads")),
        None => {
            let data = directories::ProjectDirs::from("", "", "CekyChat")
                .map_or_else(|| "CekyChat".into(), |dirs| dirs.data_dir().to_owned());
            let downloads = directories::UserDirs::new()
                .and_then(|dirs| dirs.download_dir().map(|dir| dir.join("CekyChat")))
                .unwrap_or_else(|| data.join("downloads"));
            (data, downloads)
        }
    };
    Config {
        data_dir,
        download_dir,
        listen: args.port.map(|port| (Ipv4Addr::UNSPECIFIED, port).into()),
        detect_nat: true,
    }
}
