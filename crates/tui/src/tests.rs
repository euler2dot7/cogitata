//! The reader as a whole, on a book made up for the purpose and a
//! terminal that is a script of input.

use std::collections::VecDeque;
use std::io;
use std::rc::Rc;
use std::time::Duration;

use cogitata_engine::{PageMode, Session};
use cogitata_model::{
    Align, Block, BlockStyle, BookError, BookSource, Chapter, ImageRef, Inline, LinkId, LinkTarget, Metadata,
    Paragraph, Result, Target, TextRun, TextStyle, TocEntry,
};

use crate::{
    Arrival, CellMetrics, ColorDepth, Console, Event, Grid, Key, Mouse, Outcome, Plain, Preferences, Reader,
};

/// Three chapters. The first begins with a large heading, a paragraph
/// with a link to the note "n1" in the last chapter, and a picture;
/// then forty numbered paragraphs follow in each.
struct FakeBook {
    metadata: Metadata,
    toc: Vec<TocEntry>,
}

impl FakeBook {
    fn new() -> Self {
        let entry = |title: &str, chapter| TocEntry {
            title: title.into(),
            target: Target { chapter, anchor: None },
            children: Vec::new(),
        };
        Self {
            metadata: Metadata { title: "A Book".into(), language: Some("en".into()), ..Metadata::default() },
            toc: vec![entry("Part One", 0), entry("Part Two", 1), entry("Notes", 2)],
        }
    }
}

fn text(content: &str) -> Inline {
    Inline::Text(TextRun { text: content.into(), style: TextStyle::default(), link: None })
}

fn paragraph(inlines: Vec<Inline>) -> Block {
    let style = BlockStyle { align: Align::Justify, text_indent: 1.5, ..BlockStyle::default() };
    Block::Paragraph(Paragraph { style, inlines })
}

impl BookSource for FakeBook {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    fn chapter_count(&self) -> usize {
        3
    }

    fn chapter(&self, index: usize) -> Result<Chapter> {
        let mut blocks = Vec::new();
        let mut links = Vec::new();
        match index {
            0 => {
                let large = TextStyle { size: 1.8, ..TextStyle::default() };
                let heading = TextRun { text: "Part One".into(), style: large, link: None };
                let style = BlockStyle { margin_bottom: 1.2, ..BlockStyle::default() };
                blocks.push(Block::Paragraph(Paragraph { style, inlines: vec![Inline::Text(heading)] }));
                links.push(LinkTarget::Internal(Target { chapter: 2, anchor: Some("n1".into()) }));
                let mark = TextRun { text: "[1]".into(), style: TextStyle::default(), link: Some(LinkId(0)) };
                blocks.push(paragraph(vec![
                    text("The opening sentence has a note"),
                    Inline::Text(mark),
                    text("."),
                ]));
                blocks.push(paragraph(vec![Inline::Image(ImageRef { src: "cover.jpg".into(), link: None })]));
            }
            1 => {}
            2 => blocks.push(paragraph(vec![
                Inline::Anchor("n1".into()),
                text("1"),
                text(" The note itself."),
            ])),
            _ => return Err(BookError::NotFound("no such chapter".into())),
        }
        for number in 0..40 {
            let words = format!(
                "Paragraph {number} of chapter {index} goes on for long enough to need several lines of \
                 a narrow column, with a remarkable word here and there, and then it ends."
            );
            blocks.push(paragraph(vec![text(&words)]));
        }
        Ok(Chapter { blocks, links })
    }

    fn chapter_weight(&self, _: usize) -> u64 {
        1000
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        Err(BookError::NotFound(path.into()))
    }
}

fn reader(columns: u16, rows: u16) -> Reader {
    let session = Session::open(
        Box::new(Plain::new(Box::new(FakeBook::new()))),
        Rc::new(CellMetrics),
        Reader::initial_settings(),
        (u32::from(columns), u32::from(rows)),
        None,
    );
    Reader::new(session, Preferences::default(), (columns, rows))
}

