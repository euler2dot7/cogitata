//! The bridge: the functions that the Java class `it.golovchenko.cogitata.Core`
//! declares `native`.
//!
//! This is the one place with `unsafe` in cogitata: Java hands over raw
//! pointers, and its own functions are reached through a table of them.
//! The bridge is kept thin for that reason. It takes bytes and numbers
//! apart, calls [`Reading`], and packs the answer; every rule is there.
//!
//! - Text crosses as UTF-8 in byte arrays, both ways.
//! - A book is a number to Java: the address of its [`Reading`].
//! - A page is painted straight into the pixels of a Java `Bitmap`.
//! - A fault inside (a panic) is caught here: the app is told, and lives.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::Mutex;

use cogitata_locale::Language;
use cogitata_model::{Locator, Position};
use cogitata_render::PixelOrder;

use crate::reading::{Reading, Refusal};
use crate::view::View;
use crate::wire::refused;
use crate::{fonts, wire, words};

/// `JNIEnv*`: a pointer to a pointer to Java's table of functions.
type Env = *mut *const *const c_void;
/// Any Java object: an array of bytes, a bitmap, a class.
type Object = *mut c_void;

// Where the functions used here are in the table (`jni.h` of the NDK;
// the order is part of Java's promise and does not change).
const GET_ARRAY_LENGTH: usize = 171;
const NEW_BYTE_ARRAY: usize = 176;
const GET_BYTE_ARRAY_REGION: usize = 200;
const SET_BYTE_ARRAY_REGION: usize = 208;

/// What a `Bitmap` is, as `android/bitmap.h` tells it.
#[repr(C)]
struct BitmapInfo {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

/// Four bytes a pixel: red, green, blue, alpha.
const RGBA_8888: i32 = 1;

#[link(name = "jnigraphics")]
extern "C" {
    fn AndroidBitmap_getInfo(env: Env, bitmap: Object, info: *mut BitmapInfo) -> i32;
    fn AndroidBitmap_lockPixels(env: Env, bitmap: Object, pixels: *mut *mut c_void) -> i32;
    fn AndroidBitmap_unlockPixels(env: Env, bitmap: Object) -> i32;
}

/// Why the last book was not opened: its kind and the words for it.
static REFUSED: Mutex<(u8, String)> = Mutex::new((0, String::new()));

/// One of Java's functions, by its place in the table.
///
/// # Safety
/// `env` must be the pointer Java gave to the function running now, and
/// `F` the type that `jni.h` gives the function at `index`.
unsafe fn java<F: Copy>(env: Env, index: usize) -> F {
    debug_assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*const c_void>());
    let function = (*env).add(index);
    std::mem::transmute_copy(&*function)
}

/// The bytes of a Java `byte[]`; none for `null`.
///
/// # Safety
/// As for [`java`]; `array` must be a `byte[]` or null.
unsafe fn bytes(env: Env, array: Object) -> Vec<u8> {
    if array.is_null() {
        return Vec::new();
    }
    let length: extern "system" fn(Env, Object) -> i32 = java(env, GET_ARRAY_LENGTH);
    let region: extern "system" fn(Env, Object, i32, i32, *mut u8) = java(env, GET_BYTE_ARRAY_REGION);
    let mut out = vec![0u8; length(env, array).max(0) as usize];
    region(env, array, 0, out.len() as i32, out.as_mut_ptr());
    out
}

/// Text from Java. What is not UTF-8 in it is replaced, not refused.
///
/// # Safety
/// As for [`bytes`].
unsafe fn text(env: Env, array: Object) -> String {
    String::from_utf8_lossy(&bytes(env, array)).into_owned()
}

/// A new Java `byte[]` holding `data`; null if Java has no memory for it.
///
/// # Safety
/// As for [`java`].
unsafe fn array(env: Env, data: &[u8]) -> Object {
    let new: extern "system" fn(Env, i32) -> Object = java(env, NEW_BYTE_ARRAY);
    let fill: extern "system" fn(Env, Object, i32, i32, *const u8) = java(env, SET_BYTE_ARRAY_REGION);
    let Ok(length) = i32::try_from(data.len()) else { return std::ptr::null_mut() };
    let out = new(env, length);
    if !out.is_null() {
        fill(env, out, 0, length, data.as_ptr());
    }
    out
}

