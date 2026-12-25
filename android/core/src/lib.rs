//! cogitata inside the Android app.
//!
//! The Java side of the app knows screens and touch. Everything it shows
//! of a book comes from here: [`Reading`] is one open book, and the
//! bridge (`bridge.rs`, built for Android only) lets Java call it.
//!
//! This crate is the composition root for Android, as `gui.rs` is for the
//! window: the only place that chooses the formats, the fonts of the
//! device and where notes are kept. Below it everything is the desktop's
//! core, unchanged.

mod book;
#[cfg(target_os = "android")]
mod bridge;
mod fonts;
mod reading;
mod view;
mod wire;

pub use fonts::DeviceFonts;
pub use reading::{ago, cover, keep_fonts_in, texts, Outcome, Reading, Refusal};
pub use view::View;
