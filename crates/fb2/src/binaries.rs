//! The pictures of a book, fetched when one is asked for.
//!
//! Pictures are `<binary>` elements at the end of the file: base64
//! text, often most of the file. They are not read when the book is
//! opened. The first time one is wanted the end of the file is looked
//! through once, to note where each picture's data lies; a picture is
//! then read from its place whenever it is asked for. None is kept.

use std::collections::HashMap;

use cogitata_model::{BookError, Result};

use crate::base64;
use crate::encoding::Transcoder;
use crate::source::Source;

/// The file is looked through this much at a time.
const PORTION: usize = 64 * 1024;
/// A tag longer than this is not a tag.
const LONGEST_TAG: usize = 4096;

pub(crate) struct Binaries {
    /// The pictures are at or after this offset of the file.
    from: u64,
    /// Reads the ids, which are text in the file's encoding.
    ids: Transcoder,
    /// Where each picture's data is (offset and length), once looked for.
    places: Option<HashMap<String, (u64, usize)>>,
}

/// What the look through the file is in the middle of.
enum Within {
    Text,
    /// A tag, and its bytes so far (without the `<`).
    Tag(Vec<u8>),
    /// The data of the picture with this id, begun at this offset.
    Data(Option<String>, u64),
}

impl Binaries {
    pub fn new(from: u64, ids: Transcoder) -> Self {
        Self { from, ids, places: None }
    }

    /// The picture with the given id, decoded.
    pub fn read(&mut self, source: &mut dyn Source, id: &str) -> Result<Vec<u8>> {
        if self.places.is_none() {
            self.places = Some(self.find(source));
        }
        let place = self.places.as_ref().and_then(|places| places.get(id));
        let &(at, length) = place.ok_or_else(|| BookError::NotFound(id.to_owned()))?;
        let mut data = Vec::with_capacity(length);
        while data.len() < length {
            let (have, missing) = (data.len() as u64, length - data.len());
            if source.read_at(at + have, &mut data, missing)? == 0 {
                break;
            }
        }
        Ok(base64::decode(&data))
    }

    /// Look through the file from where the pictures begin, and note
    /// where the data of each lies. Where the file cannot be read (a
    /// damaged archive) the look ends: the pictures before that place
    /// are there all the same, and the file is not gone through again
    /// for each of the others.
    fn find(&self, source: &mut dyn Source) -> HashMap<String, (u64, usize)> {
        let mut places = HashMap::new();
        let mut within = Within::Text;
        let mut portion = Vec::with_capacity(PORTION);
        let mut offset = self.from;
        loop {
            portion.clear();
            if !matches!(source.read_at(offset, &mut portion, PORTION), Ok(count) if count > 0) {
                return places;
            }
            let mut at = 0;
            while at < portion.len() {
                let rest = &portion[at..];
                let next = |byte: u8| rest.iter().position(|&b| b == byte);
                within = match within {
                    Within::Text => match next(b'<') {
                        Some(found) => {
                            at += found + 1;
                            Within::Tag(Vec::new())
                        }
                        None => break,
                    },
                    Within::Tag(mut tag) => match rest.iter().position(|&b| b == b'>' || b == b'<') {
                        // A `<` in what seemed a tag: that was text, and
                        // the tag, if it is one, begins here.
                        Some(found) if rest[found] == b'<' => {
                            at += found + 1;
                            Within::Tag(Vec::new())
                        }
                        Some(found) => {
                            tag.extend_from_slice(&rest[..found]);
                            at += found + 1;
                            match self.binary_id(&tag) {
                                Some(id) => Within::Data(id, offset + at as u64),
                                None => Within::Text,
                            }
                        }
                        None if tag.len() + rest.len() > LONGEST_TAG => Within::Text,
                        None => {
                            tag.extend_from_slice(rest);
                            at = portion.len();
                            Within::Tag(tag)
                        }
                    },
                    Within::Data(id, start) => match next(b'<') {
                        Some(found) => {
                            let end = offset + (at + found) as u64;
                            if let Some(id) = id {
                                places.entry(id).or_insert((start, (end - start) as usize));
                            }
                            at += found + 1;
                            Within::Tag(Vec::new())
                        }
                        None => {
                            at = portion.len();
                            Within::Data(id, start)
                        }
                    },
                };
            }
            offset += portion.len() as u64;
        }
    }

