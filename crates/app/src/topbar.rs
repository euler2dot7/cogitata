//! The bar across the top of the window.
//!
//! It stays out of the way while reading: it appears when the pointer
//! reaches the top edge and goes away when the pointer leaves or a key is
//! pressed. It holds very little: at the left the button of the side
//! panel, in the middle the book's title and where the reader is, at
//! the right the bookmark and a menu with everything else. Resting the
//! pointer on a button names it and its key.

use std::time::{Duration, Instant};

use cogitata_fonts::FontBackend;
use cogitata_render::{draw_text, Canvas, Theme};

use crate::chrome::{border, elide, surface, UI_FONT};
use crate::command::Command;
use crate::icons::{draw_icon, fill_shape, in_rounded_rect, Icon};

/// Sizes in logical pixels.
const HEIGHT: f32 = 40.0;
const BUTTON_WIDTH: f32 = 36.0;
const EDGE: f32 = 6.0;
const TITLE_PX: f32 = 13.5;
/// The hidden bar appears when the pointer comes this close to the top...
const REVEAL: f32 = 22.0;
/// ...and the shown bar stays until the pointer is this far below it.
const LINGER: f32 = 10.0;
/// A button is named after the pointer has rested on it this long.
const TOOLTIP_DELAY: Duration = Duration::from_millis(450);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarButton {
    Sidebar,
    Bookmark,
    /// Opens the menu with everything else.
    Menu,
}

impl BarButton {
    const ALL: [BarButton; 3] = [BarButton::Sidebar, BarButton::Bookmark, BarButton::Menu];

    /// What pressing the button does: the same command its key gives.
    pub fn command(self) -> Command {
        match self {
            BarButton::Sidebar => Command::Sidebar,
            BarButton::Bookmark => Command::Bookmark,
            BarButton::Menu => Command::ViewMenu,
        }
    }

    /// What the button is and its key, for the tooltip.
    fn hint(self) -> &'static str {
        match self {
            BarButton::Sidebar => "Contents, bookmarks, highlights  (T)",
            BarButton::Bookmark => "Bookmark this page  (B)",
            BarButton::Menu => "Menu: search, view, colours, help  (V)",
        }
    }
}

/// What the bar shows of the book and the reader's state.
#[derive(Debug, Clone, Copy)]
pub struct BarState<'a> {
    pub title: &'a str,
    /// Where the reader is: "241 / 721", "12%".
    pub place: &'a str,
    pub bookmarked: bool,
}

#[derive(Debug)]
pub struct TopBar {
    visible: bool,
    /// Shown on request rather than by the pointer: stays until hidden,
    /// wherever the pointer goes.
    pinned: bool,
    hovered: Option<BarButton>,
    /// Since when the pointer has been on the hovered button, and
    /// whether its name has been shown.
    hovered_since: Option<Instant>,
    named: bool,
    /// View width and display scale at the last draw, for hit-testing.
    width: f32,
    scale: f32,
}

impl Default for TopBar {
    fn default() -> Self {
        Self {
            visible: false,
            pinned: false,
            hovered: None,
            hovered_since: None,
            named: false,
            width: 0.0,
            scale: 1.0,
        }
    }
}

impl TopBar {
    /// Show the bar and keep it until [`TopBar::hide`]: used at start-up,
    /// so that the bar is seen once and can be found again.
    pub fn show(&mut self) {
        (self.visible, self.pinned) = (true, true);
    }

    /// Hide the bar; returns whether it was showing.
    pub fn hide(&mut self) -> bool {
        self.hovered = None;
        self.hovered_since = None;
        self.pinned = false;
        std::mem::take(&mut self.visible)
    }

    pub fn is_shown(&self) -> bool {
        self.visible
    }

    /// The bar's height in pixels.
    pub fn height(&self) -> f32 {
        (HEIGHT * self.scale).round()
    }

    /// Whether a point is on the visible bar.
    pub fn contains(&self, y: f32) -> bool {
        self.visible && y < HEIGHT * self.scale
    }

    /// The pointer moved (no button held). Returns whether the bar looks
    /// different now and must be redrawn.
    pub fn pointer(&mut self, x: f32, y: f32, now: Instant) -> bool {
        let reach = if self.visible { HEIGHT + LINGER } else { REVEAL };
        let visible = self.pinned || (y >= 0.0 && y < reach * self.scale);
        let hovered = if visible { self.button_at(x, y) } else { None };
        let changed = (visible, hovered) != (self.visible, self.hovered);
        if hovered != self.hovered {
            self.hovered_since = hovered.map(|_| now);
            self.named = false;
        }
        (self.visible, self.hovered) = (visible, hovered);
        changed
    }

    /// When the hovered button's name is due to appear, if it has not.
    pub fn tooltip_due(&self) -> Option<Instant> {
        self.hovered_since.filter(|_| !self.named && self.visible).map(|since| since + TOOLTIP_DELAY)
    }

    /// Do not name the hovered button (something lies over the place
    /// its name would appear in).
    pub fn hold_tooltip(&mut self) {
        self.hovered_since = None;
    }

    /// Where a button is: its left edge and width.
    pub fn place_of(&self, button: BarButton) -> (f32, f32) {
        let (step, edge) = (BUTTON_WIDTH * self.scale, EDGE * self.scale);
        let left = match button {
            BarButton::Sidebar => edge,
            BarButton::Bookmark => self.width - edge - 2.0 * step,
            BarButton::Menu => self.width - edge - step,
        };
        (left.max(edge), step)
    }

    pub fn button_at(&self, x: f32, y: f32) -> Option<BarButton> {
        if !self.contains(y) {
            return None;
        }
        // In a window too narrow for three buttons the leftmost wins.
        BarButton::ALL.into_iter().find(|&button| {
            let (left, width) = self.place_of(button);
            x >= left && x < left + width
        })
    }

