//! What only the operating system can do: Windows Hello quick unlock, noticing a locked session, and the
//! clipboard without history.

#[cfg(windows)]
mod imp {
    use engine::store::{open, random, seal};
    use sha2::{Digest, Sha256};
    use std::path::Path;
    use windows::core::{Array, HSTRING};
    use windows::Security::Credentials::{KeyCredential, KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus};
    use windows::Security::Cryptography::CryptographicBuffer;

    pub const HELLO: bool = true;

    fn name(profile: &Path) -> HSTRING {
        let full = std::path::absolute(profile).unwrap_or_else(|_| profile.to_path_buf());
        let h = Sha256::digest(full.to_string_lossy().to_lowercase().as_bytes());
        HSTRING::from(format!("Ghosting-{}", h[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()))
    }

    /// The Hello prompt of a desktop program can open behind its window; bring it to the front.
    fn focus_prompt() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow};
        std::thread::spawn(|| {
            for _ in 0..30 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if let Ok(h) = unsafe { FindWindowW(w!("Credential Dialog Xaml Host"), None) } {
                    let _ = unsafe { SetForegroundWindow(h) };
                    return;
                }
            }
        });
    }

    /// A signature only Hello can make (after the user's PIN, finger or face) turned into an AES key.
    /// RSA PKCS#1 signatures are deterministic, so the same challenge gives the same key every time.
    fn wrapping_key(c: &KeyCredential, challenge: &[u8]) -> windows::core::Result<Option<[u8; 32]>> {
        focus_prompt();
        let r = c.RequestSignAsync(&CryptographicBuffer::CreateFromByteArray(challenge)?)?.join()?;
        if r.Status()? != KeyCredentialStatus::Success {
            return Ok(None);
        }
        let mut sig = Array::<u8>::new();
        CryptographicBuffer::CopyToByteArray(&r.Result()?, &mut sig)?;
        Ok(Some(Sha256::digest(&*sig).into()))
    }

    const NOT_VERIFIED: &str = "Windows Hello didn't verify you";

    pub fn available() -> bool {
        KeyCredentialManager::IsSupportedAsync().and_then(|op| op.join()).unwrap_or(false)
    }

    /// Writes `<profile>.hello`: a random challenge, then the database key sealed with the Hello-derived key.
    pub fn enable(profile: &Path, data_key: [u8; 32]) -> Result<(), String> {
        if !available() {
            return Err("Windows Hello isn't set up on this computer".into());
        }
        let run = || -> windows::core::Result<Option<Vec<u8>>> {
            focus_prompt();
            let r = KeyCredentialManager::RequestCreateAsync(&name(profile), KeyCredentialCreationOption::ReplaceExisting)?.join()?;
            if r.Status()? != KeyCredentialStatus::Success {
                return Ok(None);
            }
            let challenge = random::<32>();
            let Some(k) = wrapping_key(&r.Credential()?, &challenge)? else { return Ok(None) };
            Ok(Some([challenge.as_slice(), &seal(&k, &data_key)].concat()))
        };
        let blob = run().map_err(|e| e.to_string())?.ok_or(NOT_VERIFIED)?;
        std::fs::write(profile.with_extension("hello"), blob).map_err(|e| e.to_string())
    }

    pub fn unlock(profile: &Path) -> Result<[u8; 32], String> {
        const RESET: &str = "Quick unlock was reset. Use your password.";
        let blob = std::fs::read(profile.with_extension("hello")).map_err(|_| RESET)?;
        if blob.len() < 32 {
            return Err(RESET.into());
        }
        let run = || -> windows::core::Result<Result<[u8; 32], &str>> {
            let r = KeyCredentialManager::OpenAsync(&name(profile))?.join()?;
            if r.Status()? != KeyCredentialStatus::Success {
                return Ok(Err(RESET));
            }
            let Some(k) = wrapping_key(&r.Credential()?, &blob[..32])? else { return Ok(Err(NOT_VERIFIED)) };
            Ok(open(&k, &blob[32..]).and_then(|v| v.try_into().ok()).ok_or(RESET))
        };
        run().map_err(|e| e.to_string())?.map_err(String::from)
    }

    /// DPAPI: only this Windows account on this computer can undo it.
    fn dpapi(data: &[u8], protect: bool) -> windows::core::Result<Vec<u8>> {
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: `input` points at `data`, which is only read; `out` is allocated by Windows, copied, wiped and freed once.
        unsafe {
            if protect {
                CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)?;
            } else {
                CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)?;
            }
            let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
            let v = bytes.to_vec();
            bytes.fill(0);
            LocalFree(Some(HLOCAL(out.pbData.cast())));
            Ok(v)
        }
    }

    /// App lock turned off: `<profile>.open` holds the database key for this Windows account.
    pub fn turn_lock_off(profile: &Path, data_key: [u8; 32]) -> Result<(), String> {
        let blob = dpapi(&data_key, true).map_err(|e| e.to_string())?;
        std::fs::write(profile.with_extension("open"), blob).map_err(|e| e.to_string())
    }

    pub fn open_key(profile: &Path) -> Option<[u8; 32]> {
        dpapi(&std::fs::read(profile.with_extension("open")).ok()?, false).ok()?.try_into().ok()
    }

    /// Every key kept for this profile outside its file.
    pub fn forget(profile: &Path) {
        super::turn_lock_on(profile);
        forget_hello(profile);
    }

    pub fn forget_hello(profile: &Path) {
        let _ = std::fs::remove_file(profile.with_extension("hello"));
        let _ = KeyCredentialManager::DeleteAsync(&name(profile)).and_then(|op| op.join());
    }

    /// True while the workstation is locked (the input desktop can't be opened then).
    pub fn session_locked() -> bool {
        use windows::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_SWITCHDESKTOP};
        match unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) } {
            Ok(d) => {
                let _ = unsafe { CloseDesktop(d) };
                false
            }
            Err(_) => true,
        }
    }
}

