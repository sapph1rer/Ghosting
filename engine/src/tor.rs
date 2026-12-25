//! Tor inside the app (Arti, the Tor Project's own client). Everything the app says to the network already knows how to
//! go through a SOCKS5 proxy, so this is one: on this computer only, and only for who knows the password made up for it.
use crate::store::random;
use arti_client::config::TorClientConfigBuilder;
use arti_client::{BootstrapBehavior, IsolationToken, StreamPrefs, TorClient};
use std::collections::HashMap;
use std::io::{Error, ErrorKind::InvalidData};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tor_rtcompat::tokio::TokioRustlsRuntime;

/// In place of a proxy's address: go through Tor.
pub const TOR: &str = "tor";

/// Where Tor keeps the network's directory and the first server it goes through. Nothing in it is about chats.
static HOME: OnceLock<PathBuf> = OnceLock::new();
static RUNNING: Mutex<Option<Tor>> = Mutex::new(None);

type Client = Arc<TorClient<TokioRustlsRuntime>>;

struct Tor {
    addr: String,
    password: String,
    client: Client,
    /// Dropping it ends the thread and every connection.
    _stop: watch::Sender<bool>,
}

/// Once, when the app starts, before anything connects.
pub fn home(dir: PathBuf) {
    let _ = HOME.set(dir);
}

/// 0 to 100: how ready Tor is. None = it isn't running.
pub fn progress() -> Option<u8> {
    let t = RUNNING.lock().ok()?;
    let s = t.as_ref()?.client.bootstrap_status();
    // "Ready" is the only thing that may read as done.
    Some(if s.ready_for_traffic() { 100 } else { ((s.as_frac() * 100.0) as u8).min(99) })
}

/// Ends all connections through Tor.
pub fn stop() {
    if let Ok(mut t) = RUNNING.lock() {
        *t = None;
    }
}

/// Address and password of our SOCKS5 door; starts Tor if it isn't running. None = it can't run: then nothing connects.
pub(crate) fn door() -> Option<(String, String)> {
    let mut t = RUNNING.lock().ok()?;
    if t.is_none() {
        *t = start(HOME.get()?.clone()).ok();
    }
    t.as_ref().map(|t| (t.addr.clone(), t.password.clone()))
}

fn start(dir: PathBuf) -> Result<Tor, Box<dyn std::error::Error>> {
    // Fails only if one is already installed, which is just as good.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut config = TorClientConfigBuilder::from_directories(dir.join("state"), dir.join("cache"));
    // Android's folders belong to users Arti doesn't know; the system itself keeps other apps out of them.
    if cfg!(target_os = "android") {
        config.storage().permissions().dangerously_trust_everyone();
    }
    let rt = TokioRustlsRuntime::create()?;
    let client = TorClient::with_runtime(rt.clone()).config(config.build()?).bootstrap_behavior(BootstrapBehavior::Manual).create_unbootstrapped()?;
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?.to_string();
    let password: String = random::<16>().iter().map(|b| format!("{b:02x}")).collect();
    let (stop, mut stopped) = watch::channel(false);
    let (c, p) = (client.clone(), password.clone());
    std::thread::spawn(move || {
        use tor_rtcompat::ToplevelBlockOn;
        rt.clone().block_on(async move {
            tokio::select! {
                _ = stopped.changed() => {} // the sender is gone
                _ = serve(listener, c, p) => {}
            }
        });
    });
    Ok(Tor { addr, password, client, _stop: stop })
}

