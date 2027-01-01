//! Tests of one open book, as the app uses it: by numbers and records.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cogitata_model::{
    BookError, BookSource, Chapter, Locator, Metadata, PageAim, PageLink, PageRun, PageSource, Position,
    Target, TocEntry,
};
use cogitata_render::Theme;

use crate::cover::cover;
use crate::reading::{Outcome, Reading};
use crate::view::View;
use crate::wire::{ask, field, flag, list, text, FIELD, RECORD};

/// A small book in a file: two parts with a link between them, and
/// notes without a heading.
fn book(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("cogitata-android-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook xmlns:l=\"http://www.w3.org/1999/xlink\">\
         <description><title-info><book-title>A Small Book</book-title>\
         <author><first-name>Ann</first-name><last-name>Author</last-name></author><lang>en</lang>\
         </title-info></description><body>",
    );
    for part in ["One", "Two"] {
        text.push_str(&format!("<section><title><p>Part {part}</p></title>"));
        if part == "One" {
            text.push_str("<p>It opens with a note<a l:href=\"#n1\" type=\"note\">1</a> to read.</p>");
        }
        for paragraph in 0..60 {
            text.push_str(&format!(
                "<p>Paragraph {paragraph} of part {part} has a remarkable word in it, and goes on for \
                 long enough to fill a line or two of a narrow page.</p>"
            ));
        }
        text.push_str("</section>");
    }
    text.push_str(
        "</body><body name=\"notes\"><section id=\"n1\"><p>A note.</p></section></body></FictionBook>",
    );
    std::fs::write(folder.join("book.fb2"), text).unwrap();
    folder
}

fn view() -> View {
    View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1").unwrap()
}

fn fields(record: &str) -> Vec<String> {
    record.split(FIELD).map(str::to_owned).collect()
}

/// A field of the record that says where the reader is.
fn told(reading: &mut Reading, which: i32) -> String {
    fields(&reading.state())[which as usize].clone()
}

fn flags(reading: &mut Reading) -> i32 {
    told(reading, field::FLAGS).parse().unwrap()
}

