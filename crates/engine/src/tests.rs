use std::rc::Rc;

use cogitata_fonts::{FontKey, FontMetrics, GlyphBitmap, GlyphSource, VMetrics};
use cogitata_model::{
    Block, BlockStyle, BookError, BookSource, Chapter, Inline, LinkId, LinkTarget, Locator, Metadata,
    Paragraph, Position, Result, Target, TextRun, TextStyle, TocEntry,
};
use cogitata_render::Canvas;

use crate::{Activation, PageMode, Session, ViewSettings};

/// Fixed-width metrics and a solid block for every glyph.
struct BlockFont;

impl FontMetrics for BlockFont {
    fn v_metrics(&self, _: FontKey, px: f32) -> VMetrics {
        VMetrics { ascent: px * 0.8, descent: px * 0.2 }
    }
    fn advance(&self, _: FontKey, px: f32, _: char) -> f32 {
        px * 0.5
    }
    fn kerning(&self, _: FontKey, _: f32, _: char, _: char) -> f32 {
        0.0
    }
}

impl GlyphSource for BlockFont {
    fn glyph(&self, _: FontKey, _: f32, ch: char, _: u8) -> Option<Rc<GlyphBitmap>> {
        (!ch.is_whitespace()).then(|| {
            Rc::new(GlyphBitmap { left: 0, top: -4, width: 3, height: 4, coverage: vec![255; 12].into() })
        })
    }
}

/// Three chapters of twelve one-line paragraphs; chapter 1 is unreadable.
/// The first paragraph of chapter 0 is a link to anchor "p9" of chapter 2.
struct FakeBook {
    metadata: Metadata,
    toc: Vec<TocEntry>,
}

impl FakeBook {
    fn new() -> Self {
        let entry = |title: &str, chapter, anchor: Option<&str>| TocEntry {
            title: title.into(),
            target: Target { chapter, anchor: anchor.map(Into::into) },
            children: Vec::new(),
        };
        Self {
            metadata: Metadata { title: "Fake".into(), ..Metadata::default() },
            toc: vec![entry("Zero", 0, None), entry("Two", 2, None), entry("Two, later", 2, Some("p9"))],
        }
    }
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
        if index == 1 {
            return Err(BookError::Format("broken".into()));
        }
        let blocks = (0..12)
            .map(|i| {
                let link = (index == 0 && i == 0).then_some(LinkId(0));
                let run = TextRun { text: format!("c{index}p{i}"), style: TextStyle::default(), link };
                let inlines = vec![Inline::Anchor(format!("p{i}").into()), Inline::Text(run)];
                Block::Paragraph(Paragraph { style: BlockStyle::default(), inlines })
            })
            .collect();
        let links = vec![LinkTarget::Internal(Target { chapter: 2, anchor: Some("p9".into()) })];
        Ok(Chapter { blocks, links })
    }
    fn chapter_weight(&self, _: usize) -> u64 {
        100
    }
    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        Err(BookError::NotFound(path.into()))
    }
}

/// 10px font, 1.0 line height, no margins: a 200x50 view shows 5 lines.
fn settings() -> ViewSettings {
    ViewSettings {
        font_px: 10.0,
        line_height: 1.0,
        margin_x: 0.0,
        margin_top: 0.0,
        margin_bottom: 0.0,
        ..ViewSettings::default()
    }
}

pub(crate) fn open(start: Option<Locator>) -> Session {
    Session::open(Box::new(FakeBook::new()), Rc::new(BlockFont), settings(), (200, 50), start)
}

fn at(session: &Session) -> (usize, usize) {
    let info = session.page_info();
    (info.chapter, info.page)
}

#[test]
fn pages_turn_across_chapters() {
    let mut s = open(None);
    assert_eq!(s.page_info().page_count, 3);
    assert!(!s.prev_page(), "already at the start of the book");
    assert!(s.next_page() && s.next_page());
    assert_eq!(at(&s), (0, 2));
    // Next page crosses into the (broken) chapter 1, shown as a notice.
    assert!(s.next_page());
    assert_eq!((at(&s), s.page_info().page_count), ((1, 0), 1));
    assert!(s.next_page());
    assert_eq!(at(&s), (2, 0));
    // Going back lands on the last page of the previous chapter.
    assert!(s.prev_page() && s.prev_page());
    assert_eq!(at(&s), (0, 2));

    while s.next_page() {}
    assert_eq!(at(&s), (2, 2));
    assert!(s.prev_chapter());
    assert_eq!(at(&s), (2, 0));
    assert!(s.prev_chapter());
    assert_eq!(at(&s), (1, 0));
}

#[test]
fn progress_grows_monotonically() {
    let mut s = open(None);
    let mut last = s.page_info().progress;
    assert_eq!(last, 0.0);
    while s.next_page() {
        let now = s.page_info().progress;
        assert!(now > last, "{now} should exceed {last}");
        last = now;
    }
    assert!(last > 0.85 && last <= 1.0);
}

#[test]
fn links_navigate_and_back_returns() {
    let mut s = open(None);
    assert!(!s.can_go_back());
    assert_eq!(s.activate(150.0, 5.0), Activation::Nothing);
    assert!(s.link_at(5.0, 5.0).is_some());
    assert_eq!(s.activate(5.0, 5.0), Activation::Navigated);
    // Anchor p9 is on the second page (lines 5..9) of chapter 2.
    assert_eq!(at(&s), (2, 1));
    assert_eq!(s.current_toc_index(), Some(2));
    assert!(s.back());
    assert_eq!(at(&s), (0, 0));
    assert_eq!(s.current_toc_index(), Some(0));
    assert!(!s.back());

    // Contents entries work the same way; unknown chapters are refused.
    assert!(s.go_to(&Target { chapter: 2, anchor: None }));
    assert_eq!((at(&s), s.current_toc_index()), ((2, 0), Some(1)));
    assert!(!s.go_to(&Target { chapter: 9, anchor: None }));
    // Jumping to where we already are leaves no history entry.
    assert!(s.go_to(&Target { chapter: 2, anchor: None }));
    assert!(s.back() && !s.back());
}

#[test]
fn forward_returns_to_where_back_was_made_from() {
    let mut s = open(None);
    assert!(!s.can_go_forward() && !s.forward());
    assert!(s.go_to(&Target { chapter: 2, anchor: None }));
    assert!(s.go_to(&Target { chapter: 1, anchor: None }));
    // Back twice, forward twice: the same places the other way round.
    assert!(s.back() && at(&s) == (2, 0));
    assert!(s.back() && at(&s) == (0, 0));
    assert!(s.can_go_forward() && s.forward() && at(&s) == (2, 0));
    assert!(s.forward() && at(&s) == (1, 0));
    assert!(!s.forward() && s.can_go_back());
    // A new jump after going back leaves nothing to go forward to.
    assert!(s.back() && at(&s) == (2, 0));
    assert!(s.go_to(&Target { chapter: 0, anchor: None }));
    assert!(!s.can_go_forward() && !s.forward());
    assert!(s.back() && at(&s) == (2, 0));
}

#[test]
fn reading_position_survives_font_and_window_changes() {
    let mut s = open(None);
    s.next_page();
    let reading = s.locator();
    assert_eq!(reading.position.block, 5);

    s.set_font_px(25.0); // 2 lines per page
    assert_eq!(s.page_info().page_count, 6);
    assert_eq!(at(&s), (0, 2), "the page holding block 5 (blocks 4 and 5)");
    assert_eq!(s.locator(), reading, "zooming is not navigation");
    s.set_font_px(10.0);
    assert_eq!((at(&s), s.locator()), ((0, 1), reading), "zooming back returns to the same page");

    s.resize(200, 40); // 4 lines per page
    assert_eq!((at(&s), s.page_info().page_count), ((0, 1), 3));
    s.resize(200, 50);
    assert_eq!((at(&s), s.locator()), ((0, 1), reading));

    // Turning a page while zoomed does move the reading position.
    s.set_font_px(25.0);
    s.next_page();
    assert_eq!(s.locator().position.block, 6);
    s.set_font_px(10.0);

    // A saved locator reopens the book at the same place.
    let reopened = open(Some(reading));
    assert_eq!(at(&reopened), (0, 1));
    // A locator from another edition of the book is clamped, not fatal.
    let clamped = open(Some(Locator::chapter_start(99)));
    assert_eq!(at(&clamped), (2, 0));
}

#[test]
fn paints_text_onto_the_background() {
    let mut s = open(None);
    let mut pixels = vec![0u32; 200 * 50];
    let mut canvas = Canvas::new(&mut pixels, 200, 50).unwrap();
    s.paint(&mut canvas);
    let theme = s.settings().theme;
    let count = |color: cogitata_render::Color| pixels.iter().filter(|&&p| p == color.to_pixel()).count();
    // First line is a link (4 glyphs of 12 pixels), the other four lines
    // are plain text.
    assert_eq!(count(theme.link), 4 * 12);
    assert_eq!(count(theme.text), 4 * 4 * 12);
    assert_eq!(count(theme.background), 200 * 50 - 5 * 4 * 12);
}

