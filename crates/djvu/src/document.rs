//! A DjVu file as pages: where each page's layers are, and the things
//! pages share.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::container::{self, Chunk, Part, Role};
use crate::iw44::{Pixmap, Wavelet};
use crate::jb2::{Dictionary, Mask};
use crate::source::Source;
use crate::text::{self, Bookmark, Word};

/// How many shared dictionaries are kept decoded (a book has one for
/// every ten or twenty pages, and neighbouring pages use the same).
const DICTIONARIES_KEPT: usize = 3;

/// The size of a page in its own pixels, and how many of them make an
/// inch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PageInfo {
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
}

/// The colour of the black-and-white layer's ink.
pub(crate) enum Foreground {
    Black,
    /// A picture giving the ink's colour place by place.
    Picture(Pixmap),
    /// A colour for each shape placed on the page, by its number.
    Palette {
        colours: Vec<[u8; 3]>,
        of_shape: Vec<u16>,
    },
}

/// A page taken apart: what [`crate::render`] puts together.
pub(crate) struct Layers {
    pub mask: Option<Mask>,
    pub background: Option<Pixmap>,
    pub foreground: Foreground,
}

pub(crate) struct Document {
    source: Source,
    parts: Vec<Part>,
    /// Which parts are pages, in order.
    pages: Vec<usize>,
    infos: RefCell<Vec<Option<PageInfo>>>,
    /// Decoded dictionaries by the number of their part, most recently
    /// used last.
    dictionaries: RefCell<Vec<(usize, Rc<Dictionary>)>>,
    pub bookmarks: Vec<Bookmark>,
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Document").field("pages", &self.pages.len()).finish_non_exhaustive()
    }
}

impl Document {
    /// Open a file. `None` if it is not a DjVu file with pages.
    pub fn open(path: &Path) -> Option<Self> {
        Self::new(Source::open(path).ok()?)
    }

