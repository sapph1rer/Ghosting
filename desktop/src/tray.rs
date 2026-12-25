//! Living in the background: the icon by the clock, starting with Windows, and only one window per profile.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// What reaches the window from outside it.
pub enum Call {
    /// Bring it back, at this chat if there is one.
    Show(Option<String>),
    /// The locked profile's anonymous connection heard that something is waiting.
    Waiting,
    Quit,
}

pub type Caller = Arc<dyn Fn(Call) + Send + Sync>;

/// The profile this window is for, in full: Windows starts programs in a folder of its own.
pub static PROFILE: OnceLock<PathBuf> = OnceLock::new();

/// Started by Windows, not by a person.
pub const QUIET: &str = "--background";

fn command(exe: &Path, profile: &Path) -> String {
    format!("\"{}\" \"{}\" {QUIET}", exe.display(), profile.display())
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::i18n::tr;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE};
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};
    use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

    pub const HERE: bool = true;

    pub struct Tray(TrayIcon);

    /// Clicks on any icon of ours end up at `call`.
    pub fn listen(call: Caller) {
        let c = call.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                c(Call::Show(None));
            }
        }));
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| call(if e.id() == "quit" { Call::Quit } else { Call::Show(None) }))));
    }

    /// With a dot when something is unread.
    fn picture(dot: bool) -> Option<Icon> {
        let mut i = image::load_from_memory(crate::chat::LOGO).ok()?.thumbnail(32, 32).into_rgba8();
        if dot {
            for (x, y, p) in i.enumerate_pixels_mut() {
                let d = ((x as f32 - 24.0).powi(2) + (y as f32 - 8.0).powi(2)).sqrt();
                if d < 7.5 {
                    *p = image::Rgba([0xF0, 0x3E, 0x3E, 255]);
                }
            }
        }
        let (w, h) = i.dimensions();
        Icon::from_rgba(i.into_raw(), w, h).ok()
    }

    impl Tray {
        pub fn new() -> Option<Self> {
            let menu = Menu::new();
            menu.append(&MenuItem::with_id("show", tr("Open Ghosting"), true, None)).ok()?;
            menu.append(&MenuItem::with_id("quit", tr("Quit"), true, None)).ok()?;
            let b = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("Ghosting").with_icon(picture(false)?);
            b.build().ok().map(Tray)
        }

        pub fn unread(&self, n: u32) {
            let _ = self.0.set_icon(picture(n > 0));
            let _ = self.0.set_tooltip(Some(if n > 0 { format!("Ghosting ({n})") } else { "Ghosting".into() }));
        }
    }

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

    fn ours() -> Option<String> {
        Some(command(&std::env::current_exe().ok()?, PROFILE.get()?))
    }

    /// Whether Windows starts this very program with this profile.
    pub fn starts() -> bool {
        let mut buf = [0u16; 2048];
        let mut len = std::mem::size_of_val(&buf) as u32;
        // SAFETY: `len` is the size of `buf` in bytes, and the value comes back ended by a zero.
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Ghosting"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
        r == ERROR_SUCCESS && ours() == Some(String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    }

    pub fn set_starts(on: bool) -> Result<(), String> {
        // SAFETY: `v` outlives the call and the length is its size in bytes, the zero included.
        let r = unsafe {
            if on {
                let v: Vec<u16> = ours().ok_or("no path")?.encode_utf16().chain([0]).collect();
                RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Ghosting"), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32)
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Ghosting"))
            }
        };
        if r == ERROR_FILE_NOT_FOUND { Ok(()) } else { r.ok().map_err(|e| e.message()) }
    }

    /// Rings when the program is started again for the same profile.
    pub struct Bell(HANDLE);
    // SAFETY: an event handle may be used from any thread.
    unsafe impl Send for Bell {}

    impl Bell {
        /// None: another window has this profile, and was asked to come forward.
        pub fn new(profile: &Path) -> Option<Self> {
            use sha2::Digest;
            let id: String = sha2::Sha256::digest(profile.to_string_lossy().to_lowercase()).iter().take(16).map(|b| format!("{b:02x}")).collect();
            // SAFETY: plain calls; the handle stays open for as long as the program runs.
            unsafe {
                let Ok(h) = CreateEventW(None, false, false, &HSTRING::from(format!("Local\\Ghosting-{id}"))) else { return Some(Bell(HANDLE::default())) };
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let _ = SetEvent(h);
                    return None;
                }
                Some(Bell(h))
            }
        }

        pub fn listen(self, call: Caller) {
            if self.0.is_invalid() {
                return;
            }
            std::thread::spawn(move || {
                let bell = self;
                // SAFETY: the handle is never closed.
                while unsafe { WaitForSingleObject(bell.0, INFINITE) }.0 == 0 {
                    call(Call::Show(None));
                }
            });
        }
    }
}

// shortcut: Windows only for now; elsewhere closing the window ends the program.
#[cfg(not(windows))]
mod imp {
    use super::*;
    pub const HERE: bool = false;
    pub struct Tray;
    pub fn listen(_: Caller) {}
    impl Tray {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn unread(&self, _: u32) {}
    }
    pub fn starts() -> bool {
        false
    }
    pub fn set_starts(_: bool) -> Result<(), String> {
        Err("Only on Windows".into())
    }
    pub struct Bell;
    impl Bell {
        pub fn new(_: &Path) -> Option<Self> {
            Some(Bell)
        }
        pub fn listen(self, _: Caller) {}
    }
}

pub use imp::{listen, set_starts, starts, Bell, Tray, HERE};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_rings_the_first() {
        let p = Path::new("C:\\somewhere\\a test.db");
        let bell = Bell::new(p).expect("first");
        let (tx, rx) = std::sync::mpsc::channel();
        bell.listen(Arc::new(move |c| tx.send(matches!(c, Call::Show(None))).unwrap()));
        assert!(Bell::new(Path::new("C:\\Somewhere\\A test.db")).is_none(), "the same file to Windows");
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(true));
        assert!(Bell::new(Path::new("C:\\somewhere\\other.db")).is_some());
        assert_eq!(command(Path::new("C:\\my apps\\g.exe"), p), "\"C:\\my apps\\g.exe\" \"C:\\somewhere\\a test.db\" --background");
    }
}