    /// If the tag (its bytes between `<` and `>`) opens a picture: the
    /// picture's id, if it has one.
    fn binary_id(&self, tag: &[u8]) -> Option<Option<String>> {
        let name_end = tag.iter().position(|&b| b.is_ascii_whitespace() || b == b'/').unwrap_or(tag.len());
        // A prefix is not part of the name; an end tag begins with `/`.
        if tag[..name_end].rsplit(|&b| b == b':').next() != Some(b"binary") {
            return None;
        }
        let text = self.ids.piece(tag);
        // ` id="..."`, with either kind of quote.
        let id = text.match_indices("id=").find_map(|(at, _)| {
            text[..at].ends_with(char::is_whitespace).then_some(())?;
            let value = &text[at + 3..];
            let quote = value.chars().next().filter(|q| matches!(q, '"' | '\''))?;
            value[1..].split(quote).next().map(str::to_owned)
        });
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::source::Plain;

    fn utf8() -> Transcoder {
        Transcoder::for_head(b"").unwrap()
    }

    #[test]
    fn pictures_are_found_once_and_read_from_their_places() {
        // Long enough for the look through to take several portions,
        // with a tag across the end of the first.
        let filler = "x".repeat(PORTION - 30);
        let big = "QUJD".repeat(PORTION / 2);
        let file = format!(
            "<body>{filler}</body><binary content-type=\"image/png\"\n id=\"a.png\">aGVs\n bG8=</binary>\
             <fb:binary id='big'>{big}</fb:binary><binary>IQ==</binary><<binary id='after a stray mark'>IQ==\
             </binary><binary id=\"last\">IQ=="
        );
        let mut source = Plain(Cursor::new(file.into_bytes()));
        let mut binaries = Binaries::new(0, utf8());
        assert_eq!(binaries.read(&mut source, "a.png").unwrap(), b"hello");
        assert_eq!(binaries.read(&mut source, "big").unwrap(), "ABC".repeat(PORTION / 2).as_bytes());
        // Cut off by the end of the file: not listed.
        assert!(matches!(binaries.read(&mut source, "last"), Err(BookError::NotFound(_))));
        assert!(binaries.read(&mut source, "missing").is_err());
        assert_eq!(binaries.read(&mut source, "after a stray mark").unwrap(), b"!");
        assert_eq!(binaries.places.as_ref().unwrap().len(), 3);
    }

    /// A file that cannot be read from some offset on, and counts how
    /// often it is asked.
    struct Damaged(Plain<Cursor<Vec<u8>>>, u64, usize);

    impl Source for Damaged {
        fn read_at(&mut self, at: u64, out: &mut Vec<u8>, max: usize) -> Result<usize> {
            self.2 += 1;
            if at + max as u64 > self.1 {
                return Err(BookError::Format("damaged".into()));
            }
            self.0.read_at(at, out, max)
        }
    }

    #[test]
    fn pictures_before_a_damaged_place_are_still_there() {
        let file = format!(
            "<binary id='one'>aGVsbG8=</binary><binary id='two'>{}</binary><binary id='three'>IQ==</binary>",
            "QUJD".repeat(PORTION)
        );
        let mut source = Damaged(Plain(Cursor::new(file.into_bytes())), 3 * PORTION as u64, 0);
        let mut binaries = Binaries::new(0, utf8());
        assert_eq!(binaries.read(&mut source, "one").unwrap(), b"hello");
        // Those in or after the damage are not, and the file is not gone
        // through again to learn that.
        let asked = source.2;
        assert!(binaries.read(&mut source, "two").is_err());
        assert!(binaries.read(&mut source, "three").is_err());
        assert_eq!(source.2, asked);
    }

    #[test]
    fn looking_starts_where_it_is_told_and_ids_follow_the_encoding() {
        let head = b"<?xml version=\"1.0\" encoding=\"windows-1251\"?>";
        let mut file = head.to_vec();
        file.extend(b"<binary id=\"early\">AAAA</binary><binary id=\"\xee\xe1\">IQ==</binary>");
        let from = head.len() as u64 + 10;
        let mut source = Plain(Cursor::new(file));
        let mut binaries = Binaries::new(from, Transcoder::for_head(head).unwrap());
        assert_eq!(binaries.read(&mut source, "об").unwrap(), b"!");
        assert!(binaries.read(&mut source, "early").is_err(), "before where the look began");
    }
}
