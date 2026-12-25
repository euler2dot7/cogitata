use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use cogitata_markup::{parse, NodeRef, Syntax};
use cogitata_model::{
    pack, BookError, BookSource, Chapter, ChapterKind, LinkTarget, Metadata, Result, TocEntry,
};
use cogitata_zip::ZipArchive;

use crate::binaries::Binaries;
use crate::build::{Builder, UNRESOLVED};
use crate::encoding::{self, Transcoder};
use crate::scan::{Piece, Scanner};
use crate::source::{Plain, Source};

/// The file is read this much at a time.
const PORTION: usize = 64 * 1024;

/// An FB2 book.
///
/// The file is one XML document, but it is not held whole, not even
/// while it is opened: it is read in a stream and cut into pieces
/// ([`Scanner`]), each piece is built into chapters ([`Builder`]) and
/// let go, and reading stops where the pictures begin. What stays in
/// memory is the text of the book, packed, and the way to the file;
/// a chapter is unpacked, and a picture read from the file, when asked
/// for.
///
/// The exception is a file in UTF-16, which is rare: it is read whole,
/// and a copy of it in UTF-8 is what stays in memory as "the file".
pub struct Fb2Book {
    metadata: Metadata,
    toc: Vec<TocEntry>,
    /// The chapters that begin a body of notes.
    notes: Vec<usize>,
    /// The chapters, each packed ([`cogitata_model::pack`]).
    chapters: Vec<Box<[u8]>>,
    weights: Vec<u64>,
    /// The chapter of every element id: where links by id lead.
    ids: HashMap<String, usize>,
    /// The id of the cover picture, if the book names one.
    cover: Option<String>,
    pictures: RefCell<Pictures>,
}

/// The file, and where its pictures are.
struct Pictures {
    source: Box<dyn Source>,
    binaries: Binaries,
}

impl std::fmt::Debug for Fb2Book {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fb2Book")
            .field("title", &self.metadata.title)
            .field("chapters", &self.chapters.len())
            .finish_non_exhaustive()
    }
}

impl Fb2Book {
    /// Open a `.fb2` file, or a ZIP archive holding one (`.fb2.zip`, `.fbz`).
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_store(File::open(path)?)
    }

    /// A book that is in memory already.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::from_store(Cursor::new(bytes.to_vec()))
    }

    /// Open from wherever the file's bytes are: the XML itself, or an
    /// archive with the XML in it.
    fn from_store<R: Read + Seek + 'static>(mut store: R) -> Result<Self> {
        let mut magic = [0u8; 2];
        let archive = store.read(&mut magic)? == 2 && &magic == b"PK";
        store.seek(SeekFrom::Start(0))?;
        if !archive {
            return Self::read(Box::new(Plain(store)));
        }
        let invalid = |error: cogitata_zip::ZipError| BookError::Format(error.to_string());
        let archive = ZipArchive::new(store).map_err(invalid)?;
        let name = book_in(archive.names())
            .map(str::to_owned)
            .ok_or_else(|| BookError::Format("the archive is empty".into()))?;
        Self::read(Box::new(archive.into_stream(&name).map_err(invalid)?))
    }

    /// Read the book from its XML.
    fn read(mut source: Box<dyn Source>) -> Result<Self> {
        let mut portion = Vec::with_capacity(PORTION);
        source.read_at(0, &mut portion, PORTION)?;
        let Some(mut transcoder) = Transcoder::for_head(&portion) else {
            // UTF-16, which is rare: read whole, and then as UTF-8 - with
            // the mark of UTF-8 in front, which outweighs a declaration
            // left from some other encoding, as the mark of UTF-16 did.
            while source.read_at(portion.len() as u64, &mut portion, PORTION)? > 0 {}
            let mut text = encoding::decode(&portion).into_owned();
            // One copy stays in memory, for the pictures: the file's own
            // bytes go first, and it takes no more room than it fills.
            drop(portion);
            drop(source);
            text.insert(0, '\u{feff}');
            return Self::read(Box::new(Plain(Cursor::new(text.into_bytes().into_boxed_slice()))));
        };
        let ids = transcoder.clone();

        let mut scanner = Scanner::default();
        let mut assembly = Assembly::default();
        // Where the portion in hand began.
        let mut offset = 0u64;
        loop {
            let end = portion.is_empty();
            if end {
                transcoder.finish(scanner.text());
            } else {
                transcoder.feed(&portion, scanner.text());
            }
            while let Some(piece) = scanner.next(end) {
                assembly.take(piece)?;
            }
            if end || scanner.is_done() {
                break;
            }
            offset += portion.len() as u64;
            portion.clear();
            source.read_at(offset, &mut portion, PORTION)?;
        }
        // Where to look for the pictures from. The text led to the tag
        // of the first: it lies as far before the end of what was read
        // as the scanner had text from it on - a few bytes more at most,
        // those of a character not yet whole, since text is never
        // shorter than the bytes it was made from. Otherwise (the text
        // never led there, as after a comment left open, or pictures
        // came before it) they are looked for from the start.
        let read = offset + portion.len() as u64;
        let pictures_from = match scanner.pictures_tail() {
            Some(tail) if !scanner.skipped_binaries() => read.saturating_sub(tail as u64 + 4),
            _ => 0,
        };
        drop(scanner);

        assembly.finish(Pictures { source, binaries: Binaries::new(pictures_from, ids) })
    }
}

