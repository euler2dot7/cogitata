use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use cogitata_model::paged::{chapter_of_page, page_key};
use cogitata_model::{
    Block, BookError, BookSource, Chapter, Inline, Metadata, PageAim, PageLink, PageRun, Paragraph, Result,
    Target, TextRun, TocEntry,
};

use crate::content::{Fonts, Interpreter, PageContent};
use crate::file::File;
use crate::image;
use crate::object::{Dict, Object, ObjectId};
use crate::text::{build_chapter, read_page};

/// Without bookmarks to go by, a chapter is this many pages.
const PAGES_PER_CHAPTER: usize = 20;
/// A chapter longer than this is cut into parts: a chapter is read and
/// laid out as a whole, and that should stay quick.
const MAX_CHAPTER_PAGES: usize = 40;
/// A page with at least this much text, and a picture over more than
/// this share of it, is a scan with its text: the picture is left out.
const SCAN_TEXT_BYTES: usize = 300;
const SCAN_AREA: f32 = 0.5;
/// The language is guessed from at most this many pages, or bytes of text.
const SAMPLE_PAGES: usize = 8;
const SAMPLE_BYTES: usize = 6000;
/// Limits against files built to waste time.
const MAX_PAGES: usize = 100_000;
const MAX_OUTLINE_ENTRIES: usize = 20_000;
const MAX_TREE_DEPTH: u32 = 64;

/// What is known of a page before it is read.
#[derive(Debug)]
struct Page {
    dict: Rc<Dict>,
    /// Fonts and pictures, its own or inherited.
    resources: Rc<Dict>,
    /// Left, bottom, right, top.
    bounds: [f32; 4],
    /// How many quarter turns clockwise the page is shown turned by.
    quarter_turns: u8,
}

/// What drawing a page takes.
pub(crate) struct PageJob<'a> {
    pub file: &'a File,
    pub fonts: &'a Fonts,
    /// The page's own dictionary.
    pub page: &'a Dict,
    /// The page's drawing program.
    pub content: Vec<u8>,
    pub resources: Rc<Dict>,
    /// Left, bottom, right, top of what is shown, in points.
    pub bounds: [f32; 4],
    pub quarter_turns: u8,
}

/// A PDF read as a book: its text, reflowed.
///
/// A PDF is pages of positioned text, not paragraphs; this backend reads
/// the text out of the pages and gives it to the reader as ordinary
/// paragraphs, so that font size, line width, themes, highlights and
/// search work as for any other book. What the pages looked like
/// (columns, exact line breaks, page numbers) is deliberately not kept.
///
/// Opening reads only the file's table of objects, the page list and the
/// bookmarks; pages are read when their chapter is opened.
pub struct PdfBook {
    file: File,
    fonts: Fonts,
    pages: Vec<Page>,
    /// Which page each page object is.
    page_ids: HashMap<ObjectId, usize>,
    /// The pages of each chapter.
    chapters: Vec<Range<usize>>,
    metadata: Metadata,
    toc: Vec<TocEntry>,
}

impl std::fmt::Debug for PdfBook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdfBook")
            .field("title", &self.metadata.title)
            .field("pages", &self.pages.len())
            .field("chapters", &self.chapters.len())
            .finish()
    }
}

/// A bookmark as the file has it.
struct Bookmark {
    title: String,
    page: Option<usize>,
    children: Vec<Bookmark>,
}

