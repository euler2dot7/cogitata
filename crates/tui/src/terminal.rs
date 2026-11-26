//! The terminal itself: the one module that touches it.
//!
//! [`Console`] is what the reader's loop needs of a terminal - its size,
//! bytes out, bytes in - and [`Terminal`] is the real one. Anything else
//! that can give those three (a recording for a test) is a console too.

use std::io::{self, Write as _};
use std::time::Duration;

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::termios::{tcgetattr, tcgetwinsize, tcsetattr, OptionalActions, Termios};

/// What waiting for input came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// Bytes were appended.
    Data,
    /// The wait ran out.
    Nothing,
    /// There will be no more input: the terminal is gone.
    Closed,
}

/// A terminal as the reader's loop sees it.
pub trait Console {
    /// Columns and rows.
    fn size(&mut self) -> io::Result<(u16, u16)>;

    fn write(&mut self, bytes: &[u8]) -> io::Result<()>;

    /// Wait for input, for at most `wait` (without end if `None`), and
    /// append what came to `into`.
    fn read(&mut self, into: &mut Vec<u8>, wait: Option<Duration>) -> io::Result<Arrival>;
}

/// The other screen (what was on the terminal comes back at the end),
/// no cursor, no wrapping at the right edge, and a report whenever the
/// size changes, from terminals that give one.
const ENTER: &str = "\x1b[?1049h\x1b[?25l\x1b[?7l\x1b[?2048h";
/// Clicks, drags and the wheel, as numbers of any size.
const MOUSE_ON: &str = "\x1b[?1000h\x1b[?1002h\x1b[?1006h";
/// Everything back as it was.
const LEAVE: &str = "\x1b[?2048l\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?7h\x1b[0m\x1b[?25h\x1b[?1049l";

/// The terminal the program was started in, put into the state a
/// full-screen program needs and put back when dropped.
pub struct Terminal {
    saved: Termios,
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Terminal").finish_non_exhaustive()
    }
}

impl Terminal {
    /// Take over the terminal. Fails if input or output is not one.
    pub fn enter(mouse: bool) -> io::Result<Self> {
        let stdin = io::stdin();
        let saved = tcgetattr(&stdin)?;
        tcgetwinsize(io::stdout())?;
        // Keys as they are pressed, unechoed, and Ctrl+C as a key.
        let mut raw = saved.clone();
        raw.make_raw();
        tcsetattr(&stdin, OptionalActions::Flush, &raw)?;

        // Should the program fail, the terminal is still given back
        // before the message is printed.
        let previous = std::panic::take_hook();
        let state = saved.clone();
        std::panic::set_hook(Box::new(move |info| {
            leave(&state);
            previous(info);
        }));

        let mut out = io::stdout().lock();
        out.write_all(ENTER.as_bytes())?;
        if mouse {
            out.write_all(MOUSE_ON.as_bytes())?;
        }
        out.flush()?;
        Ok(Self { saved })
    }
}

fn leave(saved: &Termios) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(LEAVE.as_bytes());
    let _ = out.flush();
    let _ = tcsetattr(io::stdin(), OptionalActions::Flush, saved);
}

impl Drop for Terminal {
    fn drop(&mut self) {
        leave(&self.saved);
    }
}

impl Console for Terminal {
    fn size(&mut self) -> io::Result<(u16, u16)> {
        let size = tcgetwinsize(io::stdout())?;
        Ok((size.ws_col, size.ws_row))
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut out = io::stdout().lock();
        out.write_all(bytes)?;
        out.flush()
    }

    fn read(&mut self, into: &mut Vec<u8>, wait: Option<Duration>) -> io::Result<Arrival> {
        let stdin = io::stdin();
        let limit = wait.map(|wait| Timespec {
            tv_sec: wait.as_secs().try_into().unwrap_or(i64::MAX),
            tv_nsec: wait.subsec_nanos().into(),
        });
        let mut waiting = [PollFd::new(&stdin, PollFlags::IN)];
        match poll(&mut waiting, limit.as_ref()) {
            Ok(0) => return Ok(Arrival::Nothing),
            Ok(_) => {}
            // A signal came in between (the window was resized): nothing
            // to read, and the caller looks at the size again.
            Err(rustix::io::Errno::INTR) => return Ok(Arrival::Nothing),
            Err(error) => return Err(error.into()),
        }
        // Straight from the terminal: a buffer in between would hold
        // bytes back from the next wait.
        let mut buffer = [0u8; 1024];
        match rustix::io::read(&stdin, &mut buffer[..]) {
            Ok(0) => Ok(Arrival::Closed),
            Ok(count) => {
                into.extend_from_slice(&buffer[..count]);
                Ok(Arrival::Data)
            }
            Err(rustix::io::Errno::INTR | rustix::io::Errno::AGAIN) => Ok(Arrival::Nothing),
            Err(error) => Err(error.into()),
        }
    }
}
