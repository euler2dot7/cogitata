//! A DjVu file as a book of fixed pages.

use std::ops::Range;
use std::path::Path;

use cogitata_model::paged::{chapter_of_pages, page_key, page_of_key};
use cogitata_model::{
    BookError, BookSource, Chapter, Locator, Metadata, PageRun, PageSource, Position, Result, Target,
    TocEntry,
};

use crate::document::Document;
use crate::render::render;
use crate::text::Bookmark;

/// Chapters hold at most this many pages: a chapter is what the reader
/// lays out at a time.
const CHAPTER_PAGES: usize = 40;
/// Bookmarks nest at most this deep; those further down are listed beside
/// the ones they are in.
const MAX_BOOKMARK_DEPTH: usize = 64;
/// Pages are said to be this many times their size in points, which is
/// more than any screen shows: a reader that lays them out as pictures
/// then scales each down to fit its view.
const NOMINAL_SCALE: f32 = 8.0;
/// The width a page is drawn at when no size is asked for.
const DEFAULT_WIDTH: u32 = 1200;

/// A DjVu book: scanned pages, shown as they are.
///
/// Opening reads only the list of the file's parts and its bookmarks;
/// a page is decoded when it is drawn. See the crate documentation for
/// what a page is made of.
#[derive(Debug)]
pub struct DjvuBook {
    document: Document,
    chapters: Vec<Range<usize>>,
    metadata: Metadata,
    toc: Vec<TocEntry>,
}

impl DjvuBook {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        // Tell "no such file" from "not a DjVu file".
        std::fs::metadata(path)?;
        let document = Document::open(path).ok_or_else(|| {
            BookError::Format("not a DjVu file this reader can read (bundled, with pages)".into())
        })?;
        // A DjVu file has no title of its own: the file's name serves.
        let stem = path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let title = stem.replace('_', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        Ok(Self::new(document, title))
    }

    fn new(document: Document, title: String) -> Self {
        let count = document.page_count();
        // Where the bookmarks lead, page by page.
        let targets: Vec<usize> =
            document.bookmarks.iter().map(|mark| bookmark_page(&document, mark)).collect();
        let chapters = chapters(count, &targets);
        let mut at = 0;
        let toc = if document.bookmarks.is_empty() {
            page_contents(&chapters)
        } else {
            contents(&document.bookmarks, &targets, &chapters, &mut at, usize::MAX, 0)
        };
        Self { document, chapters, metadata: Metadata { title, ..Metadata::default() }, toc }
    }

    fn page_of(&self, key: &str) -> Option<usize> {
        page_of_key(key, self.document.page_count())
    }

    /// A page as a picture file of the given size (PPM: plain pixels).
    fn picture(&self, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
        let pixels = self.draw_page(page, width, height)?;
        let mut file = format!("P6\n{width} {height}\n255\n").into_bytes();
        file.extend(pixels);
        Some(file)
    }
}

/// The page a bookmark leads to: "#12" is the twelfth page, "#name"
/// the page whose part has that name. Anything else: the first page.
fn bookmark_page(document: &Document, bookmark: &Bookmark) -> usize {
    let target = bookmark.target.trim_start_matches('#');
    let by_number = target.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
    let page = document.page_named(target).or(by_number).unwrap_or(0);
    page.min(document.page_count().saturating_sub(1))
}

/// Cut the pages into chapters: at the pages bookmarks lead to, and
/// wherever a chapter would grow too long.
fn chapters(count: usize, bookmark_pages: &[usize]) -> Vec<Range<usize>> {
    let mut starts: Vec<usize> =
        bookmark_pages.iter().copied().filter(|&page| page > 0 && page < count).collect();
    starts.push(0);
    starts.sort_unstable();
    starts.dedup();
    let mut chapters = Vec::new();
    for (index, &start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(count);
        let mut from = start;
        while from < end {
            let to = (from + CHAPTER_PAGES).min(end);
            chapters.push(from..to);
            from = to;
        }
    }
    chapters
}

