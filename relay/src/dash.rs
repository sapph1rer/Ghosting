//! The dashboard on the website. This side knows who gave the right password, and carries sealed envelopes between that
//! browser and the owner's app. It never sees a key: the app opens reports, and only the app signs announcements.
use crate::{whole, Shared};
use argon2::{password_hash::SaltString, Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version};
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use proto::desk::{Dash, Door, Knock, Owner};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

pub const MIN_PASSWORD: usize = 15;
/// How long a login waits for the owner's app, a session lives without its browser or app, and at all.
const WAIT: Duration = Duration::from_secs(5 * 60);
const IDLE: Duration = Duration::from_secs(15 * 60);
const MOST: Duration = Duration::from_secs(12 * 3600);
const MAX_WAITING: usize = 3;
/// Envelopes on their way in one direction. When there are more, the oldest goes.
const MAX_QUEUE: usize = 24;
/// Wrong passwords of one address: this many are free, then it waits 15 s, 30 s, a minute and so on, up to an hour.
const FREE: u32 = 3;
const FORGIVEN: Duration = Duration::from_secs(24 * 3600);
const COOKIE: &str = "__Host-desk";

/// Everything here is in memory only.
pub struct Desk {
    /// Name and Argon2id hash of the one login. None: there is no dashboard.
    login: Option<(String, String)>,
    /// One password is checked at a time, so guessing can't take the machine away from the chats.
    checking: Semaphore,
    wrong: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    sessions: Mutex<Vec<Session>>,
}

struct Session {
    id: String,
    /// The hash of what is in the cookie.
    token: String,
    /// The browser's public key.
    key: String,
    open: bool,
    made: Instant,
    browser: Instant,
    app: Instant,
    /// The number of the last thing said to the browser.
    n: u64,
    /// To the browser, to the app.
    said: VecDeque<(u64, String)>,
    asks: VecDeque<(u64, String)>,
}

fn argon() -> Argon2<'static> {
    Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(64 << 10, 3, 1, None).expect("parameters"))
}

/// For `relay password`: one line for the file GHOSTING_DASHBOARD_FILE names.
pub fn hash(user: &str, password: &str) -> Result<String, String> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(format!("The password needs at least {MIN_PASSWORD} characters."));
    }
    if user.is_empty() || user.contains(':') {
        return Err("This name can't be used.".into());
    }
    let mut salt = [0; 16];
    getrandom::fill(&mut salt).map_err(|e| e.to_string())?;
    let salt = SaltString::encode_b64(&salt).map_err(|e| e.to_string())?;
    Ok(format!("{user}:{}", argon().hash_password(password.as_bytes(), &salt).map_err(|e| e.to_string())?))
}

fn random() -> Result<String, StatusCode> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

fn digest(token: &str) -> String {
    Sha256::digest(token).iter().map(|b| format!("{b:02x}")).collect()
}

fn push(q: &mut VecDeque<(u64, String)>, n: u64, sealed: String) {
    if q.len() == MAX_QUEUE {
        q.pop_front();
    }
    q.push_back((n, sealed));
}

/// How long after the `n`th wrong password in a row.
fn pause(n: u32) -> Duration {
    if n <= FREE { Duration::ZERO } else { Duration::from_secs(15 << (n - FREE - 1).min(8)).min(Duration::from_secs(3600)) }
}

impl Desk {
    /// `line`: what `hash` gave.
    pub fn new(line: Option<&str>) -> Self {
        let login = line.and_then(|l| l.trim().split_once(':')).filter(|(_, h)| PasswordHash::new(h).is_ok());
        Desk { login: login.map(|(u, h)| (u.into(), h.into())), checking: Semaphore::new(1), wrong: Mutex::default(), sessions: Mutex::default() }
    }

