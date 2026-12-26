//! Tickets: from the app, for the desk, and as plain web pages for people who have no working app.
use crate::{status, store::Put, Shared};
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, HeaderName, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Extension, Form, Json, Router,
};
use proto::{
    desk::{self, Add, After, Ask, Board, Desk, Get, Inbox, Note, Owner, Signed, What, KINDS, MAX_NOTE},
    envelope, valid_blob, MAX_ENVELOPE,
};
use std::net::IpAddr;

/// Notes one address may leave at once, and how many seconds until it may leave another.
pub const NOTES: f32 = 20.0;
pub const NOTE_EVERY: f32 = 60.0;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/v2/ticket/add", post(add))
        .route("/v2/ticket/get", post(read))
        .route("/v2/desk", post(at_desk))
        .route("/v2/board", post(board))
        .route("/v2/board/put", post(put_board))
        .route("/ticket", post(web_new))
        .route("/ticket/{key}", get(web_read).post(web_more))
}

/// Where reports go now. None: the owner hasn't set up a desk.
fn desk_of(r: &Shared) -> Option<Desk> {
    r.board.lock().unwrap().0.desks.first().cloned()
}

/// The board, if there is a newer one than the app has.
async fn board(State(r): State<Shared>, Json(a): Json<After>) -> Response {
    let b = r.board.lock().unwrap();
    match &b.1 {
        Some(s) if b.0.seq > a.seq => Json(s).into_response(),
        _ => StatusCode::OK.into_response(),
    }
}

async fn put_board(State(r): State<Shared>, Json(s): Json<Signed>) -> Result<StatusCode, StatusCode> {
    let new: Board = Owner::ours().and_then(|o| o.read(&s)).filter(Board::sane).ok_or(StatusCode::FORBIDDEN)?;
    // Under the database's lock, so of two at the same time the newer one stays.
    let me = r.clone();
    r.db(move |db| {
        let newer = new.seq > me.board.lock().unwrap().0.seq;
        if newer {
            db.put_board(&s)?;
            *me.board.lock().unwrap() = (new, Some(s));
        }
        Ok(if newer { StatusCode::OK } else { StatusCode::CONFLICT })
    })
    .await
}

fn valid(a: &Add) -> bool {
    valid_blob(&a.ticket) && (1..=64).contains(&a.id.len()) && a.sealed.len() <= MAX_ENVELOPE
}

async fn add(State(r): State<Shared>, Extension(ip): Extension<IpAddr>, Json(a): Json<Add>) -> Result<StatusCode, StatusCode> {
    desk_of(&r).ok_or(StatusCode::NOT_FOUND)?;
    if !valid(&a) {
        return Err(StatusCode::BAD_REQUEST);
    }
    keep(&r, ip, a, None).await
}