fn target(page: usize, chapters: &[Range<usize>]) -> Target {
    let chapter = chapters.partition_point(|pages| pages.end <= page).min(chapters.len().saturating_sub(1));
    Target { chapter, anchor: Some(page_key(page)) }
}

/// The table of contents from the bookmarks, which come as a flat list
/// where each says how many of those after it are its children.
fn contents(
    bookmarks: &[Bookmark],
    pages: &[usize],
    chapters: &[Range<usize>],
    at: &mut usize,
    count: usize,
    depth: usize,
) -> Vec<TocEntry> {
    let mut entries = Vec::new();
    while *at < bookmarks.len() && entries.len() < count {
        let index = *at;
        *at += 1;
        let inside = if depth < MAX_BOOKMARK_DEPTH { bookmarks[index].children } else { 0 };
        let children = contents(bookmarks, pages, chapters, at, inside, depth + 1);
        entries.push(TocEntry {
            title: bookmarks[index].title.trim().to_owned(),
            target: target(pages[index], chapters),
            children,
        });
    }
    entries
}

/// Without bookmarks: an entry for each stretch of pages.
fn page_contents(chapters: &[Range<usize>]) -> Vec<TocEntry> {
    let entry = |pages: &Range<usize>| TocEntry {
        title: format!("Pages {}–{}", pages.start + 1, pages.end),
        target: target(pages.start, chapters),
        children: Vec::new(),
    };
    chapters.iter().map(entry).collect()
}

impl BookSource for DjvuBook {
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
        let pages =
            self.chapters.get(index).ok_or_else(|| BookError::NotFound(format!("chapter {index}")))?;
        Ok(chapter_of_pages(pages.clone()))
    }

    fn chapter_weight(&self, index: usize) -> u64 {
        self.chapters.get(index).map_or(0, |pages| pages.len() as u64)
    }

    fn image_size(&self, path: &str) -> Option<(u32, u32)> {
        let (width, height) = self.page_size(self.page_of(path)?)?;
        Some(((width * NOMINAL_SCALE).round() as u32, (height * NOMINAL_SCALE).round() as u32))
    }

    fn image_scaled(&self, path: &str, width: u32, height: u32) -> Option<Vec<u8>> {
        self.picture(self.page_of(path)?, width, height)
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        let page = self.page_of(path).ok_or_else(|| BookError::NotFound(path.to_owned()))?;
        let (width, height) = self.page_size(page).unwrap_or((1.0, 1.0));
        let scaled_height = (DEFAULT_WIDTH as f32 * height / width).round().max(1.0) as u32;
        self.picture(page, DEFAULT_WIDTH, scaled_height)
            .ok_or_else(|| BookError::Unsupported(format!("page {} could not be drawn", page + 1)))
    }

    fn pages(&self) -> Option<&dyn PageSource> {
        Some(self)
    }
}

impl PageSource for DjvuBook {
    fn page_count(&self) -> usize {
        self.document.page_count()
    }

    fn page_size(&self, page: usize) -> Option<(f32, f32)> {
        let info = self.document.info(page)?;
        let points = 72.0 / info.dpi as f32;
        Some((info.width as f32 * points, info.height as f32 * points))
    }

    fn draw_page(&self, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
        let layers = self.document.layers(page, width.clamp(1, 16_384) as usize)?;
        Some(render(&layers, width.clamp(1, 16_384) as usize, height.clamp(1, 16_384) as usize))
    }

    fn page_text(&self, page: usize) -> Vec<PageRun> {
        let Some(info) = self.document.info(page) else {
            return Vec::new();
        };
        let points = 72.0 / info.dpi as f32;
        let run = |word: crate::text::Word| PageRun {
            x: word.x as f32 * points,
            y: word.y as f32 * points,
            width: word.width as f32 * points,
            height: word.height as f32 * points,
            text: word.text,
            offsets: Vec::new(),
        };
        self.document.words(page).into_iter().map(run).collect()
    }

