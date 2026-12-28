# CekyChat

A messenger without servers. Messages and files go directly from you to your friends, encrypted end
to end. There is no account, no phone number, and nobody in between who stores what you write.

It runs on [cekyP2P](https://github.com/cekYc/ceky-p2p), a peer-to-peer engine written from scratch
in Rust, with an interface made with [Iced](https://github.com/iced-rs/iced).

| Light | Dark |
|---|---|
| ![Conversation in light mode](docs/light.png) | ![Conversation in dark mode](docs/dark.png) |

## Features

- **Private:** every connection is encrypted and both sides prove who they are
- **Works offline:** messages you write while a friend is away are delivered when you are both online
- **Honest check marks:** ✓✓ means that your friend's computer has stored the message
- **Files of any size:** the receiver decides, and interrupted transfers continue where they stopped
- **You decide who reaches you:** strangers have to ask first, and can be blocked
- **Yours:** conversations are stored on your computer only

## Install

You need [Rust](https://rustup.rs/) 1.95 or newer.

```bash
git clone https://github.com/cekYc/CekyChat.git
```

```bash
cd CekyChat
```

```bash
cargo run --release
```

On Linux, the usual desktop libraries are needed as well: `libxkbcommon`, `libwayland-client` or
`libxkbcommon-x11`, and a Vulkan or OpenGL driver. Without a working graphics driver the app falls
back to software rendering.

## Add a friend

1. Click the **add friend** button next to the search field
2. Copy your address and send it to your friend, for example by e-mail
3. Your friend pastes it into the same dialog. You get a request, accept it, done

An address looks like `ceky:d6473038…@192.168.1.20:9741`. The long part is your permanent identity.
The part after the `@` is where you can be found right now, and is only a hint.

### Over the internet

On the same network friends find each other by themselves. Between different networks, routers
usually block incoming connections, so one of these is needed:

- **A meeting point.** Any computer with a public address, such as a small rented server, running
  the engine's node program. Both of you add its address under *Settings → Meeting points*. It
  introduces you to each other, and passes your encrypted messages on if you cannot connect directly.

  ```bash
  cargo install --git https://github.com/cekYc/ceky-p2p.git ceky-node
  ```

  ```bash
  ceky-node --daemon
  ```

- **Port forwarding.** One of you forwards TCP port 9741 to their computer in the router settings.

## Your data

| System | Location |
|---|---|
| Windows | `%APPDATA%\CekyChat\data` |
| macOS | `~/Library/Application Support/CekyChat` |
| Linux | `~/.local/share/cekychat` |

- `identity.key` is your identity. Whoever has this file can pretend to be you, and if you lose it
  your friends have to add you again. Keep a backup in a safe place
- `chat.redb` holds your contacts and messages. It is not encrypted, so protect your computer

Received files are saved to `CekyChat` in your downloads folder.

## Several instances on one computer

Each instance needs its own data directory. This is the easiest way to try the app alone.

```bash
cargo run -- --data-dir /tmp/alice
```

```bash
cargo run -- --data-dir /tmp/bob
```

## Development

```
src/
├── main.rs       command line, window
├── app.rs        state of the window, reacts to clicks and updates
├── ui/           what it looks like
├── theme.rs      colors and styles
├── backend.rs    contacts, sending, receiving. Works without a window
├── packet.rs     what two apps say to each other
└── store.rs      the database
```

`app` and `backend` run independently and exchange `Command`s and `Update`s.

```bash
cargo test
```

The tests include complete conversations between two backends over the real network stack, and use
the interface by clicking and typing. To get pictures of the main screens:

```bash
CEKYCHAT_PICTURES=target cargo test app::
```

To work on the engine at the same time, add this to `Cargo.toml` without committing it:

```toml
[patch."https://github.com/cekYc/ceky-p2p.git"]
ceky-node = { path = "../ceky-p2p/crates/ceky-node" }
```

## License

MIT. The [Inter](https://rsms.me/inter/) font is licensed under the SIL Open Font License, the
[Lucide](https://lucide.dev/) icons under the ISC License.
