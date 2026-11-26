use std::collections::HashMap;
use std::io::Cursor;
use std::ops::Range;
use std::path::Path;

use cogitata_markup::{parse, NodeRef, Syntax};
use cogitata_model::{pack, BookError, BookSource, Chapter, Metadata, Result, TocEntry};
use cogitata_zip::ZipArchive;

use crate::build::Builder;
use crate::{base64, encoding};

/// An FB2 book, read completely when opened.
///
/// The file is one XML document, so there is nothing to gain from reading
/// it piecemeal: it is parsed once, turned into chapters, and the XML tree
/// is dropped. What stays in memory is the text of the book and its
/// images, still base64-encoded until one is shown.
#[derive(Debug)]
pub struct Fb2Book {
    metadata: Metadata,
    toc: Vec<TocEntry>,
    /// The chapters, each packed ([`cogitata_model::pack`]): an FB2 file is
    /// read whole, and a chapter kept as built is many small pieces that
    /// would be copied whole every time it is asked for. Unpacked, it is
    /// a new chapter at once.
    chapters: Vec<Box<[u8]>>,
    weights: Vec<u64>,
    /// The end of the file, where the images are, as it was written.
    binary_text: String,
    /// Image id to where its base64 data is in `binary_text`.
    binaries: HashMap<String, Range<usize>>,
}

impl Fb2Book {
    /// Open a `.fb2` file, or a ZIP archive holding one (`.fb2.zip`, `.fbz`).
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_owned(std::fs::read(path)?)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::from_owned(bytes.to_vec())
    }

    /// Open from the bytes of a file, which are let go as soon as they
    /// are text: a book is not kept in memory in more forms at once than
    /// opening it needs.
    fn from_owned(bytes: Vec<u8>) -> Result<Self> {
        if bytes.starts_with(b"PK") {
            let mut archive =
                ZipArchive::new(Cursor::new(&bytes[..])).map_err(|e| BookError::Format(e.to_string()))?;
            let name = archive
                .names()
                .find(|name| name.to_ascii_lowercase().ends_with(".fb2"))
                .or_else(|| archive.names().next())
                .map(str::to_owned)
                .ok_or_else(|| BookError::Format("the archive is empty".into()))?;
            let inner = archive.read(&name).map_err(|e| BookError::Format(e.to_string()))?;
            drop(archive);
            drop(bytes);
            return Self::from_xml(encoding::decode_owned(inner));
        }
        Self::from_xml(encoding::decode_owned(bytes))
    }

    fn from_xml(mut text: String) -> Result<Self> {
        // The images come last and are often most of the file. They are
        // base64 text that needs no XML parsing, so only what precedes
        // them is parsed; the parser copes with the missing end tag.
        let binary_text = text.split_off(text.find("<binary").unwrap_or(text.len()));
        let document = parse(&text, Syntax::Xml);
        let root = document
            .root()
            .find("FictionBook")
            .ok_or_else(|| BookError::Format("not an FB2 file: no <FictionBook> element".into()))?;

        let title_info = root.child("description").and_then(|d| d.child("title-info"));
        let mut builder = Builder::default();
        let cover = title_info.and_then(|info| info.child("coverpage")).and_then(|cover| cover.find("image"));
        if let Some(image) = cover {
            builder.cover(image);
        }
        for body in root.elements().filter(|e| e.local_name() == "body") {
            builder.body(body);
        }
        let built = builder.finish();
        if built.chapters.is_empty() {
            return Err(BookError::Format("the book has no text".into()));
        }
        let metadata = title_info.map(metadata).unwrap_or_default();
        // The tree and the text it was read from are done with.
        drop(document);
        drop(text);
        // Each chapter is let go as it is packed.
        let chapters =
            built.chapters.into_iter().map(|chapter| pack::pack(&chapter).into_boxed_slice()).collect();
        Ok(Self {
            metadata,
            toc: built.toc,
            chapters,
            weights: built.weights,
            binaries: find_binaries(&binary_text),
            binary_text,
        })
    }
}

/// Locate every `<binary id="...">data</binary>` in the tail of the file.
fn find_binaries(text: &str) -> HashMap<String, Range<usize>> {
    let mut found = HashMap::new();
    let mut at = 0;
    while let Some(start) = text[at..].find("<binary").map(|offset| at + offset) {
        let Some(tag_end) = text[start..].find('>').map(|offset| start + offset) else {
            break;
        };
        let data_end = text[tag_end..].find('<').map_or(text.len(), |offset| tag_end + offset);
        let tag = &text[start..tag_end];
        // The id is the value of ` id="..."` (or with single quotes).
        let id = tag.split_once(" id=").and_then(|(_, rest)| {
            let quote = rest.chars().next().filter(|q| matches!(q, '"' | '\''))?;
            rest[1..].split(quote).next()
        });
        if let Some(id) = id {
            found.insert(id.to_owned(), tag_end + 1..data_end);
        }
        at = data_end;
    }
    found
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
        pack::unpack(packed)
            .ok_or_else(|| BookError::Format(format!("chapter {index} could not be unpacked")))
    }

    fn chapter_weight(&self, index: usize) -> u64 {
        self.weights.get(index).copied().unwrap_or(0)
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        let range = self.binaries.get(path).ok_or_else(|| BookError::NotFound(path.to_owned()))?;
        Ok(base64::decode(&self.binary_text[range.clone()]))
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

    #[test]
    fn rejects_what_is_not_fb2() {
        assert!(Fb2Book::from_bytes(b"<html><body>no</body></html>").is_err());
        assert!(Fb2Book::from_bytes(b"<FictionBook><body></body></FictionBook>").is_err());
        assert!(Fb2Book::from_bytes(b"PK\x03\x04 not really a zip").is_err());
    }
}