impl PdfBook {
    /// Open a PDF file. It is read from disk as it is needed and never
    /// loaded whole.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::new(File::open(path.as_ref(), b"")?)
    }

    /// Open a PDF file that may be locked with a password (the user's
    /// or the owner's). `for_pages`: as [`PdfBook::open_for_pages`].
    pub fn open_with(path: impl AsRef<Path>, password: &str, for_pages: bool) -> Result<Self> {
        Self::build(File::open(path.as_ref(), password.as_bytes())?, !for_pages)
    }

    /// A PDF that is in memory already.
    pub fn from_bytes(data: Vec<u8>) -> Result<Self> {
        Self::new(File::load(data)?)
    }

    /// Open a PDF to show its pages rather than read its text: what
    /// only the text view needs (a guess at the language, which takes
    /// reading some pages) is left out.
    pub fn open_for_pages(path: impl AsRef<Path>) -> Result<Self> {
        Self::build(File::open(path.as_ref(), b"")?, false)
    }

    fn new(file: File) -> Result<Self> {
        Self::build(file, true)
    }

    fn build(file: File, for_text: bool) -> Result<Self> {
        let root = file.root().ok_or_else(|| BookError::Format("the PDF has no document catalog".into()))?;
        let mut pages = Vec::new();
        let mut ids = HashMap::new();
        if let Some(tree) = root.get("Pages") {
            collect_pages(&file, tree, &Inherited::default(), 0, &mut HashSet::new(), &mut pages, &mut ids);
        }
        if pages.is_empty() {
            return Err(BookError::Format("the PDF has no pages".into()));
        }

        let mut count = 0;
        let bookmarks = file
            .dict(&file.value(&root, "Outlines"))
            .map(|outlines| read_bookmarks(&file, &root, &outlines, &ids, 0, &mut count))
            .unwrap_or_default();
        let chapters = chapters(pages.len(), &bookmarks);
        let toc =
            if bookmarks.is_empty() { page_contents(&chapters) } else { contents(&bookmarks, &chapters, 0) };

        let info = file.dict(&file.value(&file.trailer, "Info"));
        let text = |key: &str| {
            info.as_deref()
                .and_then(|info| file.value(info, key).as_bytes().map(text_string))
                .unwrap_or_default()
        };
        let authors = text("Author")
            .split([';', '&'])
            .map(|name| name.trim().to_owned())
            .filter(|n| !n.is_empty())
            .collect();
        let language = file.value(&root, "Lang").as_bytes().map(text_string).filter(|lang| !lang.is_empty());
        let metadata =
            Metadata { title: text("Title").trim().to_owned(), authors, language, identifier: None };
        let mut book = Self { file, fonts: Fonts::default(), pages, page_ids: ids, chapters, metadata, toc };
        // Few files say what language they are in; the reader hyphenates
        // by it, so look at a sample of the text.
        if for_text && book.metadata.language.is_none() {
            book.metadata.language = crate::language::guess(&book.sample()).map(str::to_owned);
        }
        Ok(book)
    }

    /// The pages of every chapter, in order.
    pub(crate) fn chapters(&self) -> &[Range<usize>] {
        &self.chapters
    }

    /// The pages of a chapter, counted from 0.
    pub fn chapter_pages(&self, index: usize) -> Option<Range<usize>> {
        self.chapters.get(index).cloned()
    }

    /// A page's width and height as it is shown, in points.
    pub fn page_size(&self, page: usize) -> Option<(f32, f32)> {
        let page = self.pages.get(page)?;
        let [left, bottom, right, top] = page.bounds;
        let (width, height) = ((right - left).max(1.0), (top - bottom).max(1.0));
        Some(if page.quarter_turns % 2 == 1 { (height, width) } else { (width, height) })
    }

    /// Everything needed to draw a page.
    pub(crate) fn page_job(&self, page: usize) -> Option<PageJob<'_>> {
        let page = self.pages.get(page)?;
        Some(PageJob {
            file: &self.file,
            fonts: &self.fonts,
            page: &page.dict,
            content: self.content(page),
            resources: Rc::clone(&page.resources),
            bounds: page.bounds,
            quarter_turns: page.quarter_turns,
        })
    }

    /// The text of a page as it lies on it: pieces in reading order
    /// (line by line from the top), placed in points from the page's
    /// top-left corner. Pages shown turned give none.
    pub fn page_runs(&self, number: usize) -> Vec<PageRun> {
        let Some(page) = self.pages.get(number).filter(|page| page.quarter_turns == 0) else {
            return Vec::new();
        };
        let mut content = PageContent::default();
        Interpreter::new(&self.file, &self.fonts, &mut content).run(&self.content(page), &page.resources);
        let [left, bottom, right, top] = page.bounds;
        let mut spans = content.spans;
        spans.retain(|span| {
            span.x >= left - 1.0 && span.x <= right && span.y >= bottom && span.y <= top + 1.0
        });
        // Lines from the top; within a line (baselines less than half a
        // letter apart) from the left.
        spans.sort_by(|a, b| b.y.total_cmp(&a.y));
        let mut line_start = 0;
        for index in 1..=spans.len() {
            let same = index < spans.len()
                && (spans[index].y - spans[line_start].y).abs() < spans[line_start].size * 0.5;
            if !same {
                spans[line_start..index].sort_by(|a, b| a.x.total_cmp(&b.x));
                line_start = index;
            }
        }
        let run = |span: crate::content::Span| {
            let width = (span.end - span.x).max(span.size * 0.2);
            // Each character starts where the code that drew it does.
            let mut marks = span.marks.iter().peekable();
            let mut along = 0.0;
            let mut offsets = Vec::with_capacity(span.text.len());
            for (at, _) in span.text.char_indices() {
                while let Some(&&(from, share)) = marks.peek().filter(|(from, _)| *from as usize <= at) {
                    let _ = from;
                    along = share * width;
                    marks.next();
                }
                offsets.push(along);
            }
            PageRun {
                x: span.x - left,
                // From a little above the tallest letter to a little
                // below the baseline.
                y: top - span.y - span.size * 0.8,
                width,
                height: span.size * 1.05,
                text: span.text,
                offsets,
            }
        };
        spans.into_iter().map(run).collect()
    }

    /// The links on a page: to other pages, or to addresses outside.
    pub fn page_links(&self, number: usize) -> Vec<PageLink> {
        let file = &self.file;
        let (Some(page), Some(root)) =
            (self.pages.get(number).filter(|page| page.quarter_turns == 0), file.root())
        else {
            return Vec::new();
        };
        let [left, _, _, top] = page.bounds;
        let annotations = file.value(&page.dict, "Annots");
        let mut links = Vec::new();
        for annotation in annotations.as_array().unwrap_or(&[]).iter().take(2000) {
            let Some(annotation) = file.dict(annotation) else { continue };
            if file.value(&annotation, "Subtype").as_name() != Some("Link") {
                continue;
            }
            let numbers: Vec<f32> = file
                .value(&annotation, "Rect")
                .as_array()
                .unwrap_or(&[])
                .iter()
                .filter_map(|n| file.resolve(n).as_number())
                .map(|n| n as f32)
                .collect();
            let [a, b, c, d] = numbers[..] else { continue };
            // Where it leads: said outright, or as an action.
            let action = file.dict(&file.value(&annotation, "A"));
            let aim = match (file.value(&annotation, "Dest"), &action) {
                (Object::Null, Some(action)) => match file.value(action, "S").as_name() {
                    Some("GoTo") => destination_page(file, &root, &file.value(action, "D"), &self.page_ids)
                        .map(PageAim::Page),
                    Some("URI") => {
                        file.value(action, "URI").as_bytes().map(|url| PageAim::Url(text_string(url)))
                    }
                    _ => None,
                },
                (Object::Null, None) => None,
                (destination, _) => {
                    destination_page(file, &root, &destination, &self.page_ids).map(PageAim::Page)
                }
            };
            if let Some(aim) =
                aim.filter(|aim| !matches!(aim, PageAim::Page(page) if *page >= self.pages.len()))
            {
                links.push(PageLink {
                    x: a.min(c) - left,
                    y: top - b.max(d),
                    width: (a - c).abs(),
                    height: (b - d).abs(),
                    aim,
                });
            }
        }
        links
    }

    /// The number of pages the PDF has.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// How the fonts of the first pages are stored: one word per font
    /// ("truetype", "cff", "type1", "type3" or "none" if not embedded).
    /// For surveys of what a renderer has to cope with.
    #[doc(hidden)]
    pub fn font_kinds(&self, pages: usize) -> Vec<&'static str> {
        let mut seen = std::collections::HashSet::new();
        let mut kinds = Vec::new();
        for page in self.pages.iter().take(pages) {
            let Some(fonts) = self.file.dict(&self.file.value(&page.resources, "Font")) else { continue };
            for (_, reference) in &fonts.0 {
                if let Object::Ref(id) = reference {
                    if !seen.insert(*id) {
                        continue;
                    }
                }
                let Some(font) = self.file.dict(reference) else { continue };
                let subtype = self.file.value(&font, "Subtype");
                if subtype.as_name() == Some("Type3") {
                    kinds.push("type3");
                    continue;
                }
                let descendant = self
                    .file
                    .value(&font, "DescendantFonts")
                    .as_array()
                    .and_then(|d| self.file.dict(d.first()?));
                let details = descendant.as_deref().unwrap_or(&font);
                let Some(descriptor) = self.file.dict(&self.file.value(details, "FontDescriptor")) else {
                    kinds.push("none");
                    continue;
                };
                kinds.push(if descriptor.get("FontFile2").is_some() {
                    "truetype"
                } else if descriptor.get("FontFile3").is_some() {
                    "cff"
                } else if descriptor.get("FontFile").is_some() {
                    "type1"
                } else {
                    "none"
                });
            }
        }
        kinds
    }

    /// The pieces of text of a page as the file places them, one per
    /// line: position, size and text. For finding out why a page reads
    /// badly; not part of reading.
    #[doc(hidden)]
    pub fn page_pieces(&self, number: usize) -> Vec<String> {
        let Some(page) = self.pages.get(number) else {
            return Vec::new();
        };
        let mut content = PageContent::default();
        Interpreter::new(&self.file, &self.fonts, &mut content).run(&self.content(page), &page.resources);
        let piece = |span: &crate::content::Span| {
            let look = format!("{}{}", if span.bold { "b" } else { "" }, if span.italic { "i" } else { "" });
            format!(
                "x={:.1} end={:.1} y={:.1} size={:.1} {look} {:?}",
                span.x, span.end, span.y, span.size, span.text
            )
        };
        content.spans.iter().map(piece).collect()
    }

    /// Some of the book's text: a few pages from a little way in, past
    /// covers and title pages.
    fn sample(&self) -> String {
        let mut text = String::new();
        let start = self.pages.len() / 10;
        for page in self.pages.iter().skip(start).take(SAMPLE_PAGES) {
            let mut content = PageContent::default();
            Interpreter::new(&self.file, &self.fonts, &mut content).run(&self.content(page), &page.resources);
            for span in &content.spans {
                text.push_str(&span.text);
                text.push(' ');
            }
            if text.len() >= SAMPLE_BYTES {
                break;
            }
        }
        text
    }

    /// Everything a page draws, as one content stream.
    fn content(&self, page: &Page) -> Vec<u8> {
        let contents = self.file.value(&page.dict, "Contents");
        let parts: Vec<Object> = match &contents {
            Object::Array(parts) => parts.to_vec(),
            other => vec![other.clone()],
        };
        let mut all = Vec::new();
        for part in parts {
            if let Some(data) = self.file.stream(&part) {
                all.extend(data);
                // Operators never run across parts, but need separating.
                all.push(b'\n');
            }
        }
        all
    }

    /// The dictionary and data offset of the picture a key names.
    fn picture(&self, key: &str) -> Option<(Rc<Dict>, usize)> {
        let id: ObjectId = key.strip_prefix("image-")?.parse().ok()?;
        match self.file.get(id) {
            Object::Stream(dict, start) => Some((dict, start)),
            _ => None,
        }
    }
}

