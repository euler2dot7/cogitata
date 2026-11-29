//! Notes shown where their references are.
//!
//! A reference in the text is a small number or mark that leads to a
//! note elsewhere in the book. Two ways of reading the note without
//! losing the place are drawn here: a box that comes up by the reference
//! while the pointer is on it ([`NoteBox`]), and a page with nothing but
//! the note ([`NotePage`]) for a click. Both scroll if the note is long.
//! What the note is and how it is laid out is the engine's business.

use cogitata_engine::{Excerpt, Session};
use cogitata_fonts::FontBackend;
use cogitata_model::{Chapter, LinkId};
use cogitata_render::{draw_text, Canvas, Theme};

use crate::chrome::{border, draw_status, surface, UI_FONT};
use crate::icons::fill_shape;

/// How wide the note in a box is, in em of the book's text: a line of
/// some fifty characters, whatever the text size. It is never wider than
/// the column of the page.
const BOX_LINE_EM: f32 = 26.0;
/// The most of the view's height a box takes; a longer note scrolls.
const BOX_MAX_SHARE: f32 = 0.4;
/// The space around the note in its box, and how far from the pointer
/// the box comes up (logical pixels).
const BOX_PADDING: f32 = 14.0;
const BOX_AWAY: f32 = 16.0;
/// It keeps this far from the edges of the view...
const BOX_MARGIN: f32 = 8.0;
/// ...and stays while the pointer is this near to it, so that the way
/// from the reference to the box does not close it.
const BOX_SLACK: f32 = 20.0;
/// The bar that says how far a long note is scrolled.
const THUMB_WIDTH: f32 = 3.0;
/// "Back" at the top of a note's page: the size of its text, and the
/// height of the place a click on it counts in.
const BACK_PX: f32 = 13.0;
const BACK_HEIGHT: f32 = 24.0;

/// A scroll position kept within what there is to scroll.
fn scrolled(scroll: f32, by: f32, content: f32, room: f32) -> f32 {
    (scroll + by).clamp(0.0, (content - room).max(0.0))
}

/// The text of a note where it is shown: laid out, scrolled, and
/// selected in with the pointer. The box and the page both read a note
/// through this, so what the pointer does to its text is the same in
/// either.
#[derive(Debug)]
pub struct NoteText {
    excerpt: Excerpt,
    scroll: f32,
    /// Where in the view the part in sight has its top left corner, and
    /// how high that part is.
    origin: (f32, f32),
    room: f32,
}

impl NoteText {
    fn new(excerpt: Excerpt) -> Self {
        Self { excerpt, scroll: 0.0, origin: (0.0, 0.0), room: 0.0 }
    }

    /// Say where the note is in the view; a scroll position past the
    /// end of it (the room has grown) comes back.
    fn place(&mut self, origin: (f32, f32), room: f32) {
        (self.origin, self.room) = (origin, room);
        self.scroll = scrolled(self.scroll, 0.0, self.excerpt.size().1, room);
    }

    /// Whether there is more of the note than is in sight.
    fn overflows(&self) -> bool {
        self.excerpt.size().1 > self.room + 0.5
    }

    /// A point of the view, measured from the top left of the note.
    fn in_note(&self, x: f32, y: f32) -> (f32, f32) {
        (x - self.origin.0, y - self.origin.1 + self.scroll.round())
    }

    /// Move the note by `by` pixels; `true` if it moved.
    pub fn scroll_by(&mut self, by: f32) -> bool {
        let to = scrolled(self.scroll, by, self.excerpt.size().1, self.room);
        std::mem::replace(&mut self.scroll, to) != to
    }

    /// The button went down on the note: a selection starts there, and
    /// what was selected is dropped. `true` if that shows.
    pub fn press(&mut self, session: &Session, x: f32, y: f32) -> bool {
        let had = self.excerpt.selection().is_some();
        let (x, y) = self.in_note(x, y);
        session.select_in_excerpt(&mut self.excerpt, x, y, false);
        had
    }

