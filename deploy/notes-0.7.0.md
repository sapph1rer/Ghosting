- **Windows 10/11 (64-bit):** `Ghosting-0.7.0-windows-x64-setup.exe`
- **Android 8.0+:** `Ghosting-0.7.0-android.apk`

What's new:

- **Voice and video calls in groups**, up to four people. Everyone is connected to each of the others through our server, each pair with a key only those two have. You can join a call that is already going on from the bar above the chat.
- **Links in messages** open with a tap. With Tor on, the app first asks whether to open them outside of it.
- **Send several pictures and videos at once** from the gallery.
- **New defaults**: the app lock is off for new profiles (turn it on in Settings > Privacy and security), and notifications show the message. The lock of existing profiles stays as it is.
- **A second security review** of the whole project. The code for linking a device now holds a secret, another app can no longer make Ghosting answer a call, a call on a locked phone shows nothing but the call, old group keys are deleted after 7 days, and nobody can fill up the server or your device with junk. The [changelog](https://github.com/sapph1rer/Ghosting/blob/main/CHANGELOG.md) has the whole list.

**Before you link a new device, update Ghosting on your main device.** Group calls need 0.7.0 on every side.

The Windows installer has no code-signing certificate yet, so SmartScreen may warn about an unknown publisher. Compare the file with `SHA256SUMS.txt` first. That list is signed: [how to check it](https://ghostrelay.link/en/releases/). `build.json` says what the files were built from and with.

Website: https://ghostrelay.link/ · Support: orion_you34@proton.me