/// What pages inherit from the nodes of the page tree above them.
#[derive(Clone, Default)]
struct Inherited {
    resources: Option<Rc<Dict>>,
    bounds: Option<[f32; 4]>,
    rotate: Option<i64>,
}

/// Walk the page tree, depth first: the leaves in order are the pages.
/// `seen`: the inner nodes met so far, each of which is entered once - a
/// damaged tree may lead back into itself.
fn collect_pages(
    file: &File,
    node: &Object,
    inherited: &Inherited,
    depth: u32,
    seen: &mut HashSet<ObjectId>,
    pages: &mut Vec<Page>,
    ids: &mut HashMap<ObjectId, usize>,
) {
    let Some(dict) = file.dict(node) else { return };
    if depth > MAX_TREE_DEPTH || pages.len() >= MAX_PAGES {
        return;
    }
    let rectangle = |key: &str| {
        let numbers: Vec<f32> = file
            .value(&dict, key)
            .as_array()?
            .iter()
            .filter_map(|n| file.resolve(n).as_number())
            .map(|n| n as f32)
            .collect();
        let [a, b, c, d] = numbers[..] else { return None };
        // Corners may be given in any order.
        Some([a.min(c), b.min(d), a.max(c), b.max(d)])
    };
    let inherited = Inherited {
        resources: file.dict(&file.value(&dict, "Resources")).or_else(|| inherited.resources.clone()),
        // What is shown is the crop box; the media box is the paper.
        bounds: rectangle("CropBox").or_else(|| rectangle("MediaBox")).or(inherited.bounds),
        rotate: file.value(&dict, "Rotate").as_int().or(inherited.rotate),
    };
    match file.value(&dict, "Kids").as_array() {
        Some(kids) => {
            if matches!(node, Object::Ref(id) if !seen.insert(*id)) {
                return;
            }
            for kid in kids {
                collect_pages(file, kid, &inherited, depth + 1, seen, pages, ids);
            }
        }
        None => {
            if let Object::Ref(id) = node {
                ids.insert(*id, pages.len());
            }
            pages.push(Page {
                dict,
                resources: inherited.resources.unwrap_or_default(),
                bounds: inherited.bounds.unwrap_or([0.0, 0.0, 612.0, 792.0]),
                quarter_turns: inherited.rotate.map_or(0, |degrees| (degrees.rem_euclid(360) / 90) as u8),
            });
        }
    }
}

