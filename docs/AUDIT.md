# Ghosting: notes for a security reviewer

Written for someone who has never seen the code. Every claim names the file it is made in, so it can be checked.
Nobody outside the project has reviewed Ghosting yet. This document is a starting point, not evidence.
The shorter version for everybody is the [whitepaper](whitepaper.en.md).

- Version described: 0.10.0
- Languages: Rust (engine, relay, desktop), Kotlin (Android screens)
- Rule of the project: standard protocols and well-known libraries only; no cipher or handshake of our own

## 1. What to look at first

| Order | Where | Lines (about) | Why |
|---|---|---|---|
| 1 | `engine/src/pq.rs` | 400 | How libsignal's identity key is bound to our device id; storage for its keys |
| 2 | `engine/src/chat.rs`: `on_payload`, `accept`, `accept_list`, `on_group_key`, `apply_group` | 600 | Everything an attacker can send ends up here |
| 3 | `proto/src/envelope.rs` | 110 | The outer, sender-hiding layer |
| 4 | `engine/src/store.rs` | 300 | Password, recovery phrase, emergency password, file format |
| 5 | `engine/src/chat/call.rs`, `desktop/src/rtc.rs`, `android/.../Call.kt` | 1200 | Calls: signalling, keys, WebRTC settings |
| 6 | `relay/src/` | 1400 | What the server stores; anonymous endpoints; rate limits |
| 7 | `proto/src/desk.rs`, `relay/src/ticket.rs`, `engine/src/client/desk.rs` | 1000 | Reports of problems: a key per report, sealed to a key on the owner's signed board, answers signed |
| 7b | `relay/src/dash.rs`, `relay/src/dash/dash.js`, `relay/box/`, `engine/src/client/team.rs` | 1200 | The owner's dashboard: the only login and the only script we serve. Password, then a yes in the app; `box.wasm` is `proto/src/envelope.rs` for the browser (`relay/box/build.sh`) |
| 8 | `engine/src/clean.rs`, `engine/src/update.rs`, `engine/src/tor.rs` | 1070 | Parsers of untrusted files; signed updates; built-in Tor |

## 2. What is protected, and from whom

| Attacker | Should not be able to | Can still |
|---|---|---|
| Relay operator, or someone who took over the server | Read content, names, file names; learn who sent an envelope; add a device to an account; swap a key unnoticed; publish a fake update | See addresses, times, padded sizes, which devices form an account; delay, drop or withhold messages; withhold one-time keys, so that the last-resort bundle is used; answer "account unknown" |
| Someone listening on the network | Read or link anything beyond "this address uses the relay" | See that, and the timing and padded size of traffic |
| Someone recording today for a quantum computer later | Open sessions between two 0.6.0 devices, envelopes or TLS | Forge nothing in the past: signatures are Ed25519, so only an attacker with a quantum computer *now* could impersonate |
| Someone with the device or its files, app lock on and locked | Read the profile without the password, phrase or platform key | Attack the password offline (Argon2id, 64 MiB, t=3) |
| A contact | Learn my IP address, also during a call; learn that I blocked them directly; ring or see my online state before I accept them | Keep, copy or photograph what I sent; ignore "delete for everyone", timers and view-once with a modified app |
| Someone with a group's invite link | Join without the inviter's device being online | Join while it is |

Out of scope: a compromised operating system, a hostile keyboard, someone watching the screen, a modified app at the
other end, global traffic correlation, and floods larger than the server's line.

## 3. Keys

