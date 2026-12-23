# Hato contract v1

What self-hosted servers, the apps and Hato agree on. Everything here is
versioned: a breaking change gets `/v2` and a new ticket prefix.

All base64 in this document is **base64url without padding** (RFC 4648 §5).
JSON is UTF-8. Times are Unix seconds.

## 1. Parties

| Party | Holds | Never holds |
|---|---|---|
| App (iPhone) | its APNs device token, its ticket, its content key | Hato's keys |
| Its server (e.g. Turtle Ops) | the app's ticket and content key, sealed in a `push` notification channel | the device token, Hato's keys |
| Hato | the Apple key (`.p8`), the ticket keys | content keys, notification content, device tokens at rest, sender IPs at rest |

## 2. Register a device

`POST /v1/register`

```json
{"bundleId": "ch.totoluto.turtleops", "environment": "production", "deviceToken": "<hex APNs token>", "previousTicket": "<optional>"}
```

- `environment`: `production` or `sandbox` (Xcode and TestFlight debug builds use `sandbox`). The app must allow it.
- `deviceToken`: the APNs token in hex, 64 to 200 characters.
- `previousTicket`: the app's current ticket when renewing; it is revoked once the new one is issued.
- App Attest (`attestation`, `keyId`) is added in a later version for apps that require it; until then such apps refuse registration with `403 attest_required`.

`201`:

```json
{"ticket": "t1.<kid>.<sealed>", "ticketId": "<id>", "expiresAt": 1805800000}
```

The app stores the ticket in its Keychain and hands it, together with its
content key (section 5), to its own server. It registers again when fewer than
30 days are left, or when APNs gives it a new device token.

Errors: `400 invalid_request`, `403 app_disabled | environment_not_allowed | attest_required`, `404 unknown_app`, `429 rate_limited` (per IP: 10 registrations per hour).

## 3. Send a push

`POST /v1/push`

```json
{"ticket": "t1.<kid>.<sealed>", "payload": "<base64 ciphertext>", "collapseId": "monitor-8", "priority": "high"}
```

- `payload`: the encrypted content (section 5), at most 3000 characters.
- `collapseId` (optional, max 64 bytes): newer pushes with the same ID replace older ones on the phone.
- `priority` (optional): `high` (default, delivered now) or `normal` (may be delayed to save battery).

Answers:

| Status | Body `error` | Meaning for the server |
|---|---|---|
| `200` | (`{"status":"sent"}`) | Apple accepted it. |
| `400` | `invalid_request` | Malformed body or payload too large. |
| `401` | `invalid_ticket` | Not a ticket, or sealed with an unknown key. Delete the channel. |
| `403` | `ticket_revoked`, `ticket_expired`, `app_disabled` | Stop sending; the app must register again. |
| `410` | `unregistered` | The app was removed or the token changed. Delete the channel. |
| `429` | `rate_limited` | Retry later (`Retry-After` header, seconds). Per ticket default 60 per hour, per app 600 per minute. |
| `502` | `apns_failed` | Apple or the network failed; retrying later is safe. |

## 4. Sign out

`DELETE /v1/ticket` with `{"ticket": "..."}` → `204`. Revokes the ticket; later
pushes with it answer `403 ticket_revoked`.

`GET /v1/health` → `200 {"status":"ok"}`.

## 5. Content encryption (between server and app)

Hato never decrypts this; it is here so both sides implement the same thing.

- The app creates a random 32-byte **content key** and keeps it in the Keychain shared with its Notification Service Extension.
- Plaintext: compact JSON `{"title": string, "body": string, "event"?: string, "ref"?: string}`. `ref` lets the app open the right screen (e.g. `monitor/8`).
- Encryption: AES-256-GCM, random 12-byte nonce, associated data `hato/content/v1`.
- `payload` = base64(nonce ‖ ciphertext ‖ 16-byte tag).

Test vector:

```
key       AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8          (bytes 0x00..0x1f)
nonce     0x000102030405060708090a0b
plaintext {"title":"Public website is down","body":"connect ECONNREFUSED 203.0.113.10:443","event":"uptime.down","ref":"monitor/8"}
payload   AAECAwQFBgcICQoLPCCicrGJpzm3Y8f-04URDqOh4laDEisZGA6WpXkGd9wjPIyewKVruk6GHILm6U1bmnklzhWY7Yh60X9KXafV3MAP6Er94BdSMmWaVNu7PcoUqKwUEw0nSsff67wMmdTo5Zw2kcpj5DjseViQcldMENQOFsSR6h24MFYWv26itRaqRIrIktieNjQ
```

## 6. What reaches the phone

Hato sends an APNs `alert` push to the app's bundle ID:

```json
{"aps": {"alert": {"title": "<app banner title>", "body": "<app banner body>"}, "mutable-content": 1, "sound": "default"}, "hato": "<payload>"}
```

The Notification Service Extension decrypts `hato` and replaces title and body.
If it can't (no key, wrong key, time out), the neutral banner from the app's
settings in Hato stays, e.g. "Turtle Ops" / "New notification".

## 7. Ticket format (Hato-internal)

Servers and apps treat tickets as opaque strings. For reference:

`t1.<kid>.<base64(nonce ‖ AES-256-GCM(ticket key, JSON))>` with associated data
`hato/ticket/v1/<kid>` and JSON
`{"id": "<16 random bytes, base64>", "app": "<bundle ID>", "env": "production|sandbox", "token": "<hex device token>", "iat": <issued>, "exp": <expires>}`.

Tickets are valid 90 days. Hato keeps the ticket ID, app, environment, times
and counters (not the token) so it can revoke tickets and show them in the web
interface.