fn screen(reader: &mut Reader) -> Vec<String> {
    let (columns, rows) = (usize::from(reader_size(reader).0), usize::from(reader_size(reader).1));
    let mut grid = Grid::new(columns, rows);
    reader.paint(&mut grid);
    (0..rows).map(|y| grid.row_text(y)).collect()
}

fn reader_size(reader: &Reader) -> (u16, u16) {
    let (width, height) = reader.session().size();
    // The session's view is the page; with no panel open it is the screen.
    (width as u16, height as u16)
}

fn press(reader: &mut Reader, key: Key) -> Outcome {
    reader.handle(Event::Key { key, shift: matches!(key, Key::Char(ch) if ch.is_uppercase()) })
}

fn type_text(reader: &mut Reader, typed: &str) {
    for ch in typed.chars() {
        press(reader, Key::Char(ch));
    }
}

#[test]
fn a_page_is_set_in_cells() {
    let mut reader = reader(60, 24);
    let lines = screen(&mut reader);
    // One row of margin above, two cells at the left; the heading first.
    assert_eq!(lines[1].trim_end(), "  Part One");
    assert_eq!(lines[2].trim(), "", "a blank line under the heading");
    assert!(lines[3].starts_with("    The opening sentence has a note[1]."), "{:?}", lines[3]);
    assert!(lines.iter().any(|line| line.contains("[image]")));
    // Justified: full lines end at the right margin, two cells from the edge.
    let full = lines.iter().find(|line| line.starts_with("  need several lines")).unwrap();
    assert_eq!(full.trim_end().chars().count(), 58, "{full:?}");
    // The status line names the part and the place; the line above it
    // shows how far the book is read.
    assert!(lines[23].starts_with(" Part One") && lines[23].trim_end().contains("~1 / "), "{:?}", lines[23]);
    assert!(lines[22].starts_with(" ●") && lines[22].contains('┼'), "{:?}", lines[22]);
    assert_eq!(lines[21].trim(), "", "a blank row between the text and the progress line");
}

#[test]
fn a_short_terminal_gives_its_rows_to_the_text() {
    let mut reader = reader(60, 10);
    let lines = screen(&mut reader);
    assert_eq!(lines[0].trim_end(), "  Part One");
    assert!(lines[8].trim() != "", "text down to the status line");
    assert!(lines[9].starts_with(" Part One"));
}

#[test]
fn pages_turn_and_the_ends_are_said() {
    let mut reader = reader(60, 24);
    assert_eq!(press(&mut reader, Key::PageUp), Outcome::Redraw);
    assert!(screen(&mut reader)[23].contains("as far as the book goes"));
    press(&mut reader, Key::Char(' '));
    assert_eq!(reader.session().page_info().page, 1);
    press(&mut reader, Key::Char('з')); // P on a Russian keyboard: the chapter's start
    assert_eq!(reader.session().page_info().page, 0);
    press(&mut reader, Key::Char(']'));
    assert_eq!(reader.session().locator().chapter, 1);
    press(&mut reader, Key::End);
    let info = reader.session().page_info();
    assert_eq!((info.chapter, info.page + 1), (2, info.page_count));
    press(&mut reader, Key::Home);
    assert_eq!(reader.session().locator(), Default::default());
    assert_eq!(press(&mut reader, Key::Char('q')), Outcome::Quit);
}