    /// Without those that are over.
    fn sessions(&self) -> std::sync::MutexGuard<'_, Vec<Session>> {
        let mut all = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
        all.retain(|s| if s.open { s.made.elapsed() < MOST && s.browser.elapsed() < IDLE && s.app.elapsed() < IDLE } else { s.made.elapsed() < WAIT });
        all
    }

    /// Counts a try before it is checked, so many at the same time gain nothing. Err: how many seconds to wait.
    fn try_from(&self, ip: IpAddr) -> Result<(), u64> {
        let mut w = self.wrong.lock().unwrap_or_else(|p| p.into_inner());
        w.retain(|_, (_, at)| at.elapsed() < FORGIVEN);
        let (n, at) = w.entry(whole(ip)).or_insert((0, Instant::now()));
        let left = pause(*n).saturating_sub(at.elapsed());
        if !left.is_zero() {
            return Err(left.as_secs() + 1);
        }
        (*n, *at) = (*n + 1, Instant::now());
        Ok(())
    }

    fn right(&self, ip: IpAddr) {
        self.wrong.lock().unwrap_or_else(|p| p.into_inner()).remove(&whole(ip));
    }
}

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/v2/dash", post(from_app))
        .route("/desk", get(|r: State<Shared>| file(r, "text/html; charset=utf-8", include_bytes!("dash/index.html"))))
        .route("/desk/dash.js", get(|r: State<Shared>| file(r, "text/javascript; charset=utf-8", include_bytes!("dash/dash.js"))))
        .route("/desk/dash.css", get(|r: State<Shared>| file(r, "text/css; charset=utf-8", include_bytes!("dash/dash.css"))))
        .route("/desk/box.wasm", get(|r: State<Shared>| file(r, "application/wasm", include_bytes!("dash/box.wasm"))))
        .route("/desk/login", post(login))
        .route("/desk/state", get(state))
        .route("/desk/ask", post(ask))
        .route("/desk/out", post(out))
}

const POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; connect-src 'self'; img-src 'self' blob:; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types 'none'";

async fn file(State(r): State<Shared>, kind: &'static str, body: &'static [u8]) -> Response {
    if r.dash.login.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let head = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "no-store"),
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::HeaderName::from_static("x-robots-tag"), "noindex"),
        (header::HeaderName::from_static("cross-origin-opener-policy"), "same-origin"),
        (header::HeaderName::from_static("cross-origin-resource-policy"), "same-origin"),
    ];
    (head, body).into_response()
}

// ---------- the browser ----------

/// Only our own page may ask. Browsers say where a request comes from; the cookie is SameSite=Strict besides.
fn from_our_page(h: &HeaderMap) -> Result<(), StatusCode> {
    h.get("sec-fetch-site").is_none_or(|v| v == "same-origin").then_some(()).ok_or(StatusCode::FORBIDDEN)
}

fn cookie(h: &HeaderMap) -> Option<String> {
    let all = h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'));
    all.filter_map(|c| c.trim().split_once('=')).find(|(k, _)| *k == COOKIE).map(|(_, v)| digest(v))
}

fn set_cookie(value: &str, age: u64) -> [(header::HeaderName, String); 1] {
    [(header::SET_COOKIE, format!("{COOKIE}={value}; Path=/; Max-Age={age}; Secure; HttpOnly; SameSite=Strict"))]
}

#[derive(Deserialize)]
struct Login {
    user: String,
    password: String,
    key: String,
}

async fn login(State(r): State<Shared>, Extension(ip): Extension<IpAddr>, h: HeaderMap, Json(l): Json<Login>) -> Result<Response, StatusCode> {
    from_our_page(&h)?;
    let (user, hash) = r.dash.login.clone().ok_or(StatusCode::NOT_FOUND)?;
    if l.password.len() > 1000 || l.key.len() > 2000 || proto::envelope::seal(&l.key, "", b"").is_err() {
        return Err(StatusCode::BAD_REQUEST);
    }
    if let Err(wait) = r.dash.try_from(ip) {
        return Ok((StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, wait.to_string())]).into_response());
    }
    let turn = tokio::time::timeout(Duration::from_secs(15), r.dash.checking.acquire()).await;
    let _turn = turn.ok().and_then(Result::ok).ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let good = tokio::task::spawn_blocking(move || PasswordHash::new(&hash).is_ok_and(|p| argon().verify_password(l.password.as_bytes(), &p).is_ok()));
    // A wrong name takes just as long and gets the same answer.
    if !good.await.unwrap_or(false) || l.user != user {
        return Err(StatusCode::UNAUTHORIZED);
    }
    r.dash.right(ip);
    let (id, token, now) = (random()?, random()?, Instant::now());
    let mut all = r.dash.sessions();
    if all.iter().filter(|s| !s.open).count() >= MAX_WAITING {
        let oldest = all.iter().position(|s| !s.open).expect("counted");
        all.remove(oldest);
    }
    all.push(Session { id, token: digest(&token), key: l.key, open: false, made: now, browser: now, app: now, n: 0, said: VecDeque::new(), asks: VecDeque::new() });
    drop(all);
    r.tell_owner();
    Ok((set_cookie(&token, MOST.as_secs()), StatusCode::OK).into_response())
}

#[derive(Deserialize)]
struct Since {
    #[serde(default)]
    got: u64,
}

