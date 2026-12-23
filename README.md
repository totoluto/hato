<div align="center">
  <img src="docs/assets/logo.svg" width="96" alt="Hato logo">
  <h1>Hato</h1>
  <p>A content-blind push relay for iOS apps whose servers are self-hosted.</p>
  <p>
    <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-ff9e64?style=flat-square">
    <img alt="React 19" src="https://img.shields.io/badge/React-19-7dcfff?style=flat-square">
    <img alt="SQLite" src="https://img.shields.io/badge/SQLite-3-7aa2f7?style=flat-square">
    <img alt="MIT" src="https://img.shields.io/badge/license-MIT-bb9af7?style=flat-square">
  </p>
</div>

![Overview](docs/assets/screenshots/overview.png)

<p align="center"><sub>All screenshots show a demo setup with sample data.</sub></p>

## Why

Apple only delivers pushes signed with the key of the app's publisher. A server running in someone's home lab doesn't have that key, so it can't reach the phone of the person who runs it. Hato (鳩, the carrier pigeon) holds the key and carries the message without reading it: the server sends an encrypted payload together with the device's ticket, Hato hands it to Apple, and the app decrypts it on the phone.

## What it does

- **No secrets in the app.** A device registers its push token and gets a sealed ticket back. Only that ticket can push to that one device of that one app; a reverse-engineered app build reveals nothing useful.
- **Content-blind by design.** Servers encrypt with a key that only the phone and the server know. Hato stores no content, no device tokens and no sender IP addresses.
- **One Apple key, many apps.** Register each app's bundle ID, choose its environments, fallback banner and limits per device and per app.
- **Answers servers can act on.** Expired, revoked and uninstalled tickets come back as clear errors, so servers clean up their channels on their own.
- **One admin, done properly.** No username, password plus authenticator code, rate-limited sign-in, server-side sessions you can end from the settings.
- **Alerts when it matters.** Rejected Apple key, failing deliveries and blocked sign-ins go to Discord, ntfy or any JSON webhook.
- **Small.** One Rust binary with the web interface built in and SQLite next to it, about 20 MB of memory.

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/assets/screenshots/deliveries.png" alt="Deliveries"><br><sub><b>Deliveries:</b> every push with Apple's answer</sub></td>
    <td width="50%"><img src="docs/assets/screenshots/delivery.png" alt="One delivery"><br><sub><b>Delivery:</b> reason, size and latency, never the content</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/assets/screenshots/tickets.png" alt="Tickets"><br><sub><b>Tickets:</b> one per app install, revocable</sub></td>
    <td width="50%"><img src="docs/assets/screenshots/app.png" alt="App settings"><br><sub><b>Apps:</b> bundle ID, fallback banner and limits</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/assets/screenshots/apps.png" alt="Apps"><br><sub><b>Apps:</b> environments and traffic per app</sub></td>
    <td width="50%"><img src="docs/assets/screenshots/settings.png" alt="Settings"><br><sub><b>Settings:</b> alerts, Apple key status and sessions</sub></td>
  </tr>
</table>

## How it works

```
iPhone app ──register (bundle ID, push token)───────▶ Hato ──▶ sealed ticket
iPhone app ──ticket + content key───────────────────▶ its own server
Server     ──ticket + encrypted payload─────────────▶ Hato ──Apple key──▶ APNs ──▶ iPhone
iPhone     ──Notification Service Extension decrypts and shows the real text
```

Servers and apps implement [docs/CONTRACT.md](docs/CONTRACT.md): endpoints, error codes, the content encryption and a test vector.

## Quick start

You need Docker with Compose, a domain for Hato behind a reverse proxy (the example uses Traefik) and an APNs key from your Apple developer account (Certificates, Identifiers & Profiles → Keys).

```bash
git clone https://github.com/totoluto/hato.git && cd hato
cp sample.env .env            # set the public URL and generate the keys
cp ~/Downloads/AuthKey_XXXXXXXXXX.p8 apns.p8
docker compose -f compose.example.yaml up -d --build
docker compose -f compose.example.yaml logs hato   # prints the one-time setup token
```

Open `https://<your domain>/setup`, enter the setup token, choose a password and scan the authenticator QR code. Then register your first app under **Apps**. Every setting is explained in [sample.env](sample.env).

Lost the password or the authenticator? Run `docker compose -f compose.example.yaml exec hato /hato reset-admin`, restart Hato and set it up again.

## Documentation

| Guide | |
|---|---|
| [Contract](docs/CONTRACT.md) | API for apps and servers, error codes, content encryption, test vector |
| [sample.env](sample.env) | Every configuration variable and how to generate the keys |
| [compose.example.yaml](compose.example.yaml) | Deployment behind Traefik |

## Development

```bash
cd web && pnpm install && pnpm build && cd ..   # the binary embeds web/dist
cargo test                                     # unit and end-to-end tests against a fake APNs
cargo run                                      # with the variables from sample.env
cd web && pnpm dev                             # UI on :5173, proxies /api and /v1 to :8080
```

For `pnpm dev`, set `HATO_PUBLIC_URL=http://localhost:5173` so the origin check accepts the dev server.

<p align="center"><sub>MIT © totoluto</sub></p>