#[test]
fn a_book_is_opened_read_and_marked() {
    let folder = book("read");
    let notes = folder.join("marks.tsv");
    let mut reading =
        Reading::open(&folder.join("book.fb2"), "book.fb2", Some(&notes), view(), None, "", false).unwrap();
    assert!(reading.is_usable());
    // What the app shows around the page.
    let state = fields(&reading.state());
    assert_eq!(state.len(), field::ALL.len(), "{state:?}");
    assert!(state[0].ends_with("1 / ") || state[0].contains("1 / "), "{:?}", state[0]);
    assert_eq!(
        (state[2].as_str(), state[7].as_str(), state[8].as_str()),
        ("Part One", "A Small Book", "Ann Author")
    );
    assert_eq!(state[4], "0 0 0 0", "at the start");
    let now: i32 = state[3].parse().unwrap();
    assert_eq!(
        now & (flag::HAS_CONTENTS | flag::CAN_GO_BACK | flag::BOOKMARKED | flag::FIXED | flag::MOVES),
        flag::HAS_CONTENTS,
        "has contents; no way back, no bookmark, not fixed pages"
    );
    assert_eq!(now & (flag::WORK | flag::COUNTING), flag::WORK | flag::COUNTING, "pages to count");
    let colours: Vec<u32> = state[6].split(' ').map(|c| c.parse().unwrap()).collect();
    assert_eq!(colours[0], 0xFFFB_FAF7, "the paper of the light theme, opaque");

    // It is painted in the theme's colours, and pages turn.
    let mut pixels = vec![0u32; 360 * 640];
    assert!(reading.paint(&mut pixels, 360, 640));
    assert_eq!(pixels[0], Theme::LIGHT.background.to_pixel());
    assert!(!reading.paint(&mut pixels, 100, 100), "not the size of the view");
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert_ne!(fields(&reading.state())[4], "0 0 0 0");
    assert_eq!(reading.act(ask::PREVIOUS, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(reading.act(ask::PREVIOUS, 0.0, 0.0, 0), Outcome::Nothing, "the first page");

    // The pages are counted piece by piece; then the numbers are exact.
    let mut turns = 0;
    while reading.act(ask::QUIET, 0.0, 0.0, 0) == Outcome::More {
        turns += 1;
        assert!(turns < 10_000, "the counting does not end");
    }
    // That they are all counted is worth showing once, and then there is nothing more to do.
    assert_eq!(reading.act(ask::QUIET, 0.0, 0.0, 0), Outcome::Nothing);
    assert_eq!(flags(&mut reading) & (flag::WORK | flag::COUNTING), 0);
    let state = fields(&reading.state());
    let count: usize = state[9].parse().unwrap();
    assert!(count > 4 && state[0] == format!("1 / {count}"), "{state:?}");

    // The contents: notes without a heading get a name here.
    let contents: Vec<Vec<String>> = reading.list(list::CONTENTS).split(RECORD).map(fields).collect();
    let titles: Vec<&str> = contents.iter().map(|row| row[3].as_str()).collect();
    assert_eq!(titles, ["Part One", "Part Two", "Notes"]);
    assert_eq!((contents[0][2].as_str(), contents[1][2].as_str()), ("1", "0"), "where the reader is");
    assert_eq!(reading.act(ask::CONTENTS, 0.0, 0.0, 1), Outcome::Changed);
    assert_eq!(fields(&reading.state())[2], "Part Two");
    assert_eq!(reading.act(ask::BACK, 0.0, 0.0, 0), Outcome::Changed);

    // The slider, a page by its number, and searching.
    assert_eq!(reading.act(ask::SLIDE, 1.0, 0.0, 0), Outcome::Changed);
    assert_eq!(fields(&reading.state())[0], format!("{count} / {count}"));
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 2), Outcome::Changed);
    assert_eq!(fields(&reading.state())[0], format!("2 / {count}"));
    assert!(reading.find("remarkable", true));
    assert_eq!(reading.text(text::SELECTED, 0), "remarkable");
    assert!(!reading.find("zebra", true));
    assert_eq!(fields(&reading.state())[5], "\u{201c}zebra\u{201d} not found");
    assert_eq!(fields(&reading.state())[5], "", "told once");

    // What was found is selected: it becomes a highlight with a note.
    assert!(reading.find("remarkable", true));
    assert!(matches!(reading.act(ask::HIGHLIGHT, 0.0, 0.0, 2), Outcome::Mark(_)));
    let marks: Vec<Vec<String>> = reading.list(list::HIGHLIGHTS).split(RECORD).map(fields).collect();
    assert_eq!((marks.len(), marks[0][2].as_str(), marks[0][3].as_str()), (1, "2", "remarkable"));
    let id: u64 = marks[0][0].parse().unwrap();
    assert!(reading.set_note(id, "Why remarkable?"));
    assert_eq!(reading.text(text::NOTE, id), "Why remarkable?");
    // A bookmark on the page, and both written out.
    assert_eq!(reading.act(ask::BOOKMARK, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(flags(&mut reading) & flag::BOOKMARKED, flag::BOOKMARKED);
    assert_eq!(reading.list(list::BOOKMARKS).split(RECORD).count(), 1);
    let file = reading.text(text::NOTES_FILE, 0);
    assert!(
        file.starts_with("# A Small Book")
            && file.contains("Why remarkable?")
            && file.contains("## Bookmarks")
    );

    // They are kept: the book opened again has them, at the place given.
    let place = Locator { chapter: 1, position: Position::default() };
    let mut again =
        Reading::open(&folder.join("book.fb2"), "book.fb2", Some(&notes), view(), Some(place), "", false)
            .unwrap();
    assert_eq!(fields(&again.state())[2], "Part Two");
    assert_eq!(again.list(list::HIGHLIGHTS).split(RECORD).count(), 1);
    assert_eq!(again.act(ask::REMOVE_MARK, 0.0, 0.0, id as i64), Outcome::Changed);
    assert_eq!(again.list(list::HIGHLIGHTS), "");

    // Another look: the same place, another theme and size.
    again.set_view(View::parse("720 400 2 2 22 4 6 1 0 0 0 0 2 0 0 0 0 0 1").unwrap());
    let state = fields(&again.state());
    assert_eq!(state[2], "Part Two");
    assert_eq!(
        state[6].split(' ').next(),
        Some((0xFF00_0000u32 | Theme::DARK.background.to_pixel()).to_string().as_str())
    );
    let mut wide = vec![0u32; 720 * 400];
    assert!(again.paint(&mut wide, 720, 400));

    // The first page, small, for the list of books.
    let mut small = vec![0u32; 120 * 180];
    let told = cover(&folder.join("book.fb2"), "book.fb2", &mut small, 120, 180);
    assert_eq!(told.as_deref(), Some("A Small Book\u{1f}Ann Author"));
    assert_eq!(small[0], Theme::LIGHT.background.to_pixel());
}

#[test]
fn a_note_is_read_where_its_number_stands() {
    let folder = book("note");
    let mut reading =
        Reading::open(&folder.join("book.fb2"), "book.fb2", None, view(), None, "", false).unwrap();
    // Somewhere on the first page is the number of the note.
    let points = (60..200).step_by(4).flat_map(|y| (0..360).step_by(3).map(move |x| (x as f32, y as f32)));
    let mut points = points.skip_while(|&(x, y)| reading.act(ask::TAP, x, y, 0) != Outcome::Note);
    assert!(points.next().is_some(), "no note was found by tapping");
    let size: Vec<u32> = reading.text(text::NOTE_SIZE, 0).split(' ').map(|n| n.parse().unwrap()).collect();
    assert!(size[0] <= 360 - 44 && size[1] > 10, "{size:?}");
    let mut paper = vec![0u32; (size[0] * size[1]) as usize];
    assert!(reading.paint_note(&mut paper, size[0], size[1]));
    assert_eq!(paper[0], Theme::LIGHT.background.to_pixel());
    assert_eq!(fields(&reading.state())[2], "Part One", "the reader has not left the page");
    // From the note, on to its place in the book; and back.
    assert_eq!(reading.act(ask::TO_NOTE, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(fields(&reading.state())[2], "Notes");
    assert_eq!(reading.text(text::NOTE_SIZE, 0), "", "the note is put away");
    assert_eq!(reading.act(ask::BACK, 0.0, 0.0, 0), Outcome::Changed);
}

#[test]
fn the_text_is_set_as_the_reader_wants_at_the_same_place() {
    let folder = book("set");
    let place = Locator { chapter: 1, position: Position { block: 20, ..Position::default() } };
    let mut reading =
        Reading::open(&folder.join("book.fb2"), "book.fb2", None, view(), Some(place), "", false).unwrap();
    let before = fields(&reading.state());
    assert!(
        before[field::LEFT as usize].parse::<usize>().unwrap() >= 1,
        "pages of the part still to read: {:?}",
        before[field::LEFT as usize]
    );
    // Ragged, unhyphenated, in the reader's own font (there is none: the device's stands in).
    reading.set_view(View::parse("360 640 1 3 18 2 4 2 0 0 0 0 2 0 0 0 0 0 1").unwrap());
    let after = fields(&reading.state());
    assert_eq!((after[2].as_str(), after[4].as_str()), ("Part Two", before[4].as_str()));
    assert_eq!(reading.act(ask::NEW_FONT, 0.0, 0.0, 0), Outcome::Changed);
    let mut pixels = vec![0u32; 360 * 640];
    assert!(reading.paint(&mut pixels, 360, 640));
    assert_eq!(pixels[0], 0, "the black theme");
    // A selection says where it begins and ends on the screen, for its handles.
    assert_eq!(after[field::SELECTION as usize], "");
    assert!(reading.find("remarkable", true));
    let ends: Vec<f32> =
        told(&mut reading, field::SELECTION).split(' ').map(|n| n.parse().unwrap()).collect();
    assert!(ends.len() == 4 && ends[0] >= 0.0 && ends[2] > ends[0] && ends[3] >= ends[1], "{ends:?}");
    // It can be drawn out again from its other end.
    assert_eq!(reading.act(ask::SELECT_FROM, ends[2] - 1.0, ends[3] - 2.0, 0), Outcome::Nothing);
    assert_eq!(reading.act(ask::SELECT_TO, 2.0, ends[3] - 2.0, 0), Outcome::Changed);
    assert!(reading.text(text::SELECTED, 0).ends_with("remarkable"));
}

/// R31: how lines end at the right is changed in the chapter in view,
/// turned or scrolled, and not only in those entered later. (The chapter
/// in view once stayed as it was.) No letters are drawn here, so the
/// place of a word in its line says how the line is set: further right
/// where the words are spread to a straight edge.
#[test]
fn lines_end_as_the_reader_wants_in_the_chapter_in_view() {
    let folder = book("aligned");
    let place = Locator { chapter: 1, position: Position { block: 20, ..Position::default() } };
    let line = |align: u8, scroll: u8| {
        View::parse(&format!("360 640 1 0 18 2 4 0 0 0 0 0 {align} 1 0 0 {scroll} 0 1")).unwrap()
    };
    let open = |view: View| {
        Reading::open(&folder.join("book.fb2"), "book.fb2", None, view, Some(place), "", false).unwrap()
    };
    // How far from the left the word found first from the place stands.
    let word_at = |reading: &mut Reading| -> f32 {
        assert!(reading.find("enough", true));
        told(reading, field::SELECTION).split(' ').next().unwrap().parse().unwrap()
    };
    for scroll in [0, 1] {
        let (straight, ragged) = (word_at(&mut open(line(1, scroll))), word_at(&mut open(line(2, scroll))));
        assert!(straight > ragged + 1.0, "scrolled {scroll}: the word is at {straight} and at {ragged}");
        let mut reading = open(line(1, scroll));
        reading.set_view(line(2, scroll));
        assert_eq!(
            word_at(&mut reading),
            ragged,
            "scrolled {scroll}: ragged, chosen while the chapter is read"
        );
        let mut reading = open(line(2, scroll));
        reading.set_view(line(1, scroll));
        assert_eq!(word_at(&mut reading), straight, "scrolled {scroll}: straight, chosen while it is read");
    }
}

/// R29, D34: the text of a book stands in two columns where the reader
/// wants them - on a tablet held upright too, which is too narrow for
/// the engine to choose them by itself.
#[test]
fn text_is_set_in_as_many_columns_as_the_reader_wants() {
    let folder = book("columns");
    let tablet = |across: u32, down: u32, size: u32, scroll: u8, columns: u8| {
        let line = format!("{across} {down} 1.75 0 {size} 2 2 0 0 0 0 0 1 1 0 0 {scroll} {columns} 1");
        View::parse(&line).unwrap()
    };
    let upright = |size: u32, scroll: u8, columns: u8| tablet(1200, 2000, size, scroll, columns);
    let place = Locator { chapter: 1, position: Position { block: 20, ..Position::default() } };
    let file = folder.join("book.fb2");
    let mut reading =
        Reading::open(&file, "book.fb2", None, upright(18, 0, 0), Some(place), "", false).unwrap();
    let two = |reading: &mut Reading| flags(reading) & flag::TWO_PAGES != 0;
    // Left to itself, a tablet held upright has one column: two would not be comfortable.
    assert!(!two(&mut reading));
    let before = told(&mut reading, field::PLACE);
    let pages_in_one: usize = told(&mut reading, field::LEFT).parse().unwrap();
    // Two, as the reader chose: narrower, so the same text takes more pages; the place is kept.
    reading.set_view(upright(18, 0, 2));
    assert!(two(&mut reading));
    assert_eq!(told(&mut reading, field::PLACE), before);
    assert!(told(&mut reading, field::LEFT).parse::<usize>().unwrap() > pages_in_one);
    // A tap turns both at once: the page shown first is two further on.
    let first: usize = told(&mut reading, field::FIRST_PAGE).parse().unwrap();
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::FIRST_PAGE).parse::<usize>().unwrap(), first + 2);
    assert_eq!(reading.act(ask::PREVIOUS, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::FIRST_PAGE).parse::<usize>().unwrap(), first);
    // (Turned back to, the place is where that page begins.)
    let before = told(&mut reading, field::PLACE);
    // One, by name; and one where two were chosen but do not fit - text set large, or a phone.
    reading.set_view(upright(18, 0, 1));
    assert!(!two(&mut reading));
    reading.set_view(upright(24, 0, 2));
    assert!(!two(&mut reading), "columns of less than 16 times the text size are not set");
    reading.set_view(View::parse("1080 2400 2.625 0 18 2 2 0 0 0 0 0 1 1 0 0 0 2 1").unwrap());
    assert!(!two(&mut reading), "a phone held upright");
    // Scrolled text is one strip, whatever was chosen.
    reading.set_view(upright(18, 1, 2));
    assert!(!two(&mut reading));
    // On its side the tablet has two by itself, and one if the reader wants one.
    reading.set_view(tablet(2000, 1200, 18, 0, 0));
    assert!(two(&mut reading));
    reading.set_view(tablet(2000, 1200, 18, 0, 1));
    assert!(!two(&mut reading));
    assert_eq!(told(&mut reading, field::PLACE), before, "through all of it the reader is where they were");
}

/// N9, D35: the core says through which rows of the picture the strip of
/// scrolled text shows, and how far the strip has really been moved, so
/// that the app can keep pictures of it and move them itself.
#[test]
fn the_core_says_where_a_picture_of_the_strip_belongs() {
    let folder = book("strip");
    let file = folder.join("book.fb2");
    let scrolled = View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 1 0 1").unwrap();
    let mut reading = Reading::open(&file, "book.fb2", None, scrolled, None, "", false).unwrap();
    let window: Vec<u32> =
        told(&mut reading, field::WINDOW).split(' ').map(|number| number.parse().unwrap()).collect();
    assert!(
        window.len() == 2 && window[0] >= 1 && window[1] > 400 && window[0] + window[1] < 640,
        "{window:?}"
    );
    assert_eq!(told(&mut reading, field::TRAVEL), "0.00");
    // The finger moves the strip up by a window: the picture then goes on where the first ended.
    let rows = window[1] as f32;
    assert_eq!(reading.act(ask::MOVE, 0.0, -rows, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::TRAVEL), format!("{rows:.2}"));
    // Asked back further than the book begins, it goes back as far as it came, and says so.
    assert_eq!(reading.act(ask::MOVE, 0.0, 1.0e7, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::TRAVEL), "0.00");
    assert_eq!(reading.act(ask::MOVE, 0.0, 50.0, 0), Outcome::Nothing);
    assert_eq!(told(&mut reading, field::TRAVEL), "0.00");
    // Moved to a place on the strip by its name: there, however it was moved before; at
    // the book's beginning where less is asked; and the picture is wanted in any case.
    assert_eq!(reading.act(ask::STRIP, 0.0, 0.0, 2 * i64::from(window[1]) * 100), Outcome::Changed);
    assert_eq!(told(&mut reading, field::TRAVEL), format!("{:.2}", 2.0 * rows));
    assert_eq!(reading.act(ask::STRIP, 0.0, 0.0, 12_345), Outcome::Changed);
    assert_eq!(told(&mut reading, field::TRAVEL), "123.45");
    assert_eq!(reading.act(ask::STRIP, 0.0, 0.0, -500_000), Outcome::Changed);
    assert_eq!(told(&mut reading, field::TRAVEL), "0.00");
    // Pages that are turned have no strip; nor, for now, have pages that are pictures.
    reading.set_view(View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1").unwrap());
    assert_eq!(told(&mut reading, field::WINDOW), "");
    let mut sheets = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 1 0 1");
    assert_eq!(told(&mut sheets, field::WINDOW), "");
}

#[test]
fn what_is_no_book_is_refused_in_words() {
    let folder = book("refused");
    std::fs::write(folder.join("empty.epub"), b"not a book").unwrap();
    let refused =
        Reading::open(&folder.join("empty.epub"), "empty.epub", None, view(), None, "", false).unwrap_err();
    assert_eq!(refused.kind, 0);
    assert!(refused.words.contains("damaged"), "{}", refused.words);
    let missing =
        Reading::open(&folder.join("none.pdf"), "none.pdf", None, view(), None, "", false).unwrap_err();
    assert!(missing.words.contains("no such file"), "{}", missing.words);
    let mut pixels = vec![0u32; 4];
    assert_eq!(cover(&folder.join("empty.epub"), "empty.epub", &mut pixels, 2, 2), None);
    assert_eq!(cover(&folder.join("book.fb2"), "book.fb2", &mut [], 0, 0), None, "no picture of no size");
    assert_eq!(Outcome::Mark(7).code(), 4 | (7 << 8));
}

// ----- Pages that are pictures ---------------------------------------------

/// A book of fixed pages, 600 by 800 points: white paper with a dark
/// block from a fifth to four fifths of it each way, and twenty lines
/// of text.
#[derive(Debug)]
struct Sheets {
    metadata: Metadata,
    toc: Vec<TocEntry>,
    pages: usize,
}

impl Sheets {
    fn new(pages: usize) -> Self {
        let entry = |page| TocEntry {
            title: format!("Section {}", page + 1),
            target: Target { chapter: page, anchor: None },
            children: Vec::new(),
        };
        Self { metadata: Metadata::default(), toc: (0..pages).map(entry).collect(), pages }
    }
}

impl BookSource for Sheets {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    fn toc(&self) -> &[TocEntry] {
        &self.toc
    }
    fn chapter_count(&self) -> usize {
        self.pages
    }
    fn chapter(&self, _: usize) -> cogitata_model::Result<Chapter> {
        Ok(Chapter::default())
    }
    fn chapter_weight(&self, _: usize) -> u64 {
        1
    }
    fn resource(&self, path: &str) -> cogitata_model::Result<Vec<u8>> {
        Err(BookError::NotFound(path.to_owned()))
    }
    fn pages(&self) -> Option<&dyn PageSource> {
        Some(self)
    }
}

impl PageSource for Sheets {
    fn page_count(&self) -> usize {
        self.pages
    }
    fn page_size(&self, _: usize) -> Option<(f32, f32)> {
        Some((600.0, 800.0))
    }
    fn draw_page(&self, _: usize, width: u32, height: u32) -> Option<Vec<u8>> {
        let (width, height) = (width as usize, height as usize);
        let mut rgb = vec![255u8; width * height * 3];
        for row in height / 5..height * 4 / 5 {
            let line = &mut rgb[row * width * 3..(row + 1) * width * 3];
            line[width / 5 * 3..width * 4 / 5 * 3].fill(0);
        }
        Some(rgb)
    }
    fn page_text(&self, page: usize) -> Vec<PageRun> {
        let line = |line: usize| {
            let text = format!("page {} line {line}", page + 1);
            PageRun {
                x: 150.0,
                y: 200.0 + 20.0 * line as f32,
                width: 8.0 * text.len() as f32,
                height: 14.0,
                text,
                offsets: Vec::new(),
            }
        };
        (0..20).map(line).collect()
    }
    /// The second page has two links: its sixth line leads to the eighth
    /// page, its seventh out of the book.
    fn page_links(&self, page: usize) -> Vec<PageLink> {
        let over = |line: usize, aim: PageAim| PageLink {
            x: 150.0,
            y: 200.0 + 20.0 * line as f32,
            width: 104.0,
            height: 14.0,
            aim,
        };
        match page {
            1 => vec![over(5, PageAim::Page(7)), over(6, PageAim::Url("https://example.org/".into()))],
            _ => Vec::new(),
        }
    }
    fn locator(&self, page: usize) -> Locator {
        Locator::chapter_start(page)
    }
    fn page_at(&self, locator: &Locator) -> usize {
        locator.chapter
    }
}

/// A book of twelve such pages in a view (a line of `wire::line`).
fn sheets(view: &str) -> Reading {
    Reading::of(Box::new(Sheets::new(12)), "sheets.pdf", "sheets", None, View::parse(view).unwrap(), None)
}

/// Paint the view, and say whether a point of it is dark.
fn dark(reading: &mut Reading, (width, height): (u32, u32), x: u32, y: u32) -> bool {
    let mut pixels = vec![0x00FF_00FFu32; (width * height) as usize];
    assert!(reading.paint(&mut pixels, width, height));
    assert!(!pixels.contains(&0x00FF_00FF), "every point of the view is painted");
    let pixel = pixels[(y * width + x) as usize];
    (pixel >> 16 & 0xFF) + (pixel >> 8 & 0xFF) + (pixel & 0xFF) < 3 * 100
}

/// Paint the view, and say what colour a point of it has.
fn shade(reading: &mut Reading, x: u32, y: u32) -> u32 {
    let mut pixels = vec![0u32; 360 * 640];
    assert!(reading.paint(&mut pixels, 360, 640));
    pixels[(y * 360 + x) as usize]
}

/// R2, R6, R9, R10: pages that are pictures are turned, gone to and
/// marked by the engine's page view (D20), one whole page at a time.
#[test]
fn fixed_pages_are_turned_and_gone_to() {
    let mut reading = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert_eq!(told(&mut reading, field::LABEL), "1 / 12");
    let now = flags(&mut reading);
    assert_eq!(
        now & (flag::FIXED | flag::MOVES | flag::ENLARGED | flag::COUNTING | flag::WORK),
        flag::FIXED | flag::WORK,
        "pictures of pages, whole in the view, with a page to draw ahead"
    );
    assert_eq!(told(&mut reading, field::LEFT), "", "no pages of a part to count");
    // The page lies whole in the view, between what the screen keeps: its middle is print.
    assert!(dark(&mut reading, (360, 640), 180, 300));
    assert!(!dark(&mut reading, (360, 640), 4, 300), "its margin is paper");

    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "2 / 12");
    assert_eq!(told(&mut reading, field::PLACE), "1 0 0 0", "the session has followed");
    assert_eq!(reading.act(ask::PREVIOUS, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(reading.act(ask::PREVIOUS, 0.0, 0.0, 0), Outcome::Nothing, "the first page");
    // A page whole in the view is turned, not moved under the finger.
    assert_eq!(reading.act(ask::MOVE, 0.0, -200.0, 0), Outcome::Nothing);

    // The slider, a page by its number, the contents and "back".
    assert_eq!(reading.act(ask::SLIDE, 1.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "12 / 12");
    assert_eq!(told(&mut reading, field::SHARE), "1");
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Nothing, "the last page");
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 5), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "5 / 12");
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 99), Outcome::Nothing, "no such page");
    assert_eq!(reading.act(ask::CONTENTS, 0.0, 0.0, 8), Outcome::Changed);
    assert_eq!(
        (told(&mut reading, field::LABEL), told(&mut reading, field::SECTION)),
        ("9 / 12".into(), "Section 9".into())
    );
    let contents: Vec<Vec<String>> = reading.list(list::CONTENTS).split(RECORD).map(fields).collect();
    assert_eq!((contents.len(), contents[8][1].as_str(), contents[8][2].as_str()), (12, "9", "1"));
    assert_eq!(reading.act(ask::BACK, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "5 / 12");

    // A bookmark is on the page in view.
    assert_eq!(reading.act(ask::BOOKMARK, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(flags(&mut reading) & flag::BOOKMARKED, flag::BOOKMARKED);
    let marks: Vec<Vec<String>> = reading.list(list::BOOKMARKS).split(RECORD).map(fields).collect();
    assert_eq!((marks.len(), marks[0][1].as_str()), (1, "5"));
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(flags(&mut reading) & flag::BOOKMARKED, 0);

    // A tap meets nothing on a picture of a page, and is no fault.
    assert_eq!(reading.act(ask::TAP, 180.0, 300.0, 0), Outcome::Nothing);
}

/// R10, R23, D21: the hand makes the pages larger and moves them; the
/// core alone knows where they are.
#[test]
fn fixed_pages_are_made_larger_moved_and_fitted_again() {
    let mut reading = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 3), Outcome::Changed);
    // Twice as large, around a point: the page moves under the finger from then on.
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, 2000), Outcome::Changed);
    assert_eq!(flags(&mut reading) & (flag::ENLARGED | flag::MOVES), flag::ENLARGED | flag::MOVES);
    assert_eq!(told(&mut reading, field::LABEL), "3 / 12", "the page that was under the finger");
    assert!(dark(&mut reading, (360, 640), 180, 300), "what was under the finger is there still");
    assert_eq!(reading.act(ask::MOVE, 0.0, -150.0, 0), Outcome::Changed);
    assert_eq!(reading.act(ask::MOVE, 1.0e9, 0.0, 0), Outcome::Changed, "to the edge, and no further");
    assert_eq!(reading.act(ask::MOVE, 1.0e9, 0.0, 0), Outcome::Nothing);
    // As the reader has them fitted again; that is once.
    assert_eq!(reading.act(ask::FIT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(flags(&mut reading) & (flag::ENLARGED | flag::MOVES), 0);
    assert_eq!(reading.act(ask::FIT, 0.0, 0.0, 0), Outcome::Nothing);
    // Smaller than fitted too: the page under the finger stays there, paper is beside it, and
    // the pages are fitted again as after they were larger.
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, 700), Outcome::Changed);
    assert_eq!(flags(&mut reading) & (flag::ENLARGED | flag::MOVES), flag::ENLARGED | flag::MOVES);
    assert_eq!(told(&mut reading, field::LABEL), "2–4 / 12", "more pages are in view");
    assert!(dark(&mut reading, (360, 640), 180, 300), "what was under the finger is there still");
    assert!(!dark(&mut reading, (360, 640), 20, 300), "the page is narrower than the view");
    // Never smaller than half a whole page: the least they can be is once.
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, 100), Outcome::Changed);
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, 100), Outcome::Nothing);
    assert!(dark(&mut reading, (360, 640), 180, 300));
    // Two fingers that come near to the fitted size leave the pages fitted.
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, 1960), Outcome::Changed);
    assert_eq!(flags(&mut reading) & flag::ENLARGED, 0);
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, 700), Outcome::Changed);
    assert_eq!(reading.act(ask::FIT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(reading.act(ask::FIT, 0.0, 0.0, 0), Outcome::Nothing);
    // Nothing is done with what is no number.
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, 0), Outcome::Nothing);
    assert_eq!(reading.act(ask::LARGER, f32::NAN, 300.0, 2000), Outcome::Nothing);
    assert_eq!(reading.act(ask::MOVE, f32::NAN, f32::INFINITY, 0), Outcome::Nothing);
    assert_eq!(flags(&mut reading) & flag::ENLARGED, 0);
    // Larger than anything can be drawn is as large as the engine lets a page be.
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, i64::MAX), Outcome::Changed);
    assert!(dark(&mut reading, (360, 640), 180, 300));
    assert_eq!(reading.act(ask::FIT, 0.0, 0.0, 0), Outcome::Changed);

    // A book of text has no such pages: the same is asked of it, and nothing comes of it.
    let folder = book("larger");
    let mut text =
        Reading::open(&folder.join("book.fb2"), "book.fb2", None, view(), None, "", false).unwrap();
    for what in [ask::MOVE, ask::LARGER, ask::FIT, ask::END_SEARCH] {
        assert_eq!(text.act(what, 10.0, 10.0, 2000), Outcome::Nothing);
    }
}