/// Which entry of an archive is the book: one named `.fb2`, or failing
/// that any - but not what a Mac puts into its archives beside each
/// file (`__MACOSX/._book.fb2`: the file's attributes, not a book), nor
/// a folder. Of several, the first by name, so that the same archive
/// always opens as the same book: the names come in no order.
fn book_in<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let rank = |name: &str| {
        let file = name.rsplit('/').next().unwrap_or(name);
        let aside = name.split('/').any(|part| part == "__MACOSX") || file.starts_with("._");
        (aside || file.is_empty(), !name.to_ascii_lowercase().ends_with(".fb2"))
    };
    names.min_by_key(|name| (rank(name), *name))
}

/// A book being put together from the pieces of its file.
#[derive(Default)]
struct Assembly {
    /// Whether the file's head was seen, and was that of an FB2 file.
    recognised: bool,
    metadata: Metadata,
    /// The id of the cover picture.
    cover: Option<String>,
    builder: Builder,
    chapters: Vec<Box<[u8]>>,
    weights: Vec<u64>,
}

impl Assembly {
    /// Take in the next piece of the file: parse it, build it, and
    /// pack the chapters it completes.
    fn take(&mut self, piece: Piece<'_>) -> Result<()> {
        match piece {
            Piece::Head(xml) => {
                let document = parse(xml, Syntax::Xml);
                let root = document.root().find("FictionBook").ok_or_else(not_fb2)?;
                self.recognised = true;
                let info = root.child("description").and_then(|d| d.child("title-info"));
                self.metadata = info.map(metadata).unwrap_or_default();
                if let Some(image) = info.and_then(cover_image) {
                    self.cover = picture_id(image);
                    self.builder.cover(image);
                }
            }
            Piece::BodyStart(tag) => {
                let document = parse(tag, Syntax::Xml);
                let named = document.root().elements().next().is_some_and(|body| body.attr("name").is_some());
                self.builder.begin_body(named);
            }
            Piece::Section(xml) | Piece::Loose(xml) => {
                let document = parse(xml, Syntax::Xml);
                for node in document.root().elements() {
                    self.builder.body_block(node);
                }
            }
            Piece::BodyEnd => self.builder.end_body(),
            // Out of its place, after the text: it can still name the
            // book and its cover picture, but the cover can no longer be
            // the first page.
            Piece::Description(xml) => {
                let document = parse(xml, Syntax::Xml);
                let info = document.root().find("description").and_then(|d| d.child("title-info"));
                if let (true, Some(info)) = (self.metadata.title.is_empty(), info) {
                    self.metadata = metadata(info);
                }
                if self.cover.is_none() {
                    self.cover = info.and_then(cover_image).and_then(picture_id);
                }
            }
        }
        self.pack();
        Ok(())
    }

    /// Pack the chapters finished so far; each is let go as it is packed.
    fn pack(&mut self) {
        for (chapter, weight) in self.builder.drain() {
            self.chapters.push(pack::pack(&chapter).into_boxed_slice());
            self.weights.push(weight);
        }
    }

    /// Every piece has been taken in: the book, with the way to its
    /// pictures.
    fn finish(mut self, pictures: Pictures) -> Result<Fb2Book> {
        if !self.recognised {
            return Err(not_fb2());
        }
        self.builder.end();
        self.pack();
        if self.chapters.is_empty() {
            return Err(BookError::Format("the book has no text".into()));
        }
        let built = self.builder.finish();
        Ok(Fb2Book {
            metadata: self.metadata,
            toc: built.toc,
            notes: built.notes,
            chapters: self.chapters,
            weights: self.weights,
            ids: built.ids,
            cover: self.cover,
            pictures: RefCell::new(pictures),
        })
    }
}

fn not_fb2() -> BookError {
    BookError::Format("not an FB2 file: no <FictionBook> element".into())
}