#[test]
fn two_pages_on_a_wide_terminal_and_a_column_on_one_page() {
    let mut reader = reader(140, 30);
    assert_eq!(reader.session().pages_shown(), 2, "wide enough for two");
    let lines = screen(&mut reader);
    // 140 columns hold two columns of 67 (margins of 2, a gutter of 3):
    // the second page starts beyond the middle.
    let second = lines.iter().find(|line| line.len() > 80 && line[72..].contains("Paragraph")).is_some();
    assert!(second, "text on the right half");
    assert!(lines[29].contains("1–2 / "));

    press(&mut reader, Key::Char('d')); // auto -> one
    assert_eq!((reader.preferences().pages, reader.session().pages_shown()), (PageMode::One, 1));
    let area = reader.session().text_area();
    assert_eq!((area.w, area.x), (72.0, 34.0), "a centred column of the usual width");
    press(&mut reader, Key::Char('+'));
    assert_eq!(reader.session().text_area().w, 76.0);
    press(&mut reader, Key::Char('w'));
    assert_eq!(reader.session().text_area().w, 136.0, "the whole terminal but its margins");
    press(&mut reader, Key::Char('0'));
    assert_eq!((reader.session().text_area().w, reader.preferences().wide), (72.0, false));

    // Two pages on a huge terminal keep to the column's width.
    press(&mut reader, Key::Char('d')); // one -> two
    reader.resize(260, 40);
    let area = reader.session().text_area();
    assert_eq!(area.w, 2.0 * 72.0 + 3.0);
}

#[test]
fn links_are_followed_from_the_keyboard_and_with_the_mouse() {
    let mut reader = reader(60, 24);
    press(&mut reader, Key::Tab);
    let lines = screen(&mut reader);
    assert!(lines[23].contains("Enter follows the link"));
    press(&mut reader, Key::Enter);
    assert_eq!(reader.session().locator().chapter, 2, "at the note");
    press(&mut reader, Key::Backspace);
    assert_eq!(reader.session().locator(), Default::default(), "and back");

    // The same with a click on "[1]".
    let link = reader.links()[0];
    let (x, y) = reader.cell_of(link);
    reader.handle(Event::Mouse { kind: Mouse::Press, x: x as u16 + 1, y: y as u16 });
    reader.handle(Event::Mouse { kind: Mouse::Release, x: x as u16 + 1, y: y as u16 });
    assert_eq!(reader.session().locator().chapter, 2);

    // The note's own number has become the way back, link or no link
    // in the book.
    press(&mut reader, Key::Tab);
    press(&mut reader, Key::Enter);
    assert_eq!(reader.session().locator().chapter, 0);

    press(&mut reader, Key::Char(']'));
    press(&mut reader, Key::Tab);
    assert!(screen(&mut reader)[23].contains("No links on this page"));
}

#[test]
fn search_then_highlight_and_note() {
    let mut reader = reader(60, 24);
    press(&mut reader, Key::Char('/'));
    type_text(&mut reader, "remarkablx");
    press(&mut reader, Key::Backspace);
    assert!(screen(&mut reader)[23].starts_with(" Search: remarkabl"));
    type_text(&mut reader, "e word");
    press(&mut reader, Key::Enter);
    assert_eq!(reader.session().selected_text().as_deref(), Some("remarkable word"));
    assert!(screen(&mut reader)[23].starts_with(" /remarkable word"));
    let first = reader.session().selection();
    press(&mut reader, Key::Char('n'));
    assert_ne!(reader.session().selection(), first, "N goes to the next one while searching");
    assert_eq!(reader.session().locator().chapter, 0);

    // What was found is selected: H marks it, M writes on it.
    press(&mut reader, Key::Char('h'));
    assert_eq!(reader.session().annotations().len(), 1);
    press(&mut reader, Key::Char('m'));
    type_text(&mut reader, "Why remarkable?");
    press(&mut reader, Key::Enter);
    let annotation = reader.session().annotations().iter().next().unwrap().clone();
    assert_eq!((annotation.quote.as_str(), annotation.note.as_str()), ("remarkable word", "Why remarkable?"));
    let lines = screen(&mut reader);
    assert!(
        lines.iter().any(|line| line.contains(" Note "))
            && lines.iter().any(|line| line.contains("Why remarkable?"))
    );

    // Ctrl+C copies what is selected, and leaves only when nothing is.
    press(&mut reader, Key::Char('/'));
    type_text(&mut reader, "ends");
    press(&mut reader, Key::Enter);
    assert_eq!(press(&mut reader, Key::Ctrl('c')), Outcome::Redraw);
    assert_eq!(reader.take_clipboard().as_deref(), Some("ends"));
    press(&mut reader, Key::Esc);
    press(&mut reader, Key::Esc);
    assert_eq!(press(&mut reader, Key::Ctrl('c')), Outcome::Quit);

    press(&mut reader, Key::Char('/'));
    type_text(&mut reader, "zebra");
    press(&mut reader, Key::Enter);
    assert!(screen(&mut reader)[23].contains("\u{201c}zebra\u{201d} not found"));
}