    pub fn new(source: Source) -> Option<Self> {
        let parts = container::parts(&source)?;
        let pages: Vec<usize> = parts
            .iter()
            .enumerate()
            .filter(|(_, part)| part.role == Role::Page)
            .map(|(index, _)| index)
            .collect();
        if pages.is_empty() {
            return None;
        }
        let bookmarks = top_chunk(&source, b"NAVM").map(|chunk| text::bookmarks(&chunk)).unwrap_or_default();
        Some(Self {
            infos: RefCell::new(vec![None; pages.len()]),
            dictionaries: RefCell::default(),
            source,
            parts,
            pages,
            bookmarks,
        })
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// The page that a part's name means.
    pub fn page_named(&self, id: &str) -> Option<usize> {
        self.pages.iter().position(|&part| self.parts[part].id == id)
    }

    fn chunks(&self, page: usize) -> Option<Vec<Chunk>> {
        let part = self.parts.get(*self.pages.get(page)?)?;
        container::read_part(&self.source, part).map(|(_, chunks)| chunks)
    }

    /// A page's size. Reads only the start of the page, once.
    pub fn info(&self, page: usize) -> Option<PageInfo> {
        if let Some(known) = self.infos.borrow().get(page).copied().flatten() {
            return Some(known);
        }
        let part = self.parts.get(*self.pages.get(page)?)?;
        // "FORM", its length, "DJVU", and normally "INFO" right after.
        let head = self.source.read(part.offset, 40);
        let quick = (head.get(12..16) == Some(b"INFO")).then(|| parse_info(head.get(20..)?)).flatten();
        let info = quick.or_else(|| {
            let chunks = self.chunks(page)?;
            parse_info(&chunks.iter().find(|chunk| &chunk.name == b"INFO")?.data)
        })?;
        self.infos.borrow_mut()[page] = Some(info);
        Some(info)
    }

    /// The dictionary of shapes a page includes, if it does.
    fn dictionary(&self, chunks: &[Chunk]) -> Option<Rc<Dictionary>> {
        // A page may carry a dictionary of its own instead of sharing one.
        if let Some(own) = chunks.iter().find(|chunk| &chunk.name == b"Djbz") {
            return Some(Rc::new(Dictionary::decode(&own.data)));
        }
        // A page may include several parts, and not only a dictionary:
        // annotations shared by the whole book are included the same
        // way, and DjVuLibre's own tools put them first. The dictionary
        // is in the first included part that has one.
        let mut kept = self.dictionaries.borrow_mut();
        for include in chunks.iter().filter(|chunk| &chunk.name == b"INCL") {
            let id = String::from_utf8_lossy(&include.data);
            let id = id.trim_matches(|ch: char| ch.is_whitespace() || ch == '\0');
            let Some(index) = self.parts.iter().position(|part| part.id == id) else {
                continue;
            };
            if let Some(at) = kept.iter().position(|(part, _)| *part == index) {
                let entry = kept.remove(at);
                kept.push(entry);
                return kept.last().map(|(_, dictionary)| Rc::clone(dictionary));
            }
            let Some((_, shared)) = container::read_part(&self.source, &self.parts[index]) else {
                continue;
            };
            let Some(data) = shared.iter().find(|chunk| &chunk.name == b"Djbz") else {
                continue;
            };
            if kept.len() >= DICTIONARIES_KEPT {
                kept.remove(0);
            }
            kept.push((index, Rc::new(Dictionary::decode(&data.data))));
            return kept.last().map(|(_, dictionary)| Rc::clone(dictionary));
        }
        None
    }

    /// Decode the layers of a page.
    /// The layers of a page, the pictures put together only as finely as
    /// a page `width` pixels wide needs (`usize::MAX`: in full).
    pub fn layers(&self, page: usize, width: usize) -> Option<Layers> {
        let chunks = self.chunks(page)?;
        let named = |name: &'static [u8; 4]| chunks.iter().filter(move |chunk| &chunk.name == name);
        let mask =
            named(b"Sjbz").next().map(|chunk| Mask::decode(&chunk.data, self.dictionary(&chunks).as_deref()));
        // A picture comes in several chunks, each sharpening the last.
        let picture = |name: &'static [u8; 4]| {
            let mut parts = named(name);
            let mut picture = Wavelet::new(&parts.next()?.data)?;
            parts.for_each(|chunk| picture.add(&chunk.data));
            // The picture covers the page, whatever its own resolution:
            // as many of its pixels are needed across as the page will
            // have, if it has that many.
            Some(picture.pixmap_reduced(picture.reduction_for(width)))
        };
        let foreground = match (picture(b"FG44"), named(b"FGbz").next()) {
            (Some(picture), _) => Foreground::Picture(picture),
            (None, Some(chunk)) => parse_palette(&chunk.data).unwrap_or(Foreground::Black),
            (None, None) => Foreground::Black,
        };
        Some(Layers { mask, background: picture(b"BG44"), foreground })
    }

    /// The words of a page's hidden text, with their boxes in the
    /// page's pixels.
    pub fn words(&self, page: usize) -> Vec<Word> {
        let (Some(info), Some(chunks)) = (self.info(page), self.chunks(page)) else {
            return Vec::new();
        };
        let chunk = chunks.iter().find(|chunk| &chunk.name == b"TXTz");
        chunk.map(|chunk| text::words(&chunk.data, info.height as i32)).unwrap_or_default()
    }
}

/// An `INFO` chunk: width and height, a version, the resolution (low
/// byte first, unlike everything else in the file).
fn parse_info(data: &[u8]) -> Option<PageInfo> {
    let word = |at: usize| Some(u32::from(*data.get(at)?) << 8 | u32::from(*data.get(at + 1)?));
    let (width, height) = (word(0)?, word(2)?);
    let dpi = match (data.get(6), data.get(7)) {
        (Some(&low), Some(&high)) => u32::from(high) << 8 | u32::from(low),
        _ => 300,
    };
    (width > 0 && height > 0).then_some(PageInfo {
        width,
        height,
        dpi: if (25..=6000).contains(&dpi) { dpi } else { 300 },
    })
}