#[test]
fn selects_highlights_and_annotates_text() {
    use cogitata_annotations::HighlightColor;
    let mut s = open(None);
    // Lines are 10px tall, characters 5px wide; line 2 reads "c0p1".
    s.begin_selection(5.0, 15.0);
    assert_eq!(s.selection(), None, "a click without a drag selects nothing");
    assert!(s.extend_selection(15.0, 15.0));
    assert!(!s.extend_selection(16.0, 15.0), "same character boundary: no repaint needed");
    assert_eq!(s.selected_text().as_deref(), Some("c0p1"), "widened to the whole word");
    // Dragging backwards past the start works too.
    s.extend_selection(0.0, 15.0);
    assert_eq!(s.selected_text().as_deref(), Some("c0p1"));
    s.extend_selection(12.0, 25.0);
    assert_eq!(s.selected_text().as_deref(), Some("c0p1\nc0p2"));

    let id = s.highlight_selection(HighlightColor::Green).unwrap().unwrap();
    assert_eq!(s.selection(), None, "highlighting consumes the selection");
    assert_eq!(s.highlight_selection(HighlightColor::Green).unwrap(), None);
    let found = s.annotation_at(12.0, 25.0).expect("highlight under the pointer");
    assert_eq!((found.id, found.quote.as_str(), found.chapter), (id, "c0p1\nc0p2", 0));
    assert!(s.annotation_at(2.0, 5.0).is_none(), "the line above the highlight");
    assert!(s.annotation_at(150.0, 15.0).is_none(), "right of the text");

    // Painting shows the highlight, and a margin bar once it has a note.
    let theme = s.settings().theme;
    let paint_count = |s: &mut Session, color: cogitata_render::Color| {
        let mut pixels = vec![0u32; 200 * 50];
        s.paint(&mut Canvas::new(&mut pixels, 200, 50).unwrap());
        pixels.iter().filter(|&&p| p == color.to_pixel()).count()
    };
    let green = theme.highlights[HighlightColor::Green.index()];
    // Two whole 20px words on lines 2 and 3, 10px tall, minus glyph pixels.
    assert_eq!(paint_count(&mut s, green), (20 + 20) * 10 - 8 * 12);
    assert!(s.set_highlight_color(id, HighlightColor::Pink).unwrap());
    assert_eq!(paint_count(&mut s, green), 0);
    assert!(s.set_note(id, "remember this").unwrap());
    assert!(s.annotations().get(id).unwrap().has_note());

    // The annotation is a navigation target, with history.
    while s.next_page() {}
    assert!(s.go_to_annotation(id));
    assert_eq!(at(&s), (0, 0));
    assert!(s.back());
    assert_eq!(at(&s), (2, 2));

    assert!(s.remove_annotation(id).unwrap());
    assert!(s.annotations().is_empty());
    assert!(!s.go_to_annotation(id));
}

#[test]
fn a_selection_stays_while_the_text_moves() {
    let mut s = open(None);
    s.begin_selection(0.0, 5.0);
    s.extend_selection(20.0, 5.0);
    let selected = s.selection();
    assert_eq!(s.selected_text().as_deref(), Some("c0p0"));
    // Pages turned, lines scrolled: it is what it was.
    assert!(s.next_page() && s.scroll_lines(2) && s.scroll_lines(-1));
    assert_eq!(s.selection(), selected);
    // It is of its chapter: not there in another, there again on return.
    while at(&s).0 == 0 {
        s.next_page();
    }
    assert_eq!((s.selection(), s.selected_text()), (None, None));
    assert!(s.prev_page());
    assert_eq!((at(&s).0, s.selection()), (0, selected));
    // Another selection takes its place; so does clearing it.
    s.begin_selection(0.0, 15.0);
    s.extend_selection(20.0, 15.0);
    assert_ne!(s.selection(), selected);
    s.clear_selection();
    assert_eq!(s.selection(), None);
    // A jump (the contents, a link, a search) is to something else.
    s.begin_selection(0.0, 5.0);
    s.extend_selection(20.0, 5.0);
    s.restore(Locator::default());
    assert_eq!(s.selection(), None);
}

/// A 400px-wide view fits two 185px pages and a 30px gutter; the left
/// page starts at x = 0 and the right one at x = 215.
fn open_spread(start: Option<Locator>) -> Session {
    let settings = ViewSettings { pages: PageMode::Two, ..settings() };
    Session::open(Box::new(FakeBook::new()), Rc::new(BlockFont), settings, (400, 50), start)
}

#[test]
fn a_spread_turns_two_pages_at_a_time() {
    let mut s = open_spread(None);
    let info = s.page_info();
    assert_eq!((s.pages_shown(), info.page, info.page_count, info.shown), (2, 0, 3, 2));
    // The third page of the chapter is alone on its spread.
    assert!(s.next_page());
    assert_eq!((at(&s), s.page_info().shown), ((0, 2), 1));
    assert!(s.next_page());
    assert_eq!(at(&s), (1, 0));
    // Backwards: the previous chapter opens on its last spread.
    assert!(s.prev_page());
    assert_eq!(at(&s), (0, 2));
    assert!(s.prev_page());
    assert_eq!(at(&s), (0, 0));
    assert!(!s.prev_page());
}

#[test]
fn a_spread_starts_on_an_even_page_and_keeps_the_position() {
    // Paragraph 7 is on the second page, the right half of the first spread.
    let seventh = Locator { chapter: 0, position: Position { block: 7, inline: 1, byte: 0 } };
    let mut s = open_spread(Some(seventh));
    assert_eq!((at(&s), s.locator()), ((0, 0), seventh));
    // Back to one page: that page is the one holding the position.
    s.set_settings(settings());
    assert_eq!((s.pages_shown(), at(&s), s.locator()), (1, (0, 1), seventh));
    assert!(s.go_to_page(2) && !s.go_to_page(3));
    s.set_settings(ViewSettings { pages: PageMode::Two, ..settings() });
    assert_eq!(at(&s), (0, 2));
}

#[test]
fn a_narrow_view_shows_one_page_even_if_two_were_asked_for() {
    let mut s = open_spread(None);
    s.resize(200, 50);
    assert_eq!((s.pages_shown(), s.page_info().shown), (1, 1));
    assert!(s.next_page());
    assert_eq!(at(&s), (0, 1));
}

#[test]
fn both_pages_of_a_spread_take_clicks_and_selections() {
    let mut s = open_spread(None);
    // The same spot on the right page is plain text; on the left, the link.
    assert_eq!(s.activate(217.0, 2.0), Activation::Nothing);
    assert!(s.link_at(2.0, 2.0).is_some() && s.link_at(217.0, 2.0).is_none());
    // A selection can run from the left page onto the right one.
    s.begin_selection(0.0, 2.0);
    assert!(s.extend_selection(230.0, 2.0));
    let text = s.selected_text().unwrap();
    assert!(text.starts_with("c0p0") && text.contains("c0p4") && text.ends_with("c0p5"), "{text:?}");
    assert_eq!(s.activate(2.0, 2.0), Activation::Navigated);
}

#[test]
fn automatic_mode_follows_the_width_and_fills_the_view() {
    // 10px font: two pages need 2 x 200px and a 30px gutter.
    let mut s = Session::open(Box::new(FakeBook::new()), Rc::new(BlockFont), settings(), (429, 50), None);
    assert_eq!((s.pages_shown(), s.text_area().w), (1, 429.0));
    s.resize(430, 50);
    assert_eq!((s.pages_shown(), s.text_area().w), (2, 430.0));
    // On a very wide view the pages keep growing instead of leaving margins.
    s.resize(2000, 50);
    assert_eq!((s.pages_shown(), s.text_area().w), (2, 2000.0));
    // One page by name is a centred column of limited width.
    s.set_settings(ViewSettings { pages: PageMode::One, ..settings() });
    let area = s.text_area();
    assert_eq!((s.pages_shown(), area.x, area.w), (1, 820.0, 360.0));
}

#[test]
fn bookmarks_mark_the_page_in_view() {
    let mut s = open(None);
    assert!(s.next_page());
    assert_eq!(s.bookmark_in_view(), None);
    assert!(s.toggle_bookmark().unwrap());
    let id = s.bookmark_in_view().expect("the page is bookmarked");
    let bookmark = s.annotations().get(id).unwrap().clone();
    assert!(bookmark.is_bookmark());
    assert_eq!(bookmark.quote, "c0p5 c0p6 c0p7 c0p8 c0p9", "labelled with the words of the page");
    // Other pages are not marked, and the bookmark is a place to return to.
    assert!(s.next_page());
    assert_eq!(s.bookmark_in_view(), None);
    assert!(s.go_to_annotation(id));
    assert_eq!((at(&s), s.bookmark_in_view()), ((0, 1), Some(id)));
    // On a spread, a bookmark on either page counts.
    s.set_settings(ViewSettings { pages: PageMode::Two, ..settings() });
    s.resize(400, 50);
    assert_eq!((at(&s), s.bookmark_in_view()), ((0, 0), Some(id)));
    // Toggling again removes it; a bookmark is never a highlight.
    assert!(s.annotation_at(2.0, 2.0).is_none());
    assert!(!s.toggle_bookmark().unwrap());
    assert!(s.annotations().is_empty());
}