    /// The pointer moved with the button held: the selection runs to it.
    pub fn drag(&mut self, session: &Session, x: f32, y: f32) -> bool {
        let (x, y) = self.in_note(x, y);
        session.select_in_excerpt(&mut self.excerpt, x, y, true)
    }

    /// Select the word at a point (clicked twice).
    pub fn select_word(&mut self, session: &Session, x: f32, y: f32) -> bool {
        let (x, y) = self.in_note(x, y);
        session.select_word_in_excerpt(&mut self.excerpt, x, y)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.excerpt.selected_text()
    }

    /// The note that a reference at a point leads to, if there is a
    /// reference there: a note may refer to another.
    pub fn note_at(&self, session: &Session, x: f32, y: f32) -> Option<Chapter> {
        let (x, y) = self.in_note(x, y);
        let link = session.reference_in_excerpt(&self.excerpt, x, y)?;
        session.note_in_excerpt(&self.excerpt, link)
    }

    /// Drop the selection; `false` if there was none.
    pub fn clear_selection(&mut self) -> bool {
        let had = self.excerpt.selection().is_some();
        self.excerpt.clear_selection();
        had
    }
}

/// A note in a box by its reference.
#[derive(Debug)]
pub struct NoteBox {
    link: LinkId,
    text: NoteText,
    /// Left, top, width, height in the pixels of the view.
    rect: (f32, f32, f32, f32),
    scale: f32,
}

impl NoteBox {
    /// The width a note is laid out to, for text of `font_px` in a
    /// column `column_width` wide.
    pub fn text_width(font_px: f32, column_width: f32, scale: f32) -> f32 {
        (BOX_LINE_EM * font_px).min(column_width - 2.0 * BOX_PADDING * scale).max(1.0)
    }

    /// A box for `excerpt` (laid out to [`NoteBox::text_width`]) by the
    /// pointer: below it if there is room, otherwise above; within the
    /// text column (`column`: its left edge and width) from side to side.
    pub fn new(
        link: LinkId,
        excerpt: Excerpt,
        pointer: (f32, f32),
        view: (f32, f32),
        column: (f32, f32),
        scale: f32,
    ) -> Self {
        let (padding, margin, away) = ((BOX_PADDING * scale).round(), BOX_MARGIN * scale, BOX_AWAY * scale);
        let (text_width, text_height) = excerpt.size();
        let width = (text_width + 2.0 * padding).round();
        let most = (view.1 * BOX_MAX_SHARE).max(4.0 * padding).min(view.1 - 2.0 * margin);
        let height = (text_height + 2.0 * padding).min(most).round();
        let (left, right) = (column.0.max(margin), (column.0 + column.1).min(view.0 - margin));
        let x = (pointer.0 - width / 2.0).clamp(left, (right - width).max(left)).round();
        let below = pointer.1 + away;
        let y =
            if below + height + margin <= view.1 { below } else { (pointer.1 - away - height).max(margin) };
        let y = y.round();
        let mut text = NoteText::new(excerpt);
        text.place((x + padding, y + padding), height - 2.0 * padding);
        Self { link, text, rect: (x, y, width, height), scale }
    }

