# Security Whitepaper

How Ghosting protects what you say, which keys it uses and where they live, what it defends against, and where its limits are.

- Describes: Ghosting 0.10.0
- Source: [github.com/sapph1rer/Ghosting](https://github.com/sapph1rer/Ghosting)
- For reviewers, with file names and open questions: [docs/AUDIT.md](https://github.com/sapph1rer/Ghosting/blob/main/docs/AUDIT.md)

> Nobody outside the project has reviewed Ghosting yet. This paper says how it is built. It is not proof that it was built without mistakes.

## 1. In short

- Messages, files, calls, profiles, group names and stories are encrypted on your device and decrypted only on the devices they are meant for.
- Your ID **is** a public key. There is no phone number, e-mail address or user name, and no directory that could hand out a wrong key for it.
- The server is a letter box. It stores sealed envelopes until they are picked up, 14 days at most. It isn't told who sent them.
- We use published protocols and well-known libraries. We designed no cipher and no handshake of our own.

## 2. Architecture

| Part | What it does | What it can read |
|---|---|---|
| The app (Windows, Android) | Holds all keys. Encrypts, decrypts, stores | Everything of yours, while unlocked |
| The relay (`wss://ghostrelay.link`) | Passes sealed envelopes on. Stores public keys, signed lists of devices and encrypted files | Nothing inside them |
| The call server (coturn, same machine) | Passes sound and picture on while a call lasts | Nothing inside them |
| The website | Plain files: these pages, the downloads and a signed note about the newest version | Nothing about you |

Both apps share one engine written in Rust. It holds all the cryptography, so a phone and a PC behave the same. The screens on top of it are separate: Rust on Windows, Kotlin on Android.

A message travels like this:

```
your device                        relay                        their device
encrypt for each device   ->   sealed envelope   ->   open, check the sender,
seal in an envelope            (14 days at most)      decrypt, confirm
```

## 3. Key management

### 3.1 The keys

| Key | Kind | Where it lives | What it is for |
|---|---|---|---|
| Account key | Ed25519 | Your main device only | Its public half is your ID. Signs the list of your devices |
| Device key | Ed25519 | Each device | Its public half is the device's ID. Signs the keys below |
| Session identity | Curve25519 | Each device | Signal's PQXDH handshake |
| Prekeys | Curve25519 and Kyber1024 | Each device; public halves on the relay | Let others write to you while you are offline. 20 one-time bundles, and a last resort renewed every 15 days |
| Envelope key | X-Wing (X25519 and ML-KEM-768) | Each device | The outer layer that hides the sender |
| Session keys | Triple Ratchet | Both ends | New for every message, then deleted |
| Group key | Megolm | Each sending device | Renewed after 100 messages, and whenever members or devices change. Replaced ones are deleted after 7 days |
| File key | AES-256-GCM | Inside the message | A new one for each file |
| Call key | 32 random bytes | Inside the call's first message | A new one for each call |
| Data key | AES-256-GCM | In memory while the app is unlocked | Everything stored on the device |
| Update key | Ed25519 | The developer's computer, under a password | Signs new versions and the checksums |

### 3.2 How a key is tied to a person

There is one chain, and every step in it is a signature that your friend's app checks:

1. You give your friend your ID, as a QR code or as text. That is your account's public key.
2. The account key signs the list of your devices. The list has a version number, and an app refuses a list older than one it has seen.
3. Each device key signs that device's session, prekey and envelope keys.

The relay stores the results and can hide or delay them. It can't change them or add a device without a signature it cannot make.

What is left to check is step 1: did the ID really come from your friend? That is what [Verify identity](/en/verify/) is for.

### 3.3 On your device

- The profile is one file, encrypted as a whole with AES-256-GCM. Attachments stay encrypted in a folder beside it.
- Your password goes through Argon2id (64 MiB, 3 passes) and unlocks the data key.
- An optional recovery phrase of 12 random words (155 bits) unlocks it too.
- Quick unlock wraps the data key with Android Keystore or Windows Hello.
- An optional emergency password erases the profile when it is typed instead of yours. The file doesn't show whether one is set.
- The app lock is off until you turn it on. While it is off, the data key is wrapped only by Android Keystore or Windows (DPAPI), and anybody who can use the device or your Windows account can read your chats. Quick unlock and the emergency password need the lock.

### 3.4 Several devices, loss and removal

- Each linked device has its own keys. Those are never copied from one to another.
- The main device can remove any other. That device's name leaves the signed list, group keys are renewed, and it erases itself when it is next online.
- A linked device that signs out asks the main device to remove it in the same way, then erases its own data. Signing out on the main device erases the account there; only the 12 words or a backup bring it back.
- You can make another of your devices the main one, with your password. The account key then travels to it in an end-to-end encrypted message like any other. The old main device deletes its copy only after it has seen a device list signed by the new one with itself in first place, so the key is never nowhere, and for that moment it is in both.
- The account key exists on the main device, in the copy on the server if you keep one (4.9), and in the backups you make yourself, encrypted with the recovery phrase. A backup written every day is the same kind of file, in a folder you choose. These files are outside of the app: neither the emergency password nor signing out erases them. If all of them are lost, devices can't be managed any more. There is no way to change an account key.

## 4. Protocol

### 4.1 One-to-one messages

1. Your app asks the relay for your friend's signed list of devices and checks it against the ID you know.
2. For a device it has no session with yet, it fetches a prekey bundle and checks the signature.
3. It encrypts the message for each device with Signal's `libsignal-protocol`: **PQXDH** to begin (Curve25519 and Kyber1024), then the **Triple Ratchet** (Double Ratchet and the post-quantum SPQR).
4. The result and the sender's device ID are padded to at least 4 KiB, then to the next power of two, and sealed with **HPKE** (RFC 9180; X-Wing, HKDF-SHA256, ChaCha20-Poly1305) for the receiving device.
5. The envelope is sent without logging in. The relay learns only which device it is for.
6. The receiver opens the envelope, checks that the sending device is in the sender's signed list, decrypts, and only then trusts the name on it.

This gives **forward secrecy** (a key stolen today doesn't open earlier messages) and **healing** (a session recovers after an attacker has lost access).

### 4.2 Groups

A group message is encrypted once with **Megolm** and sent to every device. The Megolm key itself travels over the one-to-one sessions, and that is also what proves who sent it. A new member can't read what was said before, and a removed one can't read what follows. Who is a member is decided by the owner and admins on their devices; the relay doesn't know that groups exist.

### 4.3 Files, photos and voice messages

Each file gets a random AES-256-GCM key. The encrypted file is padded (Padmé, at least 64 KiB), cut into pieces and left at the relay under random names. Only the message holds the key and says which pieces belong together. Place, camera and author are removed from common picture, video, sound and document formats before sending.

### 4.4 Calls

- WebRTC with DTLS-SRTP. Each frame of sound and picture is encrypted once more with AES-GCM under the call key.
- In a group, up to eight people, everyone has a separate connection with each of the others, with a key only those two have. Whoever leaves has no key that still opens anything.
- Offer and answer are ordinary encrypted messages, so nobody can put themselves in the middle of the call's own handshake.
- When the connection of a call between two people drops, the caller makes a new offer with a new random key. It travels as an encrypted message too.
- Sound and picture always go through our server, so neither side learns the other's IP address.
- Sound has a constant bit rate, because the size of packets can otherwise give away words.
- A shared screen travels like the camera's picture, in its place, under the same keys. The size of video packets isn't hidden: whoever watches the line can tell when much moves.
- Calls are refused while Tor or a proxy is on, instead of going around it.

### 4.5 Connection

TLS 1.3 with a post-quantum key exchange (X25519MLKEM768) where offered. Tor is built in (Arti) and turned on with one switch. If the proxy or Tor fails, nothing is sent at all.

### 4.6 Older versions

With a 0.5.x app, messages use Olm (3DH and Double Ratchet) inside the same post-quantum envelope. Once a device has used the newer protocol with you, your app never goes back to the older one with it.

### 4.7 Updates

The app reads a small note from our website about the newest version. It installs a file only if its version, size and SHA-256 are in a note signed with the update key. That key isn't on the server. [Releases](/en/releases/) explains how to check a download yourself.

### 4.8 Reports of problems

Every report has an X-Wing key pair of its own, made on the reporter's device. Its name at the relay is the SHA-256 of the public half, so nobody can start a report under somebody else's name without that key. What you write is sealed with HPKE to the support desk's key; answers are sealed to the report's key and signed by the desk with Ed25519, so our server can neither read a report from the app nor invent an answer.

One public key is built into the app: the owner's (Ed25519). It signs the *board*, a numbered list with the desk's public keys, the fingerprints of the accounts on the team, and the announcements. Apps never go back to a board with a lower number. The desk's private keys reach the team inside ordinary end-to-end encrypted messages. When somebody leaves the team, the owner's app makes a new desk key and gives it to the others, so what is written from then on can't be opened by the person who left, not even together with our server.

While you have an open report, the app keeps a second connection to the relay that names the report and nothing else, so an answer reaches you at once. The desk's devices do the same with a random secret that lets them in. The relay sends only a number over it, and the app then asks for what is new.

The owner can also answer in a browser, on the [dashboard](/en/dashboard/). The server knows the password's hash, and nothing else: the owner's app opens the reports and passes them to the browser in the same HPKE envelopes, sealed to a key the browser made for this login. Six digits (from the SHA-256 of that key) on both screens show that no other key was put in between. The dev role and announcements are signed only after a yes in the app.

A report written on the website is different: the server gets it as text and seals it. A server that somebody has taken over could read such reports from then on.

### 4.9 Signing in with the 12 words

There is no user name and no password at our server. Your main device can leave a copy of the account there, and the 12 random words are enough to find and open it:

- The key is the SHA-256 of a fixed label and the words (155 random bits). With an extra password it is Argon2id of that password (64 MiB, 3 passes), salted with such a hash. The *name* of the copy is another labelled SHA-256, of the key, so it gives away nothing about the key.
- The copy holds the account key, contacts, groups and settings; chats only if you turn that on. It is padded (Padmé, at least 64 KiB) and encrypted with AES-256-GCM before it leaves the device.
- The relay keeps it under the SHA-256 of that name. Whoever has the name can fetch, replace or delete the copy, and only somebody with the words can work it out. Somebody who steals the relay's database can't.
- It is sent without logging in, over a connection of its own. The app renews it when something in it changed, and every week otherwise (daily with chats). Turning it off or making new words deletes it.
- Signing in makes the new device the main one. The others stay linked and show a message about it, and the earlier main device deletes its account key. A lost device has to be removed by hand.

## 5. Threat model

| Who | Can't | Still can |
|---|---|---|
| The relay's operator, or someone who breaks into it | Read messages, names or files; learn from an envelope who sent it; add a device to your account; change a key unnoticed; publish a false update | See IP addresses, times and padded sizes; see which devices belong to one account; delay or drop messages |
| Someone who has your 12 words | Get in if you set an extra password, as long as they can't guess it | Take over your account and remove your devices, and read the chats if they are in the copy. Your devices tell you, but see 6.9 |
| Someone listening on the network | Read anything, or see whom you write to | See that your address uses Ghosting, when and how much |
| Someone who records today, for a quantum computer later | Open messages between two 0.6.0 devices | Impersonate you once they *have* such a computer: signatures are classical (Ed25519) |
| Someone who swaps an ID on its way to you | Stay hidden once you compare safety numbers | Fool you until then |
| Someone who holds your device, with the app lock on and locked | Read it without your password, phrase or fingerprint | Try passwords, slowly. So choose a long one |
| Somebody you chat with | See your IP address; ring you before you accept them | Keep, copy or photograph what you send; use a changed app that ignores timers and deletion |

**Not covered:** a device with malware on it, a dishonest keyboard, somebody watching your screen, somebody able to watch the whole network at once, and a flood bigger than the server's line.

## 6. What we know is not perfect

1. No outside review yet.
2. During a call our server sees the IP addresses of everyone in it at the same time. It could tell which address talks to which, but not what is said. It writes nothing down.
3. The envelope key stays the same for as long as a device exists. Whoever takes it from an unlocked device can tell who sent envelopes recorded earlier. The messages inside stay closed.
4. While 0.5.x is supported, a hostile relay can hide the newer keys at the *first* contact and so force the older protocol. The envelope is post-quantum all the same.
5. Read receipts and "typing" are always on in one-to-one chats between people who accepted each other.
6. The relay can tell a receipt or a "typing" signal from a message, so that it doesn't wake sleeping phones for them. It can't tell what they are about.
7. On Android the relay can wake the app through Google (Web Push, RFC 8030, signed with VAPID, RFC 8292), if the user agreed. The push is empty: the same 32 bytes every time. Google learns that this phone has Ghosting and when something arrives, and it knows whose phone that is. Together with the times at the relay, that could tie a device to a person. Our own connection avoids this.
8. The Windows installer has no code-signing certificate yet. Builds aren't reproducible bit by bit yet; [Releases](/en/releases/) lists what each one was made with.
9. An account key can't be changed. Whoever had your 12 words and signed in keeps it, even if you sign in again and send their device away. If somebody got them, start a new account.
10. The relay can't tell from a copy of an account whose it is, but it sees the IP address and the time when one is stored, like those of your other connections. Tor hides the address.

## 7. Libraries

| For | Library |
|---|---|
| One-to-one sessions | libsignal-protocol 0.99.4 (Signal) |
| Groups, and 0.5.x peers | vodozemac 0.12 (Matrix) |
| Envelopes | hpke 0.15 |
| Encryption at rest, files | aes-gcm, argon2 (RustCrypto) |
| TLS | rustls 0.23 |
| Tor | Arti 0.49 (The Tor Project) |
| Calls | WebRTC (Google; built by LiveKit for Windows and webrtc-sdk for Android), coturn on the server |

## 8. Found something?

Please write to [orion_you34@proton.me](mailto:orion_you34@proton.me) before you publish it, or choose "Security" under Settings > Report a problem. Say what you found and how to repeat it. We answer as soon as we can, tell you when it is fixed, and name you in the changelog if you like. We won't take legal action against anyone who looks for problems in good faith, on their own accounts and devices, without harming others or slowing the service down.
