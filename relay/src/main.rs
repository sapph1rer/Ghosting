//! Ghosting relay: a mailbox for sealed envelopes. It knows which device picks up mail, never who sent it.
//! No logs, no IP addresses on disk; everything is deleted once fetched, or after two weeks.
mod dash;
mod google;
mod store;
mod ticket;

use axum::{
    Extension,
    body::{Body, Bytes},
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, DefaultBodyLimit, Request, State,
    },
    http::{header::CONTENT_LENGTH, HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use proto::{auth_message, valid_blob, Lookup, Reads, SignedList, BLOB_HEADER, C2S, MAX_BLOB, MAX_ENVELOPE, MAX_LIVE, MAX_SAFE, S2C};
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use store::{Published, Put, Store};
use tokio::sync::mpsc::{channel, unbounded_channel, Receiver, Sender, UnboundedSender};
use vodozemac::{Ed25519PublicKey, Ed25519Signature};

/// Requests one address may burst, and how many come back per second. Phones on one mobile network share an address.
const BURST: f32 = 600.0;
const REFILL: f32 = 20.0;
/// The same for bytes to keep: anybody can send, so one address must not fill the disk for all others.
const STORE_BURST: f32 = (1u32 << 30) as f32;
const STORE_REFILL: f32 = 50_000.0;
/// Keys and device lists stay for months, not until they are fetched, so they count this many times.
const LASTING: usize = 10;
/// Requests of one address at the same time, and connections that stay open. Each one costs memory for as long as it takes.
const AT_ONCE: usize = 64;
const OPEN: usize = 500;
/// Room for more devices than anybody links.
const MAX_LIST: usize = 32 << 10;
/// Reports and doors that one app listens for: see `MAX_REPORTS` in the engine.
const MAX_NAMES: usize = 60;
const SILENCE: Duration = Duration::from_secs(90);
/// So often we ask a silent app whether it is still there. Apps in use ask us every 25 s; a sleeping phone can't, but it
/// answers. Rare enough to let it sleep, often enough that networks keep the connection open.
const WATCH_PING: Duration = Duration::from_secs(240);
/// Google throws all pushes for a phone away when more than 100 wait for it. So after this many without the app coming
/// back, there is one every half hour.
const PINGS: u32 = 50;
const RARELY: Duration = Duration::from_secs(1800);

enum Wake {
    New,
    Revoked(String),
}

/// What one address did lately.
struct Limit {
    left: f32,
    room: f32,
    at: Instant,
    busy: usize,
    open: usize,
    notes: f32,
}

/// Counts as one thing its address does at the same time, until it is dropped.
struct Busy(Shared, IpAddr, bool);

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(l) = self.0.limits.lock().unwrap().get_mut(&self.1) {
            let n = if self.2 { &mut l.open } else { &mut l.busy };
            *n = n.saturating_sub(1);
        }
    }
}

/// An app that waits to hear that something happened to its reports, at the desk or at the dashboard.
struct Ear {
    /// What it showed to be let in at the desk. Checked again each time: the team changes.
    door: Option<String>,
    owner: bool,
    tickets: Vec<String>,
    tx: UnboundedSender<i64>,
}

struct Relay {
    store: Mutex<Store>,
    /// The last one takes envelopes that aren't stored. It is short: whatever doesn't fit is dropped.
    online: Mutex<HashMap<String, (u64, UnboundedSender<Wake>, Sender<String>)>>,
    next: std::sync::atomic::AtomicU64,
    /// In memory only.
    limits: Mutex<HashMap<IpAddr, Limit>>,
    /// Locked phones waiting to hear that something came, by the hash of their token.
    watchers: Mutex<HashMap<String, (u64, UnboundedSender<i64>)>>,
    ears: Mutex<HashMap<u64, Ear>>,
    /// Devices with a wake-up ping already scheduled.
    pinging: Mutex<HashSet<String>>,
    /// Pings since the device was here last.
    unanswered: Mutex<HashMap<String, u32>>,
    /// Pings go only to addresses that start with one of these, so nobody can aim the relay at other servers.
    push: Vec<String>,
    /// How long a connected device may take to pick up its mail before its phone gets a ping.
    ping_after: Duration,
    /// WATCH_PING, but for tests.
    ask_after: Duration,
    /// Where Google's push service is, and our key there.
    google: (String, google::Vapid),
    agent: ureq::Agent,
    /// The addresses of our TURN server and the secret it shares with us. None: no calls.
    turn: Option<(Vec<String>, String)>,
    /// What the owner signed last: the desk's keys, the team and the announcements.
    board: Mutex<(proto::desk::Board, Option<proto::desk::Signed>)>,
    dash: dash::Desk,
    /// Behind a reverse proxy the client's address is in X-Forwarded-For.
    proxy: bool,
}

type Shared = Arc<Relay>;

impl Relay {
    fn new(db: &str, max_bytes: i64, push: Vec<String>, proxy: bool) -> Shared {
        let store = Store::open(db, max_bytes).expect("open database");
        let board = store.board().ok().flatten().and_then(|s| Some((proto::desk::Owner::ours()?.read(&s)?, Some(s)))).unwrap_or_default();
        let vapid = google::Vapid::load(&store.vapid().expect("read database")).expect("a key of ours");
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).max_redirects(0).user_agent("").build();
        Arc::new(Relay {
            store: Mutex::new(store),
            board: Mutex::new(board),
            dash: dash::Desk::new(None),
            online: Mutex::default(),
            next: 0.into(),
            limits: Mutex::default(),
            watchers: Mutex::default(),
            ears: Mutex::default(),
            pinging: Mutex::default(),
            unanswered: Mutex::default(),
            push,
            ping_after: Duration::from_secs(4),
            ask_after: WATCH_PING,
            google: (google::GOOGLE.into(), vapid),
            agent: agent.into(),
            turn: None,
            proxy,
        })
    }

    /// Run on a worker thread: the disk must not hold up the network.
    async fn db<T: Send + 'static>(self: &Arc<Self>, f: impl FnOnce(&mut Store) -> rusqlite::Result<T> + Send + 'static) -> Result<T, StatusCode> {
        let me = self.clone();
        let r = tokio::task::spawn_blocking(move || f(&mut me.store.lock().unwrap_or_else(|p| p.into_inner()))).await;
        r.ok().and_then(Result::ok).ok_or(StatusCode::INTERNAL_SERVER_ERROR)
    }

    fn limited<T>(&self, ip: IpAddr, f: impl FnOnce(&mut Limit) -> T) -> T {
        let mut m = self.limits.lock().unwrap();
        if m.len() > 10_000 {
            forget(&mut m);
        }
        let l = m.entry(whole(ip)).or_insert_with(|| Limit { left: BURST, room: STORE_BURST, at: Instant::now(), busy: 0, open: 0, notes: ticket::NOTES });
        l.refill();
        f(l)
    }

    fn allow(&self, ip: IpAddr, cost: f32) -> bool {
        self.limited(ip, |l| {
            let ok = l.left >= cost;
            if ok {
                l.left -= cost;
            }
            ok
        })
    }

    /// May this address leave something here? What it was is taken off afterwards, so the last one may go a little over.
    fn may_store(&self, ip: IpAddr) -> bool {
        self.limited(ip, |l| l.room > 0.0)
    }

    fn stored(&self, ip: IpAddr, bytes: usize) {
        self.limited(ip, |l| l.room -= bytes as f32);
    }

    /// The same for notes in tickets, which somebody has to read.
    fn may_note(&self, ip: IpAddr) -> bool {
        self.limited(ip, |l| {
            let ok = l.notes >= 1.0;
            l.notes -= ok as u8 as f32;
            ok
        })
    }

    /// None: this address is doing too much at the same time. `open`: a connection that stays.
    fn begin(self: &Arc<Self>, ip: IpAddr, open: bool) -> Option<Busy> {
        self.limited(ip, |l| {
            let (n, most) = if open { (&mut l.open, OPEN) } else { (&mut l.busy, AT_ONCE) };
            let ok = *n < most;
            *n += ok as usize;
            ok
        })
        .then(|| Busy(self.clone(), whole(ip), open))
    }

    fn wake(&self, dev: &str, w: Wake) {
        if let Some((_, tx, _)) = self.online.lock().unwrap().get(dev) {
            let _ = tx.send(w);
        }
    }

    /// If the device isn't here, or hasn't picked its mail up shortly, send its phone an empty ping.
    fn ping_later(self: &Arc<Self>, dev: String) {
        if !self.pinging.lock().unwrap().insert(dev.clone()) {
            return;
        }
        let me = self.clone();
        let here = me.online.lock().unwrap().contains_key(&dev);
        tokio::spawn(async move {
            let mut told = 0;
            loop {
                if here || told > 0 {
                    tokio::time::sleep(me.ping_after).await;
                }
                // Before looking: mail that comes after the look starts a round of its own.
                me.pinging.lock().unwrap().remove(&dev);
                let d = dev.clone();
                let (newest, url) = me.db(move |s| Ok((s.newest(&d)?, s.push(&d)?))).await.unwrap_or_default();
                let Some(url) = url.filter(|u| newest > told && me.may_push(u)) else { break };
                told = newest;
                if url.starts_with(proto::WAKE_PREFIX) {
                    return me.tell_watcher(&url, newest);
                }
                if !me.pinging.lock().unwrap().insert(dev.clone()) {
                    break;
                }
                let google = url.starts_with(&me.google.0);
                me.post_ping(&dev, url).await;
                // Not too often: this goes through someone else's server.
                let n = {
                    let mut all = me.unanswered.lock().unwrap();
                    let n = all.entry(dev.clone()).or_default();
                    *n += 1;
                    *n
                };
                tokio::time::sleep(if n > PINGS { RARELY } else { me.ping_after * if google { 1 } else { 12 } }).await;
            }
        });
    }

    fn tell_watcher(&self, endpoint: &str, newest: i64) {
        if let Some((_, tx)) = self.watchers.lock().unwrap().get(endpoint) {
            let _ = tx.send(newest);
        }
    }

    fn tell_ears(&self, who: impl Fn(&Ear) -> bool) {
        self.ears.lock().unwrap().values().filter(|e| who(e)).for_each(|e| {
            let _ = e.tx.send(micros());
        });
    }

    fn tell_desk(&self) {
        let board = self.board.lock().unwrap().0.clone();
        // The owner is always at the desk, but may have listened before the board that says so was here.
        self.tell_ears(|e| e.owner || e.door.as_ref().is_some_and(|d| board.lets_in(d)));
    }

    fn tell_owner(&self) {
        self.tell_ears(|e| e.owner);
    }

    fn tell_reporter(&self, ticket: &str) {
        self.tell_ears(|e| e.tickets.iter().any(|t| t == ticket));
    }

    async fn post_ping(self: &Arc<Self>, dev: &str, url: String) {
        let (me, dev) = (self.clone(), dev.to_string());
        let _ = tokio::task::spawn_blocking(move || {
            if !url.starts_with(&me.google.0) {
                let _ = me.agent.post(url).send("ping");
            } else if !me.google.1.wake(&me.agent, &url, micros() as u64 / 1_000_000) {
                let _ = me.store.lock().unwrap_or_else(|p| p.into_inner()).forget_push(&dev, &url);
            }
        })
        .await;
    }

    fn may_push(&self, url: &str) -> bool {
        url.len() < 500 && (url.starts_with(proto::WAKE_PREFIX) || self.push.iter().chain([&self.google.0]).any(|p| url.starts_with(p)))
    }
}

/// Goes up with each thing told, also after the relay was started again: an app acts on a number once.
fn micros() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64)
}

impl Limit {
    fn refill(&mut self) {
        let past = self.at.elapsed().as_secs_f32();
        self.left = (self.left + past * REFILL).min(BURST);
        self.room = (self.room + past * STORE_REFILL).min(STORE_BURST);
        self.notes = (self.notes + past / ticket::NOTE_EVERY).min(ticket::NOTES);
        self.at = Instant::now();
    }
}

