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
use cogitata_model::LinkId;
use cogitata_render::{Canvas, Theme};

use crate::chrome::{border, draw_status, surface};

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

/// A scroll position kept within what there is to scroll.
fn scrolled(scroll: f32, by: f32, content: f32, room: f32) -> f32 {
    (scroll + by).clamp(0.0, (content - room).max(0.0))
}

/// A note in a box by its reference.
#[derive(Debug)]
pub struct NoteBox {
    link: LinkId,
    excerpt: Excerpt,
    /// Left, top, width, height in the pixels of the view.
    rect: (f32, f32, f32, f32),
    scroll: f32,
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
        let (padding, margin, away) = (BOX_PADDING * scale, BOX_MARGIN * scale, BOX_AWAY * scale);
        let (text_width, text_height) = excerpt.size();
        let width = text_width + 2.0 * padding;
        let most = (view.1 * BOX_MAX_SHARE).max(4.0 * padding).min(view.1 - 2.0 * margin);
        let height = (text_height + 2.0 * padding).min(most);
        let (left, right) = (column.0.max(margin), (column.0 + column.1).min(view.0 - margin));
        let x = (pointer.0 - width / 2.0).clamp(left, (right - width).max(left));
        let below = pointer.1 + away;
        let y =
            if below + height + margin <= view.1 { below } else { (pointer.1 - away - height).max(margin) };
        Self {
            link,
            excerpt,
            rect: (x.round(), y.round(), width.round(), height.round()),
            scroll: 0.0,
            scale,
        }
    }

    #[cfg(test)]
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        self.rect
    }

    pub fn link(&self) -> LinkId {
        self.link
    }

    /// Whether a point is on the box or near enough to keep it open.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        let (left, top, width, height) = self.rect;
        let slack = BOX_SLACK * self.scale;
        (left - slack..left + width + slack).contains(&x) && (top - slack..top + height + slack).contains(&y)
    }

    /// Whether a point is on the box itself: what is under it on the
    /// page is then out of the pointer's reach.
    pub fn covers(&self, x: f32, y: f32) -> bool {
        let (left, top, width, height) = self.rect;
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    }

    fn room(&self) -> f32 {
        self.rect.3 - 2.0 * BOX_PADDING * self.scale
    }

    /// A point of the view, measured from the top left of the note.
    fn in_note(&self, x: f32, y: f32) -> (f32, f32) {
        let padding = (BOX_PADDING * self.scale).round();
        (x - self.rect.0 - padding, y - self.rect.1 - padding + self.scroll.round())
    }

    /// The button went down on the box: a selection starts there (and
    /// what was selected is dropped). `true` if that shows.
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

    /// Move a long note by `by` pixels; `true` if it moved.
    pub fn scroll_by(&mut self, by: f32) -> bool {
        let to = scrolled(self.scroll, by, self.excerpt.size().1, self.room());
        std::mem::replace(&mut self.scroll, to) != to
    }

    pub fn draw(&self, canvas: &mut Canvas<'_>, session: &mut Session, theme: &Theme) {
        let (left, top, width, height) = self.rect;
        let padding = (BOX_PADDING * self.scale).round();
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
        let (inner_width, inner_height) = ((width - 2.0 * padding) as u32, self.room().max(0.0) as u32);
        let mut pixels = vec![paper.to_pixel(); inner_width as usize * inner_height as usize];
        if let Some(mut piece) = Canvas::new(&mut pixels, inner_width, inner_height) {
            session.paint_excerpt(&self.excerpt, &mut piece, (0.0, -self.scroll.round()));
        }
        canvas.blit(&pixels, inner_width, (left + padding) as i32, (top + padding) as i32);
        // More than fits: a bar at the side shows which part is in view.
        let content = self.excerpt.size().1;
        let room = self.room();
        if content > room + 0.5 {
            let thumb = (room * room / content).max(12.0 * self.scale);
            let at = (room - thumb) * self.scroll / (content - room);
            let thick = (THUMB_WIDTH * self.scale).round();
            canvas.fill_rect(
                (left + width - thick - 3.0 * self.scale) as i32,
                (top + padding + at) as i32,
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
    excerpt: Excerpt,
    scroll: f32,
    /// Where in the view the reference was clicked: what leads to the
    /// note's own place in the book.
    from: (f32, f32),
    /// The height of the part of the view the note is read in, and
    /// where its top left corner is, at the last draw.
    room: f32,
    origin: (f32, f32),
}

impl NotePage {
    pub fn new(excerpt: Excerpt, from: (f32, f32)) -> Self {
        Self { excerpt, scroll: 0.0, from, room: 0.0, origin: (0.0, 0.0) }
    }

    fn in_note(&self, x: f32, y: f32) -> (f32, f32) {
        (x - self.origin.0, y - self.origin.1 + self.scroll.round())
    }

    /// The button went down on the page: a selection starts there.
    pub fn press(&mut self, session: &Session, x: f32, y: f32) {
        let (x, y) = self.in_note(x, y);
        session.select_in_excerpt(&mut self.excerpt, x, y, false);
    }

    /// The pointer moved with the button held: the selection runs to it.
    pub fn drag(&mut self, session: &Session, x: f32, y: f32) -> bool {
        let (x, y) = self.in_note(x, y);
        session.select_in_excerpt(&mut self.excerpt, x, y, true)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.excerpt.selected_text()
    }

    /// Drop the selection; `false` if there was none.
    pub fn clear_selection(&mut self) -> bool {
        let had = self.excerpt.selection().is_some();
        self.excerpt.clear_selection();
        had
    }

    pub fn from(&self) -> (f32, f32) {
        self.from
    }

    /// Move the note by `by` pixels, or by that many times what is in
    /// view if `pages`.
    pub fn scroll_by(&mut self, by: f32, pages: bool) {
        let by = if pages { by * self.room * 0.9 } else { by };
        self.scroll = scrolled(self.scroll, by, self.excerpt.size().1, self.room);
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
        if (self.excerpt.size().0 - column.w).abs() > 0.5 {
            session.refit(&mut self.excerpt, column.w);
        }
        let height = canvas.height() as f32;
        self.room = column.h;
        self.origin = (column.x, column.y);
        self.scroll = scrolled(self.scroll, 0.0, self.excerpt.size().1, self.room);
        canvas.clear(theme.background);
        session.paint_excerpt(&self.excerpt, canvas, (column.x, column.y - self.scroll.round()));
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
        let more = self.excerpt.size().1 > self.room + 0.5;
        let left = if more { "Note  ·  the wheel and the arrow keys move it" } else { "Note" };
        let right = if self.excerpt.selection().is_some() {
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
