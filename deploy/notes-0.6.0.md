- **Windows 10/11 (64-bit):** `Ghosting-0.6.0-windows-x64-setup.exe`
- **Android 8.0+:** `Ghosting-0.6.0-android.apk`

What's new:

- **Voice and video calls**, one to one. They go through our server, so neither side sees the other's IP address, and every frame is encrypted with a key only the two of you have.
- **Post-quantum messages**: one-to-one chats now use Signal's PQXDH and Triple Ratchet when both sides have 0.6.0.
- **Tor built in**: one switch in Settings > Connection. Calls don't work over Tor.
- **Stories** that disappear after 24 hours, and you choose who doesn't see them.
- **Archive, your own chat folders and scheduled messages** (hold the send button, or right-click it on a PC).
- **A black and grey look** is now the default. The old blue one is still there as the theme "Blue".
- **Verify identity**: compare keys by scanning, reading out or pasting, on the PC too.
- **New stickers and a new look for calls.**
- **Report a problem** in Settings: you see the whole text and send it yourself.
- **Open source**: the whole source is in this repository from now on.

A call rings only while the other side's app is unlocked. When it is locked, they see that something may have arrived, and later a missed call.

The Windows installer has no code-signing certificate yet, so SmartScreen may warn about an unknown publisher. Compare the file with `SHA256SUMS.txt` first. That list is signed: [how to check it](https://ghostrelay.link/en/releases/). `build.json` says what the files were built from and with.

Website: https://ghostrelay.link/ · Support: orion_you34@proton.me
