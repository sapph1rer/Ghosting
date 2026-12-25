//! Finds the web addresses in a message, so that both apps make the same ones clickable. Nothing is ever loaded for them:
//! a preview would tell the website, and whoever watches it, who is reading.
use std::ops::Range;

/// Endings that make a bare "name.ending" an address. Everything with http:// or https:// in front is one anyway.
const ENDINGS: &str = " com net org edu gov mil int info biz name app dev page link site online store shop blog cloud tech xyz top club live news media wiki art design \
    games world today life email chat social space studio agency digital click icu vip fun pro asia io ai tv gg fm ly co cc me us uk eu th jp cn kr de fr es ru id vn my sg \
    hk tw au ca nl ch se fi pl br mx ar tr ua za la kh mm ph nz dk cz pt gr ie il ae sa hu ro ";
/// These are also words, or ends of file names ("done.it", "run.sh"): only with more around them, as in "youtu.be/x".
const WORDS: &str = " it in no to be at so is am as do sh rs py md pl ";
const MOST: usize = 50;
const LONGEST: usize = 2048;

/// Where each address stands in `text`, and what to open for it: always http:// or https://, in plain ASCII.
pub fn find(text: &str) -> Vec<(Range<usize>, String)> {
    let mut found = vec![];
    let b = text.as_bytes();
    let mut at = 0;
    while at < b.len() && found.len() < MOST {
        if !b[at].is_ascii_alphanumeric() {
            at += 1;
            continue;
        }
        let run = at + b[at..].iter().take_while(|c| c.is_ascii_alphanumeric() || b".-".contains(c)).count();
        if at > 0 && b"@_-./:\\".contains(&b[at - 1]) || text[..at].ends_with(alike) {
            at = run;
            continue;
        }
        match address(text, at) {
            Some(end) => {
                let shown = &text[at..end];
                let plain = shown.bytes().fold(String::new(), |o, c| if c.is_ascii() { o + &(c as char).to_string() } else { format!("{o}%{c:02X}") });
                found.push((at..end, if scheme(shown) > 0 { plain } else { format!("https://{plain}") }));
                at = end;
            }
            None => at = run,
        }
    }
    found
}

/// Letters of alphabets that look like ours. One of them next to a name means it isn't the name it seems to be; Thai or
/// Chinese, written without spaces, may well stand right beside an address.
fn alike(c: char) -> bool {
    !c.is_ascii() && c < '\u{590}' && c.is_alphanumeric()
}

fn scheme(t: &str) -> usize {
    ["https://", "http://"].iter().find(|s| t.get(..s.len()).is_some_and(|h| h.eq_ignore_ascii_case(s))).map_or(0, |s| s.len())
}

/// The end of the address that begins at `start`, if there is one.
fn address(text: &str, start: usize) -> Option<usize> {
    let t = &text[start..];
    let named = scheme(t);
    let rest = &t[named..];
    let mut host = rest.bytes().take_while(|c| c.is_ascii_alphanumeric() || b".-".contains(c)).count();
    while rest[..host].ends_with(['.', '-']) {
        host -= 1;
    }
    let labels: Vec<&str> = rest[..host].split('.').collect();
    let sound = host <= 253 && labels.iter().all(|l| (1..=63).contains(&l.len()) && !l.starts_with('-') && !l.ends_with('-'));
    if !sound || (labels.len() < 2 && !(named > 0 && labels[0].eq_ignore_ascii_case("localhost"))) {
        return None;
    }
    let mut end = host;
    let port = rest[end..].strip_prefix(':').map_or(0, |p| p.bytes().take_while(u8::is_ascii_digit).count());
    if port > 0 {
        end += 1 + port;
    }
    // "https://bank.com@evil.com" leads to evil.com, and "me@mail.com" to nobody's website.
    if rest[end..].starts_with(['@', '_']) || rest[end..].starts_with(alike) || rest[end..].starts_with(':') && rest[end..].contains('@') {
        return None;
    }
    let path = rest[end..].starts_with(['/', '?', '#']);
    if named == 0 {
        let last = format!(" {} ", labels.last()?.to_ascii_lowercase());
        let clear = path || labels.len() > 2;
        if !(ENDINGS.contains(&last) || clear && WORDS.contains(&last)) {
            return None;
        }
    }
    if path {
        // Invisible characters and those that turn the direction of writing would let an address look like another one.
        let stop = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '`' | '\\' | '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
        let tail = &rest[end..];
        let mut kept = &tail[..tail.find(stop).unwrap_or(tail.len())];
        // The end of a sentence isn't part of it, nor is a bracket that was opened before it.
        while let Some(c) = kept.chars().last() {
            let open = match c {
                ')' => '(',
                ']' => '[',
                '}' => '{',
                '.' | ',' | '!' | '?' | ';' | ':' | '\'' | '*' | '…' | '’' | '”' | '»' => '\0',
                _ => break,
            };
            if open != '\0' && kept.matches(open).count() >= kept.matches(c).count() {
                break;
            }
            kept = &kept[..kept.len() - c.len_utf8()];
        }
        end += kept.len();
    }
    (named + end <= LONGEST).then_some(start + named + end)
}

