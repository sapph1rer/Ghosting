# Questions and answers

What people ask first. Something missing? [Write to us](/en/support/).

## Getting started

### How do I add a friend?

Both of you need Ghosting. Scan the QR code in your friend's app, or have them send you their ID and paste it. There is no search by name or number, because we have no list of users.

### Do I need a phone number or an e-mail address?

No. Your account is a key that your device makes. We don't know your name, and we never ask for it.

### What does it cost?

Nothing. There are no ads and no paid version, and the source is [open](https://github.com/sapph1rer/Ghosting).

### Is there an app for iPhone or Mac?

Not at the moment. Ghosting runs on Windows and on Android 8.0 or later.

## Installing

### Why does Windows warn me about the installer?

Windows shows a blue window for programs whose publisher it doesn't know. To be known you buy a certificate, and we don't have one. Choose **More info**, then **Run anyway**.

You don't have to take our word for it: compare the file's SHA-256 with the one on [this page](/en/releases/).

### Why isn't it in the Play Store?

We hand the app out ourselves, so you download it from this website or from GitHub, and Android asks once whether your browser may install apps. Later versions come through the app. It checks our signature before it installs anything.

## Password and devices

### I forgot my password. What now?

If you made a recovery phrase, choose **Forgot password? Use recovery phrase**, type the 12 words and set a new password.

Without the phrase nobody can open your chats, and neither can we. The only way on is to start again with a new account.

### How do I move to a new phone?

If you still have the old one:

1. Install Ghosting on the new phone and choose **I have an account**, then **With my other device**. It shows a QR code.
2. On the old one, open **Settings > Backup and recovery > Move to a new device** and scan it.
3. Keep both open until the new one says that it is your main device.

Your chats and the newest 50 MB of files go along. The old phone stays linked; sign out there if you don't want to use it any more. Both phones need version 0.9.0 or newer.

If the old one is gone, choose **I have an account**, then **With my 12 words** on the new one. Your ID, contacts, groups and settings come back, and your chats if you had turned that on. Both need version 0.10.0 or newer. Then remove the old device under **Settings > Linked devices**. With a backup file, choose **From a backup file** instead; that locks the old phone out at once.

### How do I back up?

Write down the 12 words that you get with a new account, or create them under **Settings > Backup and recovery**. **Keep a copy on the server** then lets you sign in anywhere with the words alone. The copy is encrypted on your device; we can't open it or tell whose it is. You can add an extra password, so that the words aren't enough for somebody who finds them.

You can also save a backup file yourself, on the same page. You choose whether chats go into it. Pictures, files and disappearing messages are never in it.

**Back up every day** writes a file into a folder you choose and keeps the three newest. Without the 12 words nobody can open them. A file on the same phone or PC is lost together with it, so pick another disk or a synced folder, or copy one elsewhere now and then. The emergency password doesn't erase these files.

### I lost my phone. What should I do?

If it was a linked device, open **Settings > Linked devices** on your main device and remove it. It gets nothing new from then on.

If it was the main device, sign in on another one with your 12 words, then remove the lost one under **Settings > Linked devices**. A backup file and its 12 words do the same. Without the words you need a new account, so write them down today.

### Can I use it on my phone and my PC?

Yes. On your main device, open **Settings > Linked devices > Link a new device** and follow the steps. Each device has its own keys.

## Everyday use

### Can I save mobile data?

Yes. In **Settings > Connection** you choose when photos, and videos and files, download by themselves: always, only on Wi-Fi, or never. On the PC it is on or off. Voice messages and stickers always do, and anything over 15 MB always waits for a tap. The server deletes files nobody fetched after 14 days.

### Who can pin a message?

Everyone in the chat, up to five at a time, and everyone sees them. Hold the message (right-click on the PC) and choose **Pin for everyone**.

### Why do messages arrive late on my phone?

See what is chosen in **Settings > Notifications > What wakes the app**. **Through Google** is the fastest and uses the least battery. Google sees that something came and when, never what or from whom. With **Our own connection** nothing goes through Google, but Android likes to stop it, so allow the app to run in the background. It uses more battery.

### How long does a message wait when my friend is offline?

Up to 14 days. After that our server deletes it, and it has to be sent again.

### Can someone take a screenshot of a photo that opens once?

The app blocks screenshots of it, but nobody can stop a second camera. Send such things only to people you trust.

### Do calls work over Tor?

No. While Tor is on, calls are refused rather than sent around it, because that would show your IP address.

## Trust

### Can you really not read my messages?

We can't. They are encrypted on your device, and the keys never reach us. Our server sees which device an envelope is for and how large it is, but isn't told who sent it. The [whitepaper](/en/whitepaper/) goes into detail, including what we do see.

### What can you give the police?

What we have: public keys, the hour a device was last online, and sealed envelopes we can't open. We have no messages, no names, no contacts and no history of IP addresses. See [the privacy policy](/en/privacy/).

### Has anyone checked it from outside?

Not yet. No security firm has reviewed Ghosting. We use Signal's published protocol library instead of inventing our own, and the source is open for anyone to check. If your life depends on it, use something with a longer record, such as Signal. [Here is how we compare](/en/compare/).

### How do I know it is really my friend?

Compare your safety number once, in person or on a call. [This page](/en/verify/) shows how.