| Key | Kind | Lives | Purpose |
|---|---|---|---|
| Account key | Ed25519 | Primary device only | Is the user's ID. Signs the list of devices (with a version, no going back) |
| Device key | Ed25519 | Each device | Is the device's id. Signs everything below |
| Signal identity | Curve25519 | Each device | PQXDH; signed by the device key with the prefix `ghosting-signal-identity:` |
| Prekey bundles | Curve25519 + Kyber1024 | Each device, public half at the relay | 20 one-time ones and a last resort renewed every 15 days; each bundle as a whole is signed by the device key (`ghosting-pqxdh:`) |
| Envelope key | X-Wing (X25519 + ML-KEM-768) | Each device | Outer layer; signed by the device key; the same for as long as the device exists |
| Group session | Megolm | Each sending device | Renewed after 100 messages and whenever members or devices change. Receivers delete a replaced one after 7 days |
| File key | AES-256-GCM | Inside the message | One per file |
| Call key | 32 random bytes | Inside the call's offer | Encrypts every frame of sound and picture |
| Data key | AES-256-GCM | In memory while unlocked | The local profile; wrapped by password, phrase, Windows Hello / DPAPI, Android Keystore |
| Report key | X-Wing | Reporter's device, or the address of a page on the website | One per report; its hash is the report's name at the relay |
| Owner key | Ed25519 + 32 random bytes | The owner's Ghosting account, on all its devices and in its backup; the public half in `proto/desk.json` | Signs the board (desk keys, team, announcements; numbered, no going back) and the team's passes. The relay knows the hash of the random part |
| Desk key | X-Wing + Ed25519 | Everybody on the team, on all their devices and in their backups; sent in end-to-end encrypted messages | Opens reports, signs answers. A new one whenever somebody leaves the team |
| Dashboard session | X-Wing, one pair on each side | Memory of the browser's page and of the owner's app | Reports to the browser, wishes to the app. The browser's is compared by six digits (20 bits, one try per yes) |
| Update key | Ed25519, password-encrypted | Developer's computer only | Signs `update.json` |

## 4. A message, step by step

1. The app looks up the recipient's signed device list (`POST /v2/devices`) and verifies it against the account id, which
   *is* the public key the user added. A list with a lower version than one already seen is refused.
2. For each device without a session it fetches a prekey bundle (`POST /v2/keys`) and checks the device's signature over it.
3. The message is encrypted once per device with Signal's `libsignal-protocol` 0.99.4: PQXDH to begin, then the Triple
   Ratchet (Double Ratchet and SPQR). Our own code there is only storage and the binding of identities.
4. Result and sender's device id are padded (powers of two, at least 4 KiB) and sealed for the receiving device with HPKE
   (RFC 9180, X-Wing, ChaCha20-Poly1305), with the receiving device's id as associated data.
5. It goes to `POST /v2/send`: no account, no cookie, no user agent. The relay learns only the receiving device.
6. The receiver opens the envelope, checks that the claimed sending device is in that account's signed list, decrypts,
   and only then treats the claimed sender as proven.

Groups: the message is encrypted once with Megolm and the result sent to every device; the Megolm key travels over the
pairwise sessions. The sender of a group message is whoever sent that key pairwise, not what the message says. A message
number is accepted once. Receivers keep each session under the device that sent its key, so a member can't hand on somebody else's key as
their own (`a_member_cannot_pass_as_the_author_of_what_others_say`).

Linking a device: the code it shows holds its id and 16 random bytes. What the primary device sends must repeat them, because the relay
knows the id too and could otherwise claim the new device for an account of its own (`the_relay_cannot_link_a_new_device_to_an_account_of_its_own`).

What others can leave on a device is limited: messages that wait for a key, devices per account, length of every field
(`nobody_can_fill_this_device_or_replace_its_files`).

**Older apps.** Between a 0.6.0 and a 0.5.x device, Olm (vodozemac: 3DH and Double Ratchet, not post-quantum) is used, inside the
same post-quantum envelope. Once a device has spoken PQXDH with us we never go back to Olm with it (`Keys::met`). Before that,
a hostile relay can withhold the post-quantum bundle and so force Olm for a first contact: see section 8.

## 5. Post-quantum coverage

| Layer | Key agreement | Forward secrecy against a quantum computer |
|---|---|---|
| Pairwise messages (0.6.0 on both sides) | PQXDH (Curve25519 + Kyber1024), then SPQR (ML-KEM-768) | Yes |
| Group keys | Travel over the above | From one Megolm session to the next (100 messages) |
| Files, call keys | Keys travel over the above; AES-GCM | As the message that carried them |
| Envelope | X-Wing | **None**: one key per device, never renewed |
| TLS to the relay | X25519MLKEM768 where offered | Yes |
| Calls | WebRTC's DTLS is classical; the frame key inside is not | One key per call |
| Identity (who signs) | Ed25519 | Not applicable; **classical** |
| Built-in Tor | As the Tor network offers | As the Tor network offers |

