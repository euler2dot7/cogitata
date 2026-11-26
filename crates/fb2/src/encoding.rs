//! From the bytes of a file to text.
//!
//! XML names its encoding in its first line. Most FB2 files are UTF-8 or,
//! if they are older Russian ones, windows-1251.

use std::borrow::Cow;

/// windows-1251, bytes 0x80..=0xBF. Bytes 0xC0..=0xFF are the Russian
/// alphabet in Unicode order.
const CP1251_HIGH: &str = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–—\u{fffd}™љ›њќћџ\u{a0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{ad}®Ї°±Ііґµ¶·ё№є»јЅѕї";
/// KOI8-R, bytes 0xC0..=0xFF.
const KOI8R_LETTERS: &str = "юабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ";
/// windows-1252, bytes 0x80..=0x9F; the rest equals Latin-1.
const CP1252_HIGH: &str = "€\u{fffd}‚ƒ„…†‡ˆ‰Š‹Œ\u{fffd}Ž\u{fffd}\u{fffd}‘’“”•–—˜™š›œ\u{fffd}žŸ";

/// Decode a whole XML file.
pub(crate) fn decode(bytes: &[u8]) -> Cow<'_, str> {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return String::from_utf8_lossy(rest);
    }
    for (mark, big_endian) in [(b"\xFF\xFE", false), (b"\xFE\xFF", true)] {
        if let Some(rest) = bytes.strip_prefix(mark) {
            return Cow::Owned(utf16(rest, big_endian));
        }
    }
    match single_byte_table(&declared_encoding(bytes)) {
        Some(table) => Cow::Owned(bytes.iter().map(|&byte| table[usize::from(byte)]).collect()),
        // UTF-8, or something unknown that is hopefully close to it.
        None => String::from_utf8_lossy(bytes),
    }
}

/// The characters of an encoding of one byte a character, by that
/// byte; `None` for anything else (UTF-8 and what is unknown).
fn single_byte_table(encoding: &str) -> Option<Box<[char; 256]>> {
    let mut chars: Vec<char> = (0..0x80u8).map(char::from).collect();
    match encoding {
        "windows-1251" | "cp1251" | "win-1251" | "windows1251" | "1251" => {
            chars.extend(CP1251_HIGH.chars());
            chars.extend((0x410..=0x44f).filter_map(char::from_u32));
        }
        "koi8-r" | "koi8r" | "koi8" => {
            // The upper half below the letters is box drawing, which books
            // do not use; only the few characters that matter are mapped.
            chars.extend((0x80..0xc0).map(|b| match b {
                0x9a => '\u{a0}',
                0xa3 => 'ё',
                0xb3 => 'Ё',
                0xbf => '©',
                _ => '\u{fffd}',
            }));
            chars.extend(KOI8R_LETTERS.chars());
        }
        "windows-1252" | "cp1252" | "iso-8859-1" | "latin1" | "latin-1" => {
            chars.extend(CP1252_HIGH.chars());
            chars.extend((0xa0..=0xff).filter_map(char::from_u32));
        }
        _ => return None,
    }
    chars.resize(256, '\u{fffd}');
    let table: Box<[char]> = chars.into_boxed_slice();
    table.try_into().ok()
}

/// Turns the bytes of a file into text as they arrive, piece by piece,
/// for the encodings in which a byte below 0x80 is always that ASCII
/// character (UTF-8 and the one-byte encodings). A book can then be
/// read in a stream, and offsets counted in its bytes hold for its
/// markup.
#[derive(Clone)]
pub(crate) enum Transcoder {
    Utf8 {
        /// The start of a character whose rest has not arrived.
        pending: Vec<u8>,
        /// Whether the file's first bytes have been seen.
        started: bool,
    },
    OneByte(Box<[char; 256]>),
}

impl Transcoder {
    /// The transcoder for a file, from its first bytes. `None` for
    /// UTF-16, which is not read in a stream ([`decode`] reads it whole).
    pub fn for_head(head: &[u8]) -> Option<Self> {
        if head.starts_with(b"\xFF\xFE") || head.starts_with(b"\xFE\xFF") {
            return None;
        }
        Some(match single_byte_table(&declared_encoding(head)) {
            Some(table) if !head.starts_with(b"\xEF\xBB\xBF") => Transcoder::OneByte(table),
            _ => Transcoder::Utf8 { pending: Vec::new(), started: false },
        })
    }

    /// Take in the next bytes of the file and append their text.
    pub fn feed(&mut self, bytes: &[u8], out: &mut String) {
        let (pending, started) = match self {
            Transcoder::OneByte(table) => {
                return out.extend(bytes.iter().map(|&byte| table[usize::from(byte)]))
            }
            Transcoder::Utf8 { pending, started } => (pending, started),
        };
        // A character cut in two by the end of the last piece is put
        // together with its rest.
        let joined;
        let mut bytes = bytes;
        if !pending.is_empty() {
            let mut whole = std::mem::take(pending);
            whole.extend_from_slice(bytes);
            joined = whole;
            bytes = &joined;
        }
        let mark = out.len();
        loop {
            match std::str::from_utf8(bytes) {
                Ok(text) => {
                    out.push_str(text);
                    break;
                }
                Err(error) => {
                    let (valid, rest) = bytes.split_at(error.valid_up_to());
                    out.push_str(std::str::from_utf8(valid).unwrap_or(""));
                    match error.error_len() {
                        // Not UTF-8: one mark for the bad bytes.
                        Some(bad) => {
                            out.push('\u{fffd}');
                            bytes = &rest[bad..];
                        }
                        // The start of a character: its rest comes next.
                        None => {
                            pending.extend_from_slice(rest);
                            break;
                        }
                    }
                }
            }
        }
        // A byte order mark at the very start of the file is not text.
        if !*started && out.len() > mark {
            *started = true;
            if out[mark..].starts_with('\u{feff}') {
                out.replace_range(mark..mark + '\u{feff}'.len_utf8(), "");
            }
        }
    }