// shortcut: Windows only for now; other systems get password unlock and no session-lock detection.
#[cfg(not(windows))]
mod imp {
    use std::path::Path;
    pub const HELLO: bool = false;
    pub fn available() -> bool {
        false
    }
    pub fn enable(_: &Path, _: [u8; 32]) -> Result<(), String> {
        Err("Windows Hello isn't set up on this computer".into())
    }
    pub fn unlock(_: &Path) -> Result<[u8; 32], String> {
        Err("Quick unlock was reset. Use your password.".into())
    }
    pub fn forget(_: &Path) {}
    pub fn forget_hello(_: &Path) {}
    pub fn turn_lock_off(_: &Path, _: [u8; 32]) -> Result<(), String> {
        Err("Only on Windows".into())
    }
    pub fn open_key(_: &Path) -> Option<[u8; 32]> {
        None
    }
    pub fn session_locked() -> bool {
        false
    }
}

pub use imp::{available, enable, forget, forget_hello, open_key, session_locked, turn_lock_off, unlock, HELLO};

pub fn lock_off(profile: &std::path::Path) -> bool {
    profile.with_extension("open").exists()
}

pub fn turn_lock_on(profile: &std::path::Path) {
    let _ = std::fs::remove_file(profile.with_extension("open"));
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn a_saved_file_is_marked_and_stays_as_it_was() {
        let p = std::env::temp_dir().join(format!("ghosting-mark-{}.txt", std::process::id()));
        std::fs::write(&p, "x").unwrap();
        super::mark_foreign(&p);
        let mark = std::fs::read_to_string(format!("{}:Zone.Identifier", p.display()));
        let text = std::fs::read_to_string(&p);
        std::fs::remove_file(&p).unwrap();
        assert!(mark.unwrap().contains("ZoneId=3") && text.unwrap() == "x");
    }

    #[test]
    fn the_key_comes_back_only_while_the_lock_is_off() {
        let p = std::env::temp_dir().join(format!("ghosting-open-{}.db", std::process::id()));
        super::turn_lock_off(&p, [7; 32]).unwrap();
        assert!(super::lock_off(&p));
        let file = p.with_extension("open");
        let mut blob = std::fs::read(&file).unwrap();
        assert!(!blob.windows(32).any(|w| w == [7; 32]), "never in plain form");
        assert_eq!(super::open_key(&p), Some([7; 32]));
        let end = blob.len() - 1;
        blob[end] ^= 1;
        std::fs::write(&file, blob).unwrap();
        assert_eq!(super::open_key(&p), None);
        super::turn_lock_on(&p);
        assert!(!super::lock_off(&p) && super::open_key(&p).is_none());
    }
}

