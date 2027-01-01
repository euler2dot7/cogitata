//! The line along the bottom of the view: how far into the book the
//! reader is, cut into the book's chapters.
//!
//! At rest it is a few pixels high and says two things at a glance:
//! where one is, and how long the chapter in hand still runs. Under a
//! pointer (a window has one) it grows, names the chapter pointed at,
//! and a click goes there.

use cogitata_model::{Locator, TocEntry};
use cogitata_render::{Canvas, Theme};

use crate::Session;

/// Heights in logical pixels: at rest, and under the pointer.
const RESTING: f32 = 3.0;
const RAISED: f32 = 12.0;
/// The pointer wakes the line this close to the bottom edge.
const REACH: f32 = 16.0;
/// Chapter marks nearer to each other than this are drawn as one.
const MARK_SPACING: f32 = 4.0;
/// How much of the ink is in the part of the line that is still to read,
/// of 255: a hint of it in a window; more where the line is to be seen
/// from further away ([`ProgressLine::clearer`]).
const TRACK: u8 = 34;
const CLEARER_TRACK: u8 = 72;

/// Where a chapter or part begins.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// How far into the book, 0 to 1.
    pub at: f32,
    /// 0 for the book's main divisions, 1 for those within them.
    pub depth: usize,
    pub title: String,
}

/// Where the book's chapters and parts begin: the first two levels of
/// its table of contents, each as a share of the book. In a book of
/// fixed pages that is the page an entry leads to; in a book of text,
/// how much of the text lies before its chapter.
pub fn marks(session: &Session) -> Vec<Mark> {
    let pages = session.book().pages();
    let mut marks = Vec::new();
    TocEntry::walk(session.toc(), &mut |depth, entry| {
        let at = match pages {
            // Fixed pages: the page the entry leads to ("page-12").
            Some(source) => {
                let named = entry.target.anchor.as_deref().and_then(|anchor| anchor.strip_prefix("page-"));
                let page = named.and_then(|number| number.parse::<usize>().ok()).map_or_else(
                    || source.page_at(&Locator::chapter_start(entry.target.chapter)),
                    |n| n.saturating_sub(1),
                );
                page as f32 / source.page_count().max(1) as f32
            }
            None => session.chapter_fraction(entry.target.chapter),
        };
        marks.push(Mark { at, depth, title: entry.title.clone() });
    });
    marks
}

/// How far the reader is, 0 to 1, for the line: in a book of text by
/// how much of it lies before the page in view; in a book of fixed
/// pages - `fixed` is the last page in view, from 0, and how many there
/// are - by the pages read to the end of that one.
pub fn read(session: &Session, fixed: Option<(usize, usize)>) -> f32 {
    match fixed {
        Some((last, count)) => ((last + 1) as f32 / count.max(1) as f32).clamp(0.0, 1.0),
        None => session.page_info().progress,
    }
}

#[derive(Debug, Default)]
pub struct ProgressLine {
    marks: Vec<Mark>,
    /// Where along the line the pointer is, while it is on it.
    pointed: Option<f32>,
    /// The view's size and scale at the last draw, for the pointer.
    view: (f32, f32),
    scale: f32,
    /// How much of the ink is in the part still to read.
    track: u8,
}

impl ProgressLine {
    /// `marks` in the order of the book; deeper divisions than the
    /// second level are left out.
    pub fn new(mut marks: Vec<Mark>) -> Self {
        marks.retain(|mark| mark.depth <= 1 && (0.0..=1.0).contains(&mark.at));
        marks.sort_by(|a, b| a.at.total_cmp(&b.at));
        Self { marks, pointed: None, view: (0.0, 0.0), scale: 1.0, track: TRACK }
    }

    /// A line for a screen that is read in the hand, in daylight: the part
    /// still to read is darker, so that the cuts between chapters show on
    /// it as they do on the part that is read.
    pub fn clearer(mut self) -> Self {
        self.track = CLEARER_TRACK;
        self
    }