#[test]
fn marks_are_exported_in_either_alphabet() {
    struct Exports(Rc<std::cell::RefCell<String>>);
    impl cogitata_annotations::Exporter for Exports {
        fn export(&self, text: &str) -> io::Result<std::path::PathBuf> {
            *self.0.borrow_mut() = text.to_owned();
            Ok("/b/Book - notes.md".into())
        }
    }
    let kept = Rc::new(std::cell::RefCell::new(String::new()));
    let mut reader = reader(80, 24);
    reader.set_exporter(Box::new(Exports(Rc::clone(&kept))));
    press(&mut reader, Key::Char('e'));
    assert!(screen(&mut reader)[23].contains("No highlights, notes or bookmarks"));
    press(&mut reader, Key::Char('/'));
    type_text(&mut reader, "remarkable word");
    press(&mut reader, Key::Enter);
    press(&mut reader, Key::Char('h'));
    // The key of E with the keyboard set to Russian.
    press(&mut reader, Key::Char('у'));
    assert!(screen(&mut reader)[23].contains("Exported to Book - notes.md"));
    let text = kept.borrow().clone();
    assert!(text.starts_with("# A Book\n") && text.contains("### Part One\n\n> remarkable word\n"), "{text}");
    assert!(!reader.counting(), "the pages are counted, not guessed");
    assert!(text.contains(&format!(" of {}\n", reader.session().book_pages().count)), "{text}");
}

#[test]
fn dragging_selects_and_a_click_at_the_side_turns_the_page() {
    let mut reader = reader(60, 24);
    let mouse = |reader: &mut Reader, kind, x, y| reader.handle(Event::Mouse { kind, x, y });
    mouse(&mut reader, Mouse::Press, 4, 3);
    mouse(&mut reader, Mouse::Drag, 15, 3);
    mouse(&mut reader, Mouse::Release, 15, 3);
    assert_eq!(reader.session().selected_text().as_deref(), Some("The opening"));
    press(&mut reader, Key::Char('h'));
    assert_eq!(reader.session().annotations().iter().next().unwrap().quote, "The opening");
    // The highlight is in focus; Esc lets go of it.
    press(&mut reader, Key::Esc);

    mouse(&mut reader, Mouse::Press, 55, 10);
    mouse(&mut reader, Mouse::Release, 55, 10);
    assert_eq!(reader.session().page_info().page, 1);
    mouse(&mut reader, Mouse::WheelUp, 30, 10);
    assert!(reader.session().page_info().page <= 1);
    // The progress line takes the reader where it is clicked.
    mouse(&mut reader, Mouse::Press, 58, 22);
    assert_eq!(reader.session().locator().chapter, 2);
}

