# Verify identity

How to make sure that you are talking to your friend and not to somebody in between.

## Why

In Ghosting, an ID **is** a public key. Whoever has the matching private key can read what is sent to that ID, and nobody else can. Our server can't swap it, because the app checks every signature against the ID you added.

One thing no app can check for you: whether the ID you added is really your friend's. If they sent it through another app or a website, somebody on the way could have put in their own and passed messages on, reading along. This is called a *man in the middle*. Comparing one number finds them out.

You don't need this if you scanned the QR code from your friend's screen: then nobody was in between.

## Compare in the app

1. Open the chat, then its info, then **Verify identity**. Your friend does the same with your chat.
2. Compare in one of these ways:

| You are | Do this |
|---|---|
| Together | One of you shows the QR code, the other presses **Scan to compare** on a phone |
| Far apart | Call each other, by video if you can, and read the 60 digits aloud |
| On a PC | Paste the number or public key that your friend gave you. The app compares it for you |

3. If it matches, the chat gets a green mark. You only have to do this once for each person.

**Don't send the number in the chat you want to check.** Somebody in between could change it there. Use a call, a meeting or another app.

## If it doesn't match

Don't write anything private in that chat. Ask your friend for their ID again in person or in a call, and add them anew. If it still doesn't match, [tell us](mailto:orion_you34@proton.me).

## When to do it again

- When a friend appears with a **new ID**, for example after losing their phone without a backup. The app shows this as a new chat without a mark.
- A new phone or PC linked to the same account needs nothing: the account's key signs it, and the app checks that.

## What the number is

The number belongs to the two of you and is the same on both sides. It is made of both public keys:

```
SHA-512("ghosting-safety:" + A + ":" + B)     A and B are the two IDs, sorted
each 5 bytes, as a number, modulo 100000  ->  5 digits, 12 times
```

On the same page you can see and copy the keys themselves: your friend's public key, yours, and the key of each of your friend's devices.