/// A text string of the file as text: UTF-16 or UTF-8 if marked as such,
/// otherwise PDF's own one-byte encoding.
pub(crate) fn text_string(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let units = rest.as_chunks::<2>().0.iter().map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
        return char::decode_utf16(units).filter_map(std::result::Result::ok).collect();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    bytes.iter().map(|&byte| crate::glyphs::Encoding::PdfDoc.char(byte).unwrap_or(' ')).collect()
}

/// The page a destination leads to. A destination is an array starting
/// with a page, or the name of one kept elsewhere in the file.
fn destination_page(
    file: &File,
    root: &Dict,
    destination: &Object,
    ids: &HashMap<ObjectId, usize>,
) -> Option<usize> {
    let mut destination = file.resolve(destination);
    // A name: look it up, in the old place or the new.
    for _ in 0..4 {
        let name = match &destination {
            Object::Name(name) => name.as_bytes().to_vec(),
            Object::String(bytes) => bytes.to_vec(),
            _ => break,
        };
        let old = file
            .dict(&file.value(root, "Dests"))
            .and_then(|dests| dests.get(&String::from_utf8_lossy(&name)).cloned());
        let new = || -> Option<Object> {
            let names = file.dict(&file.value(root, "Names"))?;
            let tree = file.dict(&file.value(&names, "Dests"))?;
            find_name(file, &tree, &name, 0, &mut HashSet::new())
        };
        destination = file.resolve(&old.or_else(new)?);
    }
    // A named destination may be wrapped: << /D [page ...] >>.
    if let Some(dict) = destination.as_dict() {
        destination = file.value(dict, "D");
    }
    match destination.as_array()?.first()? {
        Object::Ref(id) => ids.get(id).copied(),
        // Rarely, a page number instead of a page.
        Object::Int(number) => usize::try_from(*number).ok(),
        _ => None,
    }
}