/// The paragraph at the top of the page in view.
fn top(session: &Session) -> u32 {
    session.locator().position.block
}

#[test]
fn scrolls_by_lines_and_pages_follow_from_there() {
    // Five one-line paragraphs per page, twelve in the chapter.
    let mut s = open(None);
    assert!(s.scroll_lines(1));
    assert_eq!((at(&s), top(&s)), ((0, 1), 1), "a short page 0 is left above");
    assert!(s.scroll_lines(3));
    assert_eq!(top(&s), 4);
    assert!(s.scroll_lines(-1));
    assert_eq!(top(&s), 3);
    // Page turns continue from the scrolled position...
    assert!(s.next_page());
    assert_eq!(top(&s), 8);
    assert!(s.scroll_lines(-2));
    assert_eq!(top(&s), 6);
    // ...and the first page back returns to the chapter's own pages,
    // showing the one with the text just above.
    assert!(s.prev_page());
    assert_eq!((at(&s), top(&s)), ((0, 1), 5));
    assert!(s.prev_page());
    assert_eq!((at(&s), top(&s)), ((0, 0), 0));
}

#[test]
fn a_page_turned_after_scrolling_turns_back_to_the_same_text() {
    // Five one-line paragraphs per page, twelve in the chapter.
    let mut s = open(None);
    assert!(s.scroll_lines(1));
    assert_eq!(top(&s), 1);
    // On a page and back: the line scrolled to is at the top again,
    // not the start of one of the chapter's own pages.
    assert!(s.next_page());
    assert_eq!(top(&s), 6);
    assert!(s.prev_page());
    assert_eq!(top(&s), 1);
    // The same over two pages.
    assert!(s.next_page() && s.next_page());
    assert_eq!(top(&s), 11);
    assert!(s.prev_page() && s.prev_page());
    assert_eq!(top(&s), 1);
    // Back from the scrolled line itself there is only what was left
    // above it: the chapter's own first page.
    assert!(s.prev_page());
    assert_eq!((at(&s), top(&s)), ((0, 0), 0));
    assert!(s.next_page());
    assert_eq!(top(&s), 5, "and its own pages go on from there");
}

#[test]
fn a_chapter_scrolls_out_of_view_before_the_next_one_begins() {
    // Five lines of 10 pixels in view.
    let mut s = open(Some(Locator { chapter: 2, ..Locator::default() }));
    assert!(s.prev_page() && s.prev_page());
    assert_eq!((at(&s), top(&s)), ((0, 2), 10), "the last page of chapter 0: two lines");
    let lines = |s: &mut Session| {
        let mut pixels = vec![0u32; 200 * 50];
        s.paint(&mut Canvas::new(&mut pixels, 200, 50).unwrap());
        let inked = |row: usize| pixels[row * 200..(row + 1) * 200].iter().any(|p| *p != pixels[0]);
        (0..5).filter(|line| (line * 10..line * 10 + 10).any(inked)).count()
    };
    assert_eq!(lines(&mut s), 2);
    // A line on: the chapter's last line is at the top, and nothing of
    // the next chapter under it - the page empties first.
    assert!(s.scroll_lines(1));
    assert_eq!((at(&s).0, top(&s), lines(&mut s)), (0, 11, 1));
    // Another: the next chapter (a notice of three lines) has the page.
    assert!(s.scroll_lines(1));
    assert_eq!((at(&s), lines(&mut s)), ((1, 0), 3));
    assert!(s.scroll_lines(2));
    assert_eq!((at(&s).0, lines(&mut s)), (1, 1), "its last line on top");
    assert!(s.scroll_lines(1));
    assert_eq!((at(&s), top(&s), lines(&mut s)), ((2, 0), 0, 5));
    // And back the same way, line by line.
    assert!(s.scroll_lines(-1));
    assert_eq!((at(&s).0, lines(&mut s)), (1, 1));
    assert!(s.scroll_lines(-2));
    assert_eq!((at(&s), lines(&mut s)), ((1, 0), 3));
    assert!(s.scroll_lines(-1));
    assert_eq!((at(&s).0, top(&s), lines(&mut s)), (0, 11, 1));
    assert!(s.scroll_lines(-1));
    assert_eq!((top(&s), lines(&mut s)), (10, 2));
    assert!(s.scroll_lines(-3));
    assert_eq!((top(&s), lines(&mut s)), (7, 5), "a full page again");
}

#[test]
fn line_scrolling_crosses_chapters_and_stops_at_the_ends() {
    let mut s = open(None);
    assert!(!s.scroll_lines(-1), "the start of the book");
    assert!(s.scroll_lines(10), "more lines than the page has: its last line comes to the top");
    assert_eq!(top(&s), 4);
    while at(&s).0 == 0 {
        assert!(s.scroll_lines(2));
    }
    assert_eq!(at(&s), (1, 0), "from the last line, on to the next chapter");
    assert!(s.scroll_lines(-1));
    assert_eq!((at(&s).0, top(&s)), (0, 11), "and back: the last line of the one before is on top");
    while s.scroll_lines(3) {}
    assert_eq!(at(&s).0, 2, "the end of the book");
}

/// The paragraphs at the top of the pages in view, left to right.
fn tops(session: &Session) -> Vec<u32> {
    session.pages_in_view().map(|(_, page)| page.start.block).collect()
}

#[test]
fn two_pages_in_view_scroll_by_lines_as_one_column() {
    // Five one-line paragraphs to a page, twelve in a chapter.
    let mut s = open_spread(None);
    assert_eq!(tops(&s), [0, 5]);
    // A line on: the left page begins with it, and the right one with
    // what follows the left.
    assert!(s.scroll_lines(1));
    assert_eq!(tops(&s), [1, 6]);
    // Pages turn from there by two, and back to the same.
    assert!(s.next_page());
    assert_eq!(tops(&s), [11]);
    assert!(s.prev_page());
    assert_eq!(tops(&s), [1, 6]);
    assert!(s.scroll_lines(3));
    assert_eq!(tops(&s), [4, 9]);
    assert!(s.scroll_lines(-2));
    assert_eq!(tops(&s), [2, 7]);
    assert!(s.scroll_lines(-2));
    assert_eq!(tops(&s), [0, 5]);
    assert!(!s.scroll_lines(-1), "the start of the book");
    // To the end of the chapter: its last lines are on the left page
    // with nothing on the right, and then the next chapter begins.
    while top(&s) < 11 {
        assert!(s.scroll_lines(1));
    }
    assert_eq!((at(&s).0, tops(&s)), (0, vec![11]));
    assert!(s.scroll_lines(1));
    assert_eq!(at(&s), (1, 0));
    // And back over the chapter's start: the last line of the one
    // before is at the top of the left page.
    assert!(s.scroll_lines(-1));
    assert_eq!((at(&s).0, tops(&s)), (0, vec![11]));
    assert!(s.scroll_lines(-4));
    assert_eq!(tops(&s), [7]);
    assert!(s.scroll_lines(-4));
    assert_eq!(tops(&s), [3, 8]);
}

#[test]
fn the_marker_of_a_note_leads_back_to_where_the_link_was() {
    let mut s = open(None);
    assert!(s.next_page());
    assert!(s.prev_page());
    // The link on the first line goes to "p9" of chapter 2, the fifth
    // line of its second page. Nothing there is a link to begin with.
    assert_eq!(s.activate(2.0, 2.0), Activation::Navigated);
    assert_eq!(at(&s), (2, 1));
    assert!(s.link_at(2.0, 45.0).is_some(), "the short text at the anchor has become a link");
    assert!(s.link_at(2.0, 35.0).is_none(), "its neighbours have not");
    assert_eq!(s.activate(2.0, 45.0), Activation::Navigated);
    assert_eq!(at(&s), (0, 0), "back at the page the link was on");
    // The round trip is in the history like any other jump.
    assert!(s.back());
    assert_eq!(at(&s), (2, 1));
    // Arriving by other means (the contents) adds no link.
    let mut s = open(None);
    assert!(s.go_to(&Target { chapter: 2, anchor: Some("p9".into()) }));
    assert!(s.link_at(2.0, 45.0).is_none());
}