    /// The file has ended: a character left unfinished is marked.
    pub fn finish(&mut self, out: &mut String) {
        if let Transcoder::Utf8 { pending, .. } = self {
            if !std::mem::take(pending).is_empty() {
                out.push('\u{fffd}');
            }
        }
    }

    /// The text of a short piece that stands on its own (a tag).
    pub fn piece(&self, bytes: &[u8]) -> String {
        match self {
            Transcoder::OneByte(table) => bytes.iter().map(|&byte| table[usize::from(byte)]).collect(),
            Transcoder::Utf8 { .. } => String::from_utf8_lossy(bytes).into_owned(),
        }
    }
}

fn utf16(bytes: &[u8], big_endian: bool) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|pair| {
        let pair = [pair[0], pair[1]];
        if big_endian {
            u16::from_be_bytes(pair)
        } else {
            u16::from_le_bytes(pair)
        }
    });
    char::decode_utf16(units).map(|unit| unit.unwrap_or('\u{fffd}')).collect()
}

/// The `encoding="..."` of the XML declaration, in lower case; empty if
/// there is none.
fn declared_encoding(bytes: &[u8]) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]);
    let declaration = head.split("?>").next().unwrap_or("");
    let Some((_, after)) = declaration.split_once("encoding") else {
        return String::new();
    };
    let value = after.trim_start().trim_start_matches('=').trim_start();
    let quote = value.chars().next().filter(|q| matches!(q, '"' | '\''));
    match quote {
        Some(quote) => value[1..].split(quote).next().unwrap_or("").trim().to_ascii_lowercase(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_xml_declaration() {
        let cp1251 = b"<?xml version=\"1.0\" encoding=\"windows-1251\"?><p>\xcf\xf0\xe8\xe2\xe5\xf2 \xb9 \xa8\xb8 \x97</p>";
        assert!(decode(cp1251).ends_with("<p>Привет № Ёё —</p>"));
        let koi8 = b"<?xml version='1.0' encoding='KOI8-R'?><p>\xf0\xd2\xc9\xd7\xc5\xd4 \xa3</p>";
        assert!(decode(koi8).ends_with("<p>Привет ё</p>"));
        let latin = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><p>caf\xe9 \x93x\x94</p>";
        assert!(decode(latin).ends_with("<p>café “x”</p>"));
    }

    #[test]
    fn utf8_and_utf16() {
        assert_eq!(decode("\u{feff}<p>Привет</p>".as_bytes()), "<p>Привет</p>");
        assert_eq!(decode("<?xml version=\"1.0\"?><p>é</p>".as_bytes()), "<?xml version=\"1.0\"?><p>é</p>");
        let mut le = vec![0xff, 0xfe];
        le.extend("<p>Да 😀</p>".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode(&le), "<p>Да 😀</p>");
        let mut be = vec![0xfe, 0xff];
        be.extend("<p>Да</p>".encode_utf16().flat_map(u16::to_be_bytes));
        assert_eq!(decode(&be), "<p>Да</p>");
    }

    #[test]
    fn a_stream_decodes_as_the_whole_does_however_it_is_cut() {
        let files: [&[u8]; 5] = [
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><p>Да — «нет» 😀</p>".as_bytes(),
            b"<?xml version=\"1.0\" encoding=\"windows-1251\"?><p>\xc4\xe0 \xb9</p>",
            b"<?xml version='1.0' encoding='KOI8-R'?><p>\xf0\xd2\xc9\xd7\xc5\xd4 \xa3</p>",
            b"<p>broken \xff utf-8 \xd0</p>\xd0",
            "\u{feff}<p>Да</p>".as_bytes(),
        ];
        for bytes in files {
            for size in [1, 2, 3, 5, 7, 1000] {
                let mut transcoder = Transcoder::for_head(bytes).unwrap();
                let mut text = String::new();
                bytes.chunks(size).for_each(|piece| transcoder.feed(piece, &mut text));
                transcoder.finish(&mut text);
                assert_eq!(text, decode(bytes), "in pieces of {size}");
            }
        }
        assert!(Transcoder::for_head(b"\xff\xfe<\0p\0").is_none(), "UTF-16 is read whole");
        let cyrillic = Transcoder::for_head(b"<?xml version=\"1.0\" encoding=\"windows-1251\"?>").unwrap();
        assert_eq!(cyrillic.piece(b"id=\"\xee\xe1\""), "id=\"об\"");
    }
}