#[derive(Serialize)]
struct Now {
    open: bool,
    /// Seconds since the owner's app was last heard.
    app: u64,
    said: Vec<(u64, String)>,
}

async fn state(State(r): State<Shared>, h: HeaderMap, Query(q): Query<Since>) -> Result<Response, StatusCode> {
    from_our_page(&h)?;
    let token = cookie(&h).ok_or(StatusCode::UNAUTHORIZED)?;
    let mut all = r.dash.sessions();
    let s = all.iter_mut().find(|s| s.token == token).ok_or(StatusCode::UNAUTHORIZED)?;
    s.browser = Instant::now();
    s.said.retain(|(n, _)| *n > q.got);
    let now = Now { open: s.open, app: s.app.elapsed().as_secs(), said: s.said.iter().cloned().collect() };
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(now)).into_response())
}

#[derive(Deserialize)]
struct Asked {
    n: u64,
    sealed: String,
}

async fn ask(State(r): State<Shared>, h: HeaderMap, Json(a): Json<Asked>) -> Result<StatusCode, StatusCode> {
    from_our_page(&h)?;
    let token = cookie(&h).ok_or(StatusCode::UNAUTHORIZED)?;
    let mut all = r.dash.sessions();
    let s = all.iter_mut().find(|s| s.token == token && s.open).ok_or(StatusCode::UNAUTHORIZED)?;
    push(&mut s.asks, a.n, a.sealed);
    drop(all);
    r.tell_owner();
    Ok(StatusCode::OK)
}

async fn out(State(r): State<Shared>, h: HeaderMap) -> Result<Response, StatusCode> {
    from_our_page(&h)?;
    let token = cookie(&h).unwrap_or_default();
    r.dash.sessions().retain(|s| s.token != token);
    r.tell_owner();
    Ok((set_cookie("", 0), StatusCode::OK).into_response())
}

// ---------- the owner's app ----------

async fn from_app(State(r): State<Shared>, Json(d): Json<Dash>) -> Result<Response, StatusCode> {
    if !Owner::ours().is_some_and(|o| o.lets_in(&d.door)) {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut all = r.dash.sessions();
    let find = |id: &str, open: bool| all.iter().position(|s| s.id == id && s.open == open).ok_or(StatusCode::NOT_FOUND);
    match d.what {
        Knock::Look { live, got } => {
            let mut door = Door { waiting: all.iter().filter(|s| !s.open).map(|s| (s.id.clone(), s.key.clone())).collect(), ..Default::default() };
            if let Some(s) = live.and_then(|id| all.iter_mut().find(|s| s.id == id && s.open)) {
                s.app = Instant::now();
                s.asks.retain(|(n, _)| *n > got);
                (door.live, door.asks) = (true, s.asks.iter().cloned().collect());
            }
            return Ok(Json(door).into_response());
        }
        Knock::Answer { id, sealed } => {
            let at = find(&id, false)?;
            match sealed {
                None => drop(all.remove(at)),
                Some(first) => {
                    let s = &mut all[at];
                    (s.open, s.app) = (true, Instant::now());
                    s.n = 1;
                    push(&mut s.said, 1, first);
                    // One dashboard at a time.
                    all.retain(|s| s.id == id || !s.open);
                }
            }
        }
        Knock::Say { id, sealed } => {
            let at = find(&id, true)?;
            let s = &mut all[at];
            s.app = Instant::now();
            s.n += 1;
            let n = s.n;
            push(&mut s.said, n, sealed);
        }
        Knock::End { id } => all.retain(|s| s.id != id),
    }
    Ok(StatusCode::OK.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guessing_gets_slower_and_a_hash_is_no_password() {
        assert_eq!([0, 3, 4, 5, 6, 40].map(|n| pause(n).as_secs()), [0, 0, 15, 30, 60, 3600]);
        assert!(hash("dev", "too short").is_err() && hash("", "long enough password").is_err());
        let d = Desk::new(Some(&hash("dev", "long enough password").unwrap()));
        assert!(d.login.as_ref().is_some_and(|(u, h)| u == "dev" && h.starts_with("$argon2id$") && !h.contains("password")));
        assert!(Desk::new(None).login.is_none() && Desk::new(Some("")).login.is_none() && Desk::new(Some("dev:junk")).login.is_none());
        let (a, b): (IpAddr, IpAddr) = ("192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap());
        assert!((0..=FREE).all(|_| d.try_from(a).is_ok()), "one more than the free ones, then it waits");
        assert!(d.try_from(a).is_err_and(|s| s <= 16) && d.try_from(b).is_ok());
        d.right(a);
        assert!(d.try_from(a).is_ok());
    }
}