/// Make the title bar the same colour as the app, so the window reads as one piece (Windows 11; ignored before).
#[cfg(windows)]
pub fn tint_title_bar(frame: &eframe::Frame, bar: [u8; 3], text: [u8; 3], dark: bool) {
    use eframe::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE};
    let Ok(RawWindowHandle::Win32(h)) = frame.window_handle().map(|h| h.as_raw()) else { return };
    let hwnd = HWND(h.hwnd.get() as *mut _);
    let bgr = |c: [u8; 3]| u32::from_le_bytes([c[0], c[1], c[2], 0]);
    let set = |attr: DWMWINDOWATTRIBUTE, v: u32| {
        // SAFETY: the window is alive while `frame` is, and `v` is the 4 bytes these attributes take.
        let _ = unsafe { DwmSetWindowAttribute(hwnd, attr, (&v as *const u32).cast(), 4) };
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32);
    set(DWMWA_CAPTION_COLOR, bgr(bar));
    set(DWMWA_TEXT_COLOR, bgr(text));
}

#[cfg(not(windows))]
pub fn tint_title_bar(_: &eframe::Frame, _: [u8; 3], _: [u8; 3], _: bool) {}

/// Whether the person wants things to move ("Animation effects" in Windows' settings).
pub fn wants_motion() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
        let mut on = 1i32;
        // SAFETY: this question is answered with one BOOL.
        let r = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&mut on as *mut i32).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        r.is_err() || on != 0
    }
    #[cfg(not(windows))]
    true
}

pub fn system_language() -> String {
    #[cfg(windows)]
    {
        let mut buf = [0u16; 85];
        let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
        String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
    }
    #[cfg(not(windows))]
    {
        std::env::var("LANG").unwrap_or_default()
    }
}

/// Copies without leaving the text in Windows clipboard history or cloud sync.
pub fn copy(text: &str) {
    let Ok(mut c) = arboard::Clipboard::new() else { return };
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        let _ = c.set().exclude_from_history().exclude_from_cloud().text(text);
    }
    #[cfg(not(windows))]
    {
        let _ = c.set_text(text);
    }
}

/// Windows' version, as it calls itself.
pub fn system() -> String {
    #[cfg(windows)]
    {
        use windows::core::{h, PCWSTR};
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
        let (mut b, mut n) = ([0u16; 32], 64u32);
        let key = PCWSTR(h!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion").as_ptr());
        let _ = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, PCWSTR(h!("CurrentBuild").as_ptr()), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) };
        format!("Windows build {}", String::from_utf16_lossy(&b).trim_end_matches('\0'))
    }
    #[cfg(not(windows))]
    {
        std::env::consts::OS.into()
    }
}

/// A new e-mail in the mail program. False: there is none.
pub fn mail(to: &str, subject: &str, body: &str) -> bool {
    let escape = |s: &str| s.bytes().fold(String::new(), |o, b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o + &(b as char).to_string() } else { format!("{o}%{b:02X}") });
    open(format!("mailto:{to}?subject={}&body={}", escape(subject), escape(&body.replace('\n', "\r\n"))))
}

/// Hands an address to the program for it. False: there is none. Windows would also start a file or a program from here, so
/// it has to be one that `engine::links` made or that we wrote ourselves.
pub fn open(url: String) -> bool {
    #[cfg(windows)]
    {
        use windows::core::{w, HSTRING, PCWSTR};
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        // More than 32 means it worked.
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) }.0 as usize > 32
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().is_ok()
    }
}