/// R23: a page as wide as the view, with its empty margins cut; a tap
/// moves down it before it turns it.
#[test]
fn fixed_pages_fill_the_width_and_lose_their_margins() {
    // On its side, a phone: the page is far taller than the view.
    let mut reading = sheets("640 360 1 0 18 2 4 0 0 0 0 0 1 1 0 1 0 0 1");
    assert_eq!(flags(&mut reading) & (flag::MOVES | flag::ENLARGED), flag::MOVES);
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "1 / 12", "further down the same page");
    let mut steps = 1;
    while told(&mut reading, field::FIRST_PAGE) == "0" {
        assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
        steps += 1;
        assert!(steps < 20, "the page does not end");
    }
    assert!(steps >= 3, "a page of several screens: {steps} steps");
    assert_eq!(told(&mut reading, field::LABEL), "2 / 12");
    // Moved under the finger: down the page, and back up.
    assert_eq!(reading.act(ask::MOVE, 0.0, 120.0, 0), Outcome::Changed);

    // Whole, the page has its margins; trimmed, its print reaches the sides of the view.
    let mut whole = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert!(!dark(&mut whole, (360, 640), 30, 300));
    whole.set_view(View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 1 0 0 0 1").unwrap());
    assert!(dark(&mut whole, (360, 640), 30, 300), "the margins are cut");
    assert_eq!(told(&mut whole, field::LABEL), "1 / 12");
    whole.set_view(View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1").unwrap());
    assert!(!dark(&mut whole, (360, 640), 30, 300), "and there again");

    // Trimmed from the start, at a place: the same page, cut.
    let place = Locator { chapter: 6, position: Position::default() };
    let view = View::parse("360 640 1 2 18 2 4 0 0 0 0 0 1 1 1 0 0 0 1").unwrap();
    let mut trimmed = Reading::of(Box::new(Sheets::new(12)), "sheets.pdf", "sheets", None, view, Some(place));
    assert_eq!(told(&mut trimmed, field::LABEL), "7 / 12");
    // In the dark theme light and dark change places: the print is light.
    assert!(!dark(&mut trimmed, (360, 640), 180, 300));
}

/// R12, N3: two pages on a wide screen; what the screen keeps at a side;
/// and the quiet moments, which end.
#[test]
fn fixed_pages_lie_in_pairs_and_are_drawn_ahead() {
    let mut reading = sheets("1280 800 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 5), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "5\u{2013}6 / 12");
    assert_eq!(flags(&mut reading) & flag::TWO_PAGES, flag::TWO_PAGES);
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "7\u{2013}8 / 12");
    // A phone on its side shows one, however wide it is.
    let mut phone = sheets("800 360 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert_eq!(told(&mut phone, field::LABEL), "1 / 12");

    // The page that will be wanted next is drawn in a quiet moment, and then there is nothing to do.
    let mut reading = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 1 0 0 0 1");
    assert!(dark(&mut reading, (360, 640), 180, 300));
    let mut turns = 0;
    loop {
        match reading.act(ask::QUIET, 0.0, 0.0, 0) {
            Outcome::Nothing => break,
            Outcome::More => {}
            // The margins were settled otherwise: the page is painted anew.
            Outcome::Changed => assert!(dark(&mut reading, (360, 640), 180, 300)),
            other => panic!("{other:?}"),
        }
        turns += 1;
        assert!(turns < 100, "the quiet work does not end");
    }
    assert!(turns >= 1, "a page was drawn ahead");
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert!(dark(&mut reading, (360, 640), 180, 300));

    // What the screen keeps at its left and right (a camera, a phone on its side) stays paper.
    let mut kept = sheets("360 640 1 0 18 2 4 0 40 30 20 10 1 1 1 0 0 0 1");
    assert!(dark(&mut kept, (360, 640), 190, 300));
    assert!(!dark(&mut kept, (360, 640), 20, 300), "left of the pages");
    assert!(!dark(&mut kept, (360, 640), 350, 300), "right of them");
    assert!(!dark(&mut kept, (360, 640), 190, 10), "above them");
    assert!(!dark(&mut kept, (360, 640), 190, 630), "where the number of the page stands");
}

/// R11: words are looked for on the pages themselves.
#[test]
fn words_are_found_on_fixed_pages() {
    let mut reading = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert!(reading.find("page 4 line 7", true));
    assert_eq!(told(&mut reading, field::LABEL), "4 / 12");
    assert_eq!(told(&mut reading, field::NOTICE), "", "nothing to tell when it is found");
    // The same words again: the next place, on the next page that has them.
    assert!(reading.find("line 7", true));
    assert_eq!(told(&mut reading, field::LABEL), "4 / 12");
    assert!(reading.find("line 7", true));
    assert_eq!(told(&mut reading, field::LABEL), "5 / 12");
    assert!(reading.find("line 7", false));
    assert_eq!(told(&mut reading, field::LABEL), "4 / 12");
    // What is found is marked on the page until the search is over.
    assert!(dark(&mut reading, (360, 640), 180, 300));
    assert_eq!(reading.act(ask::END_SEARCH, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(reading.act(ask::END_SEARCH, 0.0, 0.0, 0), Outcome::Nothing);
    // Words that are nowhere: said once, and the reader stays.
    assert!(!reading.find("zebra", true));
    assert_eq!(told(&mut reading, field::NOTICE), "\u{201c}zebra\u{201d} not found");
    assert_eq!(told(&mut reading, field::NOTICE), "");
    assert_eq!(told(&mut reading, field::LABEL), "4 / 12");
    assert!(!reading.find("  ", true), "nothing to look for");
    assert_eq!(told(&mut reading, field::NOTICE), "");
}

/// R34, D45-D47: the words on pages that are pictures are selected, marked
/// and followed like those of a book of text - by the same numbers.
#[test]
fn words_on_fixed_pages_are_selected_marked_and_followed() {
    let mut reading = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    // A page of 600 points is 360 pixels wide: a line of its text
    // begins 90 pixels in, a letter is 4.8 wide, lines are 12 apart.
    // The first line is found by trying.
    let hit =
        (0..640).step_by(2).find(|&y| reading.act(ask::SELECT_WORD, 100.0, y as f32, 0) != Outcome::Nothing);
    let top = hit.expect("a word is somewhere down the page") as f32 + 2.0;
    assert_eq!(reading.text(text::SELECTED, 0), "page");
    assert_ne!(flags(&mut reading) & flag::SELECTING, 0);
    // The handles stand at the foot of its first letter and after its last.
    let ends: Vec<f32> =
        told(&mut reading, field::SELECTION).split(' ').map(|n| n.parse().unwrap()).collect();
    assert_eq!((ends[0], ends[2]), (90.0, 109.0));
    assert!(ends[1] == ends[3] && ends[1] > top && ends[1] < top + 10.0, "{ends:?} under {top}");
    // The finger is lifted where it was held: the word stays whole.
    reading.act(ask::SELECT_TO, 100.0, top, 0);
    assert_eq!(reading.text(text::SELECTED, 0), "page");
    // Drawn out to the margin beside the next line: to the end of that line.
    assert_eq!(reading.act(ask::SELECT_TO, 300.0, top + 12.0, 0), Outcome::Changed);
    assert_eq!(reading.text(text::SELECTED, 0), "page 1 line 0 page 1 line 1");
    // Its first handle is taken (the app says that the end stays) and
    // put before the "1" of the first line; then its second, and put
    // after the "0" of that line.
    assert_eq!(reading.act(ask::SELECT_FROM, 0.0, 0.0, 2), Outcome::Nothing);
    assert_eq!(reading.act(ask::SELECT_TO, 115.0, top, 0), Outcome::Changed);
    assert_eq!(reading.text(text::SELECTED, 0), "1 line 0 page 1 line 1");
    assert_eq!(reading.act(ask::SELECT_FROM, 0.0, 0.0, 1), Outcome::Nothing);
    assert_eq!(reading.act(ask::SELECT_TO, 153.0, top, 0), Outcome::Changed);
    assert_eq!(reading.text(text::SELECTED, 0), "1 line 0");
    reading.act(ask::SELECT_TO, 300.0, top + 12.0, 0);

    // Marked: the highlight is told, nothing is selected any more, and
    // the page looks different where the words are.
    let selected = shade(&mut reading, 130, top as u32);
    let Outcome::Mark(mark) = reading.act(ask::HIGHLIGHT, 0.0, 0.0, 2) else {
        panic!("no highlight was made")
    };
    assert_eq!(flags(&mut reading) & flag::SELECTING, 0);
    assert_eq!(told(&mut reading, field::SELECTION), "");
    let marked = shade(&mut reading, 130, top as u32);
    assert_ne!(marked, selected, "the highlight is painted, and not the selection");
    let rows = reading.list(list::HIGHLIGHTS);
    let row = fields(&rows);
    assert_eq!((row[1].as_str(), row[2].as_str(), row[3].as_str()), ("1", "2", "1 line 0 page 1 line 1"));
    // A tap on it says which it is; beside it, and before it began, nothing.
    assert_eq!(reading.act(ask::TAP, 130.0, top, 0), Outcome::Mark(mark));
    assert_eq!(reading.act(ask::TAP, 100.0, top, 0), Outcome::Nothing, "\u{201c}page\u{201d} is not marked");
    assert_eq!(reading.act(ask::TAP, 300.0, 600.0, 0), Outcome::Nothing);
    assert_eq!(reading.act(ask::RECOLOUR, 0.0, 0.0, mark as i64), Outcome::Changed);
    assert_eq!(reading.act(ask::REMOVE_MARK, 0.0, 0.0, mark as i64), Outcome::Changed);
    assert_eq!(reading.list(list::HIGHLIGHTS), "");
    let plain = shade(&mut reading, 130, top as u32);
    assert!(plain != marked && plain != selected, "the page is as it was drawn");

    // A tap with words selected puts the selection away, and nothing else.
    assert_eq!(reading.act(ask::SELECT_WORD, 100.0, top, 0), Outcome::Changed);
    assert_eq!(reading.act(ask::TAP, 130.0, top, 0), Outcome::Changed);
    assert_eq!(flags(&mut reading) & flag::SELECTING, 0);
    assert_eq!(reading.act(ask::DESELECT, 0.0, 0.0, 0), Outcome::Nothing);
    // A finger held where there is no text selects nothing.
    assert_eq!(reading.act(ask::SELECT_WORD, 300.0, 600.0, 0), Outcome::Nothing);

    // Links: one to a page of the book, from which "back" leads back;
    // one out of the book, whose address the app can ask for.
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 2), Outcome::Changed);
    assert_eq!(reading.act(ask::TAP, 100.0, top + 5.0 * 12.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "8 / 12");
    assert_ne!(flags(&mut reading) & flag::CAN_GO_BACK, 0);
    assert_eq!(reading.act(ask::BACK, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "2 / 12");
    assert_eq!(reading.act(ask::TAP, 100.0, top + 6.0 * 12.0, 0), Outcome::Outside);
    assert_eq!(reading.text(text::ADDRESS, 0), "https://example.org/");
    // Words that are a link and are highlighted: a tap is on the highlight.
    assert_eq!(reading.act(ask::SELECT_WORD, 100.0, top + 5.0 * 12.0, 0), Outcome::Changed);
    let Outcome::Mark(mark) = reading.act(ask::HIGHLIGHT, 0.0, 0.0, 0) else {
        panic!("no highlight was made")
    };
    assert_eq!(reading.act(ask::TAP, 100.0, top + 5.0 * 12.0, 0), Outcome::Mark(mark));
    assert_eq!(told(&mut reading, field::LABEL), "2 / 12");
}

/// Quiet moments until the list of places is complete; how many times
/// it was worth asking for.
fn list_found(reading: &mut Reading) -> usize {
    let mut told = 0;
    for _ in 0..10_000 {
        match reading.act(ask::QUIET, 0.0, 0.0, 0) {
            Outcome::Found => told += 1,
            Outcome::More | Outcome::Changed => {}
            other => panic!("{other:?} before the list was complete"),
        }
        if reading.text(text::FOUND, 0).starts_with('1') {
            return told;
        }
    }
    panic!("the list is never complete");
}

fn rows_found(reading: &Reading) -> Vec<Vec<String>> {
    let rows = reading.list(list::FOUND);
    if rows.is_empty() {
        Vec::new()
    } else {
        rows.split(RECORD).map(fields).collect()
    }
}

/// The rows of the list that the search is said to be at.
fn here(reading: &Reading) -> Vec<usize> {
    let rows = rows_found(reading);
    rows.iter().enumerate().filter(|(_, row)| row[1] == "1").map(|(number, _)| number).collect()
}

/// R33: the places found in a book of text, all in a list.
#[test]
fn all_the_places_found_in_a_text_are_listed_and_gone_to() {
    let folder = book("found");
    let mut reading =
        Reading::open(&folder.join("book.fb2"), "book.fb2", None, view(), None, "", false).unwrap();
    let nothing = |reading: &mut Reading| (reading.text(text::FOUND, 0), reading.list(list::FOUND));
    // Nothing is looked for: there is no list to make, and no place to go to.
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::Nothing);
    assert_eq!(reading.act(ask::TO_PLACE, 0.0, 0.0, 0), Outcome::Nothing);
    assert!(reading.find("Remarkable", true));
    // The list is made only once it is asked for, and not in the asking.
    reading.act(ask::QUIET, 0.0, 0.0, 0);
    assert_eq!(nothing(&mut reading), Default::default());
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::More);
    assert_eq!(
        fields(&reading.text(text::FOUND, 0)),
        ["0", "Looking for \u{201c}Remarkable\u{201d}\u{2026}"]
    );
    assert!(rows_found(&reading).is_empty());
    // A chapter for each quiet moment; the page can be turned between two.
    assert_eq!(reading.act(ask::QUIET, 0.0, 0.0, 0), Outcome::Found, "its first places");
    assert_eq!(rows_found(&reading).len(), 60, "a chapter of the two");
    assert!(reading.text(text::FOUND, 0).contains("60 places so far"));
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert!(list_found(&mut reading) >= 1, "told when it is complete");
    assert_eq!(fields(&reading.text(text::FOUND, 0)), ["1", "\u{201c}Remarkable\u{201d}: 120 places"]);
    let rows = rows_found(&reading);
    assert_eq!(rows.len(), 120);
    assert!(rows[70][2].contains("has a remarkable word in it"), "{:?}", rows[70]);
    let page = |row: &Vec<String>| row[0].parse::<usize>().unwrap();
    assert!(page(&rows[0]) == 1 && page(&rows[119]) > page(&rows[60]), "{:?}", rows[119]);

    // A place is gone to by its number: it is what is marked, and next and previous go on from it.
    assert_eq!(reading.act(ask::TO_PLACE, 0.0, 0.0, 70), Outcome::Changed);
    assert_eq!((here(&reading), reading.text(text::SELECTED, 0)), (vec![70], "remarkable".to_owned()));
    while reading.act(ask::QUIET, 0.0, 0.0, 0) == Outcome::More {}
    let on = told(&mut reading, field::LABEL);
    assert!(on.starts_with(&format!("{} /", rows_found(&reading)[70][0])), "{on}");
    assert!(reading.find("Remarkable", true));
    assert_eq!(here(&reading), [71]);
    assert!(reading.find("Remarkable", false) && reading.find("Remarkable", false));
    assert_eq!(here(&reading), [69]);
    // Asked for again, it is there; numbers it does not have lead nowhere.
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::Found);
    assert_eq!(reading.act(ask::TO_PLACE, 0.0, 0.0, 120), Outcome::Nothing);
    assert_eq!(reading.act(ask::TO_PLACE, 0.0, 0.0, -1), Outcome::Nothing);

    // Other words, words that are nowhere, the end of the search: the list goes.
    assert!(reading.find("narrow page", true));
    assert_eq!(nothing(&mut reading), Default::default());
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::More);
    assert!(!reading.find("zebra", true));
    assert_eq!(nothing(&mut reading), Default::default());
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::Nothing);
    assert!(reading.find("narrow page", true));
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::More);
    reading.act(ask::END_SEARCH, 0.0, 0.0, 0);
    assert_eq!(nothing(&mut reading), Default::default());
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::Nothing);
    let _ = std::fs::remove_dir_all(folder);
}