/// Look a key up in a name tree: sorted (key, value) pairs in the leaves.
/// `seen`: the nodes looked into so far, as in [`collect_pages`].
fn find_name(
    file: &File,
    node: &Dict,
    key: &[u8],
    depth: u32,
    seen: &mut HashSet<ObjectId>,
) -> Option<Object> {
    if depth > MAX_TREE_DEPTH {
        return None;
    }
    if let Some(pairs) = file.value(node, "Names").as_array() {
        let found =
            pairs.as_chunks::<2>().0.iter().find(|pair| file.resolve(&pair[0]).as_bytes() == Some(key));
        return found.map(|pair| pair[1].clone());
    }
    let kids = file.value(node, "Kids");
    for kid in kids.as_array()? {
        if matches!(kid, Object::Ref(id) if !seen.insert(*id)) {
            continue;
        }
        let kid = file.dict(kid)?;
        // Skip subtrees whose range of keys cannot hold this one.
        let within = match file.value(&kid, "Limits").as_array() {
            Some([low, high]) => {
                let bound = |object: &Object| file.resolve(object).as_bytes().map(<[u8]>::to_vec);
                bound(low).is_none_or(|low| low.as_slice() <= key)
                    && bound(high).is_none_or(|high| key <= high.as_slice())
            }
            _ => true,
        };
        if within {
            if let Some(found) = find_name(file, &kid, key, depth + 1, seen) {
                return Some(found);
            }
        }
    }
    None
}

/// The bookmarks under `parent`, with those under them.
fn read_bookmarks(
    file: &File,
    root: &Dict,
    parent: &Dict,
    ids: &HashMap<ObjectId, usize>,
    depth: u32,
    count: &mut usize,
) -> Vec<Bookmark> {
    let mut bookmarks = Vec::new();
    let mut next = file.dict(&file.value(parent, "First"));
    while let Some(item) = next {
        *count += 1;
        if *count > MAX_OUTLINE_ENTRIES || depth > MAX_TREE_DEPTH {
            break;
        }
        // Where it leads: a destination, or an action that goes to one.
        let action = file.dict(&file.value(&item, "A"));
        let destination =
            item.get("Dest").cloned().or_else(|| action.as_deref().and_then(|a| a.get("D").cloned()));
        let title = file.value(&item, "Title").as_bytes().map(text_string).unwrap_or_default();
        bookmarks.push(Bookmark {
            title: title.split_whitespace().collect::<Vec<_>>().join(" "),
            page: destination.and_then(|d| destination_page(file, root, &d, ids)),
            children: read_bookmarks(file, root, &item, ids, depth + 1, count),
        });
        next = file.dict(&file.value(&item, "Next"));
    }
    bookmarks
}

