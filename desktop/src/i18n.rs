//! Same texts as the phone: the table is read from the Android app's Strings.kt, so there is one place to
//! translate. `strings.txt` adds the lines only the computer needs, in the same format.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

const PHONE: &str = include_str!("../../android/app/src/main/java/app/ghosting/Strings.kt");
const DESKTOP: &str = include_str!("strings.txt");

pub const LANGS: [&str; 5] = ["system", "en", "th", "ru", "es"];

/// 0 = English, otherwise 1 + index into the translations.
static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set(pref: &str) {
    let system;
    let code = if pref == "system" {
        system = crate::platform::system_language();
        system.get(..2).unwrap_or("en")
    } else {
        pref
    };
    let i = match code {
        "th" => 1,
        "ru" => 2,
        "es" => 3,
        _ => 0,
    };
    LANG.store(i, Ordering::Relaxed);
}

pub fn lang_name(option: &str) -> &'static str {
    match option {
        "en" => "English",
        "th" => "ไทย",
        "ru" => "Русский",
        "es" => "Español",
        _ => tr("System"),
    }
}

/// The string literals on a line, unescaped. Kotlin and our extra file use the same escapes.
fn literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => s.push('\n'),
                    Some(e) => s.push(e),
                    None => break,
                },
                c => s.push(c),
            }
        }
        out.push(s);
    }
    out
}

fn table() -> &'static HashMap<String, [String; 3]> {
    static T: OnceLock<HashMap<String, [String; 3]>> = OnceLock::new();
    T.get_or_init(|| {
        PHONE
            .lines()
            .chain(DESKTOP.lines())
            .filter(|l| l.contains("\" to arrayOf(\""))
            .filter_map(|l| {
                let mut v = literals(l).into_iter();
                Some((v.next()?, [v.next()?, v.next()?, v.next()?]))
            })
            .collect()
    })
}

fn lookup(en: &str) -> Option<&'static str> {
    let i = LANG.load(Ordering::Relaxed) as usize;
    if i == 0 {
        return None;
    }
    table().get(en).map(|t| t[i - 1].as_str())
}

/// English is the key, so a missing entry shows in English.
pub fn tr(en: &'static str) -> &'static str {
    lookup(en).unwrap_or(en)
}

fn dynamic(s: &str) -> String {
    lookup(s).unwrap_or(s).to_string()
}

/// `tr` with `%d` / `%s` filled in, in order.
pub fn trf(fmt: &'static str, args: &[&str]) -> String {
    let mut out = tr(fmt).to_string();
    for a in args {
        let at = [out.find("%d"), out.find("%s")].into_iter().flatten().min();
        if let Some(at) = at {
            out.replace_range(at..at + 2, a);
        }
    }
    out
}

/// "30 sec" / "off" as the Rust engine writes them.
fn duration(s: &str) -> String {
    let unit = match s.split_once(' ') {
        Some((n, u)) if n.parse::<u64>().is_ok() => Some((n, u)),
        _ => None,
    };
    match unit {
        Some((n, u)) => dynamic(&format!("%d {u}")).replace("%d", n),
        None => dynamic(s),
    }
}

pub fn ttl(t: Option<u64>) -> String {
    match t {
        None => tr("Off").into(),
        Some(_) => duration(&engine::chat::ttl_label(t)),
    }
}

/// Errors, notices and system messages come from the engine in English; some carry a value.
pub fn engine_text(m: &str) -> String {
    const TIMER: &str = "isappearing messages: ";
    if let Some(at) = m.find(TIMER) {
        let value = duration(&m[at + TIMER.len()..]);
        let who = m[..at.saturating_sub(1)].trim_end().trim_end_matches(" set");
        return if who.is_empty() {
            trf("Disappearing messages: %s", &[&value])
        } else {
            trf("%s set disappearing messages: %s", &[who, &value])
        };
    }
    for prefix in ["Call: ", "Group renamed: ", "Joined the group: ", "Left the group: ", "Now an admin: ", "No longer an admin: ", "Pinned a message: ", "Your main device is now: ", "Account not found on the server (never online): ", "File is too large (MB limit): ", "Couldn't save: ", "Couldn't decrypt a message from "] {
        if let Some(rest) = m.strip_prefix(prefix) {
            return format!("{}{}", dynamic(prefix), who(rest.into()));
        }
    }
    dynamic(m)
}

/// The name the engine uses for this account.
pub fn who(name: String) -> String {
    if name == "You" {
        tr("You").into()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_table_is_read_and_engine_text_translates() {
        assert!(table().len() > 150, "Strings.kt format changed: {}", table().len());
        set("th");
        assert_eq!(tr("Settings"), "ตั้งค่า");
        assert_eq!(trf("%d members", &["3"]).contains('3'), true);
        assert!(engine_text("Disappearing messages: 30 sec").contains("30 วินาที"));
        set("en");
        assert_eq!(tr("Settings"), "Settings");
    }
}