#[cfg(test)]
mod tests {
    fn all(t: &str) -> Vec<(String, String)> {
        super::find(t).into_iter().map(|(r, u)| (t[r].to_string(), u)).collect()
    }

    #[test]
    fn addresses_are_found_as_written() {
        for (text, shown, opens) in [
            ("ghostrelay.link", "ghostrelay.link", "https://ghostrelay.link"),
            ("ดูที่ ghostrelay.link/th/ นะ", "ghostrelay.link/th/", "https://ghostrelay.link/th/"),
            ("ดูghostrelay.linkนะ", "ghostrelay.link", "https://ghostrelay.link"),
            ("See https://a.example/x?q=1&r=2#s.", "https://a.example/x?q=1&r=2#s", "https://a.example/x?q=1&r=2#s"),
            ("(https://en.wikipedia.org/wiki/Ghost_(film))", "https://en.wikipedia.org/wiki/Ghost_(film)", "https://en.wikipedia.org/wiki/Ghost_(film)"),
            ("youtu.be/abc, ok", "youtu.be/abc", "https://youtu.be/abc"),
            ("HTTP://Example.COM!", "HTTP://Example.COM", "HTTP://Example.COM"),
            ("https://th.wikipedia.org/wiki/ผี", "https://th.wikipedia.org/wiki/ผี", "https://th.wikipedia.org/wiki/%E0%B8%9C%E0%B8%B5"),
            ("http://localhost:8080/x", "http://localhost:8080/x", "http://localhost:8080/x"),
            ("www.kapook.com", "www.kapook.com", "https://www.kapook.com"),
        ] {
            assert_eq!(all(text), [(shown.to_string(), opens.to_string())], "{text}");
        }
        assert_eq!(all("a.com b.com\nc.com").len(), 3);
        assert_eq!(all(&"a.com ".repeat(500)).len(), super::MOST);
    }

    #[test]
    fn what_misleads_or_only_looks_like_one_stays_text() {
        for t in ["", ".", "hello", "me@mail.com", "1.50", "0.6.0", "done.it", "main.rs", "e.g. this", "a..com", "-a.com", "https://", "javascript:alert(1)", "file:///c:/x", "https://bank.com@evil.com", "https://bank.com:80@evil.com/", "https://user:pw@evil.com", "https://gооgle.com", "paypal.comо",  "ghosting:abc.com"] {
            assert!(all(t).is_empty(), "{t}: {:?}", all(t));
        }
        // It ends where writing would turn around.
        assert_eq!(all("https://a.com/x\u{202e}moc.b")[0].1, "https://a.com/x");
        assert_eq!(all("https://a.com\\@evil.com")[0].1, "https://a.com");
    }

    #[test]
    fn any_text_gives_sound_addresses() {
        use rand::Rng;
        let bits = ["http", "https://", "://", ".", "com", "a", "-", "@", ":", "80", "/", "ผี", "é", "\u{202e}", " ", "(", ")", "[", "]", "?", "#", "\\", "…", "👻", "link", "0", "\0"];
        let mut r = rand::rng();
        for _ in 0..200_000 {
            let t: String = (0..r.random_range(0..14)).map(|_| bits[r.random_range(0..bits.len())]).collect();
            let mut last = 0;
            for (at, url) in super::find(&t) {
                assert!(at.start >= last && at.end > at.start && t.get(at.clone()).is_some(), "{t:?}");
                assert!(super::scheme(&url) > 0 && url.bytes().all(|c| c.is_ascii_graphic()), "{t:?} {url:?}");
                let host = &url[super::scheme(&url)..];
                assert!(!host.split(['/', '?', '#']).next().unwrap().contains('@'), "{t:?} {url:?}");
                last = at.end;
            }
        }
    }
}