/// The `<image>` of the cover, in the book's `<title-info>`.
fn cover_image(info: NodeRef<'_>) -> Option<NodeRef<'_>> {
    info.child("coverpage")?.find("image")
}

/// The id of the picture an `<image>` shows.
fn picture_id(image: NodeRef<'_>) -> Option<String> {
    image.attr("href").map(|href| href.trim_start_matches('#').to_owned())
}

fn metadata(info: NodeRef<'_>) -> Metadata {
    let text = |node: NodeRef<'_>| node.text().split_whitespace().collect::<Vec<_>>().join(" ");
    let authors = info.elements().filter(|e| e.local_name() == "author").filter_map(|author| {
        let parts = ["first-name", "middle-name", "last-name"];
        let name: Vec<String> =
            parts.iter().filter_map(|part| author.child(part)).map(text).filter(|t| !t.is_empty()).collect();
        let name = if name.is_empty() { author.child("nickname").map(text)? } else { name.join(" ") };
        (!name.is_empty()).then_some(name)
    });
    Metadata {
        title: info.child("book-title").map(text).unwrap_or_default(),
        authors: authors.collect(),
        language: info.child("lang").map(text).filter(|lang| !lang.is_empty()),
        identifier: None,
    }
}

impl BookSource for Fb2Book {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    fn chapter_count(&self) -> usize {
        self.chapters.len()
    }

    fn chapter(&self, index: usize) -> Result<Chapter> {
        let packed =
            self.chapters.get(index).ok_or_else(|| BookError::NotFound(format!("chapter {index}")))?;
        let mut chapter = pack::unpack(packed)
            .ok_or_else(|| BookError::Format(format!("chapter {index} could not be unpacked")))?;
        // Links by id were built before the whole book was known: now
        // they are pointed at their chapters. A link to an id that does
        // not exist stays within its own chapter.
        for link in &mut chapter.links {
            if let LinkTarget::Internal(target) = link {
                if target.chapter == UNRESOLVED {
                    let id = target.anchor.as_deref().unwrap_or("");
                    target.chapter = self.ids.get(id).copied().unwrap_or(index);
                }
            }
        }
        Ok(chapter)
    }

    fn chapter_weight(&self, index: usize) -> u64 {
        self.weights.get(index).copied().unwrap_or(0)
    }

    fn chapter_kind(&self, index: usize) -> ChapterKind {
        if self.notes.contains(&index) {
            ChapterKind::Notes
        } else {
            ChapterKind::Section
        }
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        let mut pictures = self.pictures.borrow_mut();
        let Pictures { source, binaries } = &mut *pictures;
        binaries.read(&mut **source, path)
    }

    fn cover(&self) -> Option<Vec<u8>> {
        self.resource(self.cover.as_deref()?).ok()
    }
}

#[cfg(test)]
mod tests {
    use cogitata_model::{Align, Baseline, Block, Inline, LinkTarget, Target};

    use super::*;

    const BOOK: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
 <description><title-info>
   <author><first-name>Ann</first-name><last-name>Author</last-name></author>
   <author><nickname>nick</nickname></author>
   <book-title>The  Book</book-title><lang>en</lang>
   <coverpage><image l:href="#cover.png"/></coverpage>
 </title-info></description>
 <body>
  <title><p>The Book</p></title>
  <section>
   <title><p>Part One</p></title>
   <epigraph><p>Motto</p><text-author>Someone</text-author></epigraph>
   <section id="c1">
    <title><p>Chapter</p><p>One</p></title>
    <p>First <strong>bold</strong>
       and <emphasis>italic</emphasis> text<a l:href="#n1" type="note">[1]</a>.</p>
    <empty-line/>
    <p>See <a l:href="#c2">chapter two</a> or <a l:href="http://example.org/">the web</a>.</p>
    <section><title><p>Deeper</p></title><p>Still chapter one.</p></section>
   </section>
   <section id="c2">
    <title><p>Chapter Two</p></title>
    <poem><stanza><v>A line</v><v>Another</v></stanza></poem>
    <p></p>
   </section>
  </section>
 </body>
 <body name="notes">
  <title><p>Notes</p></title>
  <section id="n1"><title><p>1</p></title><p>The note.</p></section>
 </body>
 <binary content-type="image/png" id="cover.png">aGVs
  bG8=</binary>
 <binary id='second'>IQ==</binary>
</FictionBook>"##;

    fn show(chapter: &Chapter) -> Vec<String> {
        let line = |block: &Block| match block {
            Block::Rule => "---".to_owned(),
            Block::Paragraph(p) => p
                .inlines
                .iter()
                .map(|inline| match inline {
                    Inline::Text(run) => run.text.clone(),
                    Inline::Image(image) => format!("<{}>", image.src),
                    Inline::Anchor(id) => format!("#{id}:"),
                    Inline::LineBreak => "/".to_owned(),
                })
                .collect(),
        };
        chapter.blocks.iter().map(line).collect()
    }

    #[test]
    fn reads_metadata_cover_and_images() {
        let book = Fb2Book::from_bytes(BOOK.as_bytes()).unwrap();
        let meta = book.metadata();
        assert_eq!((meta.title.as_str(), meta.language.as_deref()), ("The Book", Some("en")));
        assert_eq!(meta.authors, ["Ann Author", "nick"]);
        assert_eq!(show(&book.chapter(0).unwrap()), ["<cover.png>"]);
        assert_eq!(book.resource("cover.png").unwrap(), b"hello");
        assert_eq!(book.resource("second").unwrap(), b"!");
        assert!(book.resource("missing").is_err());
    }

    #[test]
    fn the_cover_picture_is_the_one_the_description_names() {
        let cover = |file: &str| Fb2Book::from_bytes(file.as_bytes()).unwrap().cover();
        let hello = Some(b"hello".to_vec());
        assert_eq!(cover(BOOK), hello);
        // Whatever the prefix of the attribute, or without one.
        let named = r##"<image l:href="#cover.png"/>"##;
        for other in [r##"<image xlink:href="#cover.png"/>"##, r##"<image href="#cover.png"/>"##] {
            assert_eq!(cover(&BOOK.replace(named, other)), hello, "{other}");
        }
        // None named, one without a name, and one that is not there.
        for other in ["", "<image/>", r##"<image l:href="#"/>"##, r##"<image l:href="#gone.png"/>"##] {
            assert_eq!(cover(&BOOK.replace(named, other)), None, "{other}");
        }
        assert_eq!(cover(&BOOK.replace(&format!("<coverpage>{named}</coverpage>"), "")), None);
    }

    #[test]
    fn sections_become_chapters_and_contents() {
        let book = Fb2Book::from_bytes(BOOK.as_bytes()).unwrap();
        let chapters: Vec<Vec<String>> =
            (0..book.chapter_count()).map(|i| show(&book.chapter(i).unwrap())).collect();
        assert_eq!(chapters.len(), 5, "cover, title page, two chapters, notes");
        assert_eq!(chapters[1], ["The Book"]);
        // The part's heading and epigraph open its first chapter.
        assert_eq!(
            chapters[2],
            [
                "Part One",
                "Motto",
                "Someone",
                "#c1:Chapter",
                "One",
                "First bold and italic text[1].",
                "See chapter two or the web.",
                "#cogitata-section-1:Deeper",
                "Still chapter one."
            ]
        );
        assert_eq!(chapters[3], ["#c2:Chapter Two", "A line", "Another"]);
        assert_eq!(chapters[4], ["Notes", "#n1:1", "The note."]);

        let mut toc = Vec::new();
        TocEntry::walk(book.toc(), &mut |depth, entry| {
            toc.push((depth, entry.title.as_str(), entry.target.chapter, entry.target.anchor.as_deref()));
        });
        assert_eq!(
            toc,
            [
                (0, "Part One", 2, None),
                (1, "Chapter One", 2, Some("c1")),
                (2, "Deeper", 2, Some("cogitata-section-1")),
                (1, "Chapter Two", 3, None),
                (0, "Notes", 4, None),
            ]
        );
        assert_eq!(
            [3, 4].map(|chapter| book.chapter_kind(chapter)),
            [ChapterKind::Section, ChapterKind::Notes]
        );
        // Notes without a heading are listed without a name: the reader
        // has one for them, in its own language.
        let nameless = BOOK.replace("<title><p>Notes</p></title>", "");
        let book = Fb2Book::from_bytes(nameless.as_bytes()).unwrap();
        let last = book.toc().last().unwrap();
        assert_eq!((last.title.as_str(), book.chapter_kind(last.target.chapter)), ("", ChapterKind::Notes));
    }

    #[test]
    fn links_styles_and_spacing() {
        let book = Fb2Book::from_bytes(BOOK.as_bytes()).unwrap();
        let chapter = book.chapter(2).unwrap();
        let internal =
            |chapter, anchor: &str| LinkTarget::Internal(Target { chapter, anchor: Some(anchor.into()) });
        assert_eq!(
            chapter.links,
            [internal(4, "n1"), internal(3, "c2"), LinkTarget::External("http://example.org/".into())]
        );
        let paragraph = |index: usize| match &chapter.blocks[index] {
            Block::Paragraph(p) => p,
            Block::Rule => panic!("not a paragraph"),
        };
        let runs = |index: usize| {
            paragraph(index).inlines.iter().filter_map(|i| {
                if let Inline::Text(run) = i {
                    Some(run)
                } else {
                    None
                }
            })
        };
        // Headings are centred and bold; body text is justified and indented.
        let heading = paragraph(0);
        assert_eq!((heading.style.align, heading.style.keep_with_next), (Align::Center, true));
        assert!(runs(0).all(|run| run.style.bold && run.style.size > 1.0));
        assert_eq!((paragraph(5).style.align, paragraph(5).style.text_indent), (Align::Justify, 1.5));
        // The epigraph is inset and its author set to the right.
        assert!(paragraph(1).style.margin_left > 0.0 && runs(1).all(|run| run.style.italic));
        assert_eq!(paragraph(2).style.align, Align::Right);
        // Inline styles, and the footnote reference raised.
        let styled: Vec<_> = runs(5).map(|r| (r.text.as_str(), r.style.bold, r.style.italic)).collect();
        assert_eq!(styled[1], ("bold", true, false));
        assert_eq!(styled[3], ("italic", false, true));
        let note = runs(5).find(|run| run.text == "[1]").unwrap();
        assert_eq!(
            (note.style.baseline, note.link),
            (Baseline::Superscript, Some(cogitata_model::LinkId(0)))
        );
        // <empty-line/> is space above the next paragraph.
        assert_eq!((paragraph(5).style.margin_top, paragraph(6).style.margin_top), (0.7, 1.0));
    }

    /// A long book: 300 chapters, each with a link to its note, then
    /// the notes, then two pictures. Several portions of the file.
    fn long_book() -> String {
        let mut book = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook><description><title-info>\
             <book-title>Long</book-title></title-info></description><body>",
        );
        for n in 0..300 {
            book.push_str(&format!("<section id=\"c{n}\"><title><p>Chapter {n}</p></title>"));
            for line in 0..12 {
                book.push_str(&format!(
                    "<p>Строка {line} главы {n}, довольно длинная, чтобы книга была большой.</p>"
                ));
            }
            book.push_str(&format!("<p>See <a l:href=\"#n{n}\" type=\"note\">[{n}]</a>.</p></section>"));
        }
        book.push_str("</body><body name=\"notes\"><title><p>Notes</p></title>");
        for n in 0..300 {
            book.push_str(&format!(
                "<section id=\"n{n}\"><title><p>{n}</p></title><p>Note {n}.</p></section>"
            ));
        }
        book.push_str("</body><binary id=\"one.png\">aGVsbG8=</binary>");
        book.push_str(&format!("<binary id=\"two.jpg\">{}</binary></FictionBook>", "QUJD".repeat(50_000)));
        book
    }

    /// A ZIP archive with one entry, deflated.
    fn zipped(name: &str, data: &[u8]) -> Vec<u8> {
        zipped_at(name, data, 6)
    }

    /// The same, deflated at the given level (0: only stored blocks).
    fn zipped_at(name: &str, data: &[u8], level: u8) -> Vec<u8> {
        archive_of(&[(name, data)], level)
    }

    /// A ZIP archive of these entries, deflated at the given level.
    fn archive_of(entries: &[(&str, &[u8])], level: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let mut directory = Vec::new();
        for (name, data) in entries {
            let packed = miniz_oxide::deflate::compress_to_vec(data, level);
            let header = |out: &mut Vec<u8>, signature: u32, at: Option<u32>| {
                out.extend(signature.to_le_bytes());
                out.extend([20, 0].repeat(if at.is_some() { 2 } else { 1 })); // versions
                out.extend([0, 0, 8, 0, 0, 0, 0, 0]); // flags, deflate, time, date
                out.extend(0u32.to_le_bytes()); // checksum: not looked at when read in parts
                out.extend((packed.len() as u32).to_le_bytes());
                out.extend((data.len() as u32).to_le_bytes());
                out.extend((name.len() as u16).to_le_bytes());
                out.extend([0u8; 2]); // extra
                if let Some(at) = at {
                    out.extend([0u8; 10]); // comment, disk, attributes
                    out.extend(at.to_le_bytes()); // where the entry is
                }
                out.extend(name.as_bytes());
            };
            let at = out.len() as u32;
            header(&mut out, 0x0403_4b50, None);
            out.extend(&packed);
            header(&mut directory, 0x0201_4b50, Some(at));
        }
        let start = out.len() as u32;
        out.extend(&directory);
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0, 0, 0, 0]);
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((directory.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend([0u8; 2]);
        out
    }

    /// Everything a reader can get from a book, to tell two alike.
    fn everything(book: &Fb2Book) -> (Vec<Chapter>, Vec<u64>, Vec<TocEntry>, Vec<u8>) {
        let chapters = (0..book.chapter_count()).map(|i| book.chapter(i).unwrap()).collect();
        let weights = (0..book.chapter_count()).map(|i| book.chapter_weight(i)).collect();
        (chapters, weights, book.toc().to_vec(), book.resource("two.jpg").unwrap())
    }

    #[test]
    fn a_long_book_is_read_in_a_stream() {
        let text = long_book();
        assert!(text.len() > 5 * PORTION, "longer than a few portions");
        let book = Fb2Book::from_bytes(text.as_bytes()).unwrap();
        assert_eq!((book.chapter_count(), book.toc().len()), (301, 301));
        assert_eq!(book.metadata().title, "Long");
        // A link made long before its target was read leads to it.
        let first = book.chapter(0).unwrap();
        let notes = LinkTarget::Internal(Target { chapter: 300, anchor: Some("n0".into()) });
        assert_eq!(first.links, [notes]);
        assert_eq!(show(&book.chapter(299).unwrap())[0], "#c299:Chapter 299");
        assert_eq!(show(&book.chapter(300).unwrap())[..3], ["Notes", "#n0:0", "Note 0."]);
        // The pictures were not read to open the book, and are there.
        assert_eq!(book.resource("one.png").unwrap(), b"hello");
        assert_eq!(book.resource("two.jpg").unwrap(), "ABC".repeat(50_000).as_bytes());
        assert!(book.resource("three").is_err());
    }

    #[test]
    fn a_book_reads_the_same_plain_zipped_or_in_another_encoding() {
        let text = long_book();
        let plain = everything(&Fb2Book::from_bytes(text.as_bytes()).unwrap());
        let archive = zipped("long.fb2", text.as_bytes());
        assert!(archive.len() < text.len() / 4);
        assert!(everything(&Fb2Book::from_bytes(&archive).unwrap()) == plain, "zipped");

        // UTF-16, with its mark: read whole, to the same book.
        let mut wide = vec![0xff, 0xfe];
        wide.extend(text.replace("utf-8", "utf-16").encode_utf16().flat_map(u16::to_le_bytes));
        assert!(everything(&Fb2Book::from_bytes(&wide).unwrap()) == plain, "UTF-16");

        // A file on disk, as books are opened.
        let path = std::env::temp_dir().join(format!("cogitata-fb2-test-{}.fb2.zip", std::process::id()));
        std::fs::write(&path, &archive).unwrap();
        let from_file = Fb2Book::open(&path).map(|book| everything(&book));
        std::fs::remove_file(&path).unwrap();
        assert!(from_file.unwrap() == plain, "from a file");
    }

    #[test]
    fn one_byte_encodings_are_read_in_a_stream_too() {
        // windows-1251: "Да", and a picture whose id is "об".
        let mut file = b"<?xml version=\"1.0\" encoding=\"windows-1251\"?><FictionBook><body><section>\
            <p>\xc4\xe0 <image l:href=\"#\xee\xe1\"/></p></section></body>\
            <binary id=\"\xee\xe1\">IQ==</binary></FictionBook>"
            .to_vec();
        let book = Fb2Book::from_bytes(&file).unwrap();
        assert_eq!(show(&book.chapter(0).unwrap()), ["Да <об>"]);
        assert_eq!(book.resource("об").unwrap(), b"!");
        // Pictures before the text, out of their place, are found as well.
        file = b"<FictionBook><binary id=\"early\">IQ==</binary><body><section><p>x</p></section></body>\
            <binary id=\"late\">aGVsbG8=</binary></FictionBook>"
            .to_vec();
        let book = Fb2Book::from_bytes(&file).unwrap();
        assert_eq!(
            (book.resource("early").unwrap(), book.resource("late").unwrap()),
            (b"!".to_vec(), b"hello".to_vec())
        );
    }

    #[test]
    fn utf16_wins_over_a_declaration_left_from_another_encoding() {
        // A windows-1251 book saved again as "Unicode": the declaration
        // still names the old encoding, the byte order mark tells the truth.
        let text = "<?xml version=\"1.0\" encoding=\"windows-1251\"?><FictionBook><description><title-info>\
            <book-title>Книга</book-title></title-info></description><body><section><p>Привет \
            <image l:href=\"#обложка\"/></p></section></body><binary id=\"обложка\">IQ==</binary></FictionBook>";
        for big_endian in [false, true] {
            let mut wide = if big_endian { vec![0xfe, 0xff] } else { vec![0xff, 0xfe] };
            let bytes = |unit: u16| if big_endian { unit.to_be_bytes() } else { unit.to_le_bytes() };
            wide.extend(text.encode_utf16().flat_map(bytes));
            let book = Fb2Book::from_bytes(&wide).unwrap();
            assert_eq!(book.metadata().title, "Книга");
            assert_eq!(show(&book.chapter(0).unwrap()), ["Привет <обложка>"]);
            assert_eq!(book.resource("обложка").unwrap(), b"!");
        }
    }

    #[test]
    fn pictures_are_found_when_the_text_never_reaches_them() {
        // A comment that is never closed hides the rest of the file from
        // the text; the pictures are there all the same.
        let mut file =
            String::from("<FictionBook><body><section><p>Text</p><!-- never closed</section></body>");
        file.push_str("<binary id=\"first\">IQ==</binary>");
        file.push_str(&format!("<binary id=\"big\">{}</binary>", "QUJD".repeat(3 * PORTION / 4)));
        file.push_str("<binary id=\"last\">aGVsbG8=</binary></FictionBook>");
        let book = Fb2Book::from_bytes(file.as_bytes()).unwrap();
        assert_eq!(show(&book.chapter(0).unwrap()), ["Text"]);
        assert_eq!(book.resource("first").unwrap(), b"!");
        assert_eq!(book.resource("big").unwrap().len(), 9 * PORTION / 4);
        assert_eq!(book.resource("last").unwrap(), b"hello");
    }

    #[test]
    fn the_first_picture_is_found_however_the_archive_hands_out_its_bytes() {
        // Stored blocks end where the inflater's window does, so the bytes
        // come in portions of any length, a few bytes too: the tag of the
        // first picture may lie across several of them.
        for lead in (32_700..32_800).step_by(7) {
            let mut file = String::from("<FictionBook><body><section><p>");
            file.push_str(&"x".repeat(lead - file.len() - "</p></section></body>".len()));
            file.push_str("</p></section></body>");
            assert_eq!(file.len(), lead);
            file.push_str("<binary content-type=\"image/jpeg\" id=\"cover.jpg\">aGVsbG8=</binary>");
            file.push_str(&format!("<binary id=\"second\">{}</binary></FictionBook>", "QUJD".repeat(2000)));
            let book = Fb2Book::from_bytes(&zipped_at("book.fb2", file.as_bytes(), 0)).unwrap();
            assert_eq!(book.resource("cover.jpg").unwrap(), b"hello", "the tag begins at {lead}");
            assert_eq!(book.resource("second").unwrap().len(), 6000);
        }
    }

    #[test]
    fn markup_that_only_looks_like_the_books_structure_is_left_alone() {
        let chapters = |file: &str| {
            let book = Fb2Book::from_bytes(file.as_bytes()).unwrap();
            let chapters: Vec<_> =
                (0..book.chapter_count()).map(|i| show(&book.chapter(i).unwrap())).collect();
            (book.metadata().title.clone(), chapters)
        };
        let text = |lines: &[&str]| lines.iter().map(|line| (*line).to_owned()).collect::<Vec<_>>();
        // A processing instruction and a doubled `<` are not tags.
        let (title, found) = chapters(
            "<FictionBook><description><?pi <body> ?><title-info><book-title>Title</book-title>\
             </title-info></description><<body><section><p>one</p></section><section><p>two</p></section>\
             </body></FictionBook>",
        );
        assert_eq!((title.as_str(), found), ("Title", vec![text(&["one"]), text(&["two"])]));
        // A body inside the description, or inside a section, is content.
        let (title, found) = chapters(
            "<FictionBook><description><title-info><annotation><body><p>blurb</p></body></annotation>\
             <book-title>Title</book-title></title-info></description><body><section><p>first</p>\
             <body><p>stray</p></body><p>rest of one</p></section><section><p>two</p></section></body>\
             </FictionBook>",
        );
        assert_eq!(title, "Title");
        assert_eq!(found, [text(&["first", "stray", "rest of one"]), text(&["two"])]);
        // An end tag of another name closes nothing.
        let (_, found) = chapters(
            "<FictionBook><body><section><p>first </fb:section>paragraph</p></section>\
             <section><p>two</p></section></body></FictionBook>",
        );
        assert_eq!(found, [text(&["first paragraph"]), text(&["two"])]);
    }

    #[test]
    fn sections_nested_without_end_keep_their_text() {
        let (open, close) = ("<section>".repeat(50_000), "</section>".repeat(50_000));
        let xml = format!("<FictionBook><body>{open}<p>Far down.</p>{close}</body></FictionBook>");
        let book = Fb2Book::from_bytes(xml.as_bytes()).unwrap();
        assert_eq!(show(&book.chapter(0).unwrap()).concat(), "Far down.");
    }

    #[test]
    fn a_description_after_the_text_still_names_the_book() {
        let book = Fb2Book::from_bytes(
            b"<FictionBook><body><section><p>x</p></section></body><description><title-info>\
              <author><first-name>A</first-name><last-name>B</last-name></author>\
              <book-title>Late Title</book-title><lang>ru</lang>\
              <coverpage><image l:href=\"#p\"/></coverpage></title-info></description>\
              <binary id=\"p\">IQ==</binary></FictionBook>",
        )
        .unwrap();
        let meta = book.metadata();
        assert_eq!((meta.title.as_str(), meta.language.as_deref()), ("Late Title", Some("ru")));
        assert_eq!(meta.authors, ["A B"]);
        assert_eq!(book.chapter_count(), 1);
        assert_eq!(book.resource("p").unwrap(), b"!");
        assert_eq!(book.cover().as_deref(), Some(&b"!"[..]));
    }

    #[test]
    fn the_book_is_found_among_what_else_an_archive_holds() {
        // As a Mac packs it: beside the book, a file of the same name
        // with `._` before it, which is not a book. Entries come out of
        // an archive in no order, a different one each time.
        let book = b"<FictionBook><body><section><p>the book</p></section></body></FictionBook>";
        let other = b"<FictionBook><body><section><p>another</p></section></body></FictionBook>";
        let archive = archive_of(
            &[
                ("__MACOSX/._book.fb2", &[0, 5, 22, 7, 0, 2, 0, 0][..]),
                ("notes/._zebra.fb2", &[0, 5, 22, 7][..]),
                ("zebra.FB2", &other[..]),
                ("book.fb2", &book[..]),
                ("cover.jpg", &[0xff, 0xd8][..]),
            ],
            6,
        );
        for _ in 0..40 {
            let book = Fb2Book::from_bytes(&archive).unwrap();
            assert_eq!(show(&book.chapter(0).unwrap()), ["the book"], "the first by name, each time");
        }
        // No name says which is the book: still not the Mac's own files.
        let archive =
            archive_of(&[("__MACOSX/._a", &[0, 5][..]), ("._b", &[0, 5][..]), ("text", &book[..])], 6);
        for _ in 0..40 {
            assert!(Fb2Book::from_bytes(&archive).is_ok());
        }
    }

    #[test]
    fn the_cells_of_a_table_say_where_they_stand() {
        let book = r##"<FictionBook><body><section><p>Before.</p>
            <table id="t"><tr><th>Name</th><th colspan="2">Years</th></tr>
            <tr><td rowspan="2">Ann</td><td align="right">1901</td><td>1950</td></tr>
            <tr><td></td><td>and <strong>after</strong></td></tr></table>
            <p>After.</p></section></body></FictionBook>"##;
        let book = Fb2Book::from_bytes(book.as_bytes()).unwrap();
        let chapter = book.chapter(0).unwrap();
        let cells: Vec<Option<(u16, u16, u16, bool)>> = chapter
            .blocks
            .iter()
            .map(|block| match block {
                Block::Paragraph(p) => {
                    p.style.cell.map(|cell| (cell.row, cell.column, cell.span, cell.header))
                }
                Block::Rule => None,
            })
            .collect();
        assert_eq!(
            show(&chapter),
            ["Before.", "#t:Name", "Years", "Ann", "1901", "1950", "and after", "After."]
        );
        // "Ann" goes down two rows: the last row begins beside it, and
        // its empty cell takes a column all the same.
        assert_eq!(
            cells,
            [
                None,
                Some((0, 0, 1, true)),
                Some((0, 1, 2, true)),
                Some((1, 0, 1, false)),
                Some((1, 1, 1, false)),
                Some((1, 2, 1, false)),
                Some((2, 2, 1, false)),
                None
            ]
        );
        let Block::Paragraph(year) = &chapter.blocks[4] else { panic!() };
        assert_eq!((year.style.align, year.style.text_indent), (Align::Right, 0.0));
        let Block::Paragraph(name) = &chapter.blocks[1] else { panic!() };
        assert!(matches!(&name.inlines[1], Inline::Text(run) if run.style.bold));
    }

    #[test]
    fn rejects_what_is_not_fb2() {
        assert!(Fb2Book::from_bytes(b"<html><body>no</body></html>").is_err());
        assert!(Fb2Book::from_bytes(b"<FictionBook><body></body></FictionBook>").is_err());
        assert!(Fb2Book::from_bytes(b"PK\x03\x04 not really a zip").is_err());
    }
}