/// R33: and those on the pages of a PDF.
#[test]
fn all_the_places_found_on_fixed_pages_are_listed_and_gone_to() {
    let mut reading = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert!(reading.find("line 7", true));
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::More);
    // Eight pages for each quiet moment.
    assert_eq!(reading.act(ask::QUIET, 0.0, 0.0, 0), Outcome::Found);
    assert_eq!(rows_found(&reading).len(), 8);
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(list_found(&mut reading), 1);
    let rows = rows_found(&reading);
    assert_eq!((rows.len(), rows[9][0].as_str(), here(&reading)), (12, "10", vec![0]));
    assert!(rows[9][2].contains("page 10 line 7"), "{:?}", rows[9]);
    assert_eq!(reading.act(ask::TO_PLACE, 0.0, 0.0, 9), Outcome::Changed);
    assert_eq!((told(&mut reading, field::LABEL).as_str(), here(&reading)), ("10 / 12", vec![9]));
    assert!(reading.find("line 7", true));
    assert_eq!((told(&mut reading, field::LABEL).as_str(), here(&reading)), ("11 / 12", vec![10]));
    // The quiet work goes on after the list, and ends.
    let mut turns = 0;
    while reading.act(ask::QUIET, 0.0, 0.0, 0) != Outcome::Nothing {
        turns += 1;
        assert!(turns < 100, "the quiet work does not end");
    }
    assert_eq!(reading.act(ask::END_SEARCH, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(reading.text(text::FOUND, 0), "");

    // Words that are everywhere: the list ends at a thousand.
    let many = Box::new(Sheets::new(60));
    let mut reading = Reading::of(many, "sheets.pdf", "sheets", None, view(), None);
    assert!(reading.find("line", true));
    assert_eq!(reading.act(ask::PLACES, 0.0, 0.0, 0), Outcome::More);
    list_found(&mut reading);
    assert_eq!(rows_found(&reading).len(), 1000);
    assert!(reading.text(text::FOUND, 0).contains("the first 1000 places"));
}

// ----- Scrolled text, and the line of progress -----------------------------

/// R26, D26: a book of text scrolled under the finger - the engine's
/// strip, by the numbers the app sends.
#[test]
fn text_is_scrolled_under_the_finger() {
    let folder = book("scrolled");
    let file = folder.join("book.fb2");
    let scrolled = "360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 1 0 1";
    let mut reading =
        Reading::open(&file, "book.fb2", None, View::parse(scrolled).unwrap(), None, "", false).unwrap();
    let now = flags(&mut reading);
    assert_eq!(now & (flag::MOVES | flag::FIXED | flag::ENLARGED), flag::MOVES, "a strip of text");
    let step: f32 = told(&mut reading, field::STEP).parse().unwrap();
    assert!(step > 400.0 && step < 640.0, "a tap moves it by most of a screen: {step}");
    assert_eq!(told(&mut reading, field::PLACE), "0 0 0 0");

    // The finger moves up by a hundred pixels: the text goes with it, a few lines on.
    assert_eq!(reading.act(ask::MOVE, 0.0, -100.0, 0), Outcome::Changed);
    let place = told(&mut reading, field::PLACE);
    assert_ne!(place, "0 0 0 0");
    assert_eq!(told(&mut reading, field::SECTION), "Part One");
    // Sideways it does not go.
    assert_eq!(reading.act(ask::MOVE, 300.0, 0.0, 0), Outcome::Nothing);
    assert_eq!(told(&mut reading, field::PLACE), place);
    // It is painted there, with what is above the text and below it left as paper.
    let mut pixels = vec![0x00FF_00FFu32; 360 * 640];
    assert!(reading.paint(&mut pixels, 360, 640));
    assert!(!pixels.contains(&0x00FF_00FF));
    assert_eq!(pixels[0], Theme::LIGHT.background.to_pixel());

    // A tap at the side: on by a step, and back; the screen turned: the same line at the top.
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    let further = told(&mut reading, field::PLACE);
    assert_ne!(further, place);
    reading.set_view(View::parse("640 360 1 0 18 2 4 0 0 0 0 0 1 1 0 0 1 0 1").unwrap());
    assert_eq!(told(&mut reading, field::PLACE), further);
    reading.set_view(View::parse(scrolled).unwrap());
    assert_eq!(reading.act(ask::PREVIOUS, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::PLACE), place);

    // Through the end of the first part into the second, without a turn of a page.
    let mut moves = 0;
    while told(&mut reading, field::SECTION) == "Part One" {
        assert_eq!(reading.act(ask::MOVE, 0.0, -600.0, 0), Outcome::Changed);
        moves += 1;
        assert!(moves < 200, "the part does not end");
    }
    assert_eq!(told(&mut reading, field::SECTION), "Part Two");
    // To the ends of the book, and no further; what is no number moves nothing.
    assert_eq!(reading.act(ask::MOVE, 0.0, -1.0e9, 0), Outcome::Changed);
    assert_eq!(reading.act(ask::MOVE, 0.0, -50.0, 0), Outcome::Nothing, "the last line is at the foot");
    assert_eq!(reading.act(ask::MOVE, 0.0, 1.0e9, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::PLACE), "0 0 0 0");
    assert_eq!(reading.act(ask::MOVE, 0.0, 50.0, 0), Outcome::Nothing, "the first line is at the top");
    assert_eq!(reading.act(ask::MOVE, f32::NAN, f32::NAN, 0), Outcome::Nothing);

    // Pages turned again, at the line the reader scrolled to; and the place kept is that line.
    assert_eq!(reading.act(ask::MOVE, 0.0, -100.0, 0), Outcome::Changed);
    reading.set_view(View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1").unwrap());
    assert_eq!(flags(&mut reading) & flag::MOVES, 0);
    assert_eq!(told(&mut reading, field::STEP), "0");
    assert_eq!(told(&mut reading, field::PLACE), place);
    assert_eq!(reading.act(ask::MOVE, 0.0, -100.0, 0), Outcome::Nothing, "pages are turned");

    // A book shorter than the screen has nowhere to go.
    let short = "<?xml version=\"1.0\"?><FictionBook><description><title-info><book-title>Short</book-title>\
                 </title-info></description><body><section><p>One line.</p></section></body></FictionBook>";
    std::fs::write(folder.join("short.fb2"), short).unwrap();
    let view = View::parse(scrolled).unwrap();
    let mut little =
        Reading::open(&folder.join("short.fb2"), "short.fb2", None, view, None, "", false).unwrap();
    assert_eq!(little.act(ask::MOVE, 0.0, -100.0, 0), Outcome::Nothing);
    assert_eq!(little.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Nothing);
}

/// R27, D27: along the foot of the page, how far the reader is.
#[test]
fn a_line_along_the_foot_says_how_far_the_reader_is() {
    // The row of the line, and whether a point of it is of the part that is read.
    let foot = |reading: &mut Reading, size: (u32, u32), row: u32| -> Vec<u32> {
        let mut pixels = vec![0u32; (size.0 * size.1) as usize];
        assert!(reading.paint(&mut pixels, size.0, size.1));
        pixels[(row * size.0) as usize..((row + 1) * size.0) as usize].to_vec()
    };
    // A book of pages that are pictures: read to the end of page 6 of 12, the line is half filled.
    let mut reading = sheets("360 640 2 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 6), Outcome::Changed);
    let line = foot(&mut reading, (360, 640), 638);
    let paper = Theme::LIGHT.background.to_pixel();
    assert!(
        line.iter().filter(|pixel| **pixel == paper).count() <= 40,
        "only the cuts between chapters are paper"
    );
    assert_eq!(line[10], line[170], "read");
    assert_eq!(line[190], line[350], "not read yet");
    assert_ne!(line[170], line[190]);
    // Nine pixels high at two pixels to the point (half as thick again as in a window): not higher.
    assert!(
        foot(&mut reading, (360, 640), 632).iter().any(|pixel| *pixel == line[10]),
        "the line is so high"
    );
    assert!(foot(&mut reading, (360, 640), 630)
        .iter()
        .all(|pixel| *pixel != line[10] && *pixel != line[350]));
    // The twelve parts of the book are cut apart.
    assert!(line.iter().filter(|pixel| **pixel == paper).count() >= 8, "{:?}", &line[..40]);

    // What the screen keeps at its foot is below the line.
    let mut kept = sheets("360 640 2 0 18 2 4 0 0 0 0 20 1 1 0 0 0 0 1");
    assert_eq!(kept.act(ask::PAGE, 0.0, 0.0, 12), Outcome::Changed);
    assert!(foot(&mut kept, (360, 640), 638).iter().all(|pixel| *pixel == paper));
    let line = foot(&mut kept, (360, 640), 618);
    assert!(line[5] != paper && line[5] == line[350], "read to the end");

    // A book of text: nothing read at its first page, all of it at its last.
    let folder = book("progress");
    let mut text =
        Reading::open(&folder.join("book.fb2"), "book.fb2", None, view(), None, "", false).unwrap();
    let start = foot(&mut text, (360, 640), 639);
    assert_eq!(start[5], start[350], "nothing read");
    assert_ne!(start[5], Theme::LIGHT.background.to_pixel());
    assert_eq!(text.act(ask::SLIDE, 1.0, 0.0, 0), Outcome::Changed);
    let end = foot(&mut text, (360, 640), 639);
    assert_ne!(end[5], start[5], "read");
}

/// R23, R26: the pages of a PDF or DjVu one after another on a strip,
/// when the reader has scrolling on - whole pages too.
#[test]
fn fixed_pages_are_scrolled_one_after_another() {
    // Whole pages, turned: nothing moves under the finger, and a tap has no distance to glide.
    let mut reading = sheets("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1");
    assert_eq!(flags(&mut reading) & flag::MOVES, 0);
    assert_eq!(told(&mut reading, field::STEP), "0");
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 4), Outcome::Changed);

    // Scrolled: the same page stays in view, as large as it was, with the next one below it.
    reading.set_view(View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 1 0 1").unwrap());
    assert_eq!(flags(&mut reading) & (flag::MOVES | flag::ENLARGED | flag::FIXED), flag::MOVES | flag::FIXED);
    assert_eq!(
        told(&mut reading, field::LABEL),
        "4\u{2013}5 / 12",
        "a page of 360 by 480 in a view 606 high"
    );
    let step: f32 = told(&mut reading, field::STEP).parse().unwrap();
    assert!(step > 480.0 && step < 500.0, "a tap moves on by a page and the gap after it: {step}");
    assert!(dark(&mut reading, (360, 640), 180, 240));
    // The finger moves the strip; the page named is the one at the top.
    assert_eq!(reading.act(ask::MOVE, 0.0, -step, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "5\u{2013}6 / 12");
    assert_eq!(told(&mut reading, field::PLACE), "4 0 0 0", "the session follows");
    assert_eq!(reading.act(ask::MOVE, 0.0, -100.0, 0), Outcome::Changed);
    assert_eq!(reading.act(ask::MOVE, 0.0, 100.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "5\u{2013}6 / 12");
    // A key or a tap without a glide: on by a page, the next one at the top.
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::FIRST_PAGE), "5");
    // To the ends of the book, and no further.
    assert_eq!(reading.act(ask::MOVE, 0.0, -1.0e9, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "11\u{2013}12 / 12");
    assert_eq!(reading.act(ask::MOVE, 0.0, -50.0, 0), Outcome::Nothing);
    assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Nothing);
    assert_eq!(reading.act(ask::MOVE, 0.0, 1.0e9, 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::FIRST_PAGE), "0");
    assert_eq!(reading.act(ask::MOVE, 0.0, 50.0, 0), Outcome::Nothing);

    // Made larger there is no step: a tap calls the bars. Fitted again, there is.
    assert_eq!(reading.act(ask::LARGER, 180.0, 300.0, 2000), Outcome::Changed);
    assert_eq!(told(&mut reading, field::STEP), "0");
    assert_eq!(reading.act(ask::FIT, 0.0, 0.0, 0), Outcome::Changed);
    assert_ne!(told(&mut reading, field::STEP), "0");
    // Turned again: the page being read has the view to itself.
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 7), Outcome::Changed);
    assert_eq!(reading.act(ask::MOVE, 0.0, -400.0, 0), Outcome::Changed);
    reading.set_view(View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 0 0 1").unwrap());
    assert_eq!(flags(&mut reading) & flag::MOVES, 0);
    assert_eq!(told(&mut reading, field::LABEL), "8 / 12", "most of the view was page 8");
    // Opened scrolled, at a place: that page is at the top.
    let place = Locator { chapter: 9, position: Position::default() };
    let view = View::parse("360 640 1 0 18 2 4 0 0 0 0 0 1 1 1 0 1 0 1").unwrap();
    let mut again = Reading::of(Box::new(Sheets::new(12)), "sheets.pdf", "sheets", None, view, Some(place));
    assert_eq!(told(&mut again, field::FIRST_PAGE), "9");
    assert_eq!(flags(&mut again) & flag::MOVES, flag::MOVES);
}

/// N3: a page painted in the order an Android bitmap keeps its pixels
/// in is the page as it is painted for a window, each pixel in that
/// order - without going through them a second time.
#[test]
fn a_page_is_painted_in_the_order_android_keeps_pixels_in() {
    use cogitata_render::PixelOrder;
    let put = |pixels: &[u32]| pixels.iter().map(|p| PixelOrder::Rgba.from_rgb(*p)).collect::<Vec<u32>>();
    // Pages that are pictures, with ink on them, in the dark theme and cut; scrolled, so two are in view.
    for view in
        ["360 640 1 2 18 2 4 0 0 0 0 0 1 1 1 0 1 0 1", "360 640 1 1 18 2 4 0 12 30 8 10 1 1 0 0 0 0 1"]
    {
        let mut reading = sheets(view);
        assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 3), Outcome::Changed);
        let (mut window, mut android) = (vec![0u32; 360 * 640], vec![0u32; 360 * 640]);
        assert!(reading.paint(&mut window, 360, 640));
        assert!(reading.paint_as(&mut android, 360, 640, PixelOrder::Rgba));
        assert!(android == put(&window), "{view}");
        assert!(android.iter().all(|pixel| pixel >> 24 == 0xFF), "every pixel is opaque");
    }
    // A book of text with a highlight and a selection on the page, and the note of the book.
    let folder = book("order");
    let mut reading =
        Reading::open(&folder.join("book.fb2"), "book.fb2", None, view(), None, "", false).unwrap();
    assert!(reading.find("remarkable", true));
    assert!(matches!(reading.act(ask::HIGHLIGHT, 0.0, 0.0, 1), Outcome::Mark(_)));
    assert!(reading.find("remarkable", true));
    let (mut window, mut android) = (vec![0u32; 360 * 640], vec![0u32; 360 * 640]);
    assert!(reading.paint(&mut window, 360, 640));
    assert!(reading.paint_as(&mut android, 360, 640, PixelOrder::Rgba));
    assert!(android == put(&window));
    assert!(window.iter().collect::<std::collections::HashSet<_>>().len() >= 2, "paper and the line");
    let points = (60..200).step_by(4).flat_map(|y| (0..360).step_by(3).map(move |x| (x as f32, y as f32)));
    reading.act(ask::DESELECT, 0.0, 0.0, 0);
    reading.act(ask::SLIDE, 0.0, 0.0, 0);
    let mut points = points.skip_while(|&(x, y)| reading.act(ask::TAP, x, y, 0) != Outcome::Note);
    assert!(points.next().is_some(), "no note was found by tapping");
    let size: Vec<u32> = reading.text(text::NOTE_SIZE, 0).split(' ').map(|n| n.parse().unwrap()).collect();
    let count = (size[0] * size[1]) as usize;
    let (mut window, mut android) = (vec![0u32; count], vec![0u32; count]);
    assert!(reading.paint_note(&mut window, size[0], size[1]));
    assert!(reading.paint_note_as(&mut android, size[0], size[1], PixelOrder::Rgba));
    assert!(android == put(&window));
}