    fn locator(&self, page: usize) -> Locator {
        let last = self.chapters.len().saturating_sub(1);
        let chapter = self.chapters.partition_point(|pages| pages.end <= page).min(last);
        let first = self.chapters.get(chapter).map_or(0, |pages| pages.start);
        Locator {
            chapter,
            position: Position { block: page.saturating_sub(first) as u32, ..Position::default() },
        }
    }

    fn page_at(&self, locator: &Locator) -> usize {
        let last = self.document.page_count().saturating_sub(1);
        match self.chapters.get(locator.chapter) {
            Some(pages) => (pages.start + locator.position.block as usize).min(pages.end.saturating_sub(1)),
            None => last,
        }
        .min(last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Source;

    /// A one-page file of 100 x 50 pixels at 300 dpi, with nothing on it.
    fn book() -> DjvuBook {
        let file = b"AT&TFORM\0\0\0\x16DJVUINFO\0\0\0\x0a\0\x64\0\x32\x1a\0\x2c\x01\x16\x01".to_vec();
        DjvuBook::new(Document::new(Source::Memory(file)).unwrap(), "A scan".into())
    }

    #[test]
    fn a_page_is_a_picture_with_a_size_in_points() {
        let book = book();
        assert_eq!(
            (book.metadata().title.as_str(), book.chapter_count(), book.toc().len()),
            ("A scan", 1, 1)
        );
        assert_eq!(book.toc()[0].title, "Pages 1–1");
        let pages = book.pages().unwrap();
        assert_eq!((pages.page_count(), pages.page_size(0)), (1, Some((24.0, 12.0))));
        assert_eq!(pages.draw_page(0, 4, 2), Some(vec![255; 24]), "white paper");
        assert!(pages.draw_page(1, 4, 2).is_none() && pages.page_text(0).is_empty());
        assert_eq!(book.image_size("page-1"), Some((192, 96)));
        assert!(book.resource("page-1").unwrap().starts_with(b"P6\n1200 600\n255\n"));
        assert!(book.resource("page-2").is_err() && book.chapter(1).is_err());
        assert_eq!(pages.page_at(&pages.locator(0)), 0);
    }

    #[test]
    fn bookmarks_cut_chapters_and_nest() {
        // Bookmarks to pages 1, 31 and 31 again (a child), of 100 pages.
        assert_eq!(chapters(100, &[0, 30, 30]), [0..30, 30..70, 70..100]);
        assert_eq!(chapters(10, &[]), vec![std::ops::Range { start: 0, end: 10 }]);
        let mark = |title: &str, children| Bookmark { title: title.into(), target: String::new(), children };
        let marks = [mark("One", 0), mark("Two", 1), mark("Two, first", 0), mark("Three", 0)];
        let chapters = chapters(100, &[0, 30, 30, 80]);
        let mut at = 0;
        let toc = contents(&marks, &[0, 30, 30, 80], &chapters, &mut at, usize::MAX, 0);
        let titles: Vec<(&str, usize, usize)> = toc
            .iter()
            .map(|entry| (entry.title.as_str(), entry.children.len(), entry.target.chapter))
            .collect();
        assert_eq!(titles, [("One", 0, 0), ("Two", 1, 1), ("Three", 0, 3)]);
        assert_eq!(toc[1].children[0].target.anchor.as_deref(), Some("page-31"));
    }

    #[test]
    fn bookmarks_nested_without_end_are_all_listed() {
        let mark = Bookmark { title: "In".into(), target: String::new(), children: 1 };
        let marks = vec![mark; 100_000];
        let toc = contents(&marks, &vec![0; marks.len()], &chapters(1, &[]), &mut 0, usize::MAX, 0);
        let (mut listed, mut deepest) = (0, 0);
        TocEntry::walk(&toc, &mut |depth, _| (listed, deepest) = (listed + 1, deepest.max(depth)));
        assert_eq!((listed, deepest), (marks.len(), MAX_BOOKMARK_DEPTH));
    }
}