async fn keep(r: &Shared, ip: IpAddr, a: Add, theirs: Option<String>) -> Result<StatusCode, StatusCode> {
    if !r.may_store(ip) || !r.may_note(ip) {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    r.stored(ip, a.sealed.len());
    let more = a.more;
    let put = r.db(move |s| s.report(&a, theirs.as_deref())).await?;
    if put == Put::Ok && !more {
        r.tell_desk();
    }
    Ok(status(put))
}

async fn read(State(r): State<Shared>, Json(g): Json<Get>) -> Result<Response, StatusCode> {
    let t = r.db(move |s| s.thread(&g.ticket, g.after, false)).await?;
    Ok(Json(t.ok_or(StatusCode::NOT_FOUND)?).into_response())
}

async fn at_desk(State(r): State<Shared>, Json(a): Json<Ask>) -> Result<Response, StatusCode> {
    let seq = {
        let b = r.board.lock().unwrap();
        if !b.0.lets_in(&a.door) {
            return Err(StatusCode::FORBIDDEN);
        }
        b.0.seq
    };
    let changed = match &a.what {
        What::Answer { ticket, .. } | What::Close { ticket, .. } | What::Delete { ticket } => Some(ticket.clone()),
        What::List | What::Get { .. } => None,
    };
    let done = |()| StatusCode::OK.into_response();
    let answer = match a.what {
        What::List => r.db(|s| s.tickets()).await.map(|heads| Json(Inbox { seq, heads }).into_response()),
        What::Get { ticket } => Ok(Json(r.db(move |s| s.thread(&ticket, 0, true)).await?.ok_or(StatusCode::NOT_FOUND)?).into_response()),
        What::Answer { ticket, id, mine, theirs } => {
            let a = Add { ticket, id, sealed: theirs, more: false };
            if !valid(&a) || mine.len() > MAX_ENVELOPE {
                return Err(StatusCode::BAD_REQUEST);
            }
            r.db(move |s| s.answer(&a, &mine)).await.map(|p| status(p).into_response())
        }
        What::Close { ticket, closed } => r.db(move |s| s.close(&ticket, closed)).await.map(done),
        What::Delete { ticket } => r.db(move |s| s.delete_ticket(&ticket)).await.map(done),
    };
    if let Some(t) = changed.filter(|_| answer.as_ref().is_ok_and(|a| a.status().is_success())) {
        r.tell_reporter(&t);
        r.tell_desk();
    }
    answer
}

// ---------- the website ----------

#[derive(serde::Deserialize)]
struct Filled {
    #[serde(default)]
    kind: String,
    text: String,
    #[serde(default)]
    lang: String,
    /// Not shown to people. Only programs fill it in.
    #[serde(default)]
    website: String,
}

/// Which language a page is in.
#[derive(Clone, Copy)]
struct Lang(bool);

impl Lang {
    fn of(h: &HeaderMap, said: &str) -> Lang {
        Lang(said == "th" || said != "en" && h.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()).is_some_and(|l| l.starts_with("th")))
    }

    fn say(self, en: &'static str, th: &'static str) -> &'static str {
        if self.0 { th } else { en }
    }

    fn code(self) -> &'static str {
        self.say("en", "th")
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn page(l: Lang, code: StatusCode, title: &str, main: &str) -> Response {
    // `main` last: what people wrote must not be searched for places to fill in.
    let html = include_str!("ticket.html").replace("{lang}", l.code()).replace("{title}", title).replace("{main}", main);
    let head = [
        (header::CACHE_CONTROL, "no-store"),
        (HeaderName::from_static("x-robots-tag"), "noindex"),
        (header::REFERRER_POLICY, "no-referrer"),
    ];
    (code, head, Html(html)).into_response()
}

fn sorry(l: Lang, code: StatusCode) -> Response {
    let why = match code {
        StatusCode::NOT_FOUND => l.say("There is no such report. Closed ones are deleted after 30 days.", "ไม่พบเรื่องนี้ เรื่องที่ปิดแล้วจะถูกลบหลัง 30 วัน"),
        StatusCode::TOO_MANY_REQUESTS => l.say("Too many reports from your network. Please try again in a few minutes.", "มีการส่งจากเครือข่ายของคุณมากเกินไป ลองใหม่ในอีกไม่กี่นาที"),
        StatusCode::BAD_REQUEST => l.say("Write something, up to 10,000 characters.", "กรุณาพิมพ์ข้อความ ไม่เกิน 10,000 ตัวอักษร"),
        _ => l.say("It couldn't be sent. Please try again later.", "ส่งไม่ได้ในตอนนี้ กรุณาลองใหม่ภายหลัง"),
    };
    page(l, code, l.say("That didn't work", "ทำรายการไม่สำเร็จ"), &format!("<p>{why}</p>\n<p><a href=\"/{}/support/\">{}</a></p>", l.code(), l.say("Back to the form", "กลับไปที่ฟอร์ม")))
}

/// Seals what was written, for the desk and for the reporter's own page, and forgets it.
async fn write(r: &Shared, ip: IpAddr, h: &HeaderMap, key: &str, f: &Filled) -> Result<(), StatusCode> {
    // A form on somebody else's page can't make its visitors write to us.
    let elsewhere = h.get("sec-fetch-site").is_some_and(|v| v != "same-origin");
    let text = f.text.trim().replace("\r\n", "\n");
    if elsewhere || !f.website.is_empty() || text.is_empty() || text.chars().count() > MAX_NOTE {
        return Err(StatusCode::BAD_REQUEST);
    }
    let d = desk_of(r).ok_or(StatusCode::NOT_FOUND)?;
    let public = envelope::public(key).ok_or(StatusCode::NOT_FOUND)?;
    let ticket = desk::name(&public);
    let kind = KINDS.into_iter().find(|k| *k == f.kind).unwrap_or("other").to_string();
    let n = Note { text, kind, key: public.clone(), info: format!("{} · {}", "ghostrelay.link", Lang::of(h, &f.lang).code()), ..Default::default() };
    let broken = |_| StatusCode::INTERNAL_SERVER_ERROR;
    let sealed = d.seal(&ticket, &n).map_err(broken)?;
    let theirs = envelope::seal(&public, &ticket, &serde_json::to_vec(&n).expect("serialize")).map_err(broken)?;
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    match keep(r, ip, Add { ticket, id: format!("{:032x}", u128::from_ne_bytes(id)), sealed, more: false }, Some(theirs)).await? {
        StatusCode::OK => Ok(()),
        other => Err(other),
    }
}