## 6. Calls

- Offer, answer and "ended" are ordinary encrypted messages (`Body::Call`), so the DTLS fingerprints inside the SDP
  are authenticated by the same sessions. Only accepted contacts can ring. An offer older than 60 s only becomes "Missed call".
- `iceTransportPolicy = relay`: sound and picture always go through coturn on our server. The only addresses in the SDP are the
  server's; the test `a_call_goes_through_the_server` checks this.
- Names and passwords for the TURN server come from `POST /v2/turn`: valid for 12 hours, random, tied to no account
  (`draft-uberti-behave-turn-rest`, HMAC-SHA1, which is what coturn implements).
- coturn (`deploy/turnserver.conf`) may only forward to its own address, so it is no proxy into other networks. It keeps no log.
  **While a call lasts it sees the addresses of everyone in it, and so could tell who talks to whom.** It can't see or hear anything.
- Every encoded frame is encrypted with AES-GCM (WebRTC's FrameCryptor) under a random key from the offer. FrameCryptor derives a
  **128-bit** key from it with PBKDF2 and a fixed salt.
- Opus runs at a constant bit rate, because packet sizes of a variable one can give away spoken words.
- A call between two that drops is set up anew inside the same call (`Part::Again`/`Back`/`Lost`): only the caller offers, each time with a new
  random key and new WebRTC connection, over the same encrypted messages. After 60 s without a connection the call ends.
- Groups, up to eight people (`engine/src/chat/room.rs`): everyone has a connection of this kind with each of the others, each with a key of its own
  that only those two get. There is no key for the whole call, so none has to change when somebody leaves. "I'm in the call" goes to the
  group's members; offers only from people in the group, to someone who is in the call. Whoever is taken out of the group is cut off by each of the others.
- A shared screen (`desktop/src/screen.rs`) takes the place of the camera's track on the same sender, so it goes through the same FrameCryptor
  (tested in `rtc.rs`). `Part::Camera { screen }` only tells the other side how to show it. Capturing runs only between the user's choice in the
  dialog and the end of sharing, of the camera's return or of the call; nothing is written to disk. Our own windows aren't offered. Notifications
  are without names and content while it lasts. The small pictures in the dialog come from GDI and stay in memory until it closes.
- The size of video packets isn't hidden: whoever watches the line can tell when much moves.
- Calls are refused while Tor or a proxy is on, rather than going around it.

## 7. The relay

Rust, axum, SQLite. Stores envelopes until the device confirms them, 14 days at most, with the time rounded to the hour. No access
log. A device that hasn't connected for 180 days is forgotten; an account's signed list of devices stays, so that a removed device can't put an old
one back. Caddy in front terminates TLS and logs nothing either. Accounts are proven with a signed challenge on the WebSocket; sending,
lookups and files are anonymous. Limits per address (requests, bytes stored, requests at once, open connections) are kept in memory for about
an hour, up to seven after hundreds of megabytes. Files go through a temporary file, never whole through memory. When space runs out, files are refused first and keys last. The settings are in `deploy/`; the
systemd unit gives the program no home, no capabilities, no core dumps and no swap.

## 8. Known weaknesses and decisions we would like a second opinion on

1. **Downgrade at first contact**: the relay can hide the PQXDH bundle and get Olm, for as long as 0.5.x is supported. The envelope
   stays post-quantum. To be removed together with Olm.
2. **Signatures are Ed25519** throughout, since the ID is the key.
3. **Two protocols side by side** (Olm and Signal) are more code than one.
4. **Primary device**: losing it without the 12 words or a backup means that devices can no longer be managed; there is no way to rotate an account key.
   Making another device the main one copies the account key to it (`engine/src/chat/keep.rs`); whoever held it before could have kept it.
   The same goes for signing in with the 12 words (`engine/src/client/safe.rs`, `relay/src/main.rs` `safe_*`): the copy at the relay holds the
   account key (and the desk key, for the team) under a key that comes from the words, and from the extra password if there is one.
5. **The envelope key is never renewed.** Who takes it from an unlocked device can tell from envelopes recorded earlier who sent them.
   The messages inside stay protected by the ratchet (for a 0.5.x peer: by Olm, which is not post-quantum).
6. **Device lists are not transparent**: the relay can show an old list for 60 s, or none. It can't show a false one.
7. **Read receipts and "typing" can't be turned off** (a product decision; one to one only for people who accepted each other).
8. **"Typing" and receipts are marked as such to the relay**, so that they don't wake sleeping phones.
9. **App lock off** (the default for new profiles since 0.7.0; the user's choice): the data key is then wrapped only by DPAPI or Android Keystore, and any program in the same Windows account can unwrap it.
10. **libwebrtc and libsignal are large**. libwebrtc comes prebuilt: from LiveKit for Windows (SHA-256 pinned in
   `tools/get-webrtc.ps1`), from webrtc-sdk on Maven for Android.
11. The Windows installer is not code-signed. Updates are: Ed25519 over version, size and SHA-256 (`engine/src/update.rs`).
    The checksums of each release are signed with the same key in OpenSSH's format (`engine/examples/sign.rs`, `releases/`); the two kinds of
    message begin differently, so one can't pass for the other. Builds are not reproducible yet.
12. **Reports written on the website reach the server as text** and are sealed there. Their page's address holds the key, so the server
    sees it again whenever the page is opened. Reports from the app are sealed on the device.
13. **The dashboard's script comes from the server.** Who takes the server over can change it, read what the owner opens in it from then on, and
    ask the app for things in the owner's name. Answers, closing and deleting need no further yes; the dev role and announcements do.
14. **Identity is checked by people** (`safety_number`, `same_identity` in `engine/src/chat.rs`): 60 digits from SHA-512 over both account keys.
    Until they do, whoever swapped an ID on its way to the user stays unnoticed.

## 9. Dependencies

`cargo audit`, 25 December 2026: two advisories, neither reachable as far as we can tell.

| Advisory | Where from | Our view |
|---|---|---|
| RUSTSEC-2023-0071, `rsa` 0.9 (timing of private-key operations) | Arti (built-in Tor) | A Tor client only *verifies* with RSA; it has no RSA private key. No fixed 0.9 exists |
| RUSTSEC-2026-0387, `crypto-bigint` 0.5 | In `Cargo.lock` only | `cargo tree` finds it in no program we build |

The rest are notices about unmaintained packages. `deploy/licenses.py` lists every package that ends up in the apps.

## 10. Building and testing

Windows 11, Rust stable, Visual Studio's C++ tools, Android SDK and NDK, WSL Ubuntu 24.04 for the relay.

```powershell
.\tools\get-protoc.ps1
```
```powershell
.\tools\get-webrtc.ps1
```
```powershell
cargo test --workspace
```
```powershell
.\android\build-rust.ps1
```

Tests worth reading: `engine/src/chat.rs` (a relay in memory with several devices, replays, revocation, strangers, junk),
`relay/src/main.rs` (the real relay with real clients, floods, malformed input), `desktop/src/rtc.rs` (a call between two real WebRTC
stacks: heard and seen with the key, nothing with another one; and three people in a group). `FUZZ=25000` makes the junk tests run for longer.
`fuzz/` has cargo-fuzz targets (Linux, nightly) for everything that reads a file or a message from somebody else.
Ignored by default because they need the network: `through_tor`, `a_call_goes_through_the_server`.

## 11. Questions we would ask

- Is binding libsignal's identity key to our Ed25519 device key by two prefixed signatures sound, also against unknown key share?
- Is there a way to make `on_payload` accept something from a device that has been revoked, or before its list is known?
- Can the order "receipt, typing, call, message" reaching the relay be used to link a sender to a receiver better than we say in section 2?
- Do the fixed salt and 128-bit key of FrameCryptor matter, with a random 32-byte secret per call?
- What does a hostile SDP, thumbnail, picture, video or document reach before it is checked?