/// Cut the pages into chapters: at the bookmarks of the first two
/// levels, or every so many pages if there are none.
fn chapters(page_count: usize, bookmarks: &[Bookmark]) -> Vec<Range<usize>> {
    let mut starts: Vec<usize> = vec![0];
    for bookmark in bookmarks {
        starts.extend(bookmark.page);
        starts.extend(bookmark.children.iter().filter_map(|child| child.page));
    }
    starts.retain(|&page| page < page_count);
    starts.sort_unstable();
    starts.dedup();
    if starts.len() < 2 {
        starts = (0..page_count).step_by(PAGES_PER_CHAPTER).collect();
    }
    let mut chapters = Vec::new();
    for (index, &start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(page_count);
        // Long chapters in equal parts.
        let parts = (end - start).div_ceil(MAX_CHAPTER_PAGES).max(1);
        let size = (end - start).div_ceil(parts).max(1);
        chapters.extend((start..end).step_by(size).map(|part| part..(part + size).min(end)));
    }
    chapters
}

/// Where a page is, as a target for the contents and for links.
fn target(page: usize, chapters: &[Range<usize>]) -> Target {
    let chapter = chapter_of_page(page, chapters);
    let starts_chapter = chapters.get(chapter).is_some_and(|range| range.start == page);
    Target { chapter, anchor: (!starts_chapter).then(|| page_key(page)) }
}

fn contents(bookmarks: &[Bookmark], chapters: &[Range<usize>], inherited_page: usize) -> Vec<TocEntry> {
    let mut entries = Vec::new();
    let mut page = inherited_page;
    for bookmark in bookmarks.iter().filter(|bookmark| !bookmark.title.is_empty()) {
        // A bookmark that leads nowhere stays with the one before it.
        page = bookmark.page.unwrap_or(page);
        entries.push(TocEntry {
            title: bookmark.title.clone(),
            target: target(page, chapters),
            children: contents(&bookmark.children, chapters, page),
        });
    }
    entries
}

/// A file without bookmarks is listed by its pages.
fn page_contents(chapters: &[Range<usize>]) -> Vec<TocEntry> {
    let entry = |(index, range): (usize, &Range<usize>)| TocEntry {
        title: if range.len() == 1 {
            format!("Page {}", range.start + 1)
        } else {
            format!("Pages {}–{}", range.start + 1, range.end)
        },
        target: Target { chapter: index, anchor: None },
        children: Vec::new(),
    };
    chapters.iter().enumerate().map(entry).collect()
}