    #[cfg(test)]
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        self.rect
    }

    pub fn link(&self) -> LinkId {
        self.link
    }

    /// The note's text, for the pointer and the wheel.
    pub fn text(&mut self) -> &mut NoteText {
        &mut self.text
    }

    pub fn selected_text(&self) -> Option<String> {
        self.text.selected_text()
    }

    /// Whether a point is on the box or near enough to keep it open.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        let (left, top, width, height) = self.rect;
        let slack = BOX_SLACK * self.scale;
        (left - slack..left + width + slack).contains(&x) && (top - slack..top + height + slack).contains(&y)
    }

    /// The note of a reference in the box's own text, at a point.
    pub fn note_at(&self, session: &Session, x: f32, y: f32) -> Option<Chapter> {
        self.text.note_at(session, x, y)
    }

    /// Whether a point is on the box itself: what is under it on the
    /// page is then out of the pointer's reach.
    pub fn covers(&self, x: f32, y: f32) -> bool {
        let (left, top, width, height) = self.rect;
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    }

    pub fn draw(&self, canvas: &mut Canvas<'_>, session: &mut Session, theme: &Theme) {
        let (left, top, width, height) = self.rect;
        let line = self.scale.round().max(1.0);
        let paper = surface(theme);
        canvas.fill_rect(
            (left - line) as i32,
            (top - line) as i32,
            (width + 2.0 * line) as u32,
            (height + 2.0 * line) as u32,
            border(theme),
        );
        canvas.fill_rect(left as i32, top as i32, width as u32, height as u32, paper);
        // The note is drawn on a piece of its own, which cuts off what
        // is scrolled out of the box, and that piece is set in the box.
        let (origin, room) = (self.text.origin, self.text.room);
        let padding = origin.0 - left;
        let (inner_width, inner_height) = ((width - 2.0 * padding) as u32, room.max(0.0) as u32);
        let mut pixels = vec![paper.to_pixel(); inner_width as usize * inner_height as usize];
        if let Some(mut piece) = Canvas::new(&mut pixels, inner_width, inner_height) {
            session.paint_excerpt(&self.text.excerpt, &mut piece, (0.0, -self.text.scroll.round()));
        }
        canvas.blit(&pixels, inner_width, origin.0 as i32, origin.1 as i32);
        // More than fits: a bar at the side shows which part is in view.
        if self.text.overflows() {
            let content = self.text.excerpt.size().1;
            let thumb = (room * room / content).max(12.0 * self.scale);
            let at = (room - thumb) * self.text.scroll / (content - room);
            let thick = (THUMB_WIDTH * self.scale).round();
            canvas.fill_rect(
                (left + width - thick - 3.0 * self.scale) as i32,
                (origin.1 + at) as i32,
                thick as u32,
                thumb as u32,
                theme.muted,
            );
        }
    }
}

/// A note on a page of its own, in place of the page it was called from.
#[derive(Debug)]
pub struct NotePage {
    /// The note in view, and under it those it was reached from by the
    /// references in them: "back" returns through them one by one.
    text: NoteText,
    before: Vec<NoteText>,
    /// The reference in the page of the book that all this began with:
    /// what leads to the note's own place in the book.
    from: LinkId,
    /// The text column (left edge and width), and the place of "Back"
    /// (left, top, width, height), at the last draw.
    column: (f32, f32),
    back: (f32, f32, f32, f32),
}

impl NotePage {
    pub fn new(excerpt: Excerpt, from: LinkId) -> Self {
        let text = NoteText::new(excerpt);
        Self { text, before: Vec::new(), from, column: (0.0, 0.0), back: (0.0, 0.0, 0.0, 0.0) }
    }

    pub fn from(&self) -> LinkId {
        self.from
    }

    /// The width a note is laid out to on the page.
    pub fn text_width(&self) -> f32 {
        self.text.excerpt.size().0
    }

    /// The note of a reference in the note in view, at a point.
    pub fn note_at(&self, session: &Session, x: f32, y: f32) -> Option<Chapter> {
        self.text.note_at(session, x, y)
    }

    /// Show another note, reached from the one in view.
    pub fn open(&mut self, excerpt: Excerpt) {
        let under = std::mem::replace(&mut self.text, NoteText::new(excerpt));
        self.before.push(under);
    }

    /// Return to the note this one was reached from. `false` if it was
    /// reached from the book: then the page is done with.
    pub fn back(&mut self) -> bool {
        match self.before.pop() {
            Some(text) => {
                self.text = text;
                true
            }
            None => false,
        }
    }

    /// The note's text, for the pointer and the wheel.
    pub fn text(&mut self) -> &mut NoteText {
        &mut self.text
    }

