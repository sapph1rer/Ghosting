//! Two dumb pipes to the relay on background threads. All crypto stays in `core`.
//! The WebSocket proves which device this is and only receives. Sending and lookups go over separate
//! HTTP connections that carry no identity.
use crate::tor::{self, TOR};
use futures_util::{SinkExt, StreamExt};
use proto::{Lookup, PreKeys, Reads, S2C};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;

/// For the WebSocket. Lost while offline on purpose: `Ready` makes the core say it all again.
pub enum Out {
    Hello(String),
    Msg(String),
    /// The network changed or the phone woke up: is the connection still alive?
    Check,
    /// Nobody is looking (true): stop asking, the relay does. False: like `Check`.
    Rest(bool),
}

/// For the anonymous HTTP side. `n` names the outbox entry the answer belongs to.
pub enum Req {
    Keys(String),
    Devices(String),
    Send { n: u64, body: String },
    Upload { n: u64, id: String, path: PathBuf },
    Reads { n: u64, id: String, count: u32 },
    Done { n: u64, id: String },
    Get(String),
    Turn,
    /// About tickets.
    Post { asked: crate::client::Asked, path: &'static str, body: String },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Ok,
    /// The relay will never take it (too big, or the file to upload is gone).
    Never,
    /// This recipient can't take it now (mailbox full, not known yet).
    Later,
    /// No connection, or the relay is overloaded.
    Offline,
}

pub enum Event {
    Server(S2C),
    Disconnected,
    Keys(String, Option<PreKeys>),
    Devices(String, Option<String>),
    Item(u64, Outcome),
    /// None = it expired or was deleted. Err = try again later.
    File(String, Result<Option<Vec<u8>>, ()>),
    Post(crate::client::Asked, Result<String, Outcome>),
    /// None: no calls through this relay.
    Turn(Option<proto::Turn>),
}

pub struct Net {
    pub ws: UnboundedSender<Out>,
    pub http: std::sync::mpsc::Sender<Req>,
    /// A second line for calls, so they don't wait for a big file.
    pub fast: std::sync::mpsc::Sender<Req>,
    pub events: std::sync::mpsc::Receiver<Event>,
}

pub type Notify = std::sync::Arc<dyn Fn() + Send + Sync>;
type Events = std::sync::mpsc::Sender<Event>;

/// Plain `ws://` shows device ids to everyone on the network path, so it is only for this computer or home network.
/// A Tor onion address is encrypted by itself, but only reachable through the proxy.
pub fn valid_server(url: &str, proxy: bool) -> bool {
    let host = |rest: &str| -> String {
        let h = rest.split(['/', '?', '#']).next().unwrap_or("");
        let h = h.rsplit_once('@').map_or(h, |x| x.1);
        match h.strip_prefix('[') {
            Some(v6) => v6.split(']').next().unwrap_or("").into(),
            None => h.split(':').next().unwrap_or("").into(),
        }
    };
    if let Some(rest) = url.strip_prefix("wss://") {
        return !host(rest).is_empty() && (proxy || !host(rest).ends_with(".onion"));
    }
    let Some(rest) = url.strip_prefix("ws://") else { return false };
    let h = host(rest);
    h == "localhost"
        || (proxy && h.ends_with(".onion"))
        || h.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| {
            let o = ip.octets();
            // 100.64/10 is where Tailscale lives, already encrypted
            ip.is_loopback() || ip.is_private() || ip.is_link_local() || (o[0] == 100 && o[1] & 0xC0 == 64)
        })
        || h.parse::<std::net::Ipv6Addr>().is_ok_and(|ip| ip.is_loopback() || ip.is_unique_local())
}

/// host:port, nothing else: it ends up inside a URL. Or the word for our own Tor.
pub fn valid_proxy(p: &str) -> bool {
    p == TOR || p.rsplit_once(':').is_some_and(|(h, port)| {
        !h.is_empty() && h.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)) && port.parse::<u16>().is_ok_and(|n| n > 0)
    })
}

/// Tor gives connections with different SOCKS logins different routes, so the relay can't see that the one
/// that receives and the one that sends come from the same place.
struct Socks {
    addr: String,
    user: String,
    password: String,
}

impl Socks {
    /// None = the app's own Tor can't start. Then there is no connection; never one around it.
    fn new(proxy: &str) -> Option<Self> {
        let user: String = crate::store::random::<8>().iter().map(|b| format!("{b:02x}")).collect();
        let (addr, password) = if proxy == TOR { tor::door()? } else { (proxy.into(), user.clone()) };
        Some(Socks { addr, user, password })
    }
}