/// To the reporter's page, so that reloading it sends nothing again.
fn go(l: Lang, key: &str) -> Response {
    let to = format!("/ticket/{}?{}", desk::link_part(key).unwrap_or_default(), l.code());
    (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response()
}

async fn web_new(State(r): State<Shared>, Extension(ip): Extension<IpAddr>, h: HeaderMap, Form(f): Form<Filled>) -> Response {
    let (l, key) = (Lang::of(&h, &f.lang), envelope::keypair().0);
    match write(&r, ip, &h, &key, &f).await {
        Ok(()) => go(l, &key),
        Err(code) => sorry(l, code),
    }
}

async fn web_more(State(r): State<Shared>, Extension(ip): Extension<IpAddr>, Path(part): Path<String>, h: HeaderMap, Form(f): Form<Filled>) -> Response {
    let l = Lang::of(&h, &f.lang);
    let Some(key) = desk::from_link(&part) else { return sorry(l, StatusCode::NOT_FOUND) };
    // Going on with one, never starting another under a name somebody chose.
    let ticket = envelope::public(&key).map(|p| desk::name(&p)).unwrap_or_default();
    if !matches!(r.db(move |s| s.thread(&ticket, i64::MAX, false)).await, Ok(Some(_))) {
        return sorry(l, StatusCode::NOT_FOUND);
    }
    match write(&r, ip, &h, &key, &f).await {
        Ok(()) => go(l, &key),
        Err(code) => sorry(l, code),
    }
}

async fn web_read(State(r): State<Shared>, Path(part): Path<String>, uri: axum::http::Uri, h: HeaderMap) -> Response {
    let l = Lang::of(&h, uri.query().unwrap_or_default());
    let found = async {
        let key = desk::from_link(&part)?;
        let ticket = desk::name(&envelope::public(&key)?);
        let t = ticket.clone();
        Some((r.db(move |s| s.thread(&t, 0, false)).await.ok()??, key, ticket))
    };
    let desks = r.board.lock().unwrap().0.desks.clone();
    let Some((thread, key, ticket)) = found.await else { return sorry(l, StatusCode::NOT_FOUND) };
    let notes: String = thread.notes.iter().filter_map(|k| {
        let n: Note = if k.desk { desk::answer_from(&desks, &key, &k.sealed)? } else { serde_json::from_slice(&envelope::open(&key, &ticket, &k.sealed)?).ok()? };
        let (class, who) = if k.desk { ("desk", "Ghosting") } else { ("me", l.say("You", "คุณ")) };
        Some(format!("<li class=\"{class}\"><b>{who}</b><p>{}</p></li>\n", escape(&n.text).replace('\n', "<br>")))
    }).collect();
    let state = if thread.closed {
        l.say("Closed. It will be deleted 30 days after the last note. Writing again opens it again.", "ปิดเรื่องแล้ว และจะถูกลบหลังข้อความล่าสุด 30 วัน ถ้าเขียนเพิ่มจะเปิดเรื่องอีกครั้ง")
    } else {
        l.say("Open. Answers appear on this page.", "กำลังดำเนินการ คำตอบจะขึ้นในหน้านี้")
    };
    let main = format!(
        "<p class=\"note\"><strong>{}</strong> {}</p>\n<p>{state}</p>\n<ol>\n{notes}</ol>\n\
         <form method=\"post\" action=\"/ticket/{part}\">\n<input type=\"hidden\" name=\"lang\" value=\"{}\">\n\
         <label for=\"text\">{}</label>\n<textarea id=\"text\" name=\"text\" rows=\"5\" maxlength=\"{MAX_NOTE}\" required></textarea>\n\
         <p class=\"send\"><button class=\"button\">{}</button> <a href=\"/ticket/{part}?{}\">{}</a></p>\n</form>",
        l.say("Save this page's address.", "เก็บที่อยู่ของหน้านี้ไว้"),
        l.say("It is the only way back to your report, and whoever has it can read it.", "เป็นทางเดียวที่จะกลับมาดูเรื่องนี้ และใครมีลิงก์ก็อ่านได้"),
        l.code(),
        l.say("Add something", "เขียนเพิ่มเติม"),
        l.say("Send", "ส่ง"),
        l.code(),
        l.say("Look for answers", "ดูว่ามีคำตอบหรือยัง"),
    );
    page(l, StatusCode::OK, l.say("Your report", "เรื่องที่คุณแจ้ง"), &main)
}