/// Let `paint` fill the pixels of a bitmap. `in_order`: it paints them in
/// the order Android keeps them in ([`ANDROID`]); else as `0x00RRGGBB`,
/// and they are put in that order afterwards - one more pass over all of
/// them, which a page that follows a finger cannot afford. `false` if the
/// bitmap is not one of four bytes a pixel, or `paint` says so.
///
/// # Safety
/// As for [`java`]; `bitmap` must be an `android.graphics.Bitmap`.
unsafe fn with_pixels(
    env: Env,
    bitmap: Object,
    in_order: bool,
    paint: impl FnOnce(&mut [u32], u32, u32) -> bool,
) -> bool {
    let mut info = BitmapInfo { width: 0, height: 0, stride: 0, format: 0, flags: 0 };
    if bitmap.is_null() || AndroidBitmap_getInfo(env, bitmap, &mut info) != 0 {
        return false;
    }
    if info.format != RGBA_8888 || info.stride != info.width * 4 || info.width == 0 || info.height == 0 {
        return false;
    }
    let mut address: *mut c_void = std::ptr::null_mut();
    if AndroidBitmap_lockPixels(env, bitmap, &mut address) != 0 || address.is_null() {
        return false;
    }
    let count = info.width as usize * info.height as usize;
    let painted = if address.align_offset(std::mem::align_of::<u32>()) == 0 {
        // SAFETY: the bitmap is locked, so Java keeps these `count`
        // pixels of four bytes where they are until it is unlocked, and
        // nothing else writes to them.
        let pixels = std::slice::from_raw_parts_mut(address.cast::<u32>(), count);
        // A fault while painting must still unlock the bitmap.
        let painted = catch_unwind(AssertUnwindSafe(|| paint(pixels, info.width, info.height)));
        if !in_order {
            for pixel in pixels.iter_mut() {
                *pixel = ANDROID.from_rgb(*pixel);
            }
        }
        painted
    } else {
        Ok(false)
    };
    AndroidBitmap_unlockPixels(env, bitmap);
    match painted {
        Ok(painted) => painted,
        Err(fault) => std::panic::resume_unwind(fault),
    }
}

/// The order Android keeps the pixels of a bitmap in: the bytes red,
/// green, blue, alpha.
const ANDROID: PixelOrder = PixelOrder::Rgba;

/// The book behind a number from Java, if it is one that may be used.
///
/// # Safety
/// `book` must be 0 or a number that `open` gave and `close` has not
/// taken back. The app keeps to that by using a book on one thread only
/// and forgetting the number when it closes it.
unsafe fn book<'a>(book: i64) -> Option<&'a mut Reading> {
    (book as *mut Reading).as_mut().filter(|reading| reading.is_usable())
}

/// Do something with a book; `otherwise` if there is no such book, or a
/// fault is caught, after which the book is not used again.
///
/// # Safety
/// As for [`book`].
unsafe fn with_book<T>(number: i64, otherwise: T, act: impl FnOnce(&mut Reading) -> T) -> T {
    let Some(reading) = book(number) else { return otherwise };
    match catch_unwind(AssertUnwindSafe(|| act(reading))) {
        Ok(done) => done,
        Err(_) => {
            if let Some(reading) = (number as *mut Reading).as_mut() {
                reading.give_up();
            }
            otherwise
        }
    }
}

fn place(words: &str) -> Option<Locator> {
    let numbers: Vec<u64> = words.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    let &[chapter, block, inline, byte] = &numbers[..] else { return None };
    let position = Position { block: block as u32, inline: inline as u32, byte: byte as u32 };
    Some(Locator { chapter: chapter as usize, position })
}

// ----- What Java calls ------------------------------------------------------