    /// Draw the bar if it is showing.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<'_>,
        fonts: &dyn FontBackend,
        theme: &Theme,
        scale: f32,
        state: &BarState<'_>,
        now: Instant,
    ) {
        (self.width, self.scale) = (canvas.width() as f32, scale);
        if !self.visible {
            return;
        }
        let height = (HEIGHT * scale).round();
        let step = BUTTON_WIDTH * scale;
        let middle = height / 2.0;
        canvas.fill_rect(0, 0, canvas.width(), height as u32, surface(theme));
        canvas.fill_rect(0, height as i32, canvas.width(), 1, border(theme));

        for button in BarButton::ALL {
            let (left, width) = self.place_of(button);
            if self.hovered == Some(button) {
                let inset = 3.0 * scale;
                let (w, h) = (width - 2.0 * inset, height - 2.0 * inset);
                let shade = surface(theme).mix(theme.text, 30);
                fill_shape(canvas, (left + inset, inset), (w, h), shade, |x, y| {
                    in_rounded_rect(x, y, (0.0, 0.0, w, h), 6.0 * scale)
                });
            }
            let centre = (left + width / 2.0, middle);
            match button {
                BarButton::Sidebar => draw_icon(canvas, Icon::Sidebar, centre, scale, theme.text),
                BarButton::Menu => draw_icon(canvas, Icon::More, centre, scale, theme.text),
                BarButton::Bookmark => {
                    let color = if state.bookmarked { theme.link } else { theme.text };
                    draw_icon(canvas, Icon::Bookmark { solid: state.bookmarked }, centre, scale, color);
                }
            }
        }

        // The title and, after it and fainter, where the reader is:
        // centred, unless the buttons are in the way.
        let px = TITLE_PX * scale;
        let free_left = EDGE * scale + step + px;
        let free_right = self.width - EDGE * scale - 2.0 * step - px;
        let room = free_right - free_left;
        if room >= 60.0 * scale {
            let gap = px;
            let place_width = fonts.text_width(UI_FONT, px, state.place);
            // The place is short and always kept; the title gives way.
            let title = elide(fonts, UI_FONT, px, state.title, (room - place_width - gap).max(0.0));
            let title_width =
                if title.chars().count() > 1 { fonts.text_width(UI_FONT, px, &title) } else { 0.0 };
            let total = title_width + if title_width > 0.0 { gap } else { 0.0 } + place_width;
            let x = ((self.width - total) / 2.0).min(free_right - total).max(free_left).round();
            let baseline = middle + px * 0.36;
            if title_width > 0.0 {
                let color = theme.text.mix(theme.background, 50);
                draw_text(canvas, fonts, UI_FONT, px, x, baseline, &title, color);
            }
            if place_width <= room {
                draw_text(
                    canvas,
                    fonts,
                    UI_FONT,
                    px,
                    x + total - place_width,
                    baseline,
                    state.place,
                    theme.muted,
                );
            }
        }

        // The name of the button the pointer rests on, under it.
        let due = self.hovered_since.is_some_and(|since| now >= since + TOOLTIP_DELAY);
        if let (Some(button), true) = (self.hovered, due) {
            self.named = true;
            let (x, width) = self.place_of(button);
            let text = button.hint();
            let small = 12.5 * scale;
            let (w, h) = (fonts.text_width(UI_FONT, small, text) + 16.0 * scale, 24.0 * scale);
            let limit = (self.width - w - 4.0 * scale).max(4.0 * scale);
            let left = (x + width / 2.0 - w / 2.0).clamp(4.0 * scale, limit);
            let top = height + 5.0 * scale;
            let (box_colour, text_colour) = (theme.text.mix(theme.background, 30), theme.background);
            fill_shape(canvas, (left, top), (w, h), box_colour, |x, y| {
                in_rounded_rect(x, y, (0.0, 0.0, w, h), 5.0 * scale)
            });
            draw_text(canvas, fonts, UI_FONT, small, left + 8.0 * scale, top + h * 0.68, text, text_colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(width: f32) -> TopBar {
        let mut bar = TopBar { width, ..TopBar::default() };
        bar.show();
        bar
    }

    #[test]
    fn three_buttons_at_any_width() {
        use BarButton::*;
        for width in [1200.0, 480.0, 360.0, 200.0] {
            let bar = bar(width);
            assert_eq!(bar.button_at(10.0, 10.0), Some(Sidebar), "{width}");
            assert_eq!(bar.button_at(width - 10.0, 10.0), Some(Menu));
            assert_eq!(bar.button_at(width - 50.0, 10.0), Some(Bookmark));
            assert_eq!((bar.button_at(width / 2.0, 10.0), bar.button_at(10.0, 100.0)), (None, None));
        }
        assert_eq!(BarButton::Menu.command(), Command::ViewMenu);
    }

    #[test]
    fn a_button_is_named_after_the_pointer_rests_on_it() {
        let mut bar = bar(800.0);
        let start = Instant::now();
        assert!(bar.pointer(10.0, 10.0, start));
        assert_eq!(bar.tooltip_due(), Some(start + TOOLTIP_DELAY));
        // Staying on the same button does not start the wait again.
        assert!(!bar.pointer(12.0, 11.0, start + Duration::from_millis(100)));
        assert_eq!(bar.tooltip_due(), Some(start + TOOLTIP_DELAY));
        // Off the buttons, or with a menu over the place: nothing is due.
        bar.pointer(400.0, 10.0, start + Duration::from_millis(200));
        assert_eq!(bar.tooltip_due(), None);
        bar.pointer(10.0, 10.0, start);
        bar.hold_tooltip();
        assert_eq!(bar.tooltip_due(), None);
    }
}
