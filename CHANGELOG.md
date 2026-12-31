# Changelog

What changed in every public version. The newest is first.

## 0.10.0 · 31 December 2026

New

- Sign in with 12 words. A new account gets them right away, and on a new phone or PC they are enough: your ID, contacts, groups and settings come back, without a file, a phone number or an e-mail address. The app keeps an encrypted copy on our server for this. We can't open it or tell whose it is. Chats go in only if you turn that on, and you can add an extra password or turn the copy off: Settings > Backup and recovery.
- When a new device takes over your account, your other devices tell you.
- The first page asks whether you have an account, and then how you want to sign in: with your other device, with the 12 words, or from a backup file.
- Android: Google can wake the app when something comes. Messages and calls arrive at once even when the phone has slept for long, and it uses the least battery. The app asks first. Google gets an empty push and sees only that something came and when, never what or from whom. Our own connection stays as the way without Google: Settings > Notifications > What wakes the app.

Fixed

- Android, our own connection: with the app lock off, the server dropped a sleeping phone after a minute and a half, so messages could be minutes late. Now the server keeps the connection open, and the phone is woken less often.

## 0.9.0 · 27 December 2026

Fixed

- Thai on the PC: the caret, selections and links were one letter off after every ำ, and the caret jumped back into a letter with a mark above it. Lines no longer break between a consonant and its vowel.
- The PC app could crash in its last moment when you quit it. Nothing was lost, but Windows wrote it down as a crash.

New

- Move to a new phone or PC by scanning a code. Your chats go along, and the new device becomes the main one. A device that is linked already can take over too.
- A backup every day, into a folder you choose. The three newest are kept, and nobody opens them without your 12 words.
- The app reminds you when your account isn't backed up, or not for a month. You can put it off for a week.
- Pin up to five messages in a chat. Everyone in it sees them at the top.
- Send a contact in a chat; whoever gets it can add them right there. An older app shows it as a line of text.
- Choose when photos, videos and files download by themselves: always, only on Wi-Fi, or never.
- Share your screen or a single window from the PC, in any call. On the phone, look closer with two fingers. While you share, notifications don't say who wrote or what.
- Calls in groups for up to eight people instead of four. Everyone still has a key of their own with each of the others, and pictures get smaller as more people come in. Somebody with an older app in the call keeps it at four.

## 0.8.0 · 26 December 2026

Fixed

- Calls on the PC had no sound in either direction: the app never switched on the microphone and the speaker (0.6.0 and 0.7.0).

New

- Report a problem without leaving the app: write, add pictures and send, all on one page. The answer comes back to the same place. Everything is encrypted on your device, and your ID isn't in it.
- The website has a form for it too. No account is needed; you get a secret page where the answer appears.
- People on the Ghosting team have a dev tag beside their name. It is signed, so nobody can copy it.
- Urgent announcements from us appear when you open the app. You can turn off each one for good, and nobody learns whether you have read it.
- We answer reports on a dashboard. [What it can and can't do](https://ghostrelay.link/en/dashboard/) is public.
- A call between two people that loses its connection makes a new one by itself, for up to a minute, with a new key. Both need this version.
- Share pictures, links and files from other Android apps into Ghosting.
- Sign out, in Settings. A linked device leaves your account by itself; on the main device the app first asks whether you have a backup. Everything on that device is erased.

Changed

- Settings are tidier: fewer rows in clear groups, calm icons, and a word on the right only when something needs you. On the PC the keyboard shortcuts moved into General.
- A call made small looks new. On the phone it is a small window that you drag where you like, or behind the edge of the screen; it shows the other side's picture in a video call. On the PC it is a card below the chat list, so it covers no message. Both have buttons for the microphone and for hanging up, and rings that move with the other side's voice.

## 0.7.0 · 26 December 2026

New

- Voice and video calls in groups, up to four people. Everyone is connected to each of the others with a separate key.
- Links in messages can be tapped. With Tor on, the app first asks whether to open them outside of it.
- Send several pictures and videos from the gallery at once, on the phone too.

Changed

- The app lock is off for new profiles; turn it on in Settings > Privacy and security. Existing ones stay as they are. Turning it on asks for your password.
- Notifications show the message unless you chose otherwise. On a locked phone screen it stays hidden, as before. Existing PCs keep their setting.

Safer

- The whole project was reviewed again. The code for linking a device now holds a secret, so not even our server could link it to another account.
- Another app on the phone can no longer make Ghosting answer a call.
- A call on a locked phone shows nothing but the call. Before, a chat, picture or menu left open could be seen on top of the lock (also in 0.6.0).
- Members of a group can't pass off somebody else's messages as their own.
- Nobody can fill up the server or your device with junk, and files that others send can't replace ones you have.
- Old group keys are deleted after 7 days.
- Files saved on Windows are marked as coming from someone else, so Windows warns before it runs a program.

To link a new device, update Ghosting on your main device first. Group calls need 0.7.0 on every side.

## 0.6.0 · 26 December 2026

New

- Voice and video calls, one to one, through our server: neither side sees the other's IP address.
- Post-quantum messages: Signal's PQXDH and Triple Ratchet in one-to-one chats when both sides have 0.6.0.
- Tor built in, with one switch.
- Stories that disappear after 24 hours.
- An archive, your own chat folders, and scheduled messages.
- Verify identity: scan, read out or paste to compare keys, on the PC too. All public keys can be seen and copied.
- New stickers, and a new look for calls.
- Black and grey as the main look. The blue one is still there as a theme.
- Report a problem: you see the whole text and send it yourself.

Changed

- The attach button is on the left, emoji on the right.
- The server forgets addresses it counted against floods within about an hour.

Open

- The source code is public.
- The checksums of every version are signed, and it is written down what each was built with.

Talks to 0.5.0, but calls, stories and post-quantum sessions need 0.6.0 on both sides.

## 0.5.0 · 25 December 2026

The first public version.

- End-to-end encrypted chats and groups on Windows and Android, with several devices for one account.
- Photos, videos, files up to 100 MB, voice messages, stickers and polls.
- Photos and videos to view once or twice, disappearing messages, delete for everyone.
- Recovery phrase, encrypted backup, emergency password, quick unlock.
- Updates inside the app, installed only when they carry our signature.
