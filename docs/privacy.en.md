# Privacy Policy

What Ghosting stores, what it does with it, and for how long.

- In force from: 31 December 2026
- Covers: the Ghosting apps, the server at ghostrelay.link and this website
- Run by: the Ghosting project ([sapph1rer on GitHub](https://github.com/sapph1rer)). Contact: [orion_you34@proton.me](mailto:orion_you34@proton.me)

## In short

- We don't ask for a name, phone number or e-mail address.
- We can't read your messages, files, calls, profile or group names.
- We keep no log of who connects, when, or from where.
- What is waiting for you is deleted once you have it, or after 14 days.
- No ads, no analytics, no trackers, and nothing is sold.

## 1. What stays on your device

Your chats, contacts, pictures, settings and private keys. They are encrypted there. We have no copy that we could open, and neither your password nor your 12 words, so we can't reset them. An encrypted copy is on our server only if you use signing in with the 12 words, see section 2.

## 2. What our server stores

| What | Why | Until |
|---|---|---|
| Sealed messages: which device each is for, padded size, the hour it came in, and whether it may stay quiet (a receipt, for example) | To deliver them while you are offline | The device confirms it, or 14 days |
| Encrypted files under random names, and the hour they came in | So your friends can download them | Everyone has fetched them, or 14 days |
| Your devices' public keys, your account's public key (your ID), and the hour each device was last online | So others can write to you | You remove the device, or 180 days without a connection |
| If you keep a copy on the server: one encrypted file with your contacts, groups and settings (and your chats, if you say so), under a name computed from your 12 words, its padded size and the hour it was last renewed. It doesn't say whose it is, and we can't open it | So that the 12 words alone bring your account back | You turn it off or make new words, or a year without your app renewing it |
| The signed list of your devices | So nobody can add a false one | No fixed end, see below |
| A random wake-up name or address, unless you chose that nothing wakes the app | To tell your phone that something may be waiting | You turn it off, or 180 days without a connection |
| One signed list: our announcements, and a fingerprint of the ID of each person on our team | To show announcements and the dev tag | We change it |
| Reports of problems and our answers, sealed, with the hour they came in and whether they came from the website. No ID and no address with them | To help you | 30 days after the last note once closed, or 180 days without a new one |

**The list of devices** holds only random-looking public keys and a version number. We keep it after an account goes quiet, because without it a device you have removed could come back. Write to us with your ID if you want it deleted.

The relay is **not told who sent an envelope**, and it doesn't know that groups exist.

## 3. Metadata: what our server sees for a moment

To pass anything on, a server has to see some things. These are held in memory only and are **not written down**:

| What | When | Until |
|---|---|---|
| Your IP address | While you are connected, and briefly to stop floods | You disconnect. The counters against floods forget it within about an hour, or up to seven if you sent hundreds of megabytes |
| When you are online | While you are connected | You disconnect (only the hour above is kept) |
| Which device an envelope is for, and its padded size | While it is passed on | It is delivered (see the table above) |
| "Typing" signals | Passed on to devices that are online | At once; never stored |
| The IP addresses of everyone in a call, and how much data flows | During the call | The call ends |

With **Tor** (Settings > Connection) we see the address of a Tor exit instead of yours. Calls don't work over Tor.

System logs of the machine hold technical messages and sign-ins of its administrator. They contain nothing about people who use Ghosting.

## 4. What the people you chat with receive

Your messages, your name and picture if you set them, whether you have read their message, and when you are typing. They can keep all of it. "Delete for everyone", timers and view-once are carried out by their app.

## 5. The apps

- **Permissions**: camera, microphone, notifications and files are used only when you use what needs them. Pictures and sound go only where you send them.
- **Updates**: the app reads one small file from ghostrelay.link when it opens and every 12 hours. It doesn't say who you are or which version you have.
- **Report a problem** sends what you write, and the pictures you add, only when you press Send. The app's version, your system's version, the phone's model, the kind of connection and the last messages the app showed go along; you see them first and can leave them out. All of it is encrypted on your device for us, and your ID isn't in it. While you have an open report, the app keeps a connection of its own for it, so you get the answer at once. It names the report, not you.
- **Announcements and the dev tag**: the app asks for one signed list, the same for everybody, when it connects and every few minutes. The request doesn't say who you are, and nobody learns what you have read. See [our dashboard](/en/dashboard/).
- **Waking the app** (Android): the app asks you once whether Google may do it. If you agree, your phone gets a random address from Google and gives it to our server. When something waits for you, our server sends an empty push there, the same few bytes every time, and the app then fetches your messages from us. Nothing goes to Google before you agree, and **Settings > Notifications** has a way without it.
- There is no crash reporter, no advertising ID, and no library of Google's for tracking or push in the app.

## 6. This website

No cookies, no scripts, no embedded content from others, and no log of visitors. The one exception is the [dashboard](/en/dashboard/) at /desk, where only we log in: it has a script and one cookie that ends with the login.

What you write in the form on the [support page](/en/support/) is encrypted by our server as soon as it arrives, so the server holds it in memory for a moment. The answer is on a page with a secret address. The key to it is part of that address and isn't stored with us: whoever has the address can read the report, and without it even you can't.

## 7. Others who are involved

| Who | What they could see |
|---|---|
| The company that hosts our server (in Thailand) | Encrypted traffic and the addresses it comes from |
| Cloudflare | Answers which address ghostrelay.link has. Your traffic doesn't pass through it |
| GitHub | If you download from there or look at the source, its own policy applies |
| Proton Mail | E-mail that you send us |
| The Tor network | If you turn Tor on: encrypted traffic |
| Google, if you let it wake the app | That your phone has Ghosting, and that something arrived and when. Never what or from whom. Google knows whose phone it is, and could be made to tell |
| Your UnifiedPush app, if you use one | That something arrived, never what or from whom |

We give data to nobody else, and we don't sell any.

## 8. Reports and e-mail to us

Reports are read only by Ghosting's owner and the people the owner made a dev, in the app or on the [dashboard](/en/dashboard/), and are deleted as in section 2. We keep what you write by e-mail for as long as we need to help you, and no longer than 12 months afterwards. Tell us if you want it deleted earlier.

## 9. Requests from authorities

We answer lawful requests with what we have. That is section 2: public keys, the hour a device was last online, and sealed envelopes we can't open. We can't hand over messages, names, contacts or past IP addresses, because we don't have them. If a law ever forces us to record more, we will say so here before it starts, where the law allows it.

## 10. Your rights

Depending on where you live (for example under Thailand's PDPA or the EU's GDPR), you can ask what we hold about you, have it corrected or deleted, object to its use, take it with you, and complain to your data protection authority. We use the data above only to run the service you asked for and to protect it from abuse.

We don't know who you are, so send your ID with the request. We may ask you to prove that it is yours. We answer within 30 days. Most of it you can do yourself:

- Delete the copy of your account: turn off **Keep a copy on the server** (Settings > Backup and recovery).
- Delete what the server holds for a device: remove it from your main device (Settings > Linked devices). Otherwise it expires as in section 2.
- Delete everything on a phone: clear the app's storage in Android's settings. On Windows: uninstall Ghosting and delete the folder `%LOCALAPPDATA%\Ghosting`.

## 11. Children

Ghosting isn't meant for children under 13, or under the age at which your country lets you agree to this yourself.

## 12. Changes

The date at the top changes with this text, and every earlier version stays in the [public source](https://github.com/sapph1rer/Ghosting/commits/main/docs/privacy.en.md). The app announces nothing by itself, so important changes are also in the [release notes](/en/releases/).