    pub fn selected_text(&self) -> Option<String> {
        self.text.selected_text()
    }

    /// Move the note by `by` pixels, or by that many times what is in
    /// view if `pages`.
    pub fn scroll_by(&mut self, by: f32, pages: bool) {
        let by = if pages { by * self.text.room * 0.9 } else { by };
        self.text.scroll_by(by);
    }

    /// Whether a point is on "Back".
    pub fn on_back(&self, x: f32, y: f32) -> bool {
        let (left, top, width, height) = self.back;
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    }

    /// Whether a click at a point returns to the text: on "Back", or
    /// beside the note - in the margins around the column it is read in.
    /// A click on the note itself is for its text.
    pub fn closes_at(&self, x: f32, y: f32) -> bool {
        let (left, width) = self.column;
        let (top, room) = (self.text.origin.1, self.text.room);
        let beside = !(left..left + width).contains(&x) || !(top..top + room).contains(&y);
        self.on_back(x, y) || beside
    }

    /// Draw the note in the text column of the session's page, laying
    /// it out again if the column is not as wide as it was.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<'_>,
        session: &mut Session,
        fonts: &dyn FontBackend,
        theme: &Theme,
        scale: f32,
    ) {
        let area = session.text_area();
        let column = session.pages_in_view().next().map_or(area, |(rect, _)| rect);
        if (self.text.excerpt.size().0 - column.w).abs() > 0.5 {
            session.refit(&mut self.text.excerpt, column.w);
        }
        let height = canvas.height() as f32;
        self.column = (column.x, column.w);
        self.text.place((column.x, column.y), column.h);
        canvas.clear(theme.background);
        session.paint_excerpt(&self.text.excerpt, canvas, (column.x, column.y - self.text.scroll.round()));
        // The margins stay clear of what is scrolled past them.
        let bottom = (column.y + column.h).ceil();
        canvas.fill_rect(0, 0, canvas.width(), column.y.floor().max(0.0) as u32, theme.background);
        canvas.fill_rect(
            0,
            bottom as i32,
            canvas.width(),
            (height - bottom).max(0.0) as u32,
            theme.background,
        );

        // "Back", where the eye starts: an arrow head and the word.
        let px = BACK_PX * scale;
        let back_height = (BACK_HEIGHT * scale).min(column.y).round();
        let top = ((column.y - back_height) / 2.0).max(0.0).round();
        let middle = top + back_height / 2.0;
        let head = (px * 0.9).round();
        fill_shape(canvas, (column.x, middle - head / 2.0), (head, head), theme.link, |x, y| {
            // Two strokes meeting at the left, mirrored in y.
            let (x, y) = (x / head, (y / head - 0.5).abs());
            (x - (0.25 + y)).abs() <= 0.11 && y <= 0.42
        });
        let word_x = column.x + head + px * 0.3;
        let end = draw_text(canvas, fonts, UI_FONT, px, word_x, middle + px * 0.36, "Back", theme.link);
        self.back = (column.x - px * 0.5, top, end - column.x + px, back_height);

        let left =
            if self.text.overflows() { "Note  ·  the wheel and the arrow keys move it" } else { "Note" };
        let right = if self.text.excerpt.selection().is_some() {
            "Ctrl+C copy  ·  Esc cancel"
        } else {
            "Esc back  ·  Enter its place in the book"
        };
        let baseline = height - session.settings().margin_bottom * 0.42;
        draw_status(canvas, fonts, theme, scale, (column.x, column.w), baseline, left, right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_stays_within_the_note() {
        assert_eq!(scrolled(0.0, 50.0, 300.0, 100.0), 50.0);
        assert_eq!(scrolled(180.0, 50.0, 300.0, 100.0), 200.0, "the end stays at the bottom");
        assert_eq!(scrolled(20.0, -50.0, 300.0, 100.0), 0.0);
        assert_eq!(scrolled(0.0, 50.0, 80.0, 100.0), 0.0, "a note that fits does not move");
    }
}