/// Speak the language of the device, and give the texts of the interface.
/// `fonts`: the folder where the reader's own font files are kept.
/// Android before 5.0 has no `dl_iterate_phdr` on ARM, and the library
/// would not be loaded there for want of it: Rust's standard library
/// names it, to put names to the trace of a fault. Here it finds
/// nothing. A fault is caught all the same (on ARM that goes by another
/// way); only its trace has no names, and none is shown anyway.
#[cfg(target_arch = "arm")]
#[no_mangle]
pub extern "C" fn dl_iterate_phdr(_each: *const c_void, _data: *mut c_void) -> i32 {
    0
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_init(
    env: Env,
    _class: Object,
    locale: Object,
    fonts: Object,
) -> Object {
    let (locale, own) = (text(env, locale), text(env, fonts));
    let texts = catch_unwind(|| {
        cogitata_locale::speak(Language::named(&locale).unwrap_or(&Language::all()[0]));
        fonts::keep_fonts_in(Path::new(&own));
        wire::texts()
    });
    array(env, texts.unwrap_or_default().as_bytes())
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_ago(
    env: Env,
    _class: Object,
    seconds: i64,
) -> Object {
    let words = catch_unwind(|| words::ago(seconds.max(0) as u64)).unwrap_or_default();
    array(env, words.as_bytes())
}

/// Open a book. 0 if it cannot be read; `error` then says why.
#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_open(
    env: Env,
    _class: Object,
    path: Object,
    name: Object,
    notes: Object,
    view: Object,
    at: Object,
    password: Object,
    as_text: u8,
) -> i64 {
    let (path, name, notes) = (text(env, path), text(env, name), text(env, notes));
    let (view, at, password) = (text(env, view), text(env, at), text(env, password));
    let opened = catch_unwind(|| {
        let unreadable = || Refusal { kind: refused::UNREADABLE as u8, words: String::new() };
        let view = View::parse(&view).ok_or_else(unreadable)?;
        let notes = (!notes.is_empty()).then(|| Path::new(&notes));
        Reading::open(Path::new(&path), &name, notes, view, place(&at), &password, as_text != 0)
    });
    let refused = match opened {
        Ok(Ok(reading)) => return Box::into_raw(Box::new(reading)) as i64,
        Ok(Err(refusal)) => (refusal.kind, refusal.words),
        Err(_) => (0, String::new()),
    };
    if let Ok(mut kept) = REFUSED.lock() {
        *kept = refused;
    }
    0
}

/// Why the last book was not opened: a digit for the kind (0 it cannot be
/// read, 1 it wants a password, 2 the password is wrong), then the words.
#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_error(env: Env, _class: Object) -> Object {
    let (kind, words) = REFUSED.lock().map(|kept| kept.clone()).unwrap_or_default();
    array(env, format!("{kind}{words}").as_bytes())
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_close(
    _env: Env,
    _class: Object,
    number: i64,
) {
    let reading = number as *mut Reading;
    if !reading.is_null() {
        // SAFETY: `open` made it with `Box::into_raw`, and the app closes
        // a book once. A fault while it is taken apart is not passed on.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(Box::from_raw(reading))));
    }
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_view(
    env: Env,
    _class: Object,
    number: i64,
    view: Object,
) {
    let view = text(env, view);
    with_book(number, (), |reading| {
        if let Some(view) = View::parse(&view) {
            reading.set_view(view);
        }
    });
}

/// Paint what is in view. 1 if it was painted; 0 if not; -1 if the book
/// cannot be used any more.
#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_paint(
    env: Env,
    _class: Object,
    number: i64,
    bitmap: Object,
) -> i32 {
    with_book(number, -1, |reading| {
        // SAFETY: Java gave `env` and `bitmap` to this call.
        i32::from(unsafe {
            with_pixels(env, bitmap, true, |pixels, width, height| {
                reading.paint_as(pixels, width, height, ANDROID)
            })
        })
    })
}

/// How a page is named among all the pages of a book ("12 / 340"): for
/// a page the reader is not on yet, as a slider passes it.
#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_label(
    env: Env,
    _class: Object,
    page: i32,
    pages: i32,
    exact: u8,
) -> Object {
    let (page, pages) = (page.max(0) as usize, pages.max(0) as usize);
    let label = catch_unwind(|| words::label(page, pages, exact != 0)).unwrap_or_default();
    array(env, label.as_bytes())
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_state(
    env: Env,
    _class: Object,
    number: i64,
) -> Object {
    let state = with_book(number, String::new(), Reading::state);
    array(env, state.as_bytes())
}

/// Do something (`wire::ask`). What came of it ([`crate::reading::Outcome`]);
/// -1 if the book cannot be used any more.
#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_act(
    _env: Env,
    _class: Object,
    number: i64,
    what: i32,
    x: f32,
    y: f32,
    id: i64,
) -> i64 {
    with_book(number, -1, |reading| reading.act(what, x, y, id).code())
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_list(
    env: Env,
    _class: Object,
    number: i64,
    which: i32,
) -> Object {
    let list = with_book(number, String::new(), |reading| reading.list(which));
    array(env, list.as_bytes())
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_text(
    env: Env,
    _class: Object,
    number: i64,
    which: i32,
    id: i64,
) -> Object {
    let words = with_book(number, String::new(), |reading| reading.text(which, id.max(0) as u64));
    array(env, words.as_bytes())
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_note(
    env: Env,
    _class: Object,
    number: i64,
    id: i64,
    note: Object,
) -> i32 {
    let note = text(env, note);
    with_book(number, -1, |reading| i32::from(reading.set_note(id.max(0) as u64, &note)))
}

#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_find(
    env: Env,
    _class: Object,
    number: i64,
    words: Object,
    forward: u8,
) -> i32 {
    let words = text(env, words);
    with_book(number, -1, |reading| i32::from(reading.find(&words, forward != 0)))
}

/// Paint the note that a tap called up, on a bitmap of its size.
#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_paintNote(
    env: Env,
    _class: Object,
    number: i64,
    bitmap: Object,
) -> i32 {
    with_book(number, -1, |reading| {
        // SAFETY: Java gave `env` and `bitmap` to this call.
        i32::from(unsafe {
            with_pixels(env, bitmap, true, |pixels, w, h| reading.paint_note_as(pixels, w, h, ANDROID))
        })
    })
}

/// Paint a small picture of a book, to know it by in a list: its cover
/// or its first page. What it is called and by whom comes back; null if
/// it is no book that can be read.
#[no_mangle]
pub unsafe extern "system" fn Java_it_golovchenko_cogitata_Core_cover(
    env: Env,
    _class: Object,
    path: Object,
    name: Object,
    bitmap: Object,
) -> Object {
    let (path, name) = (text(env, path), text(env, name));
    let mut told = None;
    let painted = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Java gave `env` and `bitmap` to this call.
        unsafe {
            with_pixels(env, bitmap, false, |pixels, w, h| {
                told = crate::cover::cover(Path::new(&path), &name, pixels, w, h);
                told.is_some()
            })
        }
    }));
    match (painted, told) {
        (Ok(true), Some(told)) => array(env, told.as_bytes()),
        _ => std::ptr::null_mut(),
    }
}