#[test]
fn returning_shows_the_page_as_it_was_and_points_at_the_reference() {
    let mut s = open(None);
    // Scroll two lines: the link's line is gone, the page starts at "c0p2".
    assert!(s.scroll_lines(2));
    assert!(s.next_page() && s.scroll_lines(-1));
    assert_eq!(top(&s), 6);
    let here = s.locator();
    // Leave for another chapter and come back: the page must begin with
    // the same line although the chapter's own pages break elsewhere.
    assert!(s.go_to(&Target { chapter: 2, anchor: None }));
    assert!(s.back());
    assert_eq!((s.locator(), top(&s)), (here, 6));
    assert!(s.next_page());
    assert_eq!(top(&s), 11, "and reading goes on from there");

    // Following the link and returning by the note's marker selects the
    // link's text, so that it is found at once.
    let mut s = open(None);
    assert_eq!(s.activate(2.0, 2.0), Activation::Navigated);
    assert_eq!(s.selected_text(), None);
    assert_eq!(s.activate(2.0, 45.0), Activation::Navigated);
    assert_eq!((at(&s), s.selected_text().as_deref()), ((0, 0), Some("c0p0")));
}

#[test]
fn finds_text_through_the_book_and_round_its_end() {
    let mut session = open(None);
    // Chapter 0 has "c0p3"; whatever the case it is typed in.
    assert!(session.find("C0P3", true));
    assert_eq!(session.selected_text().as_deref(), Some("c0p3"));
    assert_eq!(session.locator().chapter, 0);
    // "p1" is in c0p1, c0p10, c0p11 - and found again from each on.
    let mut found = Vec::new();
    session.restore(Locator::chapter_start(0));
    for _ in 0..4 {
        assert!(session.find("p1", true));
        let (start, _) = session.selection().unwrap();
        found.push((session.locator().chapter, start.block));
    }
    // After chapter 0's three, on past the unreadable chapter into the last.
    assert_eq!(found, [(0, 1), (0, 10), (0, 11), (2, 1)]);
    // Back again: the last of chapter 0.
    assert!(session.find("p1", false));
    assert_eq!((session.locator().chapter, session.selection().unwrap().0.block), (0, 11));
    // From the last chapter the search goes round to the first.
    assert!(session.find("c2p11", true) && session.find("c0p0", true));
    assert_eq!(session.locator().chapter, 0);
    assert!(session.back(), "a find in another chapter can be returned from");
    assert!(!session.find("nowhere", true) && !session.find("  ", true));
}

#[test]
fn every_place_of_some_words_can_be_listed_and_gone_to() {
    let mut session = open(None);
    let all: Vec<_> = (0..3).flat_map(|chapter| session.find_all(chapter, " P1 ", 100)).collect();
    // p1, p10 and p11 of the first chapter and of the last; the one
    // between cannot be read.
    let contexts: Vec<&str> = all.iter().map(|found| found.context.as_str()).collect();
    assert_eq!(contexts, ["c0p1", "c0p10", "c0p11", "c2p1", "c2p10", "c2p11"]);
    assert!(session.go_to_found(&all[4]) && session.is_at(&all[4]));
    assert_eq!((session.locator(), session.selected_text().as_deref()), (all[4].start, Some("c2p10")));
    // The search goes on from there, and "back" returns.
    assert!(session.find("p1", true));
    assert!(session.is_at(&all[5]) && !session.is_at(&all[4]));
    assert!(session.back());
    assert_eq!(session.locator().chapter, 0);
    assert_eq!(session.find_all(2, "p1", 2).len(), 2, "no more than asked for");
    assert!(session.find_all(0, " ", 9).is_empty());
}

#[test]
fn finds_phrases_whatever_looks_their_words_have() {
    /// One paragraph: "Some *Bold* wo|rds" (cut inside a word, with an
    /// anchor between), a line break, "on. Bold", a picture, "end".
    struct Styled(FakeBook);
    impl BookSource for Styled {
        fn metadata(&self) -> &Metadata {
            self.0.metadata()
        }
        fn toc(&self) -> &[TocEntry] {
            self.0.toc()
        }
        fn chapter_count(&self) -> usize {
            1
        }
        fn chapter(&self, _: usize) -> Result<Chapter> {
            let run = |text: &str, bold| {
                let style = TextStyle { bold, ..TextStyle::default() };
                Inline::Text(TextRun { text: text.into(), style, link: None })
            };
            let picture = Inline::Image(cogitata_model::ImageRef { src: "x".into(), link: None });
            let inlines = vec![
                run("Some ", false),
                run("Bold", true),
                run(" wo", false),
                Inline::Anchor("here".into()),
                run("rds", true),
                Inline::LineBreak,
                run("on. Bold", false),
                picture,
                run("end", false),
            ];
            let blocks = vec![Block::Paragraph(Paragraph { style: BlockStyle::default(), inlines })];
            Ok(Chapter { blocks, links: Vec::new() })
        }
        fn chapter_weight(&self, _: usize) -> u64 {
            1
        }
        fn resource(&self, path: &str) -> Result<Vec<u8>> {
            self.0.resource(path)
        }
    }
    let open =
        || Session::open(Box::new(Styled(FakeBook::new())), Rc::new(BlockFont), settings(), (400, 50), None);
    for (query, selected) in [
        ("some bold words", "Some Bold words"),
        ("bold wor", "Bold words"),
        ("words on.", "words\non."),
        ("bold", "Bold"),
    ] {
        let mut session = open();
        assert!(session.find(query, true), "{query}");
        assert_eq!(session.selected_text().as_deref(), Some(selected), "{query}");
    }
    // What is found begins and ends in the runs that hold its letters.
    let mut session = open();
    assert!(session.find("bold", true));
    let place = |inline, byte| Position { block: 0, inline, byte };
    assert_eq!(session.selection(), Some((place(1, 0), place(1, 4))));
    // Onwards to the second, and back to the first.
    assert!(session.find("bold", true));
    assert_eq!(session.selection(), Some((place(6, 4), place(6, 8))));
    assert!(session.find("bold", false));
    assert_eq!(session.selection(), Some((place(1, 0), place(1, 4))));
    assert!(!session.find("boldend", true), "not across a picture");
}

#[test]
fn goes_to_a_share_of_the_book() {
    let mut session = open(None);
    assert_eq!((session.chapter_fraction(0), session.chapter_fraction(2)), (0.0, 2.0 / 3.0));
    assert!(session.go_to_fraction(0.7));
    assert_eq!(session.locator().chapter, 2);
    assert!((session.page_info().progress - 0.7).abs() < 0.1);
    assert!(session.go_to_fraction(0.0));
    assert_eq!((session.locator().chapter, session.page_info().page), (0, 0));
    assert!(session.back() && session.locator().chapter == 2, "and returned from");
    assert!(session.go_to_fraction(1.0));
    assert_eq!(session.locator().chapter, 2);
}

#[test]
fn a_selection_goes_on_while_the_text_moves_under_it() {
    // Five lines a page, twelve one-line paragraphs in the chapter:
    // "c0p0" ... "c0p11". A drag from the first line...
    let mut s = open(None);
    s.begin_selection(0.0, 5.0);
    s.extend_selection(20.0, 45.0);
    assert_eq!(s.selected_text().as_deref(), Some("c0p0\nc0p1\nc0p2\nc0p3\nc0p4"));
    // ...held at the bottom edge while the text moves up a line at a
    // time: what was selected stays so, and the line that came into
    // view under the pointer is taken in.
    for line in 5..=7 {
        assert!(s.scroll_selecting(true));
        assert!(s.extend_selection(20.0, 45.0));
        let text = s.selected_text().unwrap();
        assert!(text.starts_with("c0p0\n") && text.ends_with(&format!("c0p{line}")), "{text}");
        assert_eq!(text.lines().count(), line + 1);
    }
    assert_eq!(at(&s).0, 0);
    // To the end of the chapter and no further: a selection is of one
    // chapter.
    let mut steps = 0;
    while s.scroll_selecting(true) {
        steps += 1;
        assert!(steps < 20);
    }
    s.extend_selection(20.0, 45.0);
    assert_eq!(s.selected_text().unwrap().lines().count(), 12, "the whole chapter");
    assert_eq!(at(&s).0, 0, "still in it");
    // Back up, the pointer at the top: the selection shrinks again, to
    // where it began and then no further (the chapter's start).
    let mut steps = 0;
    while s.scroll_selecting(false) {
        steps += 1;
        assert!(steps < 20);
    }
    assert_eq!(top(&s), 0);
    s.extend_selection(20.0, 5.0);
    assert_eq!(s.selected_text().as_deref(), Some("c0p0"));
    // It can be highlighted as any selection.
    s.extend_selection(20.0, 45.0);
    s.scroll_selecting(true);
    s.extend_selection(20.0, 45.0);
    assert!(s.highlight_selection(cogitata_annotations::HighlightColor::Green).unwrap().is_some());
    // With nothing selected there is nothing to keep, and nothing moves.
    assert!(!s.scroll_selecting(true));
}

#[test]
fn a_selection_drawn_out_past_the_text_takes_the_whole_line() {
    // The chapter's last page has two lines, "c0p10" and "c0p11", and
    // room below them.
    let mut s = open(None);
    s.next_page();
    s.next_page();
    assert_eq!(top(&s), 10);
    // From the middle of the first, to below the second at its very
    // left: all of the second, not none of it.
    s.begin_selection(12.0, 5.0);
    s.extend_selection(1.0, 45.0);
    assert_eq!(s.selected_text().as_deref(), Some("c0p10\nc0p11"));
    // Within the lines, the point counts as it is.
    s.extend_selection(1.0, 15.0);
    assert_eq!(s.selected_text().as_deref(), Some("c0p10"));
}