/// A book of sheets whose pages are drawn only when the test lets them:
/// one page for every word sent.
struct Gated {
    sheets: Sheets,
    gate: Arc<Mutex<Receiver<()>>>,
}

impl BookSource for Gated {
    fn metadata(&self) -> &Metadata {
        self.sheets.metadata()
    }
    fn toc(&self) -> &[TocEntry] {
        self.sheets.toc()
    }
    fn chapter_count(&self) -> usize {
        self.sheets.chapter_count()
    }
    fn chapter(&self, index: usize) -> cogitata_model::Result<Chapter> {
        self.sheets.chapter(index)
    }
    fn chapter_weight(&self, index: usize) -> u64 {
        self.sheets.chapter_weight(index)
    }
    fn resource(&self, path: &str) -> cogitata_model::Result<Vec<u8>> {
        self.sheets.resource(path)
    }
    fn pages(&self) -> Option<&dyn PageSource> {
        Some(self)
    }
}

impl PageSource for Gated {
    fn page_count(&self) -> usize {
        self.sheets.page_count()
    }
    fn page_size(&self, page: usize) -> Option<(f32, f32)> {
        self.sheets.page_size(page)
    }
    fn draw_page(&self, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
        self.gate.lock().ok()?.recv().ok()?;
        self.sheets.draw_page(page, width, height)
    }
    fn locator(&self, page: usize) -> Locator {
        self.sheets.locator(page)
    }
    fn page_at(&self, locator: &Locator) -> usize {
        self.sheets.page_at(locator)
    }
}

