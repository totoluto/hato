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

<p align="center"><img src="docs/assets/flow.svg" alt="How Hato relays a push: the app registers and gets a sealed ticket, hands ticket and content key to its server, the server sends the encrypted payload with the ticket to Hato, Hato signs it for APNs, the phone decrypts it." width="920"></p>

Servers and apps implement [docs/CONTRACT.md](docs/CONTRACT.md): endpoints, error codes, the content encryption and a test vector.

## Quick start

You need a small Debian or Ubuntu server with systemd, a DNS record for Hato pointing at it, ports 80 and 443 open, and an APNs key from your Apple developer account (Certificates, Identifiers & Profiles → Keys). For a fresh VPS, [deploy/cloud-init.yaml](deploy/cloud-init.yaml) does all of this, plus SSH hardening, a firewall, automatic security updates and Vector for Turtle Ops.

```bash
sudo apt install caddy
A=hato-$(uname -m)-linux; U=https://github.com/totoluto/hato/releases/latest/download/$A
printf '%s\n' -----BEGIN\ PUBLIC\ KEY----- MCowBQYDK2VwAyEA31rSSS2b/e/V5LU+X/phcz1GundRnd2R9iBfFwqMy3c= -----END\ PUBLIC\ KEY----- > hato-release.pem
curl -fsSLO $U && curl -fsSLO $U.sig && openssl pkeyutl -verify -rawin -pubin -inkey hato-release.pem -in $A -sigfile $A.sig && sudo install -m 755 $A /usr/local/bin/hato
sudo hato install --domain push.example.com \
  --apns-key AuthKey_XXXXXXXXXX.p8 --apns-key-id XXXXXXXXXX --apns-team-id YYYYYYYYYY
```

`hato install` creates the `hato` user, writes `/etc/hato/hato.env` with fresh keys, a hardened systemd unit and the Caddy site (Let's Encrypt included), and starts everything. Run it again any time: it keeps the keys and only updates what you pass.

Run `sudo -u hato hato setup-token` and open `https://push.example.com/setup` with the one-time token it prints (valid for an hour), choose a password and scan the authenticator QR code. Then register your first app under **Apps**.

| Task | Command |
|---|---|
| Update to the latest release | `sudo hato update` (checks the release signature, rolls back if Hato doesn't come up) |
| Install a specific release | `sudo hato update v0.2.0` |
| Lost password or authenticator | `sudo -u hato hato reset-admin && sudo systemctl restart hato`, then `sudo -u hato hato setup-token` |
| Logs | `journalctl -u hato -f` |

Back up `/etc/hato/hato.env` (its keys open every ticket) and `/var/lib/hato/hato.db`.

<details>
<summary>With Docker instead</summary>

```bash
git clone https://github.com/totoluto/hato.git && cd hato
cp sample.env .env            # set the public URL and generate the keys
cp ~/Downloads/AuthKey_XXXXXXXXXX.p8 apns.p8
docker compose -f compose.example.yaml up -d --build   # behind Traefik
docker compose -f compose.example.yaml exec hato /hato setup-token   # one-time token for /setup
```

Every setting is explained in [sample.env](sample.env).
</details>

## Documentation

| Guide | |
|---|---|
| [Contract](docs/CONTRACT.md) | API for apps and servers, error codes, content encryption, test vector |
| [sample.env](sample.env) | Every configuration variable and how to generate the keys |
| [deploy/cloud-init.yaml](deploy/cloud-init.yaml) | A fresh Debian VPS: SSH keys only, firewall, updates, Caddy, Vector, Hato |
| [compose.example.yaml](compose.example.yaml) | Docker deployment behind Traefik |

Releases are built by [the release workflow](.github/workflows/release.yml) for x86_64 and aarch64 when a `v*` tag is pushed.

## Development

```bash
cd web && pnpm install && pnpm build && cd ..   # the binary embeds web/dist
cargo test                                     # unit and end-to-end tests against a fake APNs
cargo run                                      # with the variables from sample.env
cd web && pnpm dev                             # UI on :5173, proxies /api and /v1 to :8080
```

For `pnpm dev`, set `HATO_PUBLIC_URL=http://localhost:5173` so the origin check accepts the dev server.

<p align="center"><sub>MIT © totoluto</sub></p>