#[test]
fn a_selection_goes_on_across_the_pages_of_a_spread() {
    // Two pages side by side: the text moves by lines, as with one.
    let mut s = open_spread(None);
    s.begin_selection(0.0, 5.0);
    s.extend_selection(20.0, 45.0);
    assert_eq!(s.selected_text().unwrap().lines().count(), 5);
    assert!(s.scroll_selecting(true) && s.scroll_selecting(true));
    assert_eq!(tops(&s), [2, 7]);
    assert!(s.selection().is_some(), "the selection has come with it");
    s.extend_selection(20.0, 45.0);
    assert_eq!(s.selected_text().unwrap().lines().count(), 7, "to the bottom of the left page");
    // The end of the chapter is in view: there it stops.
    assert!(!s.scroll_selecting(true));
}

#[test]
fn pages_are_numbered_through_the_whole_book() {
    let mut s = open(None);
    // Three chapters of one weight: 3 pages, 1 (a notice), 3. At first
    // only the one in view is counted, the others are estimated.
    let pages = s.book_pages();
    assert_eq!((pages.first, pages.last, pages.count, pages.exact), (0, 0, 9, false));
    assert!(s.count_pages() && s.count_pages() && !s.count_pages());
    let pages = s.book_pages();
    assert_eq!((pages.first, pages.count, pages.exact), (0, 7, true));
    // Turning the pages counts them up one by one.
    for expected in 1..7 {
        assert!(s.next_page());
        assert_eq!(s.book_pages().first, expected);
    }
    // A page is gone to by its number, and "back" returns.
    assert!(s.go_to_book_page(2));
    assert_eq!((at(&s), s.book_pages().first), ((0, 2), 2));
    assert!(!s.go_to_book_page(7) && s.back());
    assert_eq!(s.book_pages().first, 6);
    // A line scrolled to is on the page it was on.
    s.go_to_book_page(0);
    s.scroll_lines(1);
    assert_eq!(s.book_pages().first, 0);
    assert!(s.go_to_book_page(1));
    assert_eq!((at(&s), s.book_pages().first), ((0, 1), 1));
    let place = s.locator();
    assert_eq!((s.book_page_of(&place), s.book_page_at(0.0), s.book_page_at(1.0)), (1, 0, 6));
    // Another size of the view: they are to be counted again.
    s.resize(200, 1000);
    assert!(!s.pages_counted());
    assert!(s.go_to_book_page(2) && !s.go_to_book_page(3));
    // The same as typed by a reader, and a share of the book.
    assert!(s.go_to_typed(" 2 ").is_ok() && s.book_pages().first == 1);
    assert!(s.go_to_typed("0,0 %").is_ok() && s.book_pages().first == 0);
    for wrong in ["0", "4", "101%", "-1%", "NaN%", "%", "two"] {
        assert_eq!(s.go_to_typed(wrong), Err(crate::NoSuchPlace { pages: 3 }), "{wrong}");
    }
    assert_eq!(s.book_pages().first, 0, "still where it was");
    assert_eq!(s.book_pages().count, 3);
}

#[test]
fn an_entry_of_the_contents_has_the_page_its_anchor_is_on() {
    let mut s = open(None);
    while s.count_pages() {}
    let mut entries = Vec::new();
    TocEntry::walk(s.toc(), &mut |_, entry| entries.push(entry.target.clone()));
    for (index, target) in entries.iter().enumerate() {
        let said = s.book_page_of_entry(index, target);
        s.go_to(target);
        assert_eq!(s.book_pages().first, said, "{target:?}");
    }
}

/// Books of fixed pages: how the pages and the session keep to one
/// place, and what a quiet moment is used for.
#[cfg(feature = "fixed-pages")]
mod fixed_pages {
    use std::cell::Cell;
    use std::rc::Rc;

    use cogitata_annotations::HighlightColor;
    use cogitata_model::{
        BookError, BookSource, Chapter, Locator, Metadata, PageRun, PageSource, Result, TocEntry,
    };
    use cogitata_render::Theme;

    use super::{settings, BlockFont};
    use crate::{Ahead, Arrangement, Limits, PageMode, PageView, Paged, Results, Session, Stretch, Zoom};

    /// Nine blank pages of 400 x 600 points with a line of text each;
    /// each is a chapter of its own. It counts how often a page is drawn.
    struct Sheets {
        metadata: Metadata,
        drawn: Rc<Cell<usize>>,
    }

    impl BookSource for Sheets {
        fn metadata(&self) -> &Metadata {
            &self.metadata
        }
        fn toc(&self) -> &[TocEntry] {
            &[]
        }
        fn chapter_count(&self) -> usize {
            9
        }
        fn chapter(&self, _: usize) -> Result<Chapter> {
            Ok(Chapter::default())
        }
        fn chapter_weight(&self, _: usize) -> u64 {
            1
        }
        fn resource(&self, path: &str) -> Result<Vec<u8>> {
            Err(BookError::NotFound(path.to_owned()))
        }
        fn pages(&self) -> Option<&dyn PageSource> {
            Some(self)
        }
    }

    impl PageSource for Sheets {
        fn page_count(&self) -> usize {
            9
        }
        fn page_size(&self, _: usize) -> Option<(f32, f32)> {
            Some((400.0, 600.0))
        }
        fn draw_page(&self, _: usize, width: u32, height: u32) -> Option<Vec<u8>> {
            self.drawn.set(self.drawn.get() + 1);
            Some(vec![255; (width * height * 3) as usize])
        }
        fn page_text(&self, page: usize) -> Vec<PageRun> {
            let text = format!("words of page {}", page + 1);
            vec![PageRun { x: 50.0, y: 100.0, width: 150.0, height: 20.0, text, offsets: Vec::new() }]
        }
        fn locator(&self, page: usize) -> Locator {
            Locator::chapter_start(page)
        }
        fn page_at(&self, locator: &Locator) -> usize {
            locator.chapter
        }
    }

    /// The book in a session, with its pages one at a time in a view of
    /// 400 x 600; and the count of pages drawn.
    fn open(start: Option<Locator>) -> (Session, Paged, Rc<Cell<usize>>) {
        let drawn = Rc::new(Cell::new(0));
        let book = Sheets { metadata: Metadata::default(), drawn: Rc::clone(&drawn) };
        let session = Session::open(Box::new(book), Rc::new(BlockFont), settings(), (400, 600), start);
        let arrangement = Arrangement { zoom: Zoom::FitPage, mode: PageMode::One, trim: false, cover: false };
        let source = session.book().pages().unwrap();
        let mut paged = Paged::new(PageView::new(source, arrangement, (400, 600), 1.0));
        paged.follow(&session);
        (session, paged, drawn)
    }

    #[test]
    fn the_pages_follow_the_session_and_the_session_the_pages() {
        let (mut session, mut paged, _) = open(Some(Locator::chapter_start(4)));
        assert_eq!(paged.view.current_page(), 4, "the pages begin where the session is");

        // The pages are turned: the session goes with them, and "back" knows nothing of it.
        assert!(paged.view.step(true, true));
        paged.lead(&mut session);
        assert_eq!(session.locator(), Locator::chapter_start(5));
        assert!(!session.can_go_back());
        // Led again without a move in between: nothing happens.
        paged.lead(&mut session);
        assert_eq!(session.locator(), Locator::chapter_start(5));

        // The session goes somewhere (a bookmark, the contents): the pages follow.
        assert!(session.go_to_locator(Locator::chapter_start(1)));
        paged.follow(&session);
        assert_eq!(paged.view.current_page(), 1);
        // And "back" returns the session, and with it the pages, to where the jump was made.
        assert!(session.back());
        paged.follow(&session);
        assert_eq!(paged.view.current_page(), 5);

        // Following a session that has not moved leaves the pages where a finger put them.
        assert!(paged.view.step(true, true));
        paged.follow(&session);
        assert_eq!(paged.view.current_page(), 6, "not pulled back to the session's page");
        paged.lead(&mut session);
        assert_eq!(session.locator(), Locator::chapter_start(6));
    }

    #[test]
    fn the_places_found_on_the_pages_are_listed_and_gone_to() {
        let (mut session, mut paged, _) = open(None);
        paged.search(session.book().pages().unwrap(), "Words of");
        let mut list = Results::new("Words of");
        // Eight pages at a time: the first places are worth showing at once, and so is the end.
        assert!(list.look_on(&session) && !list.done());
        assert_eq!((list.places().len(), list.summary().as_str()), (8, "“Words of”: 8 places so far…"));
        assert!(list.look_on(&session) && list.done());
        assert_eq!(list.summary(), "“Words of”: 9 places");
        assert_eq!(list.places()[6].context(), "words of page 7");
        assert_eq!((list.places()[6].page(&session), list.current(&session, Some(&paged))), (6, Some(0)));
        // The session goes along, and the search goes on from the place gone to.
        let told = list.go_to(6, &mut session, Some(&mut paged)).unwrap();
        assert!(told.contains("page 7"), "{told}");
        assert_eq!((paged.view.current_page(), session.locator().chapter), (6, 6));
        paged.search_next(session.book().pages().unwrap(), true);
        assert_eq!(list.current(&session, Some(&paged)), Some(7));
        assert!(list.go_to(9, &mut session, Some(&mut paged)).is_none(), "there is no tenth place");
        assert_eq!(paged.view.current_page(), 7);
    }