/// Use quiet moments until one leads to `wanted`, and say what the last one led to.
fn quiet_until(reading: &mut Reading, wanted: Outcome) -> Outcome {
    let began = Instant::now();
    loop {
        let came = reading.act(ask::QUIET, 0.0, 0.0, 0);
        if came == wanted || began.elapsed() > Duration::from_secs(10) {
            return came;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// N7, D33: while the pages of a PDF or DjVu are moved under the finger,
/// none is drawn on the thread that moves them. A page that is not drawn
/// yet is paper, and is shown when it comes from the thread that draws.
#[test]
fn pages_are_drawn_beside_the_reading_while_they_are_moved() {
    const VIEW: (u32, u32) = (360, 640);
    let scrolled = "360 640 1 0 18 2 4 0 0 0 0 0 1 1 0 0 1 0 1";
    let (let_draw, gate) = channel();
    let gate = Arc::new(Mutex::new(gate));
    let mut reading = sheets(scrolled);
    reading.draw_beside(Arc::new(move || {
        Some(Box::new(Gated { sheets: Sheets::new(12), gate: Arc::clone(&gate) }) as Box<dyn BookSource>)
    }));
    // A book that is opened is shown whole at once: its first pages are drawn here.
    assert!(dark(&mut reading, VIEW, 180, 240));
    // The page after them is asked for beside the reading, and nothing is done here.
    assert_eq!(reading.act(ask::QUIET, 0.0, 0.0, 0), Outcome::More);

    // The finger moves the strip three and a half pages on: the lower half of one page and
    // the upper half of the next are in view. Neither is drawn, and none is drawn for the
    // picture: it comes at once, with paper where they are.
    let step: f32 = told(&mut reading, field::STEP).parse().unwrap();
    assert_eq!(reading.act(ask::MOVE, 0.0, -(3.0 * step + 240.0), 0), Outcome::Changed);
    assert_eq!(told(&mut reading, field::LABEL), "4\u{2013}5 / 12");
    assert!(!dark(&mut reading, VIEW, 180, 100) && !dark(&mut reading, VIEW, 180, 450));
    // The page that was being drawn comes, and is not in view; then the page the reader
    // is going towards, which is: worth showing.
    let_draw.send(()).unwrap();
    let_draw.send(()).unwrap();
    assert_eq!(quiet_until(&mut reading, Outcome::Changed), Outcome::Changed);
    assert!(!dark(&mut reading, VIEW, 180, 100) && dark(&mut reading, VIEW, 180, 450));
    // Then the other one, and the view is whole.
    let_draw.send(()).unwrap();
    assert_eq!(quiet_until(&mut reading, Outcome::Changed), Outcome::Changed);
    assert!(dark(&mut reading, VIEW, 180, 100) && dark(&mut reading, VIEW, 180, 450));
    // The page after them is drawn ahead, and then there is nothing to do.
    let_draw.send(()).unwrap();
    assert_eq!(quiet_until(&mut reading, Outcome::Nothing), Outcome::Nothing);
    assert_eq!(reading.act(ask::MOVE, 0.0, -step, 0), Outcome::Changed);
    assert!(dark(&mut reading, VIEW, 180, 100) && dark(&mut reading, VIEW, 180, 450), "it was there");

    // A place gone to is shown whole at once, whatever is being drawn beside the reading.
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 9), Outcome::Changed);
    assert!(dark(&mut reading, VIEW, 180, 240));
    // And where a page gone to is the one being drawn there - the seventh, asked for when
    // the strip was last moved - it is waited for, not drawn a second time.
    assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 7), Outcome::Changed);
    let later = let_draw.clone();
    let lets = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        later.send(()).unwrap();
    });
    let began = Instant::now();
    assert!(dark(&mut reading, VIEW, 180, 240));
    assert!(began.elapsed() >= Duration::from_millis(60), "the page was waited for");
    lets.join().unwrap();

    // Put aside, the book lets the thread go; taken up, its pages are shown again.
    assert_eq!(reading.act(ask::REST, 0.0, 0.0, 0), Outcome::Nothing);
    assert!(dark(&mut reading, VIEW, 180, 240));

    // A book that cannot be opened a second time: its pages are drawn here, as they come.
    let mut alone = sheets(scrolled);
    alone.draw_beside(Arc::new(|| None));
    assert!(dark(&mut alone, VIEW, 180, 240));
    assert_eq!(alone.act(ask::MOVE, 0.0, -(3.0 * step + 240.0), 0), Outcome::Changed);
    if !dark(&mut alone, VIEW, 180, 450) {
        // (The thread had not ended yet when it was asked: a quiet moment finds it gone.)
        assert_eq!(quiet_until(&mut alone, Outcome::Changed), Outcome::Changed);
    }
    assert!(dark(&mut alone, VIEW, 180, 100) && dark(&mut alone, VIEW, 180, 450));
    assert_eq!(quiet_until(&mut alone, Outcome::Nothing), Outcome::Nothing);
}