/// Says that this file came from somebody else, the way browsers do: Windows then asks before it runs a program, and Office
/// opens documents without their macros.
pub fn mark_foreign(path: &std::path::Path) {
    #[cfg(windows)]
    {
        let mut stream = path.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        // A disk that can't keep it (FAT) still gets the file.
        let _ = std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// Clears the clipboard only if it still holds what we put there.
pub fn clear_if_still(text: &str) {
    let Ok(mut c) = arboard::Clipboard::new() else { return };
    if c.get_text().is_ok_and(|t| t == text) {
        let _ = c.clear();
    }
}

/// Application id Windows shows notifications under; registered in HKCU for an unpackaged exe.
#[cfg(windows)]
const APP_ID: &str = "Ghosting.Desktop";

/// Windows only takes a picture for a notification from a file. They stay as long as the notifications do:
/// until the app is locked, closed or started again.
#[cfg(windows)]
fn faces() -> std::path::PathBuf {
    std::env::temp_dir().join("ghosting-notifications")
}

/// Everything but plain letters escaped: a user name can hold any of it.
#[cfg(windows)]
fn file_url(path: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"/:.-_~".contains(&b);
    path.replace('\\', "/").bytes().fold("file:///".into(), |s, b| if safe(b) { s + &(b as char).to_string() } else { format!("{s}%{b:02X}") })
}

/// A Windows notification: a title, a line of text and maybe a round picture (PNG). `open` runs, on another thread, when it is clicked.
#[cfg(windows)]
pub fn notify(title: &str, body: &str, face: Option<Vec<u8>>, open: impl Fn() + Send + 'static) -> Result<(), String> {
    use std::cell::RefCell;
    use windows::core::{h, w, HSTRING};
    use windows::Foundation::TypedEventHandler;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    // Windows forgets who to tell of a click once we let go of the notification.
    thread_local!(static SHOWN: RefCell<std::collections::VecDeque<ToastNotification>> = Default::default());
    let name: Vec<u16> = "Ghosting\0".encode_utf16().collect();
    let key = w!("Software\\Classes\\AppUserModelId\\Ghosting.Desktop");
    // SAFETY: `name` outlives the call and the length is its size in bytes.
    let set = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, w!("DisplayName"), REG_SZ.0, Some(name.as_ptr().cast()), (name.len() * 2) as u32) };
    set.ok().map_err(|e| e.to_string())?;
    let show = || -> windows::core::Result<()> {
        let xml = XmlDocument::new()?;
        xml.LoadXml(h!(r#"<toast><visual><binding template="ToastGeneric"><text></text><text></text></binding></visual></toast>"#))?;
        for (i, t) in [title, body].into_iter().enumerate() {
            // XML has no place for control characters; a text node keeps names and messages from being read as markup.
            let t: String = t.chars().filter(|c| !c.is_control()).collect();
            xml.GetElementsByTagName(h!("text"))?.Item(i as u32)?.AppendChild(&xml.CreateTextNode(&HSTRING::from(t))?)?;
        }
        // Without its picture it is still worth showing.
        let file = face.and_then(|png| {
            // A name that says nothing about who it is.
            let file = faces().join(format!("{:032x}.png", u128::from_le_bytes(engine::store::random())));
            std::fs::create_dir_all(faces()).and_then(|()| std::fs::write(&file, png)).ok()?;
            Some(file)
        });
        if let Some(file) = file {
            let img = xml.CreateElement(h!("image"))?;
            img.SetAttribute(h!("placement"), h!("appLogoOverride"))?;
            img.SetAttribute(h!("hint-crop"), h!("circle"))?;
            img.SetAttribute(h!("src"), &HSTRING::from(file_url(&file.to_string_lossy())))?;
            xml.GetElementsByTagName(h!("binding"))?.Item(0)?.AppendChild(&img)?;
        }
        let toast = ToastNotification::CreateToastNotification(&xml)?;
        toast.Activated(&TypedEventHandler::new(move |_, _| {
            open();
            Ok(())
        }))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)?;
        SHOWN.with_borrow_mut(|s| {
            if s.len() == 20 {
                s.pop_front();
            }
            s.push_back(toast);
        });
        Ok(())
    };
    show().map_err(|e| e.to_string())
}

#[cfg(windows)]
pub fn clear_notifications() {
    use windows::UI::Notifications::ToastNotificationManager;
    // Nothing to report: the list is empty when none was ever shown.
    let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&windows::core::HSTRING::from(APP_ID)));
    if let Ok(dir) = std::fs::read_dir(faces()) {
        for f in dir.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "png")) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

// shortcut: no system notifications outside Windows; the taskbar still asks for attention.
#[cfg(not(windows))]
pub fn notify(_title: &str, _body: &str, _face: Option<Vec<u8>>, _open: impl Fn() + Send + 'static) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
pub fn clear_notifications() {}
