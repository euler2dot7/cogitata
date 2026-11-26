//! What a terminal sends when keys are pressed and the mouse is used,
//! decoded into events.
//!
//! A terminal sends bytes: letters as they are, other keys and the
//! mouse as escape sequences. [`Decoder`] is fed whatever arrives, in
//! pieces of any size, and gives [`Event`]s. It reads nothing itself and
//! so needs no terminal to be tested.

/// A key, as far as the reader tells keys apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A character that was typed, in whatever alphabet.
    Char(char),
    /// A letter with Ctrl held, as the lower-case letter.
    Ctrl(char),
    Enter,
    Esc,
    Tab,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    /// A function key by its number.
    F(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mouse {
    /// The left button went down.
    Press,
    /// The pointer moved with the left button down.
    Drag,
    Release,
    WheelUp,
    WheelDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Key {
        key: Key,
        shift: bool,
    },
    /// Column and row counted from 0.
    Mouse {
        kind: Mouse,
        x: u16,
        y: u16,
    },
    /// The terminal told its new size itself (columns, rows).
    Resized(u16, u16),
}

const ESC: u8 = 0x1B;

/// Turns the bytes of a terminal into events.
#[derive(Debug, Default)]
pub struct Decoder {
    /// Bytes of a sequence that has not ended yet.
    pending: Vec<u8>,
}

/// What the start of the pending bytes turned out to be.
enum Step {
    /// An event, and how many bytes it took.
    Event(Event, usize),
    /// Bytes to drop: something not understood.
    Skip(usize),
    /// Not all there yet.
    Wait,
}

impl Decoder {
    /// Take in bytes and append the events they complete.
    pub fn feed(&mut self, bytes: &[u8], events: &mut Vec<Event>) {
        self.pending.extend_from_slice(bytes);
        let mut at = 0;
        while at < self.pending.len() {
            match step(&self.pending[at..]) {
                Step::Event(event, used) => {
                    events.push(event);
                    at += used;
                }
                Step::Skip(used) => at += used,
                Step::Wait => break,
            }
        }
        self.pending.drain(..at);
    }

    /// Whether a sequence has begun and not ended. More bytes should
    /// follow at once; if none do, call [`Decoder::flush`].
    pub fn is_waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Nothing more came: an escape byte left on its own was the Esc
    /// key, and anything else unfinished is dropped.
    pub fn flush(&mut self, events: &mut Vec<Event>) {
        if self.pending == [ESC] {
            events.push(key(Key::Esc));
        }
        self.pending.clear();
    }
}

fn key(key: Key) -> Event {
    Event::Key { key, shift: false }
}

fn step(bytes: &[u8]) -> Step {
    match bytes[0] {
        ESC => escape(bytes),
        b'\r' | b'\n' => Step::Event(key(Key::Enter), 1),
        b'\t' => Step::Event(key(Key::Tab), 1),
        0x7F | 0x08 => Step::Event(key(Key::Backspace), 1),
        byte @ 0x01..=0x1A => Step::Event(key(Key::Ctrl((b'a' + byte - 1) as char)), 1),
        0x00..=0x1F => Step::Skip(1),
        lead => {
            let length = match lead {
                0x00..=0x7F => 1,
                0xC0..=0xDF => 2,
                0xE0..=0xEF => 3,
                0xF0..=0xF7 => 4,
                _ => return Step::Skip(1),
            };
            if bytes.len() < length {
                return Step::Wait;
            }
            match std::str::from_utf8(&bytes[..length]).ok().and_then(|text| text.chars().next()) {
                Some(ch) => Step::Event(Event::Key { key: Key::Char(ch), shift: ch.is_uppercase() }, length),
                None => Step::Skip(1),
            }
        }
    }
}

fn escape(bytes: &[u8]) -> Step {
    match bytes.get(1) {
        None => Step::Wait,
        Some(b'[') => control(bytes),
        // The form some terminals use for arrows, Home, End and F1 to F4.
        Some(b'O') => match bytes.get(2) {
            None => Step::Wait,
            Some(&last) => match named(last) {
                Some(found) => Step::Event(key(found), 3),
                None => Step::Skip(3),
            },
        },
        // Esc and then something else: the Esc key, and the rest is its own.
        Some(_) => Step::Event(key(Key::Esc), 1),
    }
}

/// The key a final letter stands for.
fn named(last: u8) -> Option<Key> {
    Some(match last {
        b'A' => Key::Up,
        b'B' => Key::Down,
        b'C' => Key::Right,
        b'D' => Key::Left,
        b'H' => Key::Home,
        b'F' => Key::End,
        b'P'..=b'S' => Key::F(last - b'P' + 1),
        _ => return None,
    })
}

/// A control sequence: `ESC [`, numbers separated by semicolons, and a
/// final letter that says what it is.
fn control(bytes: &[u8]) -> Step {
    let body = &bytes[2..];
    let Some(end) = body.iter().position(|byte| (0x40..=0x7E).contains(byte)) else {
        // Never this long: it is not a sequence at all.
        return if body.len() > 32 { Step::Skip(2) } else { Step::Wait };
    };
    let used = 2 + end + 1;
    let last = body[end];
    let text = std::str::from_utf8(&body[..end]).unwrap_or("");
    let mouse = text.strip_prefix('<');
    let numbers: Vec<u32> =
        mouse.unwrap_or(text).split(';').map(|number| number.parse().unwrap_or(0)).collect();
    let number = |index: usize| numbers.get(index).copied().unwrap_or(0);

    if mouse.is_some() {
        return match pointer(number(0), last == b'm') {
            Some(kind) => {
                let cell = |index| number(index).saturating_sub(1).min(u32::from(u16::MAX)) as u16;
                Step::Event(Event::Mouse { kind, x: cell(1), y: cell(2) }, used)
            }
            None => Step::Skip(used),
        };
    }
    // Shift is the first bit of the modifier, which is sent one too large.
    let shift = number(1).saturating_sub(1) & 1 == 1;
    let found = match last {
        b'Z' => return Step::Event(Event::Key { key: Key::Tab, shift: true }, used),
        // A report of the size, in rows and columns.
        b't' if number(0) == 48 => {
            let size = |index| number(index).min(u32::from(u16::MAX)) as u16;
            return Step::Event(Event::Resized(size(2), size(1)), used);
        }
        b'~' => match number(0) {
            1 | 7 => Some(Key::Home),
            3 => Some(Key::Delete),
            4 | 8 => Some(Key::End),
            5 => Some(Key::PageUp),
            6 => Some(Key::PageDown),
            code @ 11..=15 => Some(Key::F(code as u8 - 10)),
            code @ 17..=21 => Some(Key::F(code as u8 - 11)),
            code @ 23..=24 => Some(Key::F(code as u8 - 12)),
            _ => None,
        },
        _ => named(last),
    };
    match found {
        Some(key) => Step::Event(Event::Key { key, shift }, used),
        None => Step::Skip(used),
    }
}

/// What a mouse report's first number means; only the left button and
/// the wheel are of interest.
fn pointer(code: u32, released: bool) -> Option<Mouse> {
    const MOVING: u32 = 32;
    const WHEEL: u32 = 64;
    let button = code & 3;
    if code & WHEEL != 0 {
        return match button {
            0 => Some(Mouse::WheelUp),
            1 => Some(Mouse::WheelDown),
            _ => None,
        };
    }
    if button != 0 {
        return None;
    }
    Some(if released {
        Mouse::Release
    } else if code & MOVING != 0 {
        Mouse::Drag
    } else {
        Mouse::Press
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        let mut decoder = Decoder::default();
        decoder.feed(bytes, &mut events);
        decoder.flush(&mut events);
        events
    }

    fn plain(found: Key) -> Event {
        key(found)
    }

    #[test]
    fn letters_and_named_keys() {
        assert_eq!(
            decode("qЖ\r\t\x7f".as_bytes()),
            [
                plain(Key::Char('q')),
                Event::Key { key: Key::Char('Ж'), shift: true },
                plain(Key::Enter),
                plain(Key::Tab),
                plain(Key::Backspace),
            ]
        );
        assert_eq!(
            decode(b"\x1b[A\x1b[6~\x1bOH\x1b[3~"),
            [Key::Up, Key::PageDown, Key::Home, Key::Delete].map(plain)
        );
        assert_eq!(decode(b"\x1bOP\x1b[11~\x1b[23~"), [Key::F(1), Key::F(1), Key::F(11)].map(plain));
        assert_eq!(decode(b"\x06\x03"), [Key::Ctrl('f'), Key::Ctrl('c')].map(plain));
        assert_eq!(decode(b"\x1b[Z"), [Event::Key { key: Key::Tab, shift: true }]);
        assert_eq!(decode(b"\x1b[1;2C"), [Event::Key { key: Key::Right, shift: true }]);
    }

    #[test]
    fn escape_alone_is_a_key_and_unknown_sequences_are_dropped() {
        assert_eq!(decode(b"\x1b"), [plain(Key::Esc)]);
        assert_eq!(decode(b"\x1b\x1b[B"), [plain(Key::Esc), plain(Key::Down)]);
        assert_eq!(decode(b"\x1b[?2026;2$ya"), [plain(Key::Char('a'))]);
        assert_eq!(decode(b"\x1b[200~"), []);
    }

    #[test]
    fn sequences_may_arrive_in_pieces() {
        let mut events = Vec::new();
        let mut decoder = Decoder::default();
        decoder.feed(b"\x1b", &mut events);
        assert!(events.is_empty() && decoder.is_waiting());
        decoder.feed(b"[5", &mut events);
        decoder.feed(b"~\xd0", &mut events);
        assert_eq!(events, [plain(Key::PageUp)]);
        decoder.feed(b"\xb6", &mut events);
        assert_eq!(events[1], plain(Key::Char('ж')));
        assert!(!decoder.is_waiting());
    }

    #[test]
    fn mouse_and_size_reports() {
        let mouse = |kind, x, y| Event::Mouse { kind, x, y };
        assert_eq!(
            decode(b"\x1b[<0;10;5M\x1b[<32;11;5M\x1b[<0;11;5m\x1b[<64;1;1M\x1b[<65;1;1M"),
            [
                mouse(Mouse::Press, 9, 4),
                mouse(Mouse::Drag, 10, 4),
                mouse(Mouse::Release, 10, 4),
                mouse(Mouse::WheelUp, 0, 0),
                mouse(Mouse::WheelDown, 0, 0),
            ]
        );
        // The right button is not ours.
        assert_eq!(decode(b"\x1b[<2;3;3M"), []);
        assert_eq!(decode(b"\x1b[48;40;120;800;1200t"), [Event::Resized(120, 40)]);
    }
}