#[test]
fn the_panel_lists_and_leads() {
    let mut reader = reader(60, 24);
    while reader.count_pages() {}
    let first_of_two = reader.session().book_page_at(0.34) + 1;
    press(&mut reader, Key::Char('b'));
    press(&mut reader, Key::Char('t'));
    let lines = screen(&mut reader);
    assert!(lines[0].starts_with(" Contents  Bookmarks  Highlights"));
    assert!(lines[2].starts_with("▌Part One") && lines[3].contains("Part Two"));
    // Each with the page it begins on.
    assert!(first_of_two > 1 && lines[3].contains(&format!(" {first_of_two}")), "{:?}", lines[3]);
    // Too narrow to stand beside the page: the page keeps its width.
    assert_eq!(reader.session().size().0, 60);

    press(&mut reader, Key::Down);
    press(&mut reader, Key::Enter);
    assert_eq!(reader.session().locator().chapter, 1);
    assert!(!screen(&mut reader)[0].contains("Contents"), "it lay over the page, and is closed");

    press(&mut reader, Key::Char('B'));
    let lines = screen(&mut reader);
    assert!(lines[2].contains("Part One The opening sentence"), "{:?}", lines[2]);
    press(&mut reader, Key::Delete);
    assert!(reader.session().annotations().is_empty());
    assert!(screen(&mut reader)[3].contains("No bookmarks yet."));
    press(&mut reader, Key::Tab);
    assert!(screen(&mut reader)[3].contains("No highlights yet."));
    press(&mut reader, Key::Esc);

    // On a wide terminal the panel stands beside the page and stays.
    reader.resize(120, 24);
    press(&mut reader, Key::Char('t'));
    assert_eq!(reader.session().size().0, 120 - 38);
    press(&mut reader, Key::End);
    press(&mut reader, Key::Enter);
    let lines = screen(&mut reader);
    assert_eq!(reader.session().locator().chapter, 2);
    assert!(lines[4].starts_with("▌Notes"), "{:?}", lines[4]);
    let page: String = lines[1].chars().skip(38).collect();
    assert!(page.contains("1 The note itself."), "{page:?}");
}

#[test]
fn help_opens_scrolls_and_closes() {
    let mut reader = reader(60, 24);
    press(&mut reader, Key::Char('?'));
    assert!(screen(&mut reader).iter().any(|line| line.contains("Keys and mouse")));
    press(&mut reader, Key::End);
    assert!(screen(&mut reader).iter().any(|line| line.contains("Quit")));
    press(&mut reader, Key::Esc);
    assert!(!screen(&mut reader).iter().any(|line| line.contains("Keys and mouse")));
}

/// A terminal that is a list of things to "type", and remembers what
/// was written to it.
struct Script {
    size: (u16, u16),
    input: VecDeque<Vec<u8>>,
    written: String,
    waits: Vec<Option<Duration>>,
}

impl Console for Script {
    fn size(&mut self) -> io::Result<(u16, u16)> {
        Ok(self.size)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.written.push_str(std::str::from_utf8(bytes).expect("the reader writes text"));
        Ok(())
    }

    fn read(&mut self, into: &mut Vec<u8>, wait: Option<Duration>) -> io::Result<Arrival> {
        // A quiet moment, in which pages are counted.
        if wait == Some(crate::COUNT_WAIT) {
            return Ok(Arrival::Nothing);
        }
        self.waits.push(wait);
        Ok(match self.input.pop_front() {
            Some(bytes) if bytes.is_empty() => Arrival::Nothing,
            Some(bytes) => {
                if let Some(size) = bytes.strip_prefix(b"resize:") {
                    self.size = (size[0].into(), size[1].into());
                    return Ok(Arrival::Nothing);
                }
                into.extend_from_slice(&bytes);
                Arrival::Data
            }
            None => Arrival::Closed,
        })
    }
}

