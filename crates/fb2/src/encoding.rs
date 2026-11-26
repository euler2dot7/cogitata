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

/// Decode a whole XML file, taking its bytes: UTF-8 (nearly every FB2
/// file of today) becomes text without being copied, so that a large
/// book is not held twice while it is opened.
pub(crate) fn decode_owned(bytes: Vec<u8>) -> String {
    let utf8 = !bytes.starts_with(b"\xEF\xBB\xBF")
        && !bytes.starts_with(b"\xFF\xFE")
        && !bytes.starts_with(b"\xFE\xFF")
        && matches!(declared_encoding(&bytes).as_str(), "" | "utf-8" | "utf8");
    if utf8 {
        return String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
    }
    decode(&bytes).into_owned()
}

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
    let table = |high: &str, first: u8| -> Vec<char> {
        let mut chars: Vec<char> = (0..first).map(char::from).collect();
        chars.extend(high.chars());
        chars
    };
    let single_byte = |chars: Vec<char>| -> Cow<'_, str> {
        Cow::Owned(bytes.iter().map(|&b| chars.get(b as usize).copied().unwrap_or('\u{fffd}')).collect())
    };
    match declared_encoding(bytes).as_str() {
        "windows-1251" | "cp1251" | "win-1251" | "windows1251" | "1251" => {
            let mut chars = table(CP1251_HIGH, 0x80);
            chars.extend((0x410..=0x44f).filter_map(char::from_u32));
            single_byte(chars)
        }
        "koi8-r" | "koi8r" | "koi8" => {
            // The upper half below the letters is box drawing, which books
            // do not use; only the few characters that matter are mapped.
            let mut chars = table("", 0x80);
            chars.extend((0x80..0xc0).map(|b| match b {
                0x9a => '\u{a0}',
                0xa3 => 'ё',
                0xb3 => 'Ё',
                0xbf => '©',
                _ => '\u{fffd}',
            }));
            chars.extend(KOI8R_LETTERS.chars());
            single_byte(chars)
        }
        "windows-1252" | "cp1252" | "iso-8859-1" | "latin1" | "latin-1" => {
            let mut chars = table(CP1252_HIGH, 0x80);
            chars.extend((0xa0..=0xff).filter_map(char::from_u32));
            single_byte(chars)
        }
        // UTF-8, or something unknown that is hopefully close to it.
        _ => String::from_utf8_lossy(bytes),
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
    fn owned_bytes_decode_alike() {
        for bytes in [
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><p>Да</p>".as_bytes().to_vec(),
            b"<?xml version=\"1.0\" encoding=\"windows-1251\"?><p>\xc4\xe0</p>".to_vec(),
            b"<p>broken \xff utf-8</p>".to_vec(),
            "\u{feff}<p>Да</p>".as_bytes().to_vec(),
        ] {
            assert_eq!(decode_owned(bytes.clone()), decode(&bytes));
        }
    }
}
