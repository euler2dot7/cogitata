//! A terminal front end for cogitata: the book as characters in cells.
//!
//! Nothing here knows a book format, and the reading itself - turning
//! pages, following notes, searching, marking - is the same
//! [`cogitata_engine::Session`] the window uses. This crate adds what a
//! terminal needs, each part behind its own small interface:
//!
//! * [`CellMetrics`] - the terminal's "font": one cell a letter, one row
//!   a line. Given this, the layout engine sets pages for a terminal.
//! * [`Plain`] - any book, with its measures made whole numbers of cells.
//! * [`Grid`] and [`Painter`] - a screen of cells, and the escape
//!   sequences that show it; [`Palette`] - colours by what they are for.
//! * [`Decoder`] - the bytes of keys and mouse, as [`Event`]s;
//!   [`command_for`] - keys as [`Command`]s.
//! * [`Panel`], [`Progress`] and the other drawing parts - components
//!   that draw into a grid.
//! * [`Reader`] - the controller: events in, a grid out.
//! * [`Console`] and [`Terminal`] - the terminal itself, and [`run`],
//!   the loop that ties a reader to one.
//!
//! Only [`Terminal`] touches a real terminal; everything else is plain
//! data in and out, and is tested that way.

mod command;
mod grid;
mod help;
mod input;
mod metrics;
mod page;
mod palette;
mod panel;
mod plain;
mod reader;
mod status;
mod terminal;
mod width;

use std::io;
use std::time::Duration;

pub use command::{command_for, Command, HelpSection, HELP};
pub use grid::{Cell, ColorDepth, Grid, Paint, Painter, Style};
pub use input::{Decoder, Event, Key, Mouse};
pub use metrics::CellMetrics;
pub use palette::{Palette, THEMES};
pub use panel::{Panel, Row, Tab};
pub use plain::Plain;
pub use reader::{Outcome, Preferences, Reader};
pub use status::Progress;
pub use terminal::{Arrival, Console, Terminal};

/// How long the rest of a key's sequence may take to arrive. An Esc
/// with nothing after it for this long was the Esc key.
const SEQUENCE_WAIT: Duration = Duration::from_millis(25);
/// How long input is waited for before each chapter whose pages are counted.
const COUNT_WAIT: Duration = Duration::from_millis(1);
/// How often the size of the terminal is looked at, for terminals that
/// do not report a change themselves.
const SIZE_CHECK: Duration = Duration::from_millis(250);

/// Read with `reader` on `console` until the user leaves or the
/// terminal goes away.
///
/// The loop sleeps until there is input. Terminals that report changes
/// of size themselves are waited on without end; for the others the
/// size is looked at four times a second.
pub fn run(reader: &mut Reader, console: &mut dyn Console, depth: ColorDepth) -> io::Result<()> {
    let mut painter = Painter::new(depth);
    let mut decoder = Decoder::default();
    let (mut bytes, mut events, mut out) = (Vec::new(), Vec::new(), String::new());
    let mut grid = Grid::new(0, 0);
    let mut reports_size = false;
    let mut dirty = true;

    loop {
        let (columns, rows) = console.size()?;
        dirty |= reader.resize(columns, rows);
        if dirty {
            if (grid.width(), grid.height()) != (usize::from(columns), usize::from(rows)) {
                grid = Grid::new(usize::from(columns), usize::from(rows));
            }
            reader.paint(&mut grid);
            if reader.take_repaint() {
                painter.invalidate();
            }
            out.clear();
            painter.frame(&grid, &mut out);
            if let Some(text) = reader.take_clipboard() {
                copy(&text, &mut out);
            }
            console.write(out.as_bytes())?;
            dirty = false;
        }

        // While no key comes, the pages of the book are counted.
        let counting = !decoder.is_waiting() && reader.counting();
        let wait = if decoder.is_waiting() {
            Some(SEQUENCE_WAIT)
        } else if counting {
            Some(COUNT_WAIT)
        } else if reports_size {
            None
        } else {
            Some(SIZE_CHECK)
        };
        bytes.clear();
        match console.read(&mut bytes, wait)? {
            Arrival::Data => decoder.feed(&bytes, &mut events),
            Arrival::Nothing => {
                decoder.flush(&mut events);
                if counting {
                    reader.count_pages();
                    // The numbers on screen are now the right ones.
                    dirty |= !reader.counting();
                }
            }
            Arrival::Closed => return Ok(()),
        }
        for event in events.drain(..) {
            reports_size |= matches!(event, Event::Resized(..));
            match reader.handle(event) {
                Outcome::Quit => return Ok(()),
                Outcome::Redraw => dirty = true,
                Outcome::Nothing => {}
            }
        }
    }
}

/// Ask the terminal to put text on the clipboard (the sequence known as
/// OSC 52; it works through SSH too, where the terminal allows it).
fn copy(text: &str, out: &mut String) {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    out.push_str("\x1b]52;c;");
    for chunk in text.as_bytes().chunks(3) {
        let group =
            chunk.iter().fold(0u32, |group, &byte| (group << 8) | u32::from(byte)) << (8 * (3 - chunk.len()));
        for place in 0..4 {
            if place <= chunk.len() {
                out.push(ALPHABET[(group >> (18 - 6 * place)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out.push_str("\x1b\\");
}

#[cfg(test)]
mod tests;
