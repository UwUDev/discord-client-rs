> [!NOTE]
> This library follows Discord Phoenix, the official Rust client. It is not exactly the same yet, so be careful with important accounts.
> Bot accounts are not supported anymore.

# Discord client RS

This repository contains a collection of crates that provide tools for building Discord clients in Rust.

It tends to provide a high-level API for interacting with Discord's real-time WebSocket API and REST API, as well as a collection of structs and enums that represent the data structures used by Discord's API.

## Key Features

- **High-level API**
- **Automatic reconnection**
- **Event dispatching**
- **Guilds subscribing**
- **Zstd-stream decompression** support for Discord's compressed payloads
- **TLS impersonation** and **HTTP/2 (H2) mimicing** of Discord Phoenix to avoid detection
- **Built to look like Phoenix**, but no guarantee against detection, and your behaviour counts too
- **Automatic heartbeat** with sequence number handling
- **Captcha handling**
- **QR code login**
- **HTTP and SOCKS5 proxies** for REST and gateway
- **Phoenix build profiles**, fetched from [phoenix-extractor](https://github.com/UwUDev/phoenix-extractor)
- **Queue system and rate limiting**

## Crates

- **[discord_client_gateway](./discord_client_gateway)**: A high-level Rust implementation of the Discord gateway, designed to provide a connection to Discord's real-time WebSocket API. See the [README](./discord_client_gateway/README.md) for more information.
- **[discord_client_rest](./discord_client_rest)**: A high-level Rust implementation of the Discord REST API, designed to provide a connection to Discord's HTTP API. See the [README](./discord_client_rest/README.md) for more information.
- **[discord_client_structs](./discord_client_structs)**: A collection of structs and enums that represent the data structures used by Discord's API.
- **[discord_client_network](./discord_client_network)**: The HTTP and WebSocket clients that match Phoenix on the wire. See the [README](./discord_client_network/README.md).
- **discord_client_utils**: What both clients share, such as `x-super-properties` and profile download.
- **discord_client_macros**: The derive macros used by the structs.

## Dependencies

The versions on crates.io are older than this code, use git:

```toml
[dependencies]
discord_client_rest = { git = "https://github.com/UwUDev/discord-client-rs" }
discord_client_gateway = { git = "https://github.com/UwUDev/discord-client-rs" }
discord_client_structs = { git = "https://github.com/UwUDev/discord-client-rs" }
```