    #[test]
    fn the_places_found_in_a_text_are_listed_a_chapter_at_a_time() {
        let mut session = super::open(None);
        assert!(session.find("p1", true));
        let mut list = Results::new("p1");
        assert_eq!(list.summary(), "Looking for “p1”…");
        assert!(list.look_on(&session));
        assert_eq!((list.places().len(), list.current(&session, None)), (3, Some(0)));
        assert!(!list.look_on(&session), "nothing in the chapter that cannot be read: nothing to show");
        assert!(list.look_on(&session) && list.done() && !list.look_on(&session));
        assert_eq!((list.places().len(), list.places()[4].context()), (6, "c2p10"));
        assert_eq!(list.go_to(4, &mut session, None).as_deref(), Some(""));
        assert_eq!((session.locator().chapter, list.current(&session, None)), (2, Some(4)));
        assert!(session.find("p1", true));
        assert_eq!(list.current(&session, None), Some(5));
        // Words that are nowhere: the whole book is looked through, and that is said.
        let mut none = Results::new("zebra");
        while !none.done() {
            none.look_on(&session);
        }
        assert_eq!(none.summary(), "“zebra” not found");
    }

    #[test]
    fn a_quiet_moment_draws_the_page_that_comes_next_and_then_rests() {
        let (session, mut paged, drawn) = open(None);
        let source = session.book().pages().unwrap();
        let theme = Theme::LIGHT;
        let mut pixels = vec![0u32; 400 * 600];
        let mut canvas = cogitata_render::Canvas::new(&mut pixels, 400, 600).unwrap();
        paged.view.paint(&mut canvas, source, &theme);
        assert_eq!(drawn.get(), 1, "the page in view");
        assert_eq!(paged.work_ahead(source, &theme), Ahead::Worked);
        assert_eq!(drawn.get(), 2, "the page after it, ahead of time");
        assert_eq!(paged.work_ahead(source, &theme), Ahead::Nothing);
        assert_eq!(drawn.get(), 2);
        // Turning to it draws nothing.
        assert!(paged.view.step(true, true));
        paged.view.paint(&mut canvas, source, &theme);
        assert_eq!(drawn.get(), 2);

        // With margins to settle, that comes first: no page is drawn ahead that might be drawn again.
        let _ = paged.view.set_trim(true, source);
        assert!(paged.view.measuring());
        let before = drawn.get();
        let mut turns = 0;
        while paged.view.measuring() {
            assert_ne!(paged.work_ahead(source, &theme), Ahead::Nothing);
            turns += 1;
            assert!(turns < 50, "the measuring does not end");
        }
        assert!(drawn.get() > before, "pages were looked at for their margins");
        // On the last page there is no next page to draw.
        paged.view.go_to_end();
        paged.view.paint(&mut canvas, source, &theme);
        assert_eq!(paged.work_ahead(source, &theme), Ahead::Nothing);
    }

    #[test]
    fn a_view_with_little_memory_keeps_no_page_behind_and_draws_none_too_large() {
        let (session, mut paged, drawn) = open(None);
        let source = session.book().pages().unwrap();
        let theme = Theme::LIGHT;
        let mut pixels = vec![0u32; 400 * 600];
        let mut canvas = cogitata_render::Canvas::new(&mut pixels, 400, 600).unwrap();
        let turn_and_back = |paged: &mut Paged, canvas: &mut cogitata_render::Canvas<'_>| {
            paged.view.go_to_page(3);
            paged.view.paint(canvas, source, &theme);
            assert!(paged.view.step(true, true));
            paged.view.paint(canvas, source, &theme);
            let before = drawn.get();
            assert!(paged.view.step(false, true));
            paged.view.paint(canvas, source, &theme);
            drawn.get() - before
        };
        // As a window has it: the page behind is kept, and turning back draws nothing.
        assert_eq!(turn_and_back(&mut paged, &mut canvas), 0);
        // With little memory the page left behind is let go: turning back draws it again.
        let little = Limits { keep_behind: false, ..Limits::default() };
        paged.view.set_limits(little);
        assert_eq!(turn_and_back(&mut paged, &mut canvas), 1);
        // What a quiet moment draws is the page the reader is going towards - the one before,
        // now, once - and it is kept: turning to it draws nothing.
        assert_eq!(paged.work_ahead(source, &theme), Ahead::Worked);
        assert_eq!(paged.work_ahead(source, &theme), Ahead::Nothing);
        let before = drawn.get();
        assert!(paged.view.step(false, true));
        paged.view.paint(&mut canvas, source, &theme);
        assert_eq!(drawn.get(), before);

        // No page is drawn with more pixels than the view may spend on one, however large it is asked for.
        paged.view.set_limits(Limits { page_pixels: 400.0 * 600.0, ..little });
        paged.view.set_zoom(Zoom::Custom(6.0));
        let frame = paged.view.visible()[0];
        assert!(
            frame.scale <= 1.0 + 1.0e-3,
            "a page of 400 x 600 points at {} pixels to the point",
            frame.scale
        );
    }

    #[test]
    fn pages_let_go_are_drawn_again_when_they_are_painted_again() {
        let (session, mut paged, drawn) = open(None);
        let source = session.book().pages().unwrap();
        let theme = Theme::LIGHT;
        let mut pixels = vec![0u32; 400 * 600];
        let mut canvas = cogitata_render::Canvas::new(&mut pixels, 400, 600).unwrap();
        paged.view.paint(&mut canvas, source, &theme);
        assert_eq!(paged.work_ahead(source, &theme), Ahead::Worked);
        paged.view.paint(&mut canvas, source, &theme);
        assert_eq!(drawn.get(), 2, "the page in view and the next, each drawn once");
        // The book is put aside: nothing is kept. Taken up again, it is as it was.
        let before = pixels.clone();
        paged.view.forget_drawn();
        let mut canvas = cogitata_render::Canvas::new(&mut pixels, 400, 600).unwrap();
        paged.view.paint(&mut canvas, source, &theme);
        assert_eq!(drawn.get(), 3);
        assert!(pixels == before);
        assert_eq!(paged.work_ahead(source, &theme), Ahead::Worked, "and the next page is drawn ahead anew");
    }

    #[test]
    fn the_highlights_on_the_pages_in_view_are_found() {
        let (mut session, mut paged, _) = open(None);
        let made = session
            .highlight_stretch(Stretch { page: 2, from: 0, to: 5 }, HighlightColor::ALL[1], "words".into())
            .unwrap();
        assert!(made.is_some());
        session.toggle_bookmark_on_pages(2, 2).unwrap();
        let theme = Theme::LIGHT;
        let source = session.book().pages().unwrap();
        assert!(paged.highlights(session.annotations(), source, &theme).is_empty(), "none on page 1");
        paged.view.go_to_page(2);
        let found = paged.highlights(session.annotations(), source, &theme);
        // The highlight, in its colour; the bookmark of the page is no highlight.
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].1, found[0].2), (Stretch { page: 2, from: 0, to: 5 }, theme.highlights[1]));
    }
}

/// The text scrolled instead of turned: the chapter's pages end to end,
/// and the chapters one after another.
mod scrolling {
    use cogitata_model::{Locator, Position};
    use cogitata_render::Canvas;

    use super::{open, settings, BlockFont, FakeBook};
    use crate::{PageMode, Session, ViewSettings};
    use std::rc::Rc;

    const WIDTH: usize = 200;
    const HEIGHT: usize = 50;

    fn painted(session: &mut Session) -> Vec<u32> {
        let mut pixels = vec![0u32; WIDTH * HEIGHT];
        session.paint(&mut Canvas::new(&mut pixels, WIDTH as u32, HEIGHT as u32).unwrap());
        pixels
    }

    fn line(block: u32) -> Position {
        Position { block, inline: 1, byte: 0 }
    }

    /// The picture after a move is the picture before it, moved: no line
    /// jumps where a page ends or a chapter does.
    fn moved_as_one(before: &[u32], after: &[u32], dy: usize) {
        let row = |pixels: &[u32], row: usize| pixels[row * WIDTH..(row + 1) * WIDTH].to_vec();
        let odd = (0..HEIGHT - dy).find(|&at| row(after, at) != row(before, at + dy));
        assert_eq!(odd, None, "a row is not the one that was {dy} below it");
    }

