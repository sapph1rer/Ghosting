# Ghosting

A private messenger for Windows and Android. Everything is encrypted on your device, and the server in between is a letter box that can't read what it passes on. No phone number, no e-mail address, no ads.

**[Download](https://ghostrelay.link/en/)** · [Security Whitepaper](docs/whitepaper.en.md) · [Privacy Policy](docs/privacy.en.md) · [Terms](docs/terms.en.md) · [Verify identity](docs/verify.en.md) · [Changelog](CHANGELOG.md) · [ภาษาไทย](README.th.md)

> No outside firm has reviewed Ghosting yet. The whitepaper says how it is built and which weaknesses we know.

## What it does

- One-to-one chats with Signal's own library (PQXDH, Triple Ratchet), groups with Megolm, and an outer envelope (HPKE, X-Wing) that hides the sender from the server
- Voice and video calls where neither side sees the other's IP address
- Several devices for one account, each with its own keys
- View-once photos, disappearing messages, stories, polls, voice messages, scheduled messages
- Tor built in, with one switch
- Everything on the device encrypted (Argon2id, AES-256-GCM), with an optional app lock, quick unlock and an emergency password

We use published protocols and well-known libraries, and design no cryptography of our own.

## What is where

| Folder | |
|---|---|
| `engine/` | The heart of both apps: cryptography, storage, network |
| `desktop/` | The Windows app (Rust, egui) |
| `android/`, `ffi/` | The Android app (Kotlin, Jetpack Compose) and its bridge to the engine |
| `relay/`, `proto/` | The server, and what app and server say to each other |
| `deploy/` | Setting up a server, building and signing a release |
| `releases/` | Signed checksums and build details of every version |
| `docs/` | The papers above, and [notes for a security reviewer](docs/AUDIT.md) |
| `web/` | The website |

## Build it

You need Windows 10 or 11, Rust (stable) and Visual Studio's C++ tools. Two helpers have to be fetched once; the scripts check their SHA-256:

```powershell
.\tools\get-protoc.ps1
.\tools\get-webrtc.ps1
```

Start a relay on your own computer, then the app. Debug builds talk to that relay, not to the real server:

```powershell
cargo run -p relay
cargo run -p ghosting -- alice.db
```

For Android, also install the SDK, the NDK and `rustup target add aarch64-linux-android x86_64-linux-android`:

```powershell
.\android\build-rust.ps1
cd android; .\gradlew.bat installDebug
```

Run the tests:

```powershell
cargo test --workspace
```

A release build of your own talks to our server and offers our updates. If you publish a changed version, please give it another name, another logo, your own server (`SERVER` in `desktop/src/main.rs` and `MainActivity.kt`) and your own update key.

## Check a download

`SHA256SUMS.txt` of every version is signed. [Here is how to check it](https://ghostrelay.link/en/releases/) with tools your system already has.

## Security problems, bugs, ideas

Please send security problems to [orion_you34@proton.me](mailto:orion_you34@proton.me) and not to the public issues; see [SECURITY.md](SECURITY.md). Everything else is welcome as an issue. Never post your ID, recovery phrase, backup or profile file.

Before a larger change, please open an issue first. A change to anything that touches keys or messages needs a test, and uses an existing standard.

## Licence

[GPL-3.0](LICENSE). The apps include Signal's `libsignal`, which is AGPL-3.0; the two may be combined, and the AGPL applies to that part. Everything else we use is listed in [third-party.txt](https://ghostrelay.link/third-party.txt).
