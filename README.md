# CekyChat

CekyChat is a modern, fully decentralized, and secure peer-to-peer (P2P) messaging application built with Rust and Iced.

What makes CekyChat truly special is that it is **powered entirely by our custom-built P2P engine: [cekyP2P](https://github.com/cekYc/ceky-p2p)**. Instead of relying on centralized servers or third-party networking solutions, CekyChat utilizes a robust, end-to-end encrypted, and DHT-enabled network architecture built from scratch.

## Features

- **True Peer-to-Peer:** No central servers. All messages are routed directly between peers using the `cekyP2P` engine.
- **End-to-End Encryption:** Powered by Noise Protocol Framework (XX Pattern) with Ed25519 identity verification and X25519 key exchange.
- **DHT (Distributed Hash Table):** Find and connect to your friends using only their unique **Peer ID**, without needing to know their current IP address.
- **Modern UI:** Built with [Iced](https://github.com/iced-rs/iced), featuring a responsive, hardware-accelerated interface with dark and light themes.
- **Local-First Storage:** All your contacts and message histories are securely stored on your own device using `redb`.

## How It Works

CekyChat acts as a graphical frontend for the `cekyP2P` ecosystem. When you run CekyChat:
1. It initializes a local `ceky-node` instance.
2. It generates a unique cryptographic `identity.key` (if it doesn't exist) which serves as your permanent address (Peer ID) on the network.
3. The application connects to the P2P network and maintains a secure event loop using Tokio.

## Getting Started

### Prerequisites
- [Rust](https://rustup.rs/) (edition 2024 compatible)

### Installation & Running

Clone the repository and run the application:

```bash
git clone https://github.com/cekYc/CekyChat.git
cd CekyChat
cargo run
```

### Running Multiple Instances Locally (Testing)
If you want to test the application locally with multiple instances without port or database conflicts:

```bash
# Terminal 1 (Main node)
cargo run

# Terminal 2 (Test node in a different directory)
mkdir test_node
cd test_node
cargo run --manifest-path ../CekyChat/Cargo.toml -- --port 18181 --db test_node.redb
```

## Adding Contacts
You can add contacts using either their IP address (e.g., `127.0.0.1:9741`) or their **Peer ID** (e.g., `d647303843f55d2fe...`). When a Peer ID is used, the underlying `cekyP2P` engine's DHT implementation will automatically locate and route messages to that peer across the network.

## Powered by cekyP2P
This application relies on the following modular crates from our engine:
- `ceky-node`: Core P2P networking and state management.
- `ceky-crypto`: Noise protocol handshakes, encryption, and cryptographic identity.
- `ceky-protocol`: Wire-level frame serialization and message types.
- `ceky-transport`: TCP/UDP wrappers and socket management.
- `ceky-dht`: Kademlia-inspired routing and node lookup.
- `ceky-telemetry`: Network metrics and monitoring.

## License
MIT License