    #[test]
    fn the_text_moves_as_one_piece_through_pages_and_chapters() {
        let mut s = open(None);
        s.set_scrolling(true);
        assert!(s.is_scrolling());
        assert_eq!((s.locator().chapter, s.locator().position.block, s.book_pages().first), (0, 0, 0));
        // By three pixels at a time through the first chapter (twelve lines on three pages), the
        // one that cannot be read (a notice in its place) and into the last: every picture is the
        // one before it, three pixels up.
        let mut before = painted(&mut s);
        let mut pages = vec![0];
        let mut chapters = vec![0];
        let mut steps = 0;
        // (Up to the middle of the last chapter: the end of the book is another test's.)
        while s.locator() != (Locator { chapter: 2, position: line(5) }) {
            steps += 1;
            assert!(steps < 500 && s.scroll_by(3.0), "step {steps}");
            let after = painted(&mut s);
            moved_as_one(&before, &after, 3);
            before = after;
            if pages.last() != Some(&s.book_pages().first) {
                pages.push(s.book_pages().first);
            }
            if chapters.last() != Some(&s.locator().chapter) {
                chapters.push(s.locator().chapter);
            }
        }
        // A page is a page still: the reader passed them in order, chapter after chapter.
        assert!(pages.windows(2).all(|pair| pair[1] == pair[0] + 1), "{pages:?}");
        assert_eq!((&pages[..3], &chapters[..]), (&[0, 1, 2][..], &[0, 1, 2][..]));
        // And back up the same way.
        assert!(steps > 80, "{steps} steps");
        for step in 0..steps {
            assert!(s.scroll_by(-3.0), "step {step} back");
            let after = painted(&mut s);
            moved_as_one(&after, &before, 3);
            before = after;
        }
        assert_eq!((s.locator().chapter, s.locator().position.block), (0, 0));
        assert!(!s.scroll_by(-3.0), "the book begins here");
        assert!(!s.can_go_back(), "scrolling is no jump to come back from");
    }

    #[test]
    fn the_place_is_a_line_and_stays_one() {
        let mut s = open(None);
        s.set_scrolling(true);
        // Twenty-five pixels down: the third line is at the top, half of it out of view.
        assert!(s.scroll_by(25.0));
        assert_eq!(s.locator(), Locator { chapter: 0, position: line(2) });
        assert_eq!(s.book_pages().first, 0);
        // A point of the view is the text that is there now: the line 2 at the top, 3 below it.
        assert!(s.select_word(5.0, 2.0));
        assert_eq!(s.selected_text().as_deref(), Some("c0p2"));
        assert!(s.select_word(5.0, 8.0));
        assert_eq!(s.selected_text().as_deref(), Some("c0p3"));
        s.clear_selection();
        // Seven lines down the reader is on the second page (lines 5 to 9).
        assert!(s.scroll_by(45.0));
        assert_eq!((s.locator().position, s.book_pages().first), (line(7), 1));
        assert!(s.select_word(5.0, 42.0));
        assert_eq!(s.selected_text().as_deref(), Some("c0p11"), "a line of the third page, in view below");
        s.clear_selection();
        // Another size of the view or of the text: the same line is at the top.
        s.resize(200, 80);
        assert_eq!(s.locator().position, line(7));
        s.set_font_px(12.0);
        assert_eq!(s.locator().position, line(7));
        s.set_font_px(10.0);
        s.resize(200, 50);
        // Pages turned again: the page that holds the line. And scrolled again: the line.
        s.set_scrolling(false);
        assert!(!s.is_scrolling());
        assert_eq!((s.page_info().page, s.locator().position), (1, line(7)));
        assert!(!s.scroll_by(10.0), "pages are turned, not moved");
        s.set_scrolling(true);
        assert_eq!(s.locator().position, line(7));
        // A place gone to is at the top of the view, whole.
        s.restore(Locator { chapter: 2, position: line(4) });
        assert_eq!(s.locator(), Locator { chapter: 2, position: line(4) });
        assert!(s.select_word(5.0, 2.0));
        assert_eq!(s.selected_text().as_deref(), Some("c2p4"));
        assert!(s.go_to_locator(Locator { chapter: 0, position: line(9) }));
        assert!(s.select_word(5.0, 2.0));
        assert_eq!(s.selected_text().as_deref(), Some("c0p9"));
        assert!(s.back());
        assert_eq!(s.locator(), Locator { chapter: 2, position: line(4) });
    }