/// An `FGbz` chunk: colours (blue, green, red), and for each shape of
/// the page which of them it has.
fn parse_palette(data: &[u8]) -> Option<Foreground> {
    let version = *data.first()?;
    let count = usize::from(*data.get(1)?) << 8 | usize::from(*data.get(2)?);
    let colours: Vec<[u8; 3]> =
        data.get(3..3 + count * 3)?.as_chunks::<3>().0.iter().map(|c| [c[2], c[1], c[0]]).collect();
    let mut of_shape = Vec::new();
    if version & 0x80 != 0 {
        let rest = data.get(3 + count * 3 + 3..)?;
        let indices = crate::bzz::decode(rest);
        of_shape = indices
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from(pair[0]) << 8 | u16::from(pair[1]))
            .collect();
    }
    Some(Foreground::Palette { colours, of_shape })
}

/// A chunk of a book's outer form (beside its parts), such as its
/// bookmarks.
fn top_chunk(source: &Source, name: &[u8; 4]) -> Option<Vec<u8>> {
    let mut at = 16;
    for _ in 0..8 {
        let head = source.read(at, 8);
        let length = u32::from_be_bytes(head.get(4..8)?.try_into().ok()?) as usize;
        match head.get(..4)? {
            found if found == name => return Some(source.read(at + 8, length.min(16 * 1024 * 1024))),
            // The parts begin: nothing more of the book's own.
            b"FORM" => return None,
            _ => at += 8 + length + length % 2,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_page_sizes_and_palettes() {
        // 2550 x 3300 at 300 dpi (0x012c, low byte first).
        let info = parse_info(&[0x09, 0xf6, 0x0c, 0xe4, 26, 0, 0x2c, 0x01, 22, 1]).unwrap();
        assert_eq!(info, PageInfo { width: 2550, height: 3300, dpi: 300 });
        assert!(parse_info(&[0, 0, 0, 5]).is_none());
        assert_eq!(parse_info(&[0, 9, 0, 5]).unwrap().dpi, 300, "no resolution given");
        let Some(Foreground::Palette { colours, of_shape }) = parse_palette(&[0, 0, 2, 1, 2, 3, 9, 8, 7])
        else {
            panic!()
        };
        assert_eq!((colours, of_shape.len()), (vec![[3, 2, 1], [7, 8, 9]], 0));
    }

    #[test]
    fn a_one_page_file_is_a_document() {
        let file = b"AT&TFORM\0\0\0\x16DJVUINFO\0\0\0\x0a\0\x64\0\x32\x1a\0\x2c\x01\x16\x01".to_vec();
        let document = Document::new(Source::Memory(file)).unwrap();
        assert_eq!(
            (document.page_count(), document.info(0)),
            (1, Some(PageInfo { width: 100, height: 50, dpi: 300 }))
        );
        assert!(document.info(1).is_none() && document.words(0).is_empty() && document.bookmarks.is_empty());
        let layers = document.layers(0, usize::MAX).unwrap();
        assert!(layers.mask.is_none() && layers.background.is_none());
        assert!(Document::new(Source::Memory(b"not a djvu file at all".to_vec())).is_none());
    }

    #[test]
    fn a_picture_is_put_together_as_finely_as_the_page_is_shown() {
        // A page 3000 pixels wide whose background picture is, as usual,
        // coarser than the page: 1024 across.
        let chunks: [(&[u8; 4], &[u8]); 2] = [
            (b"INFO", &[0x0b, 0xb8, 0x08, 0xca, 26, 0, 0x2c, 0x01, 22, 1]),
            (b"BG44", &[0, 0, 0x81, 2, 0x04, 0, 0x03, 0, 0]),
        ];
        let mut body = b"DJVU".to_vec();
        for (name, data) in chunks {
            body.extend(name);
            body.extend((data.len() as u32).to_be_bytes());
            body.extend(data);
            body.extend(&[0][..data.len() % 2]);
        }
        let mut file = b"AT&TFORM".to_vec();
        file.extend((body.len() as u32).to_be_bytes());
        file.extend(body);
        let document = Document::new(Source::Memory(file)).unwrap();
        let across = |width| document.layers(0, width).unwrap().background.unwrap().width;
        // Shown 900 wide, all 1024 of it are needed: half would be 512,
        // stretched. It is the width shown that counts, not that width
        // scaled down once more by how coarse the picture is.
        assert_eq!((across(usize::MAX), across(3000), across(900)), (1024, 1024, 1024));
        assert_eq!((across(512), across(400), across(256), across(10)), (512, 512, 256, 64));
    }
}
