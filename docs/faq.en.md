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

1. On the old one, open **Settings > Backup and recovery**. Create a recovery phrase if you have none, then save a backup.
2. Copy the file to the new phone and install Ghosting there.
3. Choose **Restore from a backup** and type the 12 words.

You choose whether chats go into the backup. Pictures, files and disappearing messages are never in it. The old phone can't use the account any more afterwards.

### I lost my phone. What should I do?

If it was a linked device, open **Settings > Linked devices** on your main device and remove it. It gets nothing new from then on.

If it was the main device, restore your backup on another one. That locks the lost device out too. Without a backup you need a new account, so make one today.

### Can I use it on my phone and my PC?

Yes. On your main device, open **Settings > Linked devices > Link a new device** and follow the steps. Each device has its own keys.

## Everyday use

### Why do messages arrive late on my phone?

We don't use Google's notifications, so the app has to stay connected itself, and Android likes to stop it. Turn on **Settings > Connection > Stay connected** and allow it to run in the background. It uses a little more battery.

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