/// ws://host/ws -> http://host
pub(crate) fn http_base(url: &str) -> String {
    let u = url.trim_end_matches('/');
    let u = u.strip_suffix("/ws").unwrap_or(u);
    u.replacen("ws", "http", 1)
}

/// For plain HTTPS requests that say nothing about who asks. None = the proxy can't be used; never go around it.
pub(crate) fn agent(proxy: Option<&str>, limit: Duration) -> Option<ureq::Agent> {
    // Fails only if one is already installed, which is just as good.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // socks5h: the proxy looks up the name, so not even DNS goes around it.
    let proxy = match proxy {
        Some(p) => Some(ureq::Proxy::new(&Socks::new(p).map(|p| format!("socks5h://{}:{}@{}", p.user, p.password, p.addr))?).ok()?),
        None => None,
    };
    let c = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(if proxy.is_some() { 60 } else { 10 })))
        .timeout_global(Some(limit))
        .http_status_as_error(false)
        .max_redirects(0)
        .user_agent("")
        .proxy(proxy);
    Some(c.build().into())
}

/// `notify` runs on a network thread whenever an event is queued (wake the UI).
pub fn spawn(url: String, proxy: Option<String>, notify: Notify) -> Net {
    // Fails only if one is already installed, which is just as good.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let (ws, wrx) = unbounded_channel();
    let (http, hrx) = std::sync::mpsc::channel();
    let (fast, frx) = std::sync::mpsc::channel();
    let (etx, events) = std::sync::mpsc::channel();
    let base = http_base(&url);
    for (rx, secs) in [(hrx, 120), (frx, 15)] {
        let (etx, notify, base, proxy) = (etx.clone(), notify.clone(), base.clone(), proxy.clone());
        std::thread::spawn(move || {
            let Some(a) = agent(proxy.as_deref(), Duration::from_secs(secs)) else { return };
            while let Ok(r) = rx.recv() {
                if let Some(ev) = request(&a, &base, r) {
                    if etx.send(ev).is_err() {
                        return;
                    }
                    notify();
                }
            }
        });
    }
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio");
        rt.block_on(websocket(url, proxy, wrx, etx, notify));
    });
    Net { ws, http, fast, events }
}

/// How long the relay may take to answer a ping before the connection counts as dead.
const ANSWER: Duration = Duration::from_secs(10);

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(url: &str, proxy: Option<&str>) -> Option<Ws> {
    let Some(p) = proxy else { return Some(tokio_tungstenite::connect_async(url).await.ok()?.0) };
    let uri: tokio_tungstenite::tungstenite::http::Uri = url.parse().ok()?;
    let port = uri.port_u16().unwrap_or(if uri.scheme_str() == Some("wss") { 443 } else { 80 });
    let p = Socks::new(p)?;
    let s = tokio_socks::tcp::Socks5Stream::connect_with_password(p.addr.as_str(), (uri.host()?, port), &p.user, &p.password).await.ok()?;
    Some(tokio_tungstenite::client_async_tls(url, s.into_inner()).await.ok()?.0)
}