    #[test]
    fn a_step_is_a_view_less_a_line_and_the_book_ends_at_its_last_line() {
        let mut s = open(None);
        s.set_scrolling(true);
        assert_eq!(s.scroll_step(), 40.0);
        // What a tap or a key does: on by a view, the last line read staying in sight.
        assert!(s.next_page());
        assert_eq!(s.locator().position, line(4));
        assert!(s.prev_page());
        assert_eq!(s.locator().position, line(0));
        assert!(!s.prev_page(), "the first line of the book");
        assert!(s.scroll_lines(2));
        assert_eq!(s.locator().position, line(2));
        // To the end, however far that is asked for: the last line is at the foot of the view.
        assert!(s.scroll_by(1.0e9));
        assert_eq!(s.locator(), Locator { chapter: 2, position: line(7) });
        assert!(s.select_word(5.0, 45.0));
        assert_eq!(s.selected_text().as_deref(), Some("c2p11"));
        assert!(!s.scroll_by(1.0) && !s.next_page(), "the book ends here");
        assert!(s.scroll_by(-1.0e9));
        assert_eq!(s.locator(), Locator { chapter: 0, position: line(0) });
        // What is no distance moves nothing.
        for nothing in [0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!s.scroll_by(nothing), "{nothing}");
        }
        assert_eq!(s.locator(), Locator { chapter: 0, position: line(0) });
    }

    /// A book whose last chapter is shorter than the view: its end is at the foot of the view
    /// with the end of the chapter before it above, and the text rests there.
    #[test]
    fn the_end_of_the_book_is_at_the_foot_though_its_last_chapter_is_short() {
        use cogitata_model::{
            Block, BlockStyle, BookSource, Chapter, Inline, Metadata, Paragraph, TextRun, TextStyle, TocEntry,
        };
        struct Tail(Metadata);
        impl BookSource for Tail {
            fn metadata(&self) -> &Metadata {
                &self.0
            }
            fn toc(&self) -> &[TocEntry] {
                &[]
            }
            fn chapter_count(&self) -> usize {
                2
            }
            fn chapter(&self, index: usize) -> cogitata_model::Result<Chapter> {
                // Twelve lines, then a chapter of one.
                let lines = if index == 0 { 12 } else { 1 };
                let line = |i: usize| {
                    let run =
                        TextRun { text: format!("c{index}p{i}"), style: TextStyle::default(), link: None };
                    Block::Paragraph(Paragraph {
                        style: BlockStyle::default(),
                        inlines: vec![Inline::Text(run)],
                    })
                };
                Ok(Chapter { blocks: (0..lines).map(line).collect(), links: Vec::new() })
            }
            fn chapter_weight(&self, _: usize) -> u64 {
                1
            }
            fn resource(&self, path: &str) -> cogitata_model::Result<Vec<u8>> {
                Err(cogitata_model::BookError::NotFound(path.into()))
            }
        }
        let book = Box::new(Tail(Metadata::default()));
        let mut s = Session::open(book, Rc::new(BlockFont), settings(), (WIDTH as u32, HEIGHT as u32), None);
        s.set_scrolling(true);
        assert!(s.scroll_by(1.0e9));
        // The one line of the last chapter is at the foot (40 to 50); above it the gap between
        // chapters (three lines), and the last line of the chapter before at the very top.
        let end = s.locator();
        assert_eq!((end.chapter, end.position.block), (0, 11));
        assert!(s.select_word(5.0, 5.0));
        assert_eq!(s.selected_text().as_deref(), Some("c0p11"));
        s.clear_selection();
        let picture = painted(&mut s);
        let paper = s.settings().theme.background.to_pixel();
        assert!(
            picture[45 * WIDTH..46 * WIDTH].iter().any(|pixel| *pixel != paper),
            "the last line of the book"
        );
        assert!(
            picture[20 * WIDTH..35 * WIDTH].iter().all(|pixel| *pixel == paper),
            "the gap before its chapter"
        );
        // It rests there: more of the same moves nothing, however often.
        for _ in 0..3 {
            assert!(!s.scroll_by(50.0) && !s.next_page());
            assert_eq!(s.locator(), end);
        }
        assert_eq!(painted(&mut s), picture);
        assert!(s.scroll_by(-10.0));
        assert_eq!(s.locator().position.block, 10);
    }

    #[test]
    fn a_book_put_aside_is_as_it_was_when_it_is_taken_up_again() {
        let mut s = open(None);
        s.set_scrolling(true);
        // Where the end of the first chapter and the beginning of the next are both in view.
        assert!(s.scroll_by(100.0));
        let before = painted(&mut s);
        s.rest();
        assert_eq!(painted(&mut s), before);
        assert_eq!(s.locator().position, line(10));
        // And when pages are turned.
        s.set_scrolling(false);
        let before = painted(&mut s);
        s.rest();
        assert_eq!(painted(&mut s), before);
    }

    #[test]
    fn what_is_found_is_shown_below_the_top_of_the_view() {
        let mut s = open(None);
        s.set_scrolling(true);
        assert!(s.find("c2p7", true));
        assert_eq!(s.selected_text().as_deref(), Some("c2p7"));
        // A third of the view (of five lines) is above it: the line before last is at the top.
        assert_eq!((s.locator().chapter, s.locator().position.block), (2, 5));
        let colour = s.settings().theme.selection.to_pixel();
        let picture = painted(&mut s);
        let rows: Vec<usize> =
            (0..HEIGHT).filter(|row| picture[row * WIDTH..(row + 1) * WIDTH].contains(&colour)).collect();
        assert_eq!((rows.first(), rows.len()), (Some(&17), 10), "the found words, a third down");
        // The next place is looked for from what was found, not from the top of the view.
        assert!(s.find("c2p", true));
        assert_eq!(s.selected_text().as_deref(), Some("c2p8"));
        // At the very beginning of the book there is nothing to put above it.
        assert!(s.find("c0p0", true));
        assert_eq!((s.locator().chapter, s.locator().position.block), (0, 0));
        // Pages that are turned show it where it stands on its page, as they did.
        s.set_scrolling(false);
        assert!(s.find("c2p7", true));
        assert_eq!((s.page_info().page, s.locator().position.block), (1, 7));
    }

    #[test]
    fn a_bookmark_and_a_highlight_are_where_the_reader_scrolled_to() {
        let mut s = open(None);
        s.set_scrolling(true);
        assert!(s.scroll_by(70.0));
        assert_eq!(s.bookmark_in_view(), None);
        assert!(s.toggle_bookmark().unwrap());
        assert!(s.bookmark_in_view().is_some());
        // It is on the page at the top, and in view while any of that page is.
        assert!(s.scroll_by(25.0));
        assert!(s.bookmark_in_view().is_some());
        assert!(s.scroll_by(-80.0));
        assert!(s.bookmark_in_view().is_some(), "its first lines are at the foot of the view");
        assert!(s.scroll_by(-15.0));
        assert_eq!(s.bookmark_in_view(), None, "the page before it fills the view");
        // A highlight made on scrolled text is painted where the text is.
        assert!(s.select_word(5.0, 22.0));
        let made = s.highlight_selection(cogitata_annotations::HighlightColor::ALL[0]).unwrap();
        assert!(made.is_some());
        let colour = s.settings().theme.highlights[0].to_pixel();
        let before = painted(&mut s);
        let rows_with = |pixels: &[u32]| -> Vec<usize> {
            (0..HEIGHT).filter(|row| pixels[row * WIDTH..(row + 1) * WIDTH].contains(&colour)).collect()
        };
        assert_eq!((rows_with(&before).first(), rows_with(&before).len()), (Some(&20), 10));
        assert!(s.scroll_by(7.0));
        let after = painted(&mut s);
        assert_eq!(rows_with(&after).first(), Some(&13), "it moved with its line");
    }

    #[test]
    fn scrolled_text_is_one_column_between_its_margins() {
        // A view wide enough for two pages side by side, with room kept above and below.
        let wide = ViewSettings { pages: PageMode::Two, margin_top: 10.0, margin_bottom: 10.0, ..settings() };
        let mut s = Session::open(Box::new(FakeBook::new()), Rc::new(BlockFont), wide, (400, 70), None);
        assert_eq!(s.pages_shown(), 2);
        s.set_scrolling(true);
        assert_eq!(s.pages_shown(), 1, "a strip is one column");
        assert!(s.scroll_by(5.0));
        let mut pixels = vec![0u32; 400 * 70];
        s.paint(&mut Canvas::new(&mut pixels, 400, 70).unwrap());
        let paper = s.settings().theme.background.to_pixel();
        // The line half moved out at the top is not painted into the margin, nor the one at the foot.
        assert!(pixels[..10 * 400].iter().all(|pixel| *pixel == paper), "above the text");
        assert!(pixels[60 * 400..].iter().all(|pixel| *pixel == paper), "below it");
        assert!(pixels[10 * 400..60 * 400].iter().any(|pixel| *pixel != paper), "the text between");
        s.set_scrolling(false);
        assert_eq!(s.pages_shown(), 2);

        // Where one page is shown when pages are turned, scrolled text is as wide as that page:
        // the pages are the same pages, and so are their numbers.
        let one = ViewSettings { pages: PageMode::Auto, ..settings() };
        let mut s = Session::open(Box::new(FakeBook::new()), Rc::new(BlockFont), one, (200, 50), None);
        while s.count_pages() {}
        let (width, count) = (s.text_area().w, s.book_pages().count);
        s.set_scrolling(true);
        while s.count_pages() {}
        assert_eq!((s.text_area().w, s.book_pages().count), (width, count));
    }
    #[test]
    fn pictures_of_the_strip_a_window_apart_show_it_without_a_seam() {
        // The strip shows through the rows between the margins; a picture taken a window's
        // height further on begins where the one before ended. So whoever keeps such
        // pictures can move them itself, and paint nothing while they move.
        let view = ViewSettings { margin_top: 10.0, margin_bottom: 12.0, ..settings() };
        let mut s = Session::open(Box::new(FakeBook::new()), Rc::new(BlockFont), view, (200, 72), None);
        assert_eq!(s.strip_window(), None, "pages are turned");
        s.set_scrolling(true);
        let (top, rows) = s.strip_window().unwrap();
        assert_eq!((top, rows), (10, 50));
        let shot = |s: &mut Session| {
            let mut pixels = vec![0u32; 200 * 72];
            s.paint(&mut Canvas::new(&mut pixels, 200, 72).unwrap());
            pixels[top as usize * 200..(top + rows) as usize * 200].to_vec()
        };
        let first = shot(&mut s);
        // Moved by less than a window, the picture is the first one moved up by as much.
        assert_eq!(s.scroll_distance(20.0), 20.0);
        let moved = shot(&mut s);
        assert!(first[20 * 200..] == moved[..30 * 200]);
        // A whole window on, it goes on where the first ended: its top rows are what the one
        // moved by 20 has at its foot.
        assert_eq!(s.scroll_distance(30.0), 30.0);
        let second = shot(&mut s);
        assert!(moved[30 * 200..] == second[..20 * 200]);
        // Back where it came from, to the pixel.
        assert_eq!(s.scroll_distance(-50.0), -50.0);
        assert!(shot(&mut s) == first);
        // The book begins here: it goes no further, and says so. Its end is as far as it goes
        // the other way, and from there the way back is as long.
        assert_eq!(s.scroll_distance(-30.0), 0.0);
        let whole = s.scroll_distance(1.0e7);
        assert!(whole > 100.0 && whole < 1.0e6, "{whole}");
        assert_eq!(s.scroll_distance(40.0), 0.0);
        assert!((s.scroll_distance(-1.0e7) + whole).abs() < 0.5);
        assert!(shot(&mut s) == first);
        // Where pages are turned nothing moves.
        s.set_scrolling(false);
        assert_eq!(s.scroll_distance(10.0), 0.0);
    }
}

/// A word is held and the finger lifted where it was - before the word's
/// first letter, at its last, or anywhere between: the word stays selected.
#[test]
fn a_held_word_stays_whole_wherever_the_finger_is_lifted() {
    let mut s = open(None);
    for x in [0.0, 1.0, 10.0, 19.0] {
        assert!(s.select_word(x, 2.0));
        s.extend_selection(x, 2.0);
        assert_eq!(s.selected_text().as_deref(), Some("c0p0"), "held and lifted at {x}");
    }
    // Drawn out to the next line, the word is in it from its start.
    assert!(s.extend_selection(19.0, 12.0));
    assert!(s.selected_text().is_some_and(|text| text.starts_with("c0p0") && text.contains("c0p1")));
    // Begun without a word, it is as the points say.
    s.begin_selection(0.0, 2.0);
    assert!(!s.extend_selection(0.0, 2.0) && s.selection().is_none());
}

/// A finger held beside a word means that word: a hand is not as exact as
/// a pointer, and a space is a few pixels wide.
#[test]
fn a_hold_beside_a_word_is_on_the_word() {
    let text = "one, two  --------  three.";
    let run = TextRun { text: text.into(), style: TextStyle::default(), link: None };
    let paragraph = Paragraph { inlines: vec![Inline::Text(run)], ..Default::default() };
    let chapter = Chapter { blocks: vec![Block::Paragraph(paragraph)], ..Default::default() };
    let held = |byte: u32| {
        let at = Position { block: 0, inline: 0, byte };
        crate::session::word_at(&chapter, at).map(|(from, to)| &text[from.byte as usize..to.byte as usize])
    };
    assert_eq!((held(1), held(3), held(4), held(5)), (Some("one"), Some("one"), Some("one"), Some("two")));
    assert_eq!((held(9), held(14), held(19)), (Some("two"), None, Some("three")));
    assert_eq!((held(25), held(26)), (Some("three"), Some("three")));
}