async fn serve(listener: std::net::TcpListener, client: Client, password: String) {
    let Ok(listener) = TcpListener::from_std(listener) else { return };
    let (up, ready) = watch::channel(false);
    let boot = async {
        while client.bootstrap().await.is_err() {
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        up.send_replace(true);
        std::future::pending::<()>().await
    };
    // Each connection of ours has a login of its own and gets a route of its own.
    let routes = Arc::new(Mutex::new(HashMap::new()));
    // Dropped with this future, and with it everything still open.
    let mut open = tokio::task::JoinSet::new();
    let accept = async {
        loop {
            tokio::select! {
                Ok((s, _)) = listener.accept() => {
                    let (client, password, ready, routes) = (client.clone(), password.clone(), ready.clone(), routes.clone());
                    open.spawn(async move { let _ = pass(s, client, &password, ready, routes).await; });
                }
                Some(_) = open.join_next() => {}
                else => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    };
    tokio::join!(boot, accept);
}

/// One connection: SOCKS5 (RFC 1928) with a login (RFC 1929), CONNECT only.
async fn pass(mut s: TcpStream, client: Client, password: &str, mut ready: watch::Receiver<bool>, routes: Arc<Mutex<HashMap<Vec<u8>, IsolationToken>>>) -> std::io::Result<()> {
    let (user, host, port) = tokio::time::timeout(Duration::from_secs(10), greet(&mut s, password)).await??;
    let _ = ready.wait_for(|r| *r).await;
    let mut prefs = StreamPrefs::new();
    prefs.set_isolation(*routes.lock().map_err(|_| InvalidData)?.entry(user).or_insert_with(IsolationToken::new));
    let mut far = match client.connect_with_prefs((host.as_str(), port), &prefs).await {
        Ok(f) => f,
        Err(_) => return s.write_all(&[5, 1, 0, 1, 0, 0, 0, 0, 0, 0]).await,
    };
    s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
    tokio::io::copy_bidirectional(&mut s, &mut far).await.map(|_| ())
}

async fn greet(s: &mut (impl AsyncReadExt + AsyncWriteExt + Unpin), password: &str) -> std::io::Result<(Vec<u8>, String, u16)> {
    let bad = || Error::from(InvalidData);
    async fn some(s: &mut (impl AsyncReadExt + Unpin)) -> std::io::Result<Vec<u8>> {
        let mut b = vec![0; s.read_u8().await? as usize];
        s.read_exact(&mut b).await?;
        Ok(b)
    }
    if s.read_u8().await? != 5 || !some(s).await?.contains(&2) {
        return Err(bad());
    }
    s.write_all(&[5, 2]).await?;
    if s.read_u8().await? != 1 {
        return Err(bad());
    }
    let (user, given) = (some(s).await?, some(s).await?);
    if given != password.as_bytes() {
        s.write_all(&[1, 1]).await?;
        return Err(bad());
    }
    s.write_all(&[1, 0]).await?;
    let mut head = [0; 4];
    s.read_exact(&mut head).await?;
    let host = match head {
        [5, 1, _, 1] => std::net::Ipv4Addr::from(s.read_u32().await?).to_string(),
        [5, 1, _, 3] => String::from_utf8(some(s).await?).map_err(|_| bad())?,
        [5, 1, _, 4] => std::net::Ipv6Addr::from(s.read_u128().await?).to_string(),
        _ => return Err(bad()),
    };
    Ok((user, host, s.read_u16().await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_opens_only_with_the_password() {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let ask = |bytes: Vec<u8>| {
            rt.block_on(async {
                let (mut a, mut b) = tokio::io::duplex(1024);
                a.write_all(&bytes).await.unwrap();
                a.shutdown().await.unwrap();
                greet(&mut b, "secret").await.ok()
            })
        };
        let hello = |pass: &str| [&[5, 1, 2, 1, 2, b'm', b'e', pass.len() as u8][..], pass.as_bytes()].concat();
        let to = |tail: &[u8]| [hello("secret"), tail.to_vec()].concat();
        assert_eq!(ask(to(b"\x05\x01\x00\x03\x05a.org\x01\xbb")), Some((b"me".to_vec(), "a.org".into(), 443)));
        assert_eq!(ask(to(&[5, 1, 0, 1, 1, 2, 3, 4, 0, 80])), Some((b"me".to_vec(), "1.2.3.4".into(), 80)));
        assert_eq!(ask([hello("wrong"), b"\x05\x01\x00\x03\x05a.org\x01\xbb".to_vec()].concat()), None);
        assert_eq!(ask(vec![5, 1, 0]), None, "no login offered");
        assert_eq!(ask(to(&[5, 2, 0, 1, 1, 2, 3, 4, 0, 80])), None, "only CONNECT");
        assert_eq!(ask(to(&[5, 1, 0, 3, 200, b'a'])), None, "cut short");
    }

    /// Needs the internet: cargo test -p engine through_tor -- --ignored
    #[test]
    #[ignore]
    fn through_tor() {
        let dir = std::env::temp_dir().join(format!("ghosting-tor-{}", std::process::id()));
        home(dir.clone());
        let a = crate::net::agent(Some(TOR), Duration::from_secs(120)).unwrap();
        let t = std::time::Instant::now();
        let says = a.get("https://check.torproject.org/api/ip").call().unwrap().body_mut().read_to_string().unwrap();
        assert!(says.contains("\"IsTor\":true"), "{says}");
        eprintln!("first answer after {:?}, {:?} ready", t.elapsed(), progress());
        let r = a.get("https://ghostrelay.link/update.json").call().unwrap();
        assert_eq!(r.status(), 200);
        stop();
        assert_eq!(progress(), None);
        assert!(a.get("https://ghostrelay.link/update.json").call().is_err(), "never around it");
        let _ = std::fs::remove_dir_all(dir);
    }
}