async fn websocket(url: String, proxy: Option<String>, mut orx: UnboundedReceiver<Out>, etx: Events, notify: Notify) {
    const PING: Duration = Duration::from_secs(25);
    let mut wait = 1;
    let mut rest = false;
    loop {
        // Building a Tor route takes a while.
        let patience = Duration::from_secs(if proxy.is_some() { 60 } else { 15 });
        if let Ok(Some(ws)) = tokio::time::timeout(patience, connect(&url, proxy.as_deref())).await {
            let (mut w, mut r) = ws.split();
            let (mut challenged, mut authed) = (false, false);
            let mut ping = tokio::time::interval(PING);
            let mut heard = Instant::now();
            let mut until: Option<Instant> = None;
            loop {
                tokio::select! {
                    m = r.next() => match m {
                        Some(Ok(m)) => {
                            (heard, until) = (Instant::now(), None);
                            let Message::Text(t) = m else { continue };
                            if let Ok(s) = serde_json::from_str::<S2C>(&t) {
                                challenged |= matches!(s, S2C::Challenge { .. });
                                if matches!(s, S2C::Ready { .. }) {
                                    wait = 1;
                                }
                                let _ = etx.send(Event::Server(s));
                                notify();
                            }
                        }
                        _ => break,
                    },
                    // A phone that changed network keeps a dead connection open; silence gives it away.
                    _ = ping.tick(), if !rest => if heard.elapsed() > PING * 2 || w.send(Message::Ping(Default::default())).await.is_err() { break },
                    _ = tokio::time::sleep_until(until.unwrap_or_else(Instant::now)), if until.is_some() => break,
                    o = orx.recv() => {
                        let text = match o {
                            None => return, // app closed
                            Some(Out::Rest(true)) => { rest = true; continue }
                            Some(o @ (Out::Check | Out::Rest(_))) => {
                                if matches!(o, Out::Rest(_)) { (rest, heard) = (false, Instant::now()) }
                                if w.send(Message::Ping(Default::default())).await.is_err() { break }
                                until.get_or_insert(Instant::now() + ANSWER);
                                continue;
                            }
                            Some(Out::Hello(h)) if challenged && !authed => { authed = true; h }
                            Some(Out::Msg(m)) if authed => m,
                            Some(_) => continue, // from an earlier connection
                        };
                        if w.send(Message::Text(text.into())).await.is_err() { break }
                    }
                }
            }
        }
        if etx.send(Event::Disconnected).is_err() {
            return;
        }
        notify();
        let until = Instant::now() + Duration::from_secs(wait);
        wait = (wait * 2).min(30);
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(until) => break,
                o = orx.recv() => match o {
                    None => return,
                    Some(Out::Check) => break,
                    Some(Out::Rest(on)) => {
                        rest = on;
                        if !on { break }
                    }
                    _ => {}
                },
            }
        }
    }
}

pub use proto::wake_endpoint;

/// While the profile is locked nothing can be decrypted, not even our name to the relay. This connection only
/// shows a random token and hears "something is waiting". Send to check that it is still alive; drop to stop.
pub fn watch(server: &str, proxy: Option<&str>, token: String, wake: Notify) -> Option<UnboundedSender<()>> {
    if !valid_server(server, proxy.is_some()) || proxy.is_some_and(|p| !valid_proxy(p)) {
        return None;
    }
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let base = server.trim_end_matches('/');
    let url = format!("{}/wake", base.strip_suffix("/ws").unwrap_or(base));
    let proxy = proxy.map(String::from);
    let (tx, rx) = unbounded_channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio");
        rt.block_on(watching(url, proxy, token, rx, wake));
    });
    Some(tx)
}

async fn watching(url: String, proxy: Option<String>, token: String, mut poke: UnboundedReceiver<()>, wake: Notify) {
    let mut wait = 1;
    // The relay says the number of the newest envelope: each one is announced once, however often we reconnect.
    let mut told = 0;
    loop {
        let patience = Duration::from_secs(if proxy.is_some() { 60 } else { 15 });
        if let Ok(Some(mut ws)) = tokio::time::timeout(patience, connect(&url, proxy.as_deref())).await {
            if ws.send(Message::Text(token.clone().into())).await.is_ok() {
                // No timer of ours runs while the phone sleeps: the relay does the pinging.
                let mut until: Option<Instant> = None;
                loop {
                    tokio::select! {
                        m = ws.next() => match m {
                            Some(Ok(m)) if !m.is_close() => {
                                (until, wait) = (None, 1);
                                if let Some(n) = m.to_text().ok().and_then(|t| t.parse::<i64>().ok()).filter(|n| *n > told) {
                                    told = n;
                                    wake();
                                }
                            }
                            _ => break,
                        },
                        p = poke.recv() => {
                            if p.is_none() { return }
                            if ws.send(Message::Ping(Default::default())).await.is_err() { break }
                            until.get_or_insert(Instant::now() + ANSWER);
                        }
                        _ = tokio::time::sleep_until(until.unwrap_or_else(Instant::now)), if until.is_some() => break,
                    }
                }
            }
        }
        let until = Instant::now() + Duration::from_secs(wait);
        wait = (wait * 2).min(300);
        tokio::select! {
            _ = tokio::time::sleep_until(until) => {}
            // Someone is looking at the phone, or it woke up: try now.
            p = poke.recv() => if p.is_none() { return },
        }
    }
}

pub(crate) fn outcome(status: u16) -> Outcome {
    match status {
        200..=299 => Outcome::Ok,
        404 | 410 | 507 => Outcome::Later,
        408 | 429 | 500..=599 => Outcome::Offline,
        _ => Outcome::Never,
    }
}