impl BookSource for PdfBook {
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
        let range =
            self.chapters.get(index).ok_or_else(|| BookError::NotFound(format!("chapter {index}")))?;
        let mut pages = Vec::with_capacity(range.len());
        for number in range.clone() {
            let page = &self.pages[number];
            let mut content = PageContent::default();
            Interpreter::new(&self.file, &self.fonts, &mut content).run(&self.content(page), &page.resources);
            // A scanned page with its text recognised carries the scan as
            // a picture under the text. The text is what is wanted; the
            // picture of it would only repeat it, slowly.
            let characters: usize = content.spans.iter().map(|span| span.text.len()).sum();
            let [left, bottom, right, top] = page.bounds;
            let page_area = (right - left) * (top - bottom);
            if characters >= SCAN_TEXT_BYTES {
                content.pictures.retain(|picture| picture.width * picture.height < page_area * SCAN_AREA);
            }
            // Only pictures that can be shown take up room.
            content.pictures.retain(|picture| {
                self.picture(&format!("image-{}", picture.id))
                    .is_some_and(|(dict, _)| image::kind(&self.file, &dict).is_some())
            });
            pages.push((number, read_page(content, page.bounds)));
        }
        let mut chapter = build_chapter(pages);
        // Pages that are pictures of text in a format this reader cannot
        // show: say so instead of showing nothing.
        if chapter.blocks.iter().all(|block| matches!(block, Block::Paragraph(p) if !p.inlines.iter().any(|i| matches!(i, Inline::Text(_) | Inline::Image(_))))) {
            let pages = if range.len() == 1 { format!("Page {}", range.start + 1) } else { format!("Pages {} to {}", range.start + 1, range.end) };
            let message = format!("{pages}: no text. These pages are scanned images without a text layer.");
            let run = TextRun { text: message, style: Default::default(), link: None };
            chapter.blocks.push(Block::Paragraph(Paragraph { style: Default::default(), inlines: vec![Inline::Text(run)] }));
        }
        Ok(chapter)
    }

    fn chapter_weight(&self, index: usize) -> u64 {
        self.chapters.get(index).map_or(0, |range| range.len() as u64)
    }

    fn image_size(&self, path: &str) -> Option<(u32, u32)> {
        // The file states it; no need to unpack the picture.
        let (dict, _) = self.picture(path)?;
        let side = |key: &str| {
            self.file
                .value(&dict, key)
                .as_int()
                .and_then(|value| u32::try_from(value).ok())
                .filter(|v| *v > 0)
        };
        Some((side("Width")?, side("Height")?))
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        let (dict, start) = self.picture(path).ok_or_else(|| BookError::NotFound(path.to_owned()))?;
        image::encoded(&self.file, &dict, start)
            .ok_or_else(|| BookError::Unsupported(format!("the picture {path}")))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::file::tests::{build, stream};

    /// A PDF of pages each showing one line (in a 10-point font whose
    /// glyphs are half as wide), with bookmarks given as (title, page).
    pub(crate) fn pdf(page_texts: &[&str], bookmarks: &[(&str, usize)]) -> Vec<u8> {
        let count = page_texts.len();
        // Objects: 1 catalog, 2 pages, 3 font, 4 outlines, then per page
        // its dictionary and content, then the bookmarks.
        let page_object = |index: usize| 5 + 2 * index;
        let first_bookmark = 5 + 2 * count;
        let mut objects: Vec<Vec<u8>> = Vec::new();
        let outlines = if bookmarks.is_empty() { String::new() } else { "/Outlines 4 0 R".to_owned() };
        objects.push(format!("<< /Type /Catalog /Pages 2 0 R {outlines} /Lang (en) >>").into_bytes());
        let kids: String = (0..count).map(|i| format!("{} 0 R ", page_object(i))).collect();
        objects.push(format!("<< /Type /Pages /Kids [{kids}] /Count {count} /MediaBox [0 0 400 600] /Resources << /Font << /F1 3 0 R >> >> >>").into_bytes());
        objects.push(
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>".to_vec(),
        );
        objects.push(format!("<< /Type /Outlines /First {first_bookmark} 0 R >>").into_bytes());
        for (index, text) in page_texts.iter().enumerate() {
            objects.push(
                format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>", page_object(index) + 1)
                    .into_bytes(),
            );
            objects.push(stream("", format!("BT /F1 10 Tf 50 500 Td ({text}) Tj ET").as_bytes()));
        }
        for (index, (title, page)) in bookmarks.iter().enumerate() {
            let next = if index + 1 < bookmarks.len() {
                format!("/Next {} 0 R", first_bookmark + index + 1)
            } else {
                String::new()
            };
            objects.push(
                format!("<< /Title ({title}) /Dest [{} 0 R /Fit] {next} >>", page_object(*page)).into_bytes(),
            );
        }
        let bodies: Vec<&[u8]> = objects.iter().map(Vec::as_slice).collect();
        let mut file = build(&bodies);
        let info = b"/Info << /Title (A Test Book) /Author (Ann Author; B. Second) >>";
        let at = file.windows(5).rposition(|w| w == b"/Root").unwrap();
        file.splice(at..at, info.iter().copied());
        file
    }

    fn text(chapter: &Chapter) -> Vec<String> {
        let show = |block: &Block| match block {
            Block::Paragraph(p) => p
                .inlines
                .iter()
                .filter_map(|i| if let Inline::Text(run) = i { Some(run.text.as_str()) } else { None })
                .collect(),
            Block::Rule => String::new(),
        };
        chapter.blocks.iter().map(show).collect()
    }

    #[test]
    fn bookmarks_make_chapters_and_contents() {
        let pages = ["Preface text.", "Chapter one begins.", "It goes on.", "Chapter two."];
        let book = PdfBook::from_bytes(pdf(&pages, &[("One", 1), ("Two", 3)])).unwrap();
        assert_eq!((book.page_count(), book.chapter_count()), (4, 3));
        let meta = book.metadata();
        assert_eq!((meta.title.as_str(), meta.language.as_deref()), ("A Test Book", Some("en")));
        assert_eq!(meta.authors, ["Ann Author", "B. Second"]);
        assert_eq!(text(&book.chapter(0).unwrap()), ["Preface text."]);
        assert_eq!(text(&book.chapter(1).unwrap()), ["Chapter one begins.", "It goes on."]);
        assert_eq!(text(&book.chapter(2).unwrap()), ["Chapter two."]);
        let toc: Vec<_> = book
            .toc()
            .iter()
            .map(|e| (e.title.as_str(), e.target.chapter, e.target.anchor.as_deref()))
            .collect();
        assert_eq!(toc, [("One", 1, None), ("Two", 2, None)]);
        assert_eq!((book.chapter_weight(1), book.chapter_weight(9)), (2, 0));
        assert!(
            book.chapter(3).is_err()
                && book.resource("image-1").is_err()
                && book.resource("nonsense").is_err()
        );
    }

    #[test]
    fn without_bookmarks_pages_are_grouped() {
        let texts: Vec<String> = (1..=45).map(|n| format!("Text of page {n}.")).collect();
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let book = PdfBook::from_bytes(pdf(&refs, &[])).unwrap();
        assert_eq!(book.chapter_count(), 3);
        let titles: Vec<&str> = book.toc().iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Pages 1–20", "Pages 21–40", "Pages 41–45"]);
        assert_eq!(text(&book.chapter(2).unwrap()).len(), 5);
        // Every page can be landed on.
        let chapter = book.chapter(1).unwrap();
        let anchors = chapter
            .blocks
            .iter()
            .filter_map(|b| if let Block::Paragraph(p) = b { Some(&p.inlines) } else { None })
            .flatten();
        let names: Vec<String> = anchors
            .filter_map(|i| if let Inline::Anchor(name) = i { Some(name.to_string()) } else { None })
            .collect();
        assert_eq!((names.len(), names[0].as_str(), names[19].as_str()), (20, "page-21", "page-40"));
    }

    #[test]
    fn chapters_and_targets() {
        let mark =
            |page: usize, children: Vec<Bookmark>| Bookmark { title: "t".into(), page: Some(page), children };
        // Bookmarks of two levels cut chapters; a long chapter is halved.
        let cut = chapters(100, &[mark(0, vec![mark(4, vec![mark(6, vec![])])]), mark(10, vec![])]);
        assert_eq!(cut, [0..4, 4..10, 10..40, 40..70, 70..100]);
        assert_eq!(target(4, &cut), Target { chapter: 1, anchor: None });
        assert_eq!(target(6, &cut), Target { chapter: 1, anchor: Some("page-7".into()) });
        assert_eq!(target(999, &cut).chapter, 4);
        assert_eq!(chapters(3, &[]), vec![std::ops::Range { start: 0, end: 3 }]);
        assert_eq!(text_string(&[0xfe, 0xff, 0x04, 0x1f, 0x04, 0x40]), "Пр");
        assert_eq!(text_string(b"Caf\xe9"), "Café");
        assert_eq!(text_string(b"Kant \x84 \x8dCritique\x8e"), "Kant — “Critique”");
    }

    #[test]
    fn trees_that_lead_back_into_themselves_are_walked_once() {
        let page = b"<< /Type /Page /MediaBox [0 0 9 9] >>";
        let link = b"<< /Title (Lost) /Dest (nowhere) >>";
        let book = PdfBook::from_bytes(build(&[
            b"<< /Type /Catalog /Pages 2 0 R /Outlines 5 0 R /Names << /Dests 4 0 R >> >>",
            b"<< /Type /Pages /Kids [2 0 R 3 0 R 2 0 R] /Count 1 >>",
            page,
            b"<< /Kids [4 0 R 4 0 R] >>",
            b"<< /First 6 0 R >>",
            link,
        ]))
        .unwrap();
        assert_eq!((book.page_count(), book.toc().len()), (1, 1));
        // Nothing but a circle: no pages, and an end.
        let circle = build(&[b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Kids [2 0 R 2 0 R] >>"]);
        assert!(PdfBook::from_bytes(circle).is_err());
    }

    #[test]
    fn scanned_pages_say_so() {
        let book = PdfBook::from_bytes(pdf(&["", ""], &[])).unwrap();
        let shown = text(&book.chapter(0).unwrap()).join(" ");
        assert!(shown.contains("Pages 1 to 2") && shown.contains("scanned"), "{shown}");
        assert!(PdfBook::from_bytes(b"not a pdf".to_vec()).is_err());
    }
}
