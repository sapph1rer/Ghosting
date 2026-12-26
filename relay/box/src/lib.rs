//! Three functions for the dashboard's script: a key pair, sealing and opening. Nothing here is written for the browser
//! but the way in and out: texts go through memory the script asks for with `room`, answers wait in `ANSWER`.
#[allow(dead_code)]
#[path = "../../../proto/src/envelope.rs"]
mod envelope;

use std::cell::RefCell;

thread_local!(static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(vec![]) });

#[link(wasm_import_module = "env")]
extern "C" {
    /// `crypto.getRandomValues`.
    fn random(to: *mut u8, len: usize);
}

#[no_mangle]
unsafe extern "Rust" fn __getrandom_v03_custom(to: *mut u8, len: usize) -> Result<(), getrandom::Error> {
    random(to, len);
    Ok(())
}

#[no_mangle]
pub extern "C" fn room(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// Takes back what `room` gave.
unsafe fn take(at: *mut u8, len: usize) -> Vec<u8> {
    Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)).into_vec()
}

unsafe fn text(at: *mut u8, len: usize) -> String {
    String::from_utf8(take(at, len)).unwrap_or_default()
}

/// The answer's length, or -1 for none.
fn answer(a: Option<Vec<u8>>) -> i32 {
    a.map_or(-1, |a| {
        let n = a.len() as i32;
        ANSWER.set(a);
        n
    })
}

#[no_mangle]
pub extern "C" fn result() -> *const u8 {
    ANSWER.with_borrow(|a| a.as_ptr())
}

/// "secret public"
#[no_mangle]
pub extern "C" fn keypair() -> i32 {
    let (secret, public) = envelope::keypair();
    answer(Some(format!("{secret} {public}").into_bytes()))
}

/// # Safety
/// Each pair is what `room` gave and the length asked for.
#[no_mangle]
pub unsafe extern "C" fn seal(key: *mut u8, key_len: usize, to: *mut u8, to_len: usize, msg: *mut u8, msg_len: usize) -> i32 {
    answer(envelope::seal(&text(key, key_len), &text(to, to_len), &take(msg, msg_len)).ok().map(String::into_bytes))
}

/// # Safety
/// As with `seal`.
#[no_mangle]
pub unsafe extern "C" fn open(key: *mut u8, key_len: usize, me: *mut u8, me_len: usize, sealed: *mut u8, sealed_len: usize) -> i32 {
    answer(envelope::open(&text(key, key_len), &text(me, me_len), &text(sealed, sealed_len)))
}