/// One home or server gets a whole /64 of IPv6.
fn whole(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v) if v.to_ipv4_mapped().is_none() => IpAddr::V6((u128::from(v) >> 64 << 64).into()),
        ip => ip,
    }
}

fn app(relay: Shared) -> Router {
    Router::new()
        .route("/ws", get(upgrade))
        .route("/wake", get(upgrade_wake))
        .route("/v2/keys", post(keys))
        .route("/v2/devices", post(devices))
        .route("/v2/send", post(send_envelope))
        .route("/v2/turn", post(turn))
        .route("/v2/blob/reads", post(blob_reads))
        .route("/v2/blob/done", post(blob_done))
        .route("/v2/blob/get", post(blob_get))
        .route("/v2/safe/get", post(safe_get))
        .route("/v2/safe/drop", post(safe_drop))
        .merge(ticket::routes())
        .merge(dash::routes())
        .layer(DefaultBodyLimit::max(MAX_ENVELOPE + 1024))
        .route("/v2/blob/put", post(blob_put)) // counts for itself
        .route("/v2/safe/put", post(safe_put))
        .layer(middleware::from_fn_with_state(relay.clone(), limit))
        .with_state(relay)
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:8080".into());
    if addr == "password" {
        return password(&args.next().unwrap_or_else(|| "dev".into()));
    }
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let db = var("GHOSTING_DB").unwrap_or_else(|| "relay.db".into());
    let gb: i64 = var("GHOSTING_MAX_GB").and_then(|v| v.parse().ok()).unwrap_or(5);
    // The slash keeps https://ntfy.example from also matching https://ntfy.example.evil.com
    let push = var("GHOSTING_PUSH").map_or(vec![], |v| v.split(',').map(|p| format!("{}/", p.trim().trim_end_matches('/'))).collect());
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut relay = Relay::new(&db, gb << 30, push, var("GHOSTING_BEHIND_PROXY").is_some());
    let secret = var("GHOSTING_TURN_SECRET_FILE").and_then(|f| std::fs::read_to_string(f).ok()).map(|s| s.trim().to_string()).filter(|s| s.len() >= 32);
    if let (Some(urls), Some(s), Some(r)) = (var("GHOSTING_TURN"), secret, Arc::get_mut(&mut relay)) {
        r.turn = Some((urls.split(',').map(String::from).collect(), s));
    }
    let login = var("GHOSTING_DASHBOARD_FILE").and_then(|f| std::fs::read_to_string(f).ok());
    if let Some(r) = Arc::get_mut(&mut relay) {
        r.dash = dash::Desk::new(login.as_deref());
    }
    let r = relay.clone();
    tokio::spawn(async move {
        loop {
            let _ = r.db(|s| s.expire()).await;
            forget(&mut r.limits.lock().unwrap());
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind");
    println!("ghosting relay on ws://{addr}/ws, mailbox in {db}, no logs");
    axum::serve(listener, app(relay).into_make_service_with_connect_info::<SocketAddr>()).await.expect("serve");
}

/// `relay password [name]`: reads a password from standard input, twice, and prints the line for GHOSTING_DASHBOARD_FILE.
/// See deploy/dashboard.sh, which keeps it off the screen.
fn password(user: &str) {
    let ask = |what: &str| {
        eprint!("{what}: ");
        let mut s = String::new();
        std::io::stdin().read_line(&mut s).ok();
        eprintln!();
        s.trim_end_matches(['\r', '\n']).to_string()
    };
    let (a, b) = (ask("New password"), ask("Again"));
    let line = if a == b { dash::hash(user, &a) } else { Err("These two are not the same.".into()) };
    match line {
        Ok(l) => println!("{l}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

/// Drops the addresses that have been quiet long enough to have their full allowance back: six hours at most.
fn forget(limits: &mut HashMap<IpAddr, Limit>) {
    limits.retain(|_, l| {
        l.refill();
        l.left < BURST || l.room < STORE_BURST || l.notes < ticket::NOTES || l.busy + l.open > 0
    });
}

async fn limit(State(r): State<Shared>, ConnectInfo(peer): ConnectInfo<SocketAddr>, mut req: Request, next: Next) -> Response {
    // The last entry is the one our own proxy added; anything before it is up to the client.
    let forwarded = |h: &HeaderMap| h.get_all("x-forwarded-for").iter().next_back()?.to_str().ok()?.rsplit(',').next()?.trim().parse().ok();
    let ip = if r.proxy { forwarded(req.headers()).unwrap_or(peer.ip()) } else { peer.ip() };
    let cost = match req.uri().path() {
        "/v2/blob/put" | "/v2/safe/put" => 20.0,
        "/v2/turn" | "/desk/login" => 10.0,
        "/v2/keys" => 5.0, // uses up someone's one-time key
        _ => 1.0,
    };
    let stays = matches!(req.uri().path(), "/ws" | "/wake");
    let busy = if r.allow(ip, cost) { r.begin(ip, stays) } else { None };
    let Some(busy) = busy.map(Arc::new) else { return StatusCode::TOO_MANY_REQUESTS.into_response() };
    req.extensions_mut().insert(ip);
    req.extensions_mut().insert(busy.clone());
    next.run(req).await
}

// ---------- anonymous: sending and lookups ----------

async fn keys(State(r): State<Shared>, Json(q): Json<Lookup>) -> Result<Response, StatusCode> {
    Ok(Json(r.db(move |s| s.keys(&q.id)).await?).into_response())
}

async fn devices(State(r): State<Shared>, Json(q): Json<Lookup>) -> Result<Response, StatusCode> {
    Ok(Json(r.db(move |s| s.list(&q.id)).await?).into_response())
}

fn status(p: Put) -> StatusCode {
    match p {
        Put::Ok => StatusCode::OK,
        Put::Unknown => StatusCode::NOT_FOUND,
        Put::Full => StatusCode::INSUFFICIENT_STORAGE,
    }
}

async fn send_envelope(State(r): State<Shared>, Extension(ip): Extension<IpAddr>, Json(m): Json<proto::Send>) -> Result<StatusCode, StatusCode> {
    if m.payload.len() > MAX_ENVELOPE {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    if m.live {
        if m.payload.len() > MAX_LIVE {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        if let Some((_, _, tx)) = r.online.lock().unwrap().get(&m.to) {
            let _ = tx.try_send(m.payload);
        }
        // The same answer either way: whether someone is online is nobody's business.
        return Ok(StatusCode::OK);
    }
    if !r.may_store(ip) {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    let (dev, size) = (m.to.clone(), m.payload.len());
    let put = r.db(move |s| s.put(&m.to, &m.payload, m.quiet)).await?;
    if put == Put::Ok {
        r.stored(ip, size);
        r.wake(&dev, Wake::New);
        if !m.quiet {
            r.ping_later(dev);
        }
    }
    Ok(status(put))
}

/// How long the name and password for a call work. The TURN server asks for them again and again during the call.
const TURN_HOURS: u64 = 12;

/// As in draft-uberti-behave-turn-rest, which coturn follows: the name is when it stops working, the password proves
/// that we gave it out. The random part belongs to nobody, it only keeps two calls apart.
async fn turn(State(r): State<Shared>) -> Result<Response, StatusCode> {
    use aws_lc_rs::hmac;
    let (urls, secret) = r.turn.as_ref().ok_or(StatusCode::NOT_FOUND)?;
    let mut id = [0u8; 8];
    getrandom::fill(&mut id).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let until = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) + TURN_HOURS * 3600;
    let user = format!("{until}:{:016x}", u64::from_ne_bytes(id));
    let sum = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret.as_bytes()), user.as_bytes());
    let pass = vodozemac::base64_encode(sum.as_ref());
    // Our base64 has no padding, coturn's does.
    let pass = format!("{pass}{}", &"==="[..(4 - pass.len() % 4) % 4]);
    Ok(Json(proto::Turn { urls: urls.clone(), user, pass }).into_response())
}

fn blob_id(h: &HeaderMap) -> Result<String, StatusCode> {
    h.get(BLOB_HEADER).and_then(|v| v.to_str().ok()).filter(|v| valid_blob(v)).map(String::from).ok_or(StatusCode::BAD_REQUEST)
}

/// A file that is gone as soon as nobody needs it.
struct Temp(std::path::PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Onto the disk as it comes in and only then into the database, so that many slow senders don't fill the memory.
async fn blob_put(State(r): State<Shared>, Extension(ip): Extension<IpAddr>, h: HeaderMap, body: Body) -> Result<StatusCode, StatusCode> {
    let id = blob_id(&h)?;
    if !r.db(|s| s.room()).await? {
        return Ok(status(Put::Full));
    }
    let (temp, len) = take_in(&r, ip, &h, body, MAX_BLOB).await?;
    let from = std::fs::File::open(&temp.0).map_err(broken)?;
    r.db(move |s| s.put_blob(&id, len, from)).await.map(status)
}

/// The file, which is gone when this is dropped, and how long it is.
async fn take_in(r: &Shared, ip: IpAddr, h: &HeaderMap, body: Body, most: usize) -> Result<(Temp, usize), StatusCode> {
    use tokio::io::AsyncWriteExt;
    // Said beforehand, it is refused beforehand.
    if h.get(CONTENT_LENGTH).and_then(|v| v.to_str().ok()?.parse::<usize>().ok()).is_some_and(|n| n > most) {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    if !r.may_store(ip) {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    let mut name = [0u8; 16];
    getrandom::fill(&mut name).map_err(broken)?;
    let temp = Temp(std::env::temp_dir().join(format!("ghosting-{:032x}", u128::from_ne_bytes(name))));
    let mut file = tokio::fs::File::create_new(&temp.0).await.map_err(broken)?;
    let (mut parts, mut len) = (body.into_data_stream(), 0);
    while let Some(part) = parts.next().await {
        let part = part.map_err(|_| StatusCode::BAD_REQUEST)?;
        len += part.len();
        r.stored(ip, part.len());
        if len > most {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        file.write_all(&part).await.map_err(broken)?;
    }
    file.flush().await.map_err(broken)?;
    Ok((temp, len))
}

/// Copies of accounts are kept under the hash of the name the app says: whoever gets hold of the database can't ask for
/// one, replace it or delete it. Whose it is, nobody can tell.
fn safe_id(h: &HeaderMap) -> Result<String, StatusCode> {
    use sha2::Digest;
    Ok(sha2::Sha256::digest(blob_id(h)?).iter().map(|b| format!("{b:02x}")).collect())
}

async fn safe_put(State(r): State<Shared>, Extension(ip): Extension<IpAddr>, h: HeaderMap, body: Body) -> Result<StatusCode, StatusCode> {
    let id = safe_id(&h)?;
    let (temp, len) = take_in(&r, ip, &h, body, MAX_SAFE).await?;
    let from = std::fs::File::open(&temp.0).map_err(broken)?;
    r.db(move |s| s.put_safe(&id, len, from)).await.map(status)
}

async fn safe_get(State(r): State<Shared>, h: HeaderMap) -> Result<Vec<u8>, StatusCode> {
    let id = safe_id(&h)?;
    r.db(move |s| s.safe(&id)).await?.ok_or(StatusCode::NOT_FOUND)
}

async fn safe_drop(State(r): State<Shared>, h: HeaderMap) -> Result<StatusCode, StatusCode> {
    let id = safe_id(&h)?;
    r.db(move |s| s.drop_safe(&id)).await.map(|()| StatusCode::OK)
}

fn broken<E>(_: E) -> StatusCode {
    StatusCode::INTERNAL_SERVER_ERROR
}

/// Piece by piece, as fast as the other side takes it. It counts as busy until the last one is gone.
async fn blob_get(State(r): State<Shared>, Extension(busy): Extension<Arc<Busy>>, h: HeaderMap) -> Result<Response, StatusCode> {
    let id = blob_id(&h)?;
    let find = id.clone();
    let (row, len) = r.db(move |s| s.find_blob(&find)).await?.ok_or(StatusCode::NOT_FOUND)?;
    let parts = futures_util::stream::try_unfold((r, busy, id, 0), move |(r, busy, id, at)| async move {
        if at >= len {
            return Ok(None);
        }
        let find = id.clone();
        // Deleted meanwhile: the answer stays shorter than it said, which the other side notices.
        let part = r.db(move |s| s.blob_piece(row, &find, at)).await.map_err(|_| std::io::Error::other("gone"))?;
        let next = at + part.len();
        Ok::<_, std::io::Error>(Some((Bytes::from(part), (r, busy, id, next))))
    });
    Ok(([(CONTENT_LENGTH, len)], Body::from_stream(parts)).into_response())
}

async fn blob_done(State(r): State<Shared>, h: HeaderMap) -> Result<StatusCode, StatusCode> {
    let id = blob_id(&h)?;
    r.db(move |s| s.count_blob(&id, None)).await.map(|()| StatusCode::OK)
}

async fn blob_reads(State(r): State<Shared>, Json(q): Json<Reads>) -> Result<StatusCode, StatusCode> {
    r.db(move |s| s.count_blob(&q.id, Some(q.n))).await.map(|()| StatusCode::OK)
}

// ---------- identified: receiving ----------

async fn upgrade(up: WebSocketUpgrade, State(r): State<Shared>, Extension(ip): Extension<IpAddr>, Extension(busy): Extension<Arc<Busy>>) -> Response {
    up.max_message_size(256 << 10).on_upgrade(move |ws| async move {
        conn(ws, r, ip).await;
        drop(busy);
    })
}

fn verify(id: &str, msg: &str, sig: &str) -> bool {
    let (Ok(k), Ok(s)) = (Ed25519PublicKey::from_base64(id), Ed25519Signature::from_base64(sig)) else {
        return false;
    };
    k.verify(msg.as_bytes(), &s).is_ok()
}

async fn send(ws: &mut WebSocket, m: &S2C) -> Option<()> {
    let txt = serde_json::to_string(m).expect("serialize");
    // A stuck client must not hold its connection for ever.
    tokio::time::timeout(SILENCE, ws.send(Message::Text(txt.into()))).await.ok()?.ok()
}

/// Next client message; None = closed, silent or garbage (we drop the connection).
/// It is asked once whether it is still there after `ask`; no answer in the same time counts as silent.
async fn recv(ws: &mut WebSocket, ask: Duration) -> Option<C2S> {
    let mut asked = false;
    loop {
        match tokio::time::timeout(ask, ws.recv()).await {
            Err(_) if asked => return None,
            Err(_) => {
                asked = true;
                tokio::time::timeout(SILENCE, ws.send(Message::Ping(Bytes::new()))).await.ok()?.ok()?;
            }
            Ok(m) => match m?.ok()? {
                Message::Text(t) => return serde_json::from_str(&t).ok(),
                Message::Close(_) => return None,
                _ => asked = false,
            },
        }
    }
}

async fn conn(mut ws: WebSocket, r: Shared, ip: IpAddr) {
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).expect("rng");
    let nonce = vodozemac::base64_encode(nonce);
    if send(&mut ws, &S2C::Challenge { nonce: nonce.clone() }).await.is_none() {
        return;
    }
    let me = match recv(&mut ws, SILENCE / 2).await {
        Some(C2S::Hello { id, sig }) if verify(&id, &auth_message(&nonce), &sig) => id,
        _ => return,
    };
    let gen = r.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (tx, mut rx) = unbounded_channel();
    let _ = tx.send(Wake::New); // whatever came while it was away
    let (live, mut live_rx) = channel(16);
    r.online.lock().unwrap().insert(me.clone(), (gen, tx, live));
    // It is back: what comes after it leaves again doesn't wait for the half hour to pass.
    if r.unanswered.lock().unwrap().remove(&me).is_some_and(|n| n > PINGS) {
        r.pinging.lock().unwrap().remove(&me);
    }
    session(&mut ws, &r, &me, ip, &mut rx, &mut live_rx).await;
    let mut online = r.online.lock().unwrap();
    if online.get(&me).is_some_and(|(g, ..)| *g == gen) {
        online.remove(&me);
    }
}

async fn upgrade_wake(up: WebSocketUpgrade, State(r): State<Shared>, Extension(busy): Extension<Arc<Busy>>) -> Response {
    up.max_message_size(8 << 10).on_upgrade(move |ws| async move {
        watch(ws, r).await;
        drop(busy);
    })
}

/// A locked phone. It shows only a token its owner registered earlier and hears the number of the newest envelope
/// when mail is waiting.
async fn watch(mut ws: WebSocket, r: Shared) {
    let token = match tokio::time::timeout(Duration::from_secs(20), ws.recv()).await {
        Ok(Some(Ok(Message::Text(t)))) if t.len() >= 32 => t,
        _ => return,
    };
    if let Ok(names) = serde_json::from_str::<Vec<String>>(&token) {
        return listen(ws, r, names).await;
    }
    let me = proto::wake_endpoint(&token);
    let e = me.clone();
    // Unknown tokens are not kept waiting.
    let Ok(Some(mail)) = r.db(move |s| s.mail_for(&e)).await else { return };
    let gen = r.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (tx, mut rx) = unbounded_channel();
    if mail > 0 {
        let _ = tx.send(mail);
    }
    r.watchers.lock().unwrap().insert(me.clone(), (gen, tx));
    watching(&mut ws, &mut rx).await;
    let mut w = r.watchers.lock().unwrap();
    if w.get(&me).is_some_and(|(g, _)| *g == gen) {
        w.remove(&me);
    }
}

/// An app in use, by the reports it made and the doors it can open. It hears that there is something new, not what, and
/// asks for that the usual way. Like those questions this connection doesn't say which device it is.
async fn listen(mut ws: WebSocket, r: Shared, names: Vec<String>) {
    if names.len() > MAX_NAMES {
        return;
    }
    let (doors, tickets): (Vec<_>, Vec<_>) = {
        let board = r.board.lock().unwrap();
        let ours = proto::desk::Owner::ours();
        let opens = |n: &String| board.0.lets_in(n) || ours.as_ref().is_some_and(|o| o.lets_in(n));
        names.into_iter().partition(opens)
    };
    let Ok(tickets) = r.db(move |s| tickets.into_iter().filter_map(|t| s.has_ticket(&t).map(|h| h.then_some(t)).transpose()).collect::<rusqlite::Result<Vec<_>>>()).await else { return };
    if doors.is_empty() && tickets.is_empty() {
        return;
    }
    let (tx, mut rx) = unbounded_channel();
    // Whatever came before it listened.
    let _ = tx.send(micros());
    let owner = proto::desk::Owner::ours().is_some_and(|o| doors.iter().any(|d| o.lets_in(d)));
    let door = doors.into_iter().find(|d| r.board.lock().unwrap().0.lets_in(d));
    let gen = r.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    r.ears.lock().unwrap().insert(gen, Ear { door, owner, tickets, tx });
    watching(&mut ws, &mut rx).await;
    r.ears.lock().unwrap().remove(&gen);
}

async fn watching(ws: &mut WebSocket, rx: &mut tokio::sync::mpsc::UnboundedReceiver<i64>) -> Option<()> {
    let mut ping = tokio::time::interval(WATCH_PING);
    let mut heard = Instant::now();
    loop {
        let m = tokio::select! {
            w = rx.recv() => Message::Text(w?.to_string().into()),
            _ = ping.tick() => if heard.elapsed() > WATCH_PING * 5 / 2 { return None } else { Message::Ping(Bytes::new()) },
            m = ws.recv() => {
                if matches!(m?.ok()?, Message::Close(_)) { return None }
                heard = Instant::now();
                continue;
            }
        };
        tokio::time::timeout(SILENCE, ws.send(m)).await.ok()?.ok()?;
    }
}

async fn session(ws: &mut WebSocket, r: &Shared, me: &str, ip: IpAddr, rx: &mut tokio::sync::mpsc::UnboundedReceiver<Wake>, live: &mut Receiver<String>) -> Option<()> {
    let id = me.to_string();
    let (otk_count, pq) = r.db(move |s| s.hello(&id)).await.ok()?;
    send(ws, &S2C::Ready { otk_count, pq: Some(pq), vapid: Some(r.google.1.public.clone()) }).await?;
    let mut last = 0;
    loop {
        tokio::select! {
            w = rx.recv() => match w? {
                Wake::Revoked(list) => {
                    send(ws, &S2C::Revoked { list }).await;
                    return None;
                }
                // Envelopes stay in the mailbox until acked, so a lost connection loses nothing.
                Wake::New => loop {
                    let id = me.to_string();
                    let batch = r.db(move |s| s.queued(&id, last)).await.ok()?;
                    if batch.is_empty() {
                        break;
                    }
                    for (id, payload) in batch {
                        last = id;
                        send(ws, &S2C::Deliver { id, payload }).await?;
                    }
                },
            },
            Some(payload) = live.recv() => send(ws, &S2C::Deliver { id: 0, payload }).await?,
            m = recv(ws, r.ask_after) => {
                // Slowed down, not cut off: a phone back from holiday has thousands of messages to confirm.
                while !r.allow(ip, 0.2) {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                handle(ws, r, me.to_string(), ip, m?).await?
            }
        }
    }
}

async fn handle(ws: &mut WebSocket, r: &Shared, me: String, ip: IpAddr, m: C2S) -> Option<()> {
    let size = match &m {
        C2S::PublishKeys { otks, .. } => otks.iter().map(|k| k.key.len()).sum::<usize>() + 1000,
        C2S::PublishPq { one, .. } => one.iter().map(|k| k.key.len()).sum::<usize>() + 4000,
        C2S::PublishDevices { list } => list.len(),
        _ => 0,
    };
    if size > 0 {
        // The app says it all again the next time it connects.
        if !r.may_store(ip) {
            return None;
        }
        r.stored(ip, size * LASTING);
    }
    match m {
        C2S::Hello { .. } => {}
        C2S::PublishKeys { identity, seal, fallback, otks } => {
            let small = |k: &proto::SignedKey| k.key.len() < 2000 && k.sig.len() < 200;
            if [&identity, &seal, &fallback].into_iter().chain(&otks).all(small) {
                r.db(move |s| s.publish_keys(&me, &identity, &seal, &fallback, &otks)).await.ok()?;
            }
        }
        C2S::PublishPq { last, one } => {
            // ML-KEM keys are big.
            if one.iter().chain([&last]).all(|k| k.key.len() < 4000 && k.sig.len() < 200) {
                r.db(move |s| s.publish_pq(&me, &last, &one)).await.ok()?;
            }
        }
        C2S::PublishDevices { list } if list.len() > MAX_LIST => return None,
        C2S::PublishDevices { list } => {
            let new = serde_json::from_str::<SignedList>(&list).ok().and_then(|s| s.verify())?;
            match r.db(move |s| s.publish_list(&me, &new, &list)).await.ok()? {
                Published::Ok => {}
                Published::Removed(list) => {
                    send(ws, &S2C::Revoked { list }).await;
                    return None;
                }
                Published::Dropped(devs, list) => devs.iter().for_each(|d| r.wake(d, Wake::Revoked(list.clone()))),
            }
        }
        C2S::Ack { id } => r.db(move |s| s.ack(&me, id)).await.ok()?,
        C2S::Push { endpoint } => {
            let endpoint = endpoint.filter(|u| r.may_push(u));
            r.db(move |s| s.set_push(&me, endpoint.as_deref())).await.ok()?;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::chat::{FileState, MsgBody, State as Sent};
    use engine::client::Client;
    use std::path::{Path, PathBuf};

    const PASS: &str = "correct horse";

    /// A relay on a free port, and an empty folder for profiles.
    fn start(ping: Vec<String>) -> (String, Shared, PathBuf) {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let dir = std::env::temp_dir().join(format!("ghosting-test-{}", vodozemac::base64_encode(engine::store::random::<6>()).replace('/', "_")));
        std::fs::create_dir_all(&dir).unwrap();
        let mut relay = Relay::new(":memory:", 1 << 30, ping, false);
        static LOGIN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let r = Arc::get_mut(&mut relay).unwrap();
        r.ping_after = Duration::from_millis(100);
        r.ask_after = Duration::from_millis(300);
        r.dash = dash::Desk::new(Some(LOGIN.get_or_init(|| dash::hash("dev", "the right password").unwrap())));
        let (tx, rx) = std::sync::mpsc::channel();
        let r = relay.clone();
        std::thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                tx.send(l.local_addr().unwrap()).unwrap();
                axum::serve(l, app(r).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
            })
        });
        (format!("ws://{}/ws", rx.recv().unwrap()), relay, dir)
    }

    fn create(dir: &Path, name: &str, url: &str, link: bool) -> Client {
        Client::create(dir.join(name), PASS, url.into(), name.into(), link, Box::new(|| {})).unwrap()
    }

    /// Pump until `done`, or fail after a while.
    fn until(what: &str, cs: &mut [&mut Client], mut done: impl FnMut(&mut [&mut Client]) -> bool) {
        let t = Instant::now();
        while !done(cs) {
            assert!(t.elapsed() < Duration::from_secs(40), "timed out: {what}; {:?}", cs.iter().map(|c| c.core.notice.clone()).collect::<Vec<_>>());
            for c in cs.iter_mut() {
                c.pump();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn texts(c: &Client, chat: &str) -> Vec<String> {
        c.core.chats.get(chat).map_or(vec![], |c| c.msgs.iter().filter_map(|m| if let MsgBody::Text(t) = &m.body { Some(t.clone()) } else { None }).collect())
    }

    fn rows(r: &Shared, table: &str) -> i64 {
        r.store.lock().unwrap().count(table)
    }

    #[test]
    fn messages_files_receipts_and_an_empty_relay_afterwards() {
        let (url, relay, dir) = start(vec![]);
        let (mut a, mut b) = (create(&dir, "a.db", &url, false), create(&dir, "b.db", &url, false));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        a.core.add_contact(&bid, "Bob").unwrap();
        a.core.send_text(&bid, "hello".into());
        a.core.send_file(&bid, "notes.txt".into(), b"secret file");
        until("arrives", &mut [&mut a, &mut b], |c| c[1].core.chats.get(&aid).is_some_and(|c| c.msgs.len() == 2));
        until("sent", &mut [&mut a, &mut b], |c| c[0].core.chats[&bid].msgs.iter().all(|m| m.state == Sent::Sent));
        // Alice is a stranger to Bob: no receipt and no download until he accepts.
        let state = |c: &Client, chat: &str, i: usize| match &c.core.chats[chat].msgs[i].body {
            MsgBody::File { file, .. } => file.clone(),
            _ => panic!("not a file"),
        };
        assert!(!b.core.chats[&aid].accepted && state(&b, &aid, 1).state == FileState::Waiting);
        b.core.send_text(&aid, "hi".into());
        until("file and receipt", &mut [&mut a, &mut b], |c| {
            state(c[1], &aid, 1).state == FileState::Ready && c[1].core.chats[&aid].msgs[2].state == Sent::Delivered
        });
        assert_eq!(b.file(&state(&b, &aid, 1)).unwrap(), b"secret file");
        assert_eq!(a.file(&state(&a, &bid, 1)).unwrap(), b"secret file");
        until("relay empty", &mut [&mut a, &mut b], |_| rows(&relay, "queue") == 0 && rows(&relay, "blobs") == 0);

        // Forwarded: a new message with a new key and blob, that doesn't say it was one.
        let (first, at) = (state(&b, &aid, 1), b.core.chats[&aid].msgs[1].id.clone());
        b.forward(&aid, &at, &[aid.clone()]).unwrap();
        until("forwarded", &mut [&mut a, &mut b], |c| c[0].core.chats[&bid].msgs.len() == 4 && state(c[0], &bid, 3).state == FileState::Ready);
        let copy = state(&a, &bid, 3);
        assert!(a.file(&copy).unwrap() == b"secret file" && copy.id != first.id);
        b.core.delete_message(&aid, &b.core.chats[&aid].msgs[3].id.clone(), false);
        b.pump();
        until("relay empty again", &mut [&mut a, &mut b], |_| rows(&relay, "queue") == 0 && rows(&relay, "blobs") == 0);
        let on_disk = std::fs::read_dir(dir.join("b.files")).unwrap().count();
        assert_eq!(on_disk, 1);
        b.core.delete_chat(&aid);
        b.pump();
        assert_eq!(std::fs::read_dir(dir.join("b.files")).unwrap().count(), 0, "file went with its chat");
        drop((a, b));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// From the app and from the website to the desk and back, with a relay that can read none of the app's.
    #[test]
    fn a_report_is_answered_in_the_app_and_on_the_website() {
        use engine::client::News;
        let (url, relay, dir) = start(vec![]);
        let (mut a, mut d) = (create(&dir, "a.db", &url, false), create(&dir, "desk.db", &url, false));
        // Where reports go is on the owner's board, so there has to be an owner first.
        assert!(a.send_report(None, "bug", "x", "", &[]).is_err());
        d.found_desk().unwrap();
        assert!(d.is_desk() && d.is_owner() && !a.is_desk());
        until("the board is out", &mut [&mut d], |_| rows(&relay, "board") == 1);
        a.tickets = Default::default();
        until("and in the app", &mut [&mut a], |c| c[0].core.v2.board.seq == 1);
        // Written offline: it waits.
        let id = a.send_report(None, "bug", "  no sound in calls\n", "Ghosting 0.8", &[vec![7; 300_000]]).unwrap();
        assert!(a.core.v2.tickets[0].waiting() && a.send_report(None, "bug", " ", "", &[]).is_err());
        until("sent", &mut [&mut a], |c| !c[0].core.v2.tickets[0].waiting());
        assert_eq!((rows(&relay, "tickets"), rows(&relay, "notes")), (1, 2));

        // What nobody can open doesn't stay in the way of the rest.
        relay.store.lock().unwrap().report(&proto::desk::Add { ticket: "c".repeat(64), id: "x".into(), sealed: "junk".into(), more: false }, None).unwrap();
        assert_eq!(rows(&relay, "tickets"), 2);

        d.tickets = Default::default();
        until("junk goes", &mut [&mut d], |_| rows(&relay, "tickets") == 1);
        until("in the list", &mut [&mut d], |c| c[0].tickets.cases.len() == 1);
        assert!(d.take_news() == [News::Ticket("no sound in calls".into())] && d.tickets.cases[0].kind == "bug" && !d.tickets.cases[0].web);
        // A device linked later answers too.
        let mut e = create(&dir, "e.db", &url, true);
        until("online", &mut [&mut e], |c| c[0].online);
        d.link_device(&e.core.link_code(), false).unwrap();
        until("the inbox on it", &mut [&mut d, &mut e], |c| c[1].tickets.cases.len() == 1);
        // One that ran an older version back then gets the owner's key when the owner's app is next started.
        (e.core.v2.owned, e.core.v2.pass) = (None, None);
        d.tickets = Default::default();
        until("the owner on it", &mut [&mut d, &mut e], |c| c[1].is_owner() && c[1].is_desk() && c[0].tickets.cases.len() == 1);
        drop(e);
        d.open_case(Some(&id));
        until("opened", &mut [&mut d], |c| c[0].tickets.case.as_ref().unwrap().loaded);
        let n = &d.tickets.case.as_ref().unwrap().notes;
        assert!(n.len() == 2 && n[0].info == "Ghosting 0.8" && n[1].picture.as_ref().unwrap().len() == 300_000);
        d.answer_case("Fixed in <0.8>").unwrap();
        until("answered", &mut [&mut d], |c| c[0].tickets.case.as_ref().unwrap().notes.iter().any(|n| n.desk));
        // It is told, long before it would ask by itself.
        until("the answer", &mut [&mut a], |c| c[0].core.v2.tickets[0].unread);
        assert!(a.core.v2.tickets[0].lines[1].text == "Fixed in <0.8>" && a.take_news() == [News::Answer(id.clone())]);
        d.close_case(&id, true);
        until("closed", &mut [&mut d], |c| c[0].tickets.cases[0].closed);

        // The website: a form, a page of one's own, and nothing for programs or other sites.
        let base = url.replace("ws://", "http://").replace("/ws", "");
        let http: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).max_redirects(0).build().into();
        let form = |to: &str, body: &str, site: &str| {
            let r = http.post(format!("{base}{to}")).header("content-type", "application/x-www-form-urlencoded").header("sec-fetch-site", site).send(body).unwrap();
            (r.status().as_u16(), r.headers().get("location").map(|l| l.to_str().unwrap().to_string()).unwrap_or_default())
        };
        for (body, site) in [("text=x&website=spam", "same-origin"), ("text=x", "cross-site"), ("text=+", "same-origin")] {
            assert_eq!(form("/ticket", body, site).0, 400, "{body}");
        }
        let (code, page) = form("/ticket", "lang=th&kind=idea&text=%3Cscript%3Ealert(1)%3C%2Fscript%3E%0D%0A%7Bmain%7D", "same-origin");
        assert!(code == 303 && page.starts_with("/ticket/") && page.ends_with("?th"));
        let look = || http.get(format!("{base}{page}")).call().unwrap().body_mut().read_to_string().unwrap();
        let html = look();
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;<br>{main}") && !html.contains("<script") && html.contains("lang=\"th\""));
        until("from the website", &mut [&mut d], |c| c[0].tickets.cases.iter().any(|t| t.web && t.kind == "idea"));
        let web = d.tickets.cases.iter().find(|t| t.web).unwrap().id.clone();
        d.open_case(Some(&web));
        until("opened too", &mut [&mut d], |c| c[0].tickets.case.as_ref().unwrap().loaded);
        d.answer_case("Good idea").unwrap();
        until("shown on the page", &mut [&mut d], |_| look().contains("Good idea"));
        assert_eq!(form(&page, "lang=th&text=thanks", "same-origin").0, 303);
        assert!(look().contains("thanks"));
        until("and in the one that is open", &mut [&mut d], |c| c[0].tickets.case.as_ref().unwrap().notes.iter().any(|n| n.text == "thanks"));
        let nobody = format!("/ticket/{}", "a".repeat(64));
        assert!(form(&nobody, "text=x", "same-origin").0 == 404 && form("/ticket/..%2F..%2Fetc", "text=x", "same-origin").0 == 404);
        assert_eq!(rows(&relay, "tickets"), 2);

        // Without the desk's key there is no list.
        let ask = |door: &str| post(&http, &format!("{base}/v2/desk"), "", format!("{{\"door\":\"{door}\",\"what\":\"List\"}}").as_bytes());
        assert_eq!(ask("x"), 403);
        d.delete_case(&web);
        until("deleted", &mut [&mut d], |_| rows(&relay, "tickets") == 1 && rows(&relay, "notes") == 3);

        // Somebody who never stops is asked to.
        assert!((0..40).any(|_| form("/ticket", "text=x", "same-origin").0 == 429));
        drop((a, d));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Password, a yes in the app, and then what the browser may ask for and what needs another yes.
    #[test]
    fn the_dashboard_only_asks_and_the_app_decides() {
        use engine::client::{digits, News, Order};
        use proto::envelope;
        use serde_json::{json, Value};
        let (url, relay, dir) = start(vec![]);
        let (mut d, mut b, mut a) = (create(&dir, "owner.db", &url, false), create(&dir, "bob.db", &url, false), create(&dir, "ann.db", &url, false));
        d.found_desk().unwrap();
        let mut round = 0;
        until("everybody has the board", &mut [&mut d, &mut b, &mut a], |c| {
            round += 1;
            // Those who came before the first board don't wait five minutes for the next look.
            for c in c.iter_mut().filter(|c| round % 100 == 0 && c.core.v2.board.seq == 0 && c.online) {
                c.tickets = Default::default();
            }
            c.iter().all(|c| c.core.v2.board.seq == 1 && c.core.me.is_some())
        });
        let bob = b.core.me.clone().unwrap();
        a.send_report(None, "bug", "no sound", "", &[vec![7; 1000]]).unwrap();
        until("sent", &mut [&mut a], |c| !c[0].core.v2.tickets[0].waiting());

        let base = url.replace("ws://", "http://").replace("/ws", "");
        let http: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let post = |to: &str, cookie: &str, site: &str, body: Value| {
            let r = http.post(format!("{base}/desk/{to}")).header("content-type", "application/json").header("cookie", cookie).header("sec-fetch-site", site);
            let r = r.send(body.to_string()).unwrap();
            let c = r.headers().get("set-cookie").map(|c| c.to_str().unwrap().to_string()).unwrap_or_default();
            (r.status().as_u16(), c)
        };
        let (key, public) = envelope::keypair();
        let login = |password: &str, site: &str| post("login", "", site, json!({"user": "dev", "password": password, "key": public}));
        assert!(login("the right password", "cross-site").0 == 403 && login("wrong", "same-origin").0 == 401);
        let (code, cookie) = login("the right password", "same-origin");
        assert!(code == 200 && ["__Host-", "HttpOnly", "Secure", "SameSite=Strict"].iter().all(|p| cookie.contains(p)));
        let cookie = cookie.split(';').next().unwrap().to_string();
        let state = |cookie: &str, got: u64| {
            let mut r = http.get(format!("{base}/desk/state?got={got}")).header("cookie", cookie).call().unwrap();
            (r.status() == 200).then(|| serde_json::from_str::<Value>(&r.body_mut().read_to_string().unwrap()).unwrap())
        };
        // The password alone shows nothing.
        assert!(state("", 0).is_none() && state("__Host-desk=x", 0).is_none());
        assert_eq!(state(&cookie, 0).unwrap()["open"], false);
        assert_eq!(post("ask", &cookie, "same-origin", json!({"n": 1, "sealed": "x"})).0, 401);
        let page = http.get(format!("{base}/desk")).call().unwrap();
        assert!(page.headers()["content-security-policy"].to_str().unwrap().contains("default-src 'none'"));

        until("the app hears of it", &mut [&mut d], |c| c[0].tickets.logins.len() == 1);
        assert!(d.take_news().contains(&News::Login) && digits(&d.tickets.logins[0].1) == digits(&public));
        let id = d.tickets.logins[0].0.clone();
        d.let_in(&id);
        let (mut got, mut app, mut view, mut pictures) = (0, String::new(), Value::Null, 0);
        // What the browser's script does.
        let mut browser = |c: &mut [&mut Client], what: &str, done: &dyn Fn(&Value, usize) -> bool| -> String {
            let mut asked = Instant::now();
            until(what, c, |_| {
                // As anybody else it may not ask without end.
                if asked.elapsed() < Duration::from_millis(100) {
                    return false;
                }
                asked = Instant::now();
                for s in state(&cookie, got).expect("still in")["said"].as_array().unwrap() {
                    got = s[0].as_u64().unwrap();
                    let w: Value = serde_json::from_slice(&envelope::open(&key, "dashboard-browser", s[1].as_str().unwrap()).unwrap()).unwrap();
                    if let Some(k) = w["hello"]["key"].as_str() { app = k.into() }
                    if w["view"].is_object() { view = w["view"].clone() }
                    pictures += w["picture"].is_object() as usize;
                }
                done(&view, pictures)
            });
            app.clone()
        };
        let app = browser(&mut [&mut d], "the list in the browser", &|v, _| v["cases"].as_array().is_some_and(|c| c.len() == 1));
        let mut n = 0;
        let mut ask = |what: Value| {
            n += 1;
            let sealed = envelope::seal(&app, "dashboard-app", json!({"n": n, "ask": what}).to_string().as_bytes()).unwrap();
            assert_eq!(post("ask", &cookie, "same-origin", json!({"n": n, "sealed": sealed})).0, 200);
        };
        let ticket = d.tickets.cases[0].id.clone();
        ask(json!({"open": ticket}));
        browser(&mut [&mut d], "the report and its picture", &|v, p| v["case"]["loaded"] == true && v["case"]["notes"][0]["text"] == "no sound" && p == 1);
        // After a reload the page has nothing, and gets it all once more.
        ask(json!("again"));
        browser(&mut [&mut d], "the picture again", &|v, p| v["case"]["loaded"] == true && p == 2);
        ask(json!({"answer": {"ticket": ticket, "text": "Fixed in 0.7.1"}}));
        browser(&mut [&mut d], "the answer", &|v, _| v["case"]["notes"].as_array().is_some_and(|n| n.last().unwrap()["desk"] == true));

        // A new member of the team, only after a yes in the app.
        ask(json!({"grant": "anon-abc123"}));
        browser(&mut [&mut d], "a short id is refused", &|v, _| v["flash"][1] == "This isn't a full Ghosting ID");
        ask(json!({"grant": bob}));
        browser(&mut [&mut d], "waits for the app", &|v, _| v["orders"][0]["what"] == "grant");
        assert!(d.tickets.orders == [Order::Grant(bob.clone())] && !d.on_team(&bob));
        d.confirm(&Order::Grant(bob.clone()));
        until("bob has the inbox", &mut [&mut d, &mut b], |c| c[1].is_desk() && c[1].tickets.cases.len() == 1);
        assert!(b.on_team(&bob) && !b.is_owner());
        browser(&mut [&mut d], "both on the team", &|v, _| v["team"].as_array().is_some_and(|t| t.len() == 2 && t[0]["me"] == true));

        // An announcement: the same.
        let t = engine::chat::now();
        ask(json!({"announce": {"title": "Maintenance", "text": "Tonight", "from": t, "until": t - 5}}));
        browser(&mut [&mut d], "bad times", &|v, _| v["flash"][1] == "Check the text and the times");
        ask(json!({"announce": {"title": "Maintenance", "text": "Tonight", "from": t - 5, "until": t + 3600}}));
        browser(&mut [&mut d], "waits too", &|v, _| v["orders"][0]["text"] == "Maintenance");
        assert!(d.announcement().is_none());
        let order = d.tickets.orders[0].clone();
        d.confirm(&order);
        browser(&mut [&mut d], "announced", &|v, _| v["news"][0]["title"] == "Maintenance");
        a.tickets = Default::default();
        until("ann reads it", &mut [&mut a], |c| c[0].announcement().is_some());
        assert!(a.on_team(&bob) && !a.on_team(a.core.me.as_deref().unwrap()));
        let news = a.announcement().unwrap().id.clone();
        a.seen(&news, false);
        assert!(a.announcement().is_none());
        a.tickets = Default::default(); // the next start
        assert!(a.announcement().is_some());
        a.seen(&news, true);
        a.tickets = Default::default();
        assert!(a.announcement().is_none() && b.tickets.cases.len() == 1);
        ask(json!({"cancel": news}));
        browser(&mut [&mut d], "taken back", &|v, _| v["news"].as_array().is_some_and(|n| n.is_empty()));

        // Bob leaves: his inbox closes, and what comes now he couldn't read.
        ask(json!({"revoke": bob}));
        browser(&mut [&mut d], "asks first", &|v, _| v["orders"][0]["what"] == "revoke");
        d.confirm(&Order::Revoke(bob.clone()));
        browser(&mut [&mut d], "gone from the list", &|v, _| v["team"].as_array().is_some_and(|t| t.len() == 1));
        until("the new board is out", &mut [&mut d], |c| relay.board.lock().unwrap().0.seq == c[0].core.v2.board.seq);
        b.tickets.desk_again();
        until("bob is out", &mut [&mut b], |c| !c[0].is_desk() && c[0].tickets.cases.is_empty() && c[0].core.v2.pass.is_none());
        a.tickets = Default::default();
        until("ann knows the new desk", &mut [&mut a], |c| c[0].core.v2.board.desks.len() == 2 && c[0].core.v2.tickets[0].lines.len() == 2);
        a.send_report(None, "idea", "second", "", &[]).unwrap();
        d.tickets.desk_again();
        until("the owner reads both", &mut [&mut a, &mut d], |c| c[1].tickets.cases.len() == 2);

        // Out is out, and guessing gets nowhere.
        assert_eq!(post("out", &cookie, "same-origin", json!({})).0, 200);
        assert!(state(&cookie, 0).is_none());
        until("the app notices", &mut [&mut d], |c| !c[0].dash_live());
        let codes: Vec<u16> = (0..6).map(|_| login("wrong", "same-origin").0).collect();
        assert_eq!(codes, [401, 401, 401, 401, 429, 429]);
        assert_eq!(login("the right password", "same-origin").0, 429, "not even with the right one, until the time is up");
        drop((a, b, d));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A big file in pieces, a photo to see once, history for a new device, and envelopes that aren't kept.
    #[test]
    fn big_files_photos_seen_once_and_history() {
        let (url, relay, dir) = start(vec![]);
        let (mut a, mut b, mut b2) = (create(&dir, "a.db", &url, false), create(&dir, "b.db", &url, false), create(&dir, "b2.db", &url, true));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b, &mut b2], |c| c.iter().all(|c| c.online));
        a.core.add_contact(&bid, "Bob").unwrap();
        b.core.add_contact(&aid, "Alice").unwrap();
        let big: Vec<u8> = (0..(16 << 20) + 5u32).map(|i| (i % 251) as u8).collect();
        let p = engine::client::pack(&a.files_dir(), "big.bin".into(), &big, 0).unwrap();
        a.send_packed(&bid, p).unwrap();
        a.core.send_text(&bid, "after".into());
        until("arrives", &mut [&mut a, &mut b], |c| c[1].core.chats[&aid].msgs.len() == 2);
        let msgs = |c: &Client, chat: &str| c.core.chats[chat].msgs.iter().map(|m| (m.id.clone(), m.body.file_state())).collect::<Vec<_>>();
        let (id, state) = msgs(&b, &aid)[0].clone();
        assert!(state == FileState::Offered && b.reader(&aid, &id).is_none(), "big: waits for a tap");
        b.core.fetch(&aid, &id);
        until("downloaded", &mut [&mut a, &mut b], |c| msgs(c[1], &aid)[0].1 == FileState::Ready);
        assert!(b.content(&aid, &id).unwrap() == big);
        let mut r = b.reader(&aid, &id).unwrap();
        let edge = 4 << 20;
        assert_eq!(r.read(edge - 3, 100).unwrap(), big[edge as usize - 3..edge as usize]);
        assert_eq!(r.read(edge, 7).unwrap(), big[edge as usize..edge as usize + 7]);
        assert!(r.size() == big.len() as u64 && r.read(r.size(), 9).unwrap().is_empty());
        let mut out = vec![];
        r.write_to(&mut out).unwrap();
        assert!(out == big);
        until("relay empty", &mut [&mut a, &mut b], |_| rows(&relay, "queue") == 0 && rows(&relay, "blobs") == 0);

        // once
        let jpeg = [0xFF, 0xD8, 0xFF, 0xD9];
        assert!(engine::client::pack(&a.files_dir(), "x.txt".into(), b"no", 1).is_err());
        let p = engine::client::pack(&a.files_dir(), "x.jpg".into(), &jpeg, 1).unwrap();
        a.send_packed(&bid, p).unwrap();
        until("photo", &mut [&mut a, &mut b], |c| msgs(c[1], &aid).len() == 3 && msgs(c[1], &aid)[2].1 == FileState::Ready);
        let id = msgs(&b, &aid)[2].0.clone();
        assert!(b.content(&aid, &id).is_none() && b.reader(&aid, &id).is_none() && b.forward(&aid, &id, &[aid.clone()]).is_err());
        assert!(a.open_once(&bid, &id).is_err(), "not its sender");
        assert!(b.open_once(&aid, &id).unwrap().starts_with(&[0xFF, 0xD8]) && b.open_once(&aid, &id).is_err());
        assert_eq!(std::fs::read_dir(b.files_dir()).unwrap().count(), 5, "only the big one is left");
        until("sender knows", &mut [&mut a, &mut b], |c| matches!(c[0].core.chats[&bid].msgs[2].body, MsgBody::Opened));
        assert_eq!(std::fs::read_dir(a.files_dir()).unwrap().count(), 5);

        // a video in several pieces, twice: only its last look takes it from the disk
        a.send_packed(&bid, engine::client::pack(&a.files_dir(), "x.mp4".into(), &big, 2).unwrap()).unwrap();
        until("video", &mut [&mut a, &mut b], |c| msgs(c[1], &aid).len() == 4);
        let (id, state) = msgs(&b, &aid)[3].clone();
        assert!(state == FileState::Offered && b.watch_once(&aid, &id).is_err());
        b.core.fetch(&aid, &id);
        until("downloaded", &mut [&mut a, &mut b], |c| msgs(c[1], &aid)[3].1 == FileState::Ready);
        for left in [10, 5] {
            let mut r = b.watch_once(&aid, &id).unwrap();
            assert!(r.size() == big.len() as u64 && r.read(edge - 1, 9).unwrap() == big[edge as usize - 1..edge as usize + 8] && r.read(r.size(), 9).unwrap().is_empty());
            assert_eq!(std::fs::read_dir(b.files_dir()).unwrap().count(), left);
        }
        assert!(b.watch_once(&aid, &id).is_err());
        until("sender knows", &mut [&mut a, &mut b], |c| matches!(c[0].core.chats[&bid].msgs[3].body, MsgBody::OpenedVideo));

        // a new device gets what was said, and the files
        b.link_device(&b2.core.link_code(), true).unwrap();
        until("history", &mut [&mut a, &mut b, &mut b2], |c| c[2].core.chats.get(&aid).is_some_and(|c| c.msgs.len() == 4 && c.msgs[0].body.file_state() == FileState::Ready));
        assert!(b2.content(&aid, &msgs(&b2, &aid)[0].0).unwrap() == big && b2.core.chats[&aid].unread == 0);
        until("relay empty", &mut [&mut a, &mut b, &mut b2], |_| rows(&relay, "queue") == 0 && rows(&relay, "blobs") == 0);
        b.core.send_text(&aid, "new".into());
        until("both have it", &mut [&mut a, &mut b, &mut b2], |c| c[1..].iter().all(|c| texts(c, &aid) == ["after", "new"]));

        // typing reaches whoever is there and leaves nothing behind
        a.core.set_typing(&bid);
        until("typing", &mut [&mut a, &mut b, &mut b2], |c| !c[1].core.typing(&aid).is_empty());
        drop(b);
        until("gone", &mut [&mut a], |_| relay.online.lock().unwrap().len() == 2);
        until("quiet", &mut [&mut a, &mut b2], |_| rows(&relay, "queue") == 0);
        std::thread::sleep(Duration::from_secs(5)); // typing is said every 4 s at most
        a.core.set_typing(&bid);
        a.pump();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(rows(&relay, "queue"), 0);
        drop((a, b2));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn written_offline_then_locked_still_arrives() {
        let (url, _relay, dir) = start(vec![]);
        let (mut a, mut b) = (create(&dir, "a.db", &url, false), create(&dir, "b.db", &url, false));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        a.core.add_contact(&bid, "Bob").unwrap();
        a.core.send_text(&bid, "first".into());
        until("session", &mut [&mut a, &mut b], |c| texts(c[1], &aid) == ["first"]);

        // Same profile with an address where nothing answers: written, saved, then the app closes.
        a.set_server("ws://127.0.0.1:1/ws").unwrap();
        a.pump();
        drop(a);
        let open = || Client::unlock(dir.join("a.db"), PASS, Box::new(|| {}));
        let mut a = open().unwrap();
        a.core.send_text(&bid, "written offline".into());
        a.pump();
        assert_eq!(a.core.chats[&bid].msgs[1].state, Sent::Sending);
        assert!(open().is_err_and(|e| e.contains("already open")), "one copy per profile");
        a.set_server(&url).unwrap();
        a.pump();
        drop(a);
        let mut a = open().unwrap();
        until("arrives after reopening", &mut [&mut a, &mut b], |c| texts(c[1], &aid) == ["first", "written offline"]);
        until("marked sent", &mut [&mut a, &mut b], |c| c[0].core.chats[&bid].msgs[1].state != Sent::Sending);
        drop((a, b));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn moving_to_an_empty_relay_keeps_accounts_and_chats() {
        let ((old, _r1, dir), (new, _r2, dir2)) = (start(vec![]), start(vec![]));
        let (mut a, mut b) = (create(&dir, "a.db", &old, false), create(&dir, "b.db", &old, false));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        a.core.add_contact(&bid, "Bob").unwrap();
        a.core.send_text(&bid, "old relay".into());
        until("arrives", &mut [&mut a, &mut b], |c| texts(c[1], &aid) == ["old relay"]);

        // Alice moves first and writes to someone the new relay has never heard of.
        a.set_server(&new).unwrap();
        a.core.send_text(&bid, "written too early".into());
        until("moved", &mut [&mut a, &mut b], |c| c[0].online);
        b.set_server(&new).unwrap();
        until("both moved", &mut [&mut a, &mut b], |c| c[1].online);
        b.core.accept_chat(&aid);
        b.core.send_text(&aid, "new relay".into());
        until("moved ahead", &mut [&mut a, &mut b], |c| texts(c[0], &bid).len() == 3);
        // On a slow computer the next try may have come already, so its state says nothing.
        assert!(texts(&a, &bid).contains(&"written too early".to_string()), "kept, not lost");
        // It is tried again every minute, and at once after reopening.
        drop(a);
        let mut a = Client::unlock(dir.join("a.db"), PASS, Box::new(|| {})).unwrap();
        until("the early one arrives", &mut [&mut a, &mut b], |c| texts(c[1], &aid).iter().any(|t| t == "written too early"));
        let mut c = create(&dir, "c.db", &new, false);
        until("newcomer", &mut [&mut a, &mut b, &mut c], |c| c[2].online);
        let cid = c.core.me.clone().unwrap();
        c.core.add_contact(&bid, "Bob").unwrap();
        c.core.send_text(&bid, "hi from the new one".into());
        until("newcomer writes", &mut [&mut a, &mut b, &mut c], |c| texts(c[1], &cid) == ["hi from the new one"]);
        drop((a, b, c));
        std::fs::remove_dir_all(dir).unwrap();
        std::fs::remove_dir_all(dir2).unwrap();
    }

    #[test]
    fn link_then_revoke_and_nobody_else_can() {
        let (url, _relay, dir) = start(vec![]);
        let (mut a, mut phone, mut eve) = (create(&dir, "a.db", &url, false), create(&dir, "phone.db", &url, true), create(&dir, "eve.db", &url, false));
        until("online", &mut [&mut a, &mut phone, &mut eve], |c| c.iter().all(|c| c.online));
        a.link_device(&phone.core.link_code(), false).unwrap();
        until("linked", &mut [&mut a, &mut phone, &mut eve], |c| c[1].core.me == c[0].core.me && c[1].core.devices().iter().any(|d| d.name == "a.db"));

        // Eve claims the phone in her own list, then drops it.
        eve.link_device(&phone.core.link_code(), false).unwrap();
        let t = Instant::now();
        until("eve", &mut [&mut a, &mut phone, &mut eve], |_| t.elapsed() > Duration::from_millis(400));
        let id = phone.core.device.clone();
        eve.core.revoke_device(&id).unwrap();
        let t = Instant::now();
        until("eve", &mut [&mut a, &mut phone, &mut eve], |_| t.elapsed() > Duration::from_millis(400));
        assert!(dir.join("phone.db").exists() && phone.core.me == a.core.me, "only its own account can revoke it");

        // Revoked while online, right after linking: erased at once.
        let mut tablet = create(&dir, "tablet.db", &url, true);
        until("tablet online", &mut [&mut a, &mut tablet], |c| c[1].online);
        a.link_device(&tablet.core.link_code(), false).unwrap();
        until("tablet linked", &mut [&mut a, &mut phone, &mut tablet], |c| c[2].core.me == c[0].core.me);
        let t = Instant::now();
        until("claimed", &mut [&mut a, &mut phone, &mut tablet], |_| t.elapsed() > Duration::from_millis(400));
        let tid = tablet.core.device.clone();
        a.core.revoke_device(&tid).unwrap();
        let t = Instant::now();
        while tablet.pump() {
            a.pump();
            assert!(t.elapsed() < Duration::from_secs(10), "an online device was not told");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!dir.join("tablet.db").exists());

        // Revoked while away: it finds out when it comes back.
        phone.pump();
        drop(phone);
        a.core.revoke_device(&id).unwrap();
        let t = Instant::now();
        until("revoked", &mut [&mut a, &mut eve], |_| t.elapsed() > Duration::from_millis(400));
        let mut phone = Client::unlock(dir.join("phone.db"), PASS, Box::new(|| {})).unwrap();
        let t = Instant::now();
        while phone.pump() {
            assert!(t.elapsed() < Duration::from_secs(10), "never learned it was revoked");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!dir.join("phone.db").exists(), "erased itself");
        drop((a, eve, phone));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lost_computer_comes_back_from_a_backup() {
        let (url, _relay, dir) = start(vec![]);
        let (mut a, mut b) = (create(&dir, "a.db", &url, false), create(&dir, "b.db", &url, false));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        a.core.add_contact(&bid, "Bob").unwrap();
        a.core.send_text(&bid, "before".into());
        until("before", &mut [&mut a, &mut b], |c| texts(c[1], &aid) == ["before"]);
        let phrase = a.create_recovery(PASS, "").unwrap();
        let backup = a.backup(true).unwrap();
        drop(a);
        // Nothing can be stolen with the file alone, and the phrase must be right.
        let restore = |words: &str| Client::restore(dir.join("new.db"), &backup, words, "", "another password", "new".into(), Box::new(|| {}));
        assert!(restore("zoom ".repeat(12).trim()).is_err() && !dir.join("new.db").exists());
        let mut n = restore(&phrase).unwrap();
        until("restored", &mut [&mut n, &mut b], |c| c[0].online && c[0].core.is_primary() && c[0].core.devices().len() == 1);
        b.core.accept_chat(&aid);
        b.core.send_text(&aid, "is it you?".into());
        n.core.send_text(&bid, "yes".into());
        until("talking again", &mut [&mut n, &mut b], |c| texts(c[0], &bid).contains(&"is it you?".into()) && texts(c[1], &aid).contains(&"yes".into()));
        // The lost computer, switched on by whoever has it, erases itself.
        let mut a = Client::unlock(dir.join("a.db"), PASS, Box::new(|| {})).unwrap();
        let t = Instant::now();
        while a.pump() {
            assert!(t.elapsed() < Duration::from_secs(10), "still trusted");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!dir.join("a.db").exists());
        // The same phrase also opens the new profile if its password is forgotten.
        drop(n);
        assert!(Client::recover(dir.join("new.db"), &phrase, "third password", Box::new(|| {})).is_ok_and(|c| c.core.can_backup()));
        drop((a, b));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_words_alone_bring_the_account_to_a_new_device() {
        let (url, relay, dir) = start(vec![]);
        let (mut a, mut b) = (create(&dir, "a.db", &url, false), create(&dir, "b.db", &url, false));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        a.core.add_contact(&bid, "Bob").unwrap();
        assert!(a.create_recovery("not my password", "").is_err());
        let old = a.create_recovery(PASS, "").unwrap();
        let copies = || relay.store.lock().unwrap().count("safes");
        let there = |c: &Client| c.core.v2.safe.as_ref().is_some_and(|s| s.at > 0);
        until("the first copy", &mut [&mut a], |c| there(c[0]));
        // New words with a password of my own: the old words are worth nothing any more.
        let words = a.create_recovery(PASS, "my own").unwrap();
        until("the second copy", &mut [&mut a], |c| there(c[0]) && c[0].core.unwanted_safe().is_none());
        assert_eq!(copies(), 1);
        let sign_in = |words: &str, extra: &str| Client::sign_in(dir.join("new.db"), url.clone(), None, words, extra, "another password", "new".into(), Box::new(|| {}));
        assert!(sign_in(&old, "").is_err() && sign_in(&words, "").is_err() && sign_in(&words, "my won").is_err() && !dir.join("new.db").exists());
        let nobody = Client::sign_in(dir.join("new.db"), "ws://127.0.0.1:9/ws".into(), None, &words, "my own", PASS, "x".into(), Box::new(|| {}));
        assert!(nobody.is_err_and(|e| e == "Couldn't reach the server"));
        let mut n = sign_in(&words, "my own").unwrap();
        until("signed in", &mut [&mut n, &mut a], |c| c[0].online && c[0].core.is_primary() && c[0].core.devices().len() == 2 && !c[1].core.is_primary());
        assert!(n.core.me.as_ref() == Some(&aid) && n.core.title(&bid) == "Bob" && a.core.chats[&aid].unread == 1);
        n.core.send_text(&bid, "from the new one".into());
        until("heard by all", &mut [&mut n, &mut a, &mut b], |c| texts(c[1], &bid).contains(&"from the new one".into()) && texts(c[2], &aid).contains(&"from the new one".into()));
        // The old main device can be sent away, and turning it off leaves nothing behind.
        let gone = a.core.device.clone();
        n.core.revoke_device(&gone).unwrap();
        n.set_safe(false, false);
        until("deleted", &mut [&mut n], |c| c[0].core.unwanted_safe().is_none());
        assert_eq!(copies(), 0);
        assert!(Client::sign_in(dir.join("x.db"), url.clone(), None, &words, "my own", PASS, "x".into(), Box::new(|| {})).is_err());
        drop((a, b, n));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn duress_password_leaves_an_empty_profile() {
        let (url, _relay, dir) = start(vec![]);
        let mut a = create(&dir, "a.db", &url, false);
        a.core.device_name = "โทรศัพท์ · 📱".into(); // more bytes than letters
        let aid = a.core.me.clone().unwrap();
        a.core.add_contact(&vodozemac::Ed25519SecretKey::new().public_key().to_base64(), "Secret friend").unwrap();
        assert!(a.set_duress("not my password", "open it now").is_err() && a.set_duress(PASS, PASS).is_err());
        a.set_duress(PASS, "open it now").unwrap();
        a.pump();
        drop(a);
        let open = |p: &str| Client::unlock(dir.join("a.db"), p, Box::new(|| {}));
        assert!(open("something else").is_err());
        let a = open(PASS).unwrap();
        assert!(!a.wiped && a.core.chats.len() == 1 && a.core.v2.has_duress);
        drop(a);
        let mut a = open("open it now").unwrap();
        assert!(a.wiped && a.core.chats.is_empty() && a.core.me.as_ref() != Some(&aid) && !a.core.v2.has_duress);
        until("works like any new profile", &mut [&mut a], |c| c[0].online);
        drop(a);
        assert!(open(PASS).is_err());
        assert!(open("open it now").is_ok_and(|c| !c.wiped));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Everything goes through the proxy, names included, and nothing goes around it when it is down.
    #[test]
    fn proxy_carries_everything() {
        use std::io::{Read, Write};
        let (url, _relay, dir) = start(vec![]);
        let port: u16 = url.rsplit(':').next().unwrap().trim_end_matches("/ws").parse().unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let seen: Arc<Mutex<Vec<(String, String)>>> = Default::default();
        let s2 = seen.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let (mut s, seen) = (s.unwrap(), s2.clone());
                std::thread::spawn(move || {
                    let take = |s: &mut std::net::TcpStream, n: usize| {
                        let mut b = vec![0; n];
                        s.read_exact(&mut b).map(|()| b)
                    };
                    let n = take(&mut s, 2)?[1];
                    take(&mut s, n as usize)?;
                    s.write_all(&[5, 2])?;
                    let n = take(&mut s, 2)?[1];
                    let user = take(&mut s, n as usize)?;
                    let n = take(&mut s, 1)?[0];
                    take(&mut s, n as usize)?;
                    s.write_all(&[1, 0])?;
                    assert_eq!(take(&mut s, 4)?[3], 3, "a name, not an address looked up here");
                    let n = take(&mut s, 1)?[0];
                    let host = take(&mut s, n as usize)?;
                    take(&mut s, 2)?;
                    seen.lock().unwrap().push((String::from_utf8_lossy(&user).into(), String::from_utf8_lossy(&host).into()));
                    let mut out = std::net::TcpStream::connect(("127.0.0.1", port))?;
                    s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])?;
                    let (mut s2, mut out2) = (s.try_clone()?, out.try_clone()?);
                    std::thread::spawn(move || std::io::copy(&mut out2, &mut s2));
                    std::io::copy(&mut s, &mut out).map(|_| ())
                });
            }
        });
        let mut b = create(&dir, "b.db", &url, false);
        let mut a = Client::create_via(dir.join("a.db"), PASS, "ws://nowhere.onion/ws".into(), Some(addr), "a".into(), false, Box::new(|| {})).unwrap();
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        a.core.add_contact(&bid, "Bob").unwrap();
        a.core.send_text(&bid, "through the proxy".into());
        until("arrives", &mut [&mut a, &mut b], |c| texts(c[1], &aid) == ["through the proxy"]);
        let hops = seen.lock().unwrap().clone();
        assert!(hops.iter().all(|(_, host)| host == "nowhere.onion"));
        assert!(hops.iter().any(|(u, _)| *u != hops[0].0), "receiving and sending take different routes");
        // Without the proxy an onion address makes no sense, and a dead proxy means no connection.
        assert!(a.set_proxy(None).is_err());
        a.set_server(&url).unwrap();
        a.set_proxy(Some("127.0.0.1:1")).unwrap();
        a.core.send_text(&bid, "must wait".into());
        let t = Instant::now();
        until("wait", &mut [&mut a, &mut b], |_| t.elapsed() > Duration::from_millis(700));
        assert!(!a.online && texts(&b, &aid).len() == 1);
        a.set_proxy(None).unwrap();
        until("direct again", &mut [&mut a, &mut b], |c| texts(c[1], &aid).len() == 2);
        drop((a, b));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn locked_phone_hears_only_that_something_waits() {
        let (url, relay, dir) = start(vec![]);
        let (mut a, mut b) = (create(&dir, "a.db", &url, false), create(&dir, "b.db", &url, false));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        let token = "0123456789abcdef0123456789abcdef".to_string();
        b.core.set_push(Some(proto::wake_endpoint(&token)));
        a.core.add_contact(&bid, "Bob").unwrap();
        a.core.send_text(&bid, "one".into());
        let dev = b.core.device.clone();
        until("ready", &mut [&mut a, &mut b], |c| texts(c[1], &aid) == ["one"] && relay.store.lock().unwrap().push(&dev).unwrap().is_some());
        // Receipts and the profile follow on their own; b has to have confirmed them too.
        let t = Instant::now();
        until("quiet", &mut [&mut a, &mut b], |_| t.elapsed() > Duration::from_millis(600) && relay.store.lock().unwrap().queued(&dev, 0).unwrap().is_empty());
        drop(b);
        let watch = |token: &str| {
            let (tx, rx) = std::sync::mpsc::channel();
            let tx = Mutex::new(tx);
            (engine::net::watch(&url, None, token.into(), Arc::new(move || { let _ = tx.lock().unwrap().send(()); })).unwrap(), rx)
        };
        let ((poke, heard), (_other, wrong)) = (watch(&token), watch("another token that nobody registered"));
        assert!(heard.recv_timeout(Duration::from_millis(700)).is_err(), "nothing waits yet");
        poke.send(()).unwrap();
        a.core.send_text(&bid, "two".into());
        let t = Instant::now();
        until("sent", &mut [&mut a], |_| t.elapsed() > Duration::from_millis(300));
        heard.recv_timeout(Duration::from_secs(5)).expect("told while connected");
        poke.send(()).unwrap();
        assert!(heard.recv_timeout(Duration::from_millis(900)).is_err(), "each one once");
        drop(poke);
        let (_poke, late) = watch(&token);
        late.recv_timeout(Duration::from_secs(5)).expect("told about older mail on connecting");
        assert!(wrong.try_recv().is_err());
        drop(a);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sleeping_phone_gets_an_empty_ping_only_at_an_allowed_address() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let ntfy = format!("http://{}/", l.local_addr().unwrap());
        let (url, relay, dir) = start(vec![ntfy.clone()]);
        assert!(!relay.may_push("http://169.254.169.254/") && relay.may_push(&format!("{ntfy}up123")));
        let (mut a, mut b) = (create(&dir, "a.db", &url, false), create(&dir, "b.db", &url, false));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        b.core.set_push(Some(format!("{ntfy}up123")));
        a.core.add_contact(&bid, "Bob").unwrap();
        a.core.send_text(&bid, "one".into());
        until("session", &mut [&mut a, &mut b], |c| texts(c[1], &aid) == ["one"]);
        let dev = b.core.device.clone();
        until("endpoint", &mut [&mut a, &mut b], |_| relay.store.lock().unwrap().push(&dev).unwrap().is_some());
        drop(b);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = [0; 2000];
            let mut got = String::new();
            while !got.ends_with("ping") {
                let n = s.read(&mut buf).unwrap();
                got += &String::from_utf8_lossy(&buf[..n]);
            }
            s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n").unwrap();
            tx.send(got).unwrap();
        });
        a.core.send_text(&bid, "very secret".into());
        let t = Instant::now();
        until("sent", &mut [&mut a], |_| t.elapsed() > Duration::from_millis(300));
        let got = rx.recv_timeout(Duration::from_secs(10)).expect("no ping");
        assert!(got.starts_with("POST /up123 ") && got.ends_with("ping"));
        assert!(!got.contains(&aid) && !got.contains(&bid) && !got.contains(&dev));
        drop(a);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn google_gets_an_empty_push_and_a_dead_address_is_forgotten() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (url, relay, dir) = start(vec![]);
        let to = format!("{}token", relay.google.0);
        let fake = format!("http://{}/fcm/send/token", l.local_addr().unwrap());
        assert!(relay.may_push(&to) && !relay.may_push(&fake));
        let mut b = create(&dir, "b.db", &url, false);
        until("ready", &mut [&mut b], |c| c[0].core.vapid.is_some());
        assert_eq!(b.core.vapid.as_deref(), Some(&*relay.google.1.public));
        let dev = b.core.device.clone();
        b.core.set_push(Some(to.clone()));
        until("endpoint", &mut [&mut b], |_| relay.store.lock().unwrap().push(&dev).unwrap().is_some());
        let heard = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (mut buf, mut got) = ([0; 4000], vec![]);
            while !got.ends_with(&[0; 32]) {
                let n = s.read(&mut buf).unwrap();
                got.extend_from_slice(&buf[..n]);
            }
            s.write_all(b"HTTP/1.1 410 Gone\r\ncontent-length: 0\r\n\r\n").unwrap();
            String::from_utf8(got).unwrap().to_lowercase()
        });
        assert!(!relay.google.1.wake(&relay.agent, &fake, 1_800_000_000), "410: gone for good");
        let got = heard.join().unwrap();
        for h in ["post /fcm/send/token ", "ttl: 86400", "urgency: high", "content-encoding: aes128gcm", "authorization: vapid t=", "content-length: 32"] {
            assert!(got.contains(h), "{h} missing in {got}");
        }
        assert!(!got.contains(&dev.to_lowercase()));
        // A newer address stays.
        let store = relay.store.lock().unwrap();
        store.forget_push(&dev, "older").unwrap();
        assert!(store.push(&dev).unwrap().is_some());
        store.forget_push(&dev, &to).unwrap();
        assert!(store.push(&dev).unwrap().is_none());
        drop(store);
        // Back after many pings without an answer.
        relay.unanswered.lock().unwrap().insert(dev.clone(), PINGS + 1);
        relay.pinging.lock().unwrap().insert(dev.clone());
        drop(b);
        let mut b = Client::unlock(dir.join("b.db"), PASS, Box::new(|| {})).unwrap();
        until("back", &mut [&mut b], |c| c[0].online && relay.unanswered.lock().unwrap().is_empty());
        assert!(relay.pinging.lock().unwrap().is_empty());
        // Whoever signs out can't be pinged any more.
        b.core.set_push(None);
        b.core.set_push(Some(to));
        until("endpoint again", &mut [&mut b], |_| relay.store.lock().unwrap().push(&dev).unwrap().is_some());
        b.sign_out();
        until("signed out", &mut [&mut b], |_| relay.store.lock().unwrap().push(&dev).unwrap().is_none());
        drop(b);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A sleeping phone says nothing by itself, but its app answers when it is asked.
    #[test]
    fn a_silent_connection_stays_as_long_as_it_answers() {
        let (url, relay, dir) = start(vec![]);
        let mut b = create(&dir, "b.db", &url, false);
        b.rest(true);
        until("online", &mut [&mut b], |c| c[0].online);
        let dev = b.core.device.clone();
        let gen = |r: &Relay| r.online.lock().unwrap().get(&dev).map(|x| x.0);
        let first = gen(&relay);
        assert!(first.is_some());
        std::thread::sleep(Duration::from_millis(1500)); // five times what silence is allowed in a test
        assert_eq!(gen(&relay), first, "still the same connection");
        drop(b);
        // Somebody who is there but never answers.
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = l.local_addr().unwrap();
            let (tx, rx) = tokio::sync::oneshot::channel();
            let tx = Arc::new(Mutex::new(Some(tx)));
            let up = Router::new().route("/", get(move |u: WebSocketUpgrade| async move {
                u.on_upgrade(move |mut ws| async move {
                    let r = recv(&mut ws, Duration::from_millis(100)).await;
                    let _ = tx.lock().unwrap().take().unwrap().send(r.is_none());
                })
            }));
            tokio::spawn(async move { axum::serve(l, up).await });
            use tokio::io::AsyncWriteExt;
            let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
            s.write_all(b"GET / HTTP/1.1\r\nHost: a\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").await.unwrap();
            assert!(tokio::time::timeout(Duration::from_secs(3), rx).await.expect("given up").unwrap());
        });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_pass_for_the_call_server_is_what_coturn_expects() {
        let http: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let mut r = Relay::new(":memory:", 1 << 20, vec![], false);
        let ask = |r: Shared| {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
            let l = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
            let url = format!("http://{}/v2/turn", l.local_addr().unwrap());
            rt.spawn(async move { axum::serve(l, app(r).into_make_service_with_connect_info::<SocketAddr>()).await });
            let mut a = http.post(url).send_empty().unwrap();
            let out = (a.status().as_u16(), a.body_mut().read_to_string().unwrap());
            rt.shutdown_background();
            out
        };
        assert_eq!(ask(r.clone()).0, 404);
        r = Relay::new(":memory:", 1 << 20, vec![], false);
        Arc::get_mut(&mut r).unwrap().turn = Some((vec!["turn:x:3478".into()], "secret".into()));
        let (code, body) = ask(r);
        let t: proto::Turn = serde_json::from_str(&body).unwrap();
        let until: u64 = t.user.split(':').next().unwrap().parse().unwrap();
        assert!(code == 200 && t.urls == ["turn:x:3478"] && until > 1_700_000_000 && t.pass.len() == 28 && t.pass.ends_with('='));
        // Worked out with Python's hmac.
        let sum = aws_lc_rs::hmac::sign(&aws_lc_rs::hmac::Key::new(aws_lc_rs::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, b"secret"), b"1700000000:a");
        assert_eq!(vodozemac::base64_encode(sum.as_ref()), "3BYHAowNdl7aYyxYHgYptWA5YxM");
    }

    #[test]
    fn a_flood_is_turned_away() {
        let r = Relay::new(":memory:", 1, vec![], false);
        let (one, two): (IpAddr, IpAddr) = ("192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap());
        assert!(r.allow(one, BURST - 1.0) && !r.allow(one, 5.0) && r.allow(two, 5.0));
        let (x, y): (IpAddr, IpAddr) = ("2001:db8::1".parse().unwrap(), "2001:db8::2".parse().unwrap());
        assert!(r.allow(x, BURST - 1.0) && !r.allow(y, 5.0), "same /64");

        let mut all: Vec<Busy> = (0..AT_ONCE).map(|_| r.begin(x, false).unwrap()).collect();
        assert!(r.begin(y, false).is_none() && r.begin(y, true).is_some() && r.begin(two, false).is_some());
        all.pop();
        assert!(r.begin(y, false).is_some());
        r.stored(one, STORE_BURST as usize + 1000);
        assert!(!r.may_store(one) && r.may_store(two));
        // Whoever is still busy isn't forgotten, or it could begin anew.
        let three: IpAddr = "192.0.2.3".parse().unwrap();
        let still = r.begin(three, true);
        forget(&mut r.limits.lock().unwrap());
        assert!(r.limits.lock().unwrap().contains_key(&three));
        drop(still);
        forget(&mut r.limits.lock().unwrap());
        assert!(!r.limits.lock().unwrap().contains_key(&three));
    }

    /// Just enough WebSocket to say things our own client never would.
    struct Ws(std::net::TcpStream);

    impl Ws {
        fn open(addr: &str) -> Self {
            use std::io::{Read, Write};
            let mut s = std::net::TcpStream::connect(addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            write!(s, "GET /ws HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").unwrap();
            let mut head = vec![];
            while !head.ends_with(b"\r\n\r\n") {
                let mut b = [0];
                s.read_exact(&mut b).unwrap();
                head.push(b[0]);
            }
            assert!(head.starts_with(b"HTTP/1.1 101"));
            Ws(s)
        }

        fn write(&mut self, text: &str) {
            use std::io::Write;
            let mut f = vec![0x81, 0xFF];
            f.extend((text.len() as u64).to_be_bytes());
            f.extend([0; 4]); // a mask of zeros changes nothing
            f.extend(text.as_bytes());
            let _ = self.0.write_all(&f); // the relay may hang up first
        }

        fn read(&mut self) -> String {
            use std::io::Read;
            let mut h = [0; 2];
            self.0.read_exact(&mut h).unwrap();
            let len = match h[1] {
                126 => {
                    let mut l = [0; 2];
                    self.0.read_exact(&mut l).unwrap();
                    u16::from_be_bytes(l) as usize
                }
                n => n as usize,
            };
            let mut body = vec![0; len];
            self.0.read_exact(&mut body).unwrap();
            String::from_utf8(body).unwrap()
        }
    }

    fn post(http: &ureq::Agent, url: &str, blob: &str, body: &[u8]) -> u16 {
        let q = http.post(url).header("content-type", "application/json").header(BLOB_HEADER, blob);
        q.send(body).map_or(0, |r| r.status().as_u16())
    }

    /// Nonsense on every address, before and after logging in; then a normal chat still works.
    #[test]
    fn garbage_does_not_break_the_relay() {
        let (url, relay, dir) = start(vec![]);
        let base = url.replace("ws://", "http://").replace("/ws", "/v2/");
        // No reuse: a connection the relay just hung up on would fail the next, innocent request.
        let http: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).max_idle_connections(0).build().into();
        let long = "x".repeat(MAX_ENVELOPE + 5000);
        let bodies: Vec<Vec<u8>> = [
            "", "{", "null", "[]", "{\"id\":1}", "{\"id\":\"\"}", "{\"id\":\"' OR 1=1 --\"}", "{\"to\":\"x\",\"payload\":\"y\"}", "{\"id\":\"x\",\"n\":4294967295}", "{\"id\":\"x\",\"n\":-1}", &long,
        ]
        .iter()
        .map(|s| s.as_bytes().to_vec())
        .chain([vec![0xFF; 100], "[".repeat(50_000).into_bytes()])
        .collect();
        let refill = || relay.limits.lock().unwrap().clear();
        for path in ["keys", "devices", "send", "blob/reads", "blob/done", "blob/get", "blob/put", "ticket/add", "ticket/get", "desk", "nothing"] {
            for body in &bodies {
                for blob in ["", "../../etc/passwd", &"a".repeat(64)] {
                    let ask = || post(&http, &format!("{base}{path}"), blob, body);
                    // Refused unread, the hang-up can overtake the answer on Windows; a relay that broke stays at 0.
                    let code = (0..5).map(|_| ask()).find(|c| *c != 0).unwrap_or(0);
                    // 0: it hung up without reading a long body it has no use for.
                    let fine = (200..500).contains(&code) || code == 507 || (code == 0 && body.len() > 10_000);
                    assert!(fine, "{path}: {code}");
                    refill();
                }
            }
        }
        let big = vec![0; MAX_BLOB + 1];
        let code = (0..5).map(|_| post(&http, &format!("{base}blob/put"), &"b".repeat(64), &big)).find(|c| *c != 0).unwrap_or(0);
        assert!([0, 413].contains(&code) && relay.store.lock().unwrap().find_blob(&"b".repeat(64)).unwrap().is_none(), "{code}");
        assert!(relay.limits.lock().unwrap().values().all(|l| l.busy == 0), "nobody is left counted as busy");

        // Logged in with a real key, then garbage: the connection goes, the relay stays.
        let id = vodozemac::Ed25519SecretKey::new();
        let me = id.public_key().to_base64();
        let k = || proto::SignedKey { key: "k".repeat(3000), sig: String::new() };
        let text = |m: &C2S| serde_json::to_string(m).unwrap();
        let junk = [
            "nonsense".to_string(),
            "x".repeat(300 << 10),
            text(&C2S::Ack { id: i64::MIN }),
            text(&C2S::PublishDevices { list: "{}".into() }),
            text(&C2S::PublishKeys { identity: k(), seal: k(), fallback: k(), otks: vec![k(); 3] }),
            text(&C2S::PublishPq { last: k(), one: vec![proto::SignedKey { key: "k".repeat(5000), sig: String::new() }; 3] }),
            text(&C2S::Push { endpoint: Some("http://127.0.0.1:22/".into()) }),
        ];
        for j in junk {
            let r = relay.clone();
            let (id, me, j, addr) = (&id, &me, &j, url.replace("ws://", "").replace("/ws", ""));
            let mut s = Ws::open(&addr);
            let S2C::Challenge { nonce } = serde_json::from_str(&s.read()).unwrap() else { panic!() };
            s.write(&text(&C2S::Hello { id: me.clone(), sig: id.sign(auth_message(&nonce).as_bytes()).to_base64() }));
            assert!(s.read().contains("otk_count"));
            s.write(j);
            drop(s);
            r.limits.lock().unwrap().clear();
        }
        assert_eq!(rows(&relay, "queue"), 0);

        let (mut a, mut b) = (create(&dir, "a.db", &url, false), create(&dir, "b.db", &url, false));
        let (aid, bid) = (a.core.me.clone().unwrap(), b.core.me.clone().unwrap());
        until("online", &mut [&mut a, &mut b], |c| c[0].online && c[1].online);
        a.core.add_contact(&bid, "b").unwrap();
        a.core.send_text(&bid, "hello".into());
        until("arrives", &mut [&mut a, &mut b], |c| texts(c[1], &aid) == ["hello"]);
        drop((a, b));
        let _ = std::fs::remove_dir_all(dir);
    }
}