#[test]
fn the_loop_draws_reads_and_leaves() {
    let mut reader = reader(60, 24);
    let input: [&[u8]; 8] = [b"\x1b[6~", b"\x1b", b"", b"resize:\x50\x1e", b"/Para", b"\r", b"\x03", b"q"];
    let mut console = Script {
        size: (60, 24),
        input: input.iter().map(|bytes| bytes.to_vec()).collect(),
        written: String::new(),
        waits: Vec::new(),
    };
    crate::run(&mut reader, &mut console, ColorDepth::True).unwrap();

    assert!(console.input.is_empty(), "everything was read before Q ended it");
    assert_eq!(reader.session().size(), (80, 30), "the new size was noticed");
    // A whole screen at first, and again when the size changed.
    assert_eq!(console.written.matches("\x1b[2J").count(), 2);
    assert!(console.written.contains("Part One"));
    assert!(!reader.counting(), "the pages were counted meanwhile");
    // What Ctrl+C copied went to the clipboard: the search found "Para",
    // and a selection takes whole words.
    assert!(console.written.contains("\x1b]52;c;UGFyYWdyYXBo\x1b\\"));
    // After a lone Esc the wait is short: is it a key, or a sequence's start?
    assert_eq!(console.waits[2], Some(crate::SEQUENCE_WAIT));
    assert_eq!(console.waits[0], Some(crate::SIZE_CHECK));

    // A terminal that reports its size is waited on without end.
    let mut console = Script {
        size: (60, 24),
        input: [b"\x1b[48;24;60;0;0t".to_vec(), b"j".to_vec()].into(),
        written: String::new(),
        waits: Vec::new(),
    };
    crate::run(&mut reader, &mut console, ColorDepth::Indexed).unwrap();
    assert_eq!(console.waits, [Some(crate::SIZE_CHECK), None, None]);
}

/// One chapter: a sentence, a table of three columns and three rows
/// (the last cell of the first row is long), a sentence.
struct TableBook(Metadata);

impl BookSource for TableBook {
    fn metadata(&self) -> &Metadata {
        &self.0
    }

    fn toc(&self) -> &[TocEntry] {
        &[]
    }

    fn chapter_count(&self) -> usize {
        1
    }

    fn chapter(&self, _: usize) -> Result<Chapter> {
        let cell = |row, column, header, content: &str| {
            let cell = cogitata_model::Cell { row, column, span: 1, header };
            let style = BlockStyle { cell: Some(cell), ..BlockStyle::default() };
            Block::Paragraph(Paragraph { style, inlines: vec![text(content)] })
        };
        let plain = |content: &str| {
            Block::Paragraph(Paragraph { inlines: vec![text(content)], ..Paragraph::default() })
        };
        let blocks = vec![
            plain("Before."),
            cell(0, 0, true, "Name"),
            cell(0, 1, true, "Born"),
            cell(0, 2, true, "Work"),
            cell(1, 0, false, "Descartes"),
            cell(1, 1, false, "1596"),
            cell(1, 2, false, "Meditations on First Philosophy and other works"),
            cell(2, 0, false, "Hume"),
            cell(2, 1, false, "1711"),
            cell(2, 2, false, "Treatise"),
            plain("After."),
        ];
        Ok(Chapter { blocks, links: Vec::new() })
    }

    fn chapter_weight(&self, _: usize) -> u64 {
        100
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        Err(BookError::NotFound(path.into()))
    }
}

#[test]
fn a_table_is_a_grid_of_box_characters() {
    let book = TableBook(Metadata { title: "Tables".into(), ..Metadata::default() });
    let session = Session::open(
        Box::new(Plain::new(Box::new(book))),
        Rc::new(CellMetrics),
        Reader::initial_settings(),
        (50, 16),
        None,
    );
    let mut reader = Reader::new(session, Preferences::default(), (50, 16));
    let screen = screen(&mut reader);
    let shown: Vec<&str> = screen[..13].iter().map(|row| row.trim_end()).collect();
    // The columns are as wide as their text where the page has the
    // room; the long cell takes what is left and wraps. Headings stand
    // in the middle of their cells.
    assert_eq!(
        shown,
        [
            "  Before.",
            "",
            "  ┌───────────┬──────┬─────────────────────────┐",
            "  │    Name   │ Born │           Work          │",
            "  ├───────────┼──────┼─────────────────────────┤",
            "  │ Descartes │ 1596 │ Meditations on First    │",
            "  │           │      │ Philosophy and other    │",
            "  │           │      │ works                   │",
            "  ├───────────┼──────┼─────────────────────────┤",
            "  │ Hume      │ 1711 │ Treatise                │",
            "  └───────────┴──────┴─────────────────────────┘",
            "",
            "  After.",
        ]
    );
}