fn request(a: &ureq::Agent, base: &str, r: Req) -> Option<Event> {
    let url = |p: &str| format!("{base}/v2/{p}");
    let post = |p: &str, body: String| {
        a.post(url(p)).header("content-type", "application/json").send(body).map_or(Outcome::Offline, |r| outcome(r.status().as_u16()))
    };
    // Lookups that fail are asked again by Core::retry.
    let look = |p: &str, id: &str| -> Option<String> {
        let body = json(&Lookup { id: id.into() });
        let mut r = a.post(url(p)).header("content-type", "application/json").send(body).ok()?;
        (r.status() == 200).then(|| r.body_mut().read_to_string().ok())?
    };
    Some(match r {
        Req::Keys(id) => {
            let keys = serde_json::from_str(&look("keys", &id)?).ok()?;
            Event::Keys(id, keys)
        }
        Req::Devices(id) => {
            let list = serde_json::from_str(&look("devices", &id)?).ok()?;
            Event::Devices(id, list)
        }
        Req::Send { n, body } => Event::Item(n, post("send", body)),
        Req::Reads { n, id, count } => Event::Item(n, post("blob/reads", json(&Reads { id, n: count }))),
        Req::Done { n, id } => {
            let r = a.post(url("blob/done")).header(proto::BLOB_HEADER, id).send_empty();
            Event::Item(n, r.map_or(Outcome::Offline, |r| outcome(r.status().as_u16())))
        }
        Req::Upload { n, id, path } => {
            let Ok(data) = std::fs::read(path) else { return Some(Event::Item(n, Outcome::Never)) };
            let r = a.post(url("blob/put")).header(proto::BLOB_HEADER, id).send(&data[..]);
            // A full store empties again, so for uploads "later" means everything behind waits too.
            Event::Item(n, r.map_or(Outcome::Offline, |r| outcome(r.status().as_u16())))
        }
        Req::Post { asked, path, body } => {
            let got = a.post(url(path)).header("content-type", "application/json").send(body).map_err(|_| Outcome::Offline);
            Event::Post(asked, got.and_then(|mut r| match outcome(r.status().as_u16()) {
                // A ticket is no bigger than this: see `MAX_TICKET_BYTES` in the relay.
                Outcome::Ok => r.body_mut().with_config().limit(32 << 20).read_to_string().map_err(|_| Outcome::Offline),
                other => Err(other),
            }))
        }
        Req::Turn => {
            let r = a.post(url("turn")).send_empty().ok().filter(|r| r.status() == 200);
            Event::Turn(r.and_then(|mut r| serde_json::from_str(&r.body_mut().read_to_string().ok()?).ok()))
        }
        Req::Get(id) => {
            let got = a.post(url("blob/get")).header(proto::BLOB_HEADER, &id).send_empty().map_err(|_| ()).and_then(|mut r| match r.status().as_u16() {
                200 => r.body_mut().with_config().limit(proto::MAX_BLOB as u64 + 1).read_to_vec().map(Some).map_err(|_| ()),
                404 => Ok(None),
                _ => Err(()),
            });
            Event::File(id, got)
        }
    })
}

fn json(v: &impl serde::Serialize) -> String {
    serde_json::to_string(v).expect("serialize")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_ws_is_for_home_only() {
        for ok in ["wss://ghostrelay.link/ws", "ws://127.0.0.1:8080/ws", "ws://192.168.1.111:8080/ws", "ws://10.0.2.2:8080/ws", "ws://localhost:1/ws", "ws://100.100.1.2/ws", "ws://[::1]:8080/ws"] {
            assert!(valid_server(ok, false), "{ok}");
        }
        for bad in ["ws://ghostrelay.link/ws", "ws://8.8.8.8/ws", "http://127.0.0.1", "", "wss://", "ws://127.0.0.1@evil.com/ws", "ws://localhost.evil.com/ws", "ws://abc.onion/ws", "wss://abc.onion/ws"] {
            assert!(!valid_server(bad, false), "{bad}");
        }
        assert!(valid_server("ws://abc.onion/ws", true) && !valid_server("ws://onion.evil.com/ws", true));
        assert!(valid_proxy("127.0.0.1:9050") && valid_proxy("localhost:9150"));
        for bad in ["", "127.0.0.1", ":9050", "a:0", "a:99999", "u:p@evil:1", "a/b:1"] {
            assert!(!valid_proxy(bad), "{bad}");
        }
        assert_eq!(http_base("wss://ghostrelay.link/ws"), "https://ghostrelay.link");
        assert_eq!(http_base("ws://127.0.0.1:8080/ws/"), "http://127.0.0.1:8080");
    }
}