    /// The pointer moved; `true` if the line looks different now.
    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        let near = self.view.1 > 0.0 && y >= self.view.1 - REACH * self.scale && y <= self.view.1;
        let pointed = near.then(|| (x / self.view.0.max(1.0)).clamp(0.0, 1.0));
        std::mem::replace(&mut self.pointed, pointed) != pointed
    }

    pub fn leave(&mut self) -> bool {
        self.pointed.take().is_some()
    }

    /// How far into the book the pointer points, while on the line.
    pub fn pointed(&self) -> Option<f32> {
        self.pointed
    }

    /// The division a place in the book is in.
    pub fn title_at(&self, at: f32) -> Option<&str> {
        self.marks.iter().rev().find(|mark| mark.at <= at + 1e-4).map(|mark| mark.title.as_str())
    }

    /// Draw the line; `progress` is how far the reader is, 0 to 1.
    pub fn draw(&mut self, canvas: &mut Canvas<'_>, theme: &Theme, scale: f32, progress: f32) {
        let (width, height) = (canvas.width() as f32, canvas.height() as f32);
        (self.view, self.scale) = ((width, height), scale);
        let thick = ((if self.pointed.is_some() { RAISED } else { RESTING }) * scale).round().max(2.0);
        let top = (height - thick) as i32;
        let track = theme.background.mix(theme.text, self.track);
        let done = theme.background.mix(theme.link, 190);
        let reached = (width * progress.clamp(0.0, 1.0)).round();
        canvas.fill_rect(0, top, width as u32, thick as u32, track);
        canvas.fill_rect(0, top, reached as u32, thick as u32, done);
        // Chapters are cut apart by notches in the page's own colour:
        // whole ones between the main divisions, half ones within.
        let notch = scale.round().max(1.0) as u32;
        let mut last = f32::MIN;
        for mark in self.marks.iter().filter(|mark| mark.at > 0.0) {
            let x = (mark.at * width).round();
            if x - last < MARK_SPACING * scale {
                continue;
            }
            last = x;
            let cut = if mark.depth == 0 { thick } else { (thick / 2.0).ceil() };
            canvas.fill_rect(x as i32, top, notch, cut as u32, theme.background);
        }
        // Where a click would go.
        if let Some(pointed) = self.pointed {
            let x = (pointed * width).round() as i32 - notch as i32;
            canvas.fill_rect(
                x,
                top - (2.0 * scale) as i32,
                notch * 2,
                thick as u32 + (2.0 * scale) as u32,
                theme.text,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(at: f32, depth: usize, title: &str) -> Mark {
        Mark { at, depth, title: title.to_owned() }
    }

    #[test]
    fn names_chapters_and_follows_the_pointer() {
        let marks =
            vec![mark(0.5, 0, "Two"), mark(0.0, 0, "One"), mark(0.75, 1, "Two, b"), mark(0.8, 2, "deep")];
        let mut line = ProgressLine::new(marks);
        assert_eq!(
            (line.title_at(0.2), line.title_at(0.5), line.title_at(0.9)),
            (Some("One"), Some("Two"), Some("Two, b"))
        );
        let mut pixels = vec![0u32; 200 * 100];
        let mut canvas = Canvas::new(&mut pixels, 200, 100).unwrap();
        line.draw(&mut canvas, &Theme::LIGHT, 1.0, 0.25);
        // Three pixels high: read to a quarter, cut at the half.
        let row = |y: usize, x: usize| pixels[y * 200 + x];
        let background = Theme::LIGHT.background.to_pixel();
        assert_ne!(row(98, 10), row(98, 60), "read and unread differ");
        assert_eq!((row(96, 10), row(98, 100)), (0, background), "nothing above the line; the notch");
        assert_ne!(row(99, 150), background, "a division within is cut only half-way down");
        // The pointer near the bottom raises it and says where it points.
        assert!(!line.pointer(100.0, 50.0) && line.pointed().is_none());
        assert!(line.pointer(150.0, 95.0));
        assert_eq!(line.pointed(), Some(0.75));
        let mut canvas = Canvas::new(&mut pixels, 200, 100).unwrap();
        line.draw(&mut canvas, &Theme::LIGHT, 1.0, 0.25);
        assert_ne!(pixels[90 * 200 + 10], background, "raised");
        assert!(line.leave() && !line.leave());
    }
}
