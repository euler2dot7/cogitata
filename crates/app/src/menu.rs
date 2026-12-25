//! A small menu: things to do, each with the key that does the same. It drops from a button of the top bar,
//! or comes up where the pointer is (the menu of the right button).

use std::borrow::Cow;

use cogitata_fonts::FontBackend;
use cogitata_locale::Text;
use cogitata_render::{draw_text, Canvas, Theme};

use crate::chrome::{border, draw_popup, elide, surface, UI_FONT};
use crate::command::Command;

/// Sizes in logical pixels.
const ROW_HEIGHT: f32 = 28.0;
const ROW_PX: f32 = 13.5;
const PADDING: f32 = 16.0;
const END_SPACE: f32 = 6.0;
const RULE_SPACE: f32 = 9.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub label: Text,
    /// The key that does the same.
    pub keys: Cow<'static, str>,
    pub command: Command,
    /// The item starts a new group: a line is drawn above it.
    pub new_group: bool,
}

/// What is at a point of the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuHit {
    Item(usize),
    /// The menu, but not an item of it.
    Inside,
    Outside,
}

/// Where a menu is put.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    /// Under a button: its right edge and its top are given.
    Under { right: f32, top: f32 },
    /// At the pointer: its corner is there, or as near as the window
    /// lets it be.
    At { x: f32, y: f32 },
}

#[derive(Debug)]
pub struct Menu {
    items: Vec<MenuItem>,
    /// The item the pointer or the keys are on, once they are on one.
    selected: Option<usize>,
    place: Place,
    // Geometry of the last draw, for hit-testing: the box, and the top
    // of each item.
    frame: (f32, f32, f32, f32),
    tops: Vec<f32>,
    row_height: f32,
}

impl Menu {
    /// A menu whose right edge is at `right`, hanging from `top`.
    pub fn new(items: Vec<MenuItem>, right: f32, top: f32) -> Self {
        Self::placed(items, Place::Under { right, top })
    }

    /// A menu that comes up at a point: the menu of the right button.
    pub fn at(items: Vec<MenuItem>, x: f32, y: f32) -> Self {
        Self::placed(items, Place::At { x, y })
    }

    fn placed(items: Vec<MenuItem>, place: Place) -> Self {
        Self { items, selected: None, place, frame: (0.0, 0.0, 0.0, 0.0), tops: Vec::new(), row_height: 1.0 }
    }

    pub fn move_by(&mut self, delta: isize) {
        let last = self.items.len().saturating_sub(1);
        self.selected = Some(self.selected.map_or(0, |item| item.saturating_add_signed(delta).min(last)));
    }

    /// Whether it hangs from the bar, rather than being at the pointer.
    pub fn hangs(&self) -> bool {
        matches!(self.place, Place::Under { .. })
    }

    /// The command of an item.
    pub fn command(&self, item: usize) -> Option<Command> {
        self.items.get(item).map(|item| item.command)
    }

    /// What the items say, in order.
    #[cfg(test)]
    pub fn labels(&self) -> Vec<&'static str> {
        self.items.iter().map(|item| item.label.text()).collect()
    }

    /// The command of the item the keys are on.
    pub fn chosen(&self) -> Option<Command> {
        self.command(self.selected?)
    }

    pub fn hit(&self, x: f32, y: f32) -> MenuHit {
        let (left, top, width, height) = self.frame;
        if x < left || x >= left + width || y < top || y >= top + height {
            return MenuHit::Outside;
        }
        let item = self.tops.iter().position(|&from| y >= from && y < from + self.row_height);
        item.map_or(MenuHit::Inside, MenuHit::Item)
    }

    /// The pointer moved: the item under it becomes the selected one.
    /// Returns whether the menu looks different now.
    pub fn hover(&mut self, x: f32, y: f32) -> bool {
        match self.hit(x, y) {
            MenuHit::Item(item) if self.selected != Some(item) => {
                self.selected = Some(item);
                true
            }
            _ => false,
        }
    }

    pub fn draw(&mut self, canvas: &mut Canvas<'_>, fonts: &dyn FontBackend, theme: &Theme, scale: f32) {
        let px = ROW_PX * scale;
        let (padding, end) = (PADDING * scale, END_SPACE * scale);
        let rule_space = (RULE_SPACE * scale).round();
        // In a short window the rows are made lower, so that all fit.
        let groups = self.items.iter().skip(1).filter(|item| item.new_group).count() as f32;
        let edge = 4.0 * scale;
        let (view_width, view_height) = (canvas.width() as f32, canvas.height() as f32);
        // Under a button it has the window below the button; at the
        // pointer, the whole window.
        let hangs_from = match self.place {
            Place::Under { top, .. } => top,
            Place::At { .. } => 0.0,
        };
        let room = view_height - hangs_from - groups * rule_space - 16.0 * scale;
        let row_height =
            (ROW_HEIGHT * scale).min(room / self.items.len().max(1) as f32).max(px * 1.25).round();
        let labels = self
            .items
            .iter()
            .map(|item| fonts.text_width(UI_FONT, px, item.label.text()))
            .fold(0.0, f32::max);
        let keys =
            self.items.iter().map(|item| fonts.text_width(UI_FONT, px, &item.keys)).fold(0.0, f32::max);
        // In a window too narrow for both, the keys are left out; in one
        // narrower still, the labels are cut short.
        let room = (view_width - 2.0 * edge).max(1.0);
        let with_keys = padding + labels + 4.0 * px + keys + padding <= room;
        let wanted = if with_keys { labels + 4.0 * px + keys } else { labels };
        let width = (padding + wanted + padding).min(room).round();
        let height = self.items.len() as f32 * row_height + groups * rule_space + 2.0 * end;
        // Kept inside the window. At the pointer it opens downwards
        // and to the right, and the other way where there is no room.
        let (wanted_left, top) = match self.place {
            Place::Under { right, top } => (right - width, top),
            Place::At { x, y } => {
                let left = if x + width + edge > view_width { x - width } else { x };
                let top = if y + height + edge > view_height { y - height } else { y };
                (left, top.min(view_height - height - edge).max(edge).round())
            }
        };
        let left = wanted_left.min(view_width - width - edge).max(edge).round();
        self.frame = (left, top, width, height);
        self.row_height = row_height;
        let line = border(theme);
        draw_popup(canvas, theme, scale, self.frame);
        self.tops.clear();
        let mut y = top + end;
        for (index, item) in self.items.iter().enumerate() {
            if item.new_group && index > 0 {
                let rule = (y + rule_space / 2.0) as i32;
                canvas.fill_rect(left as i32 + padding as i32, rule, (width - 2.0 * padding) as u32, 1, line);
                y += rule_space;
            }
            self.tops.push(y);
            if self.selected == Some(index) {
                let shade = surface(theme).mix(theme.link, 52);
                canvas.fill_rect(left as i32, y as i32, width as u32, row_height as u32, shade);
            }
            let baseline = y + (row_height + px * 0.7) / 2.0;
            let label = elide(fonts, UI_FONT, px, item.label.text(), width - 2.0 * padding);
            draw_text(canvas, fonts, UI_FONT, px, left + padding, baseline, &label, theme.text);
            if with_keys {
                let keys_x = left + width - padding - fonts.text_width(UI_FONT, px, &item.keys);
                draw_text(canvas, fonts, UI_FONT, px, keys_x, baseline, &item.keys, theme.muted);
            }
            y += row_height;
        }
    }
}

#[cfg(test)]
mod tests {
    use cogitata_locale::say;

    use super::*;
    use crate::chrome::tests::BlockFont;

    fn item(label: Text, command: Command, new_group: bool) -> MenuItem {
        MenuItem { label, keys: "K".into(), command, new_group }
    }

    #[test]
    fn hangs_inside_the_window_and_finds_its_items() {
        let items = vec![
            item(say::FITTED_PAGE, Command::FitPage, false),
            item(say::FITTED_WIDTH, Command::FitWidth, false),
            item(say::SEARCH, Command::Trim, true),
        ];
        let mut menu = Menu::new(items, 390.0, 40.0);
        assert_eq!(menu.chosen(), None, "nothing is chosen by itself");
        let mut pixels = vec![0u32; 400 * 300];
        let mut canvas = Canvas::new(&mut pixels, 400, 300).unwrap();
        menu.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0);
        let (left, top, width, height) = menu.frame;
        assert!(left >= 4.0 && left + width <= 396.0 && top == 40.0 && height > 90.0);
        // Rows of 28 pixels; the third lies below a line.
        let x = left + 20.0;
        assert_eq!(menu.hit(x, 52.0), MenuHit::Item(0));
        assert_eq!(menu.hit(x, 80.0), MenuHit::Item(1));
        assert_eq!(menu.hit(x, 102.0 + 9.0 + 12.0), MenuHit::Item(2));
        assert_eq!((menu.hit(x, 106.0), menu.hit(x, 20.0)), (MenuHit::Inside, MenuHit::Outside));
        assert_eq!(menu.command(2), Some(Command::Trim));
        // The pointer and the keys move the selection.
        assert!(menu.hover(x, 52.0) && !menu.hover(x, 54.0));
        menu.move_by(5);
        assert_eq!(menu.chosen(), Some(Command::Trim));
        menu.move_by(-9);
        assert_eq!(menu.chosen(), Some(Command::FitPage));
    }

    #[test]
    fn at_the_pointer_it_opens_where_there_is_room() {
        let items = || {
            vec![
                item(say::COPY, Command::Copy, false),
                item(say::HIGHLIGHT, Command::Highlight, false),
                item(say::SEARCH, Command::Search, true),
            ]
        };
        let frame = |x: f32, y: f32| {
            let mut menu = Menu::at(items(), x, y);
            let mut pixels = vec![0u32; 400 * 300];
            let mut canvas = Canvas::new(&mut pixels, 400, 300).unwrap();
            menu.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0);
            menu.frame
        };
        // In the open: its corner is at the pointer.
        let (left, top, width, height) = frame(50.0, 40.0);
        assert_eq!((left, top), (50.0, 40.0));
        assert!(width > 80.0 && height > 90.0);
        // By the right and the bottom edges: to the left of the
        // pointer, and above it.
        let (left, top, ..) = frame(390.0, 290.0);
        assert_eq!((left, top), (390.0 - width, 290.0 - height));
        // In a corner too small either way: inside the window all the same.
        let mut menu = Menu::at(items(), 50.0, 60.0);
        let mut pixels = vec![0u32; 120 * 100];
        let mut canvas = Canvas::new(&mut pixels, 120, 100).unwrap();
        menu.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0);
        let (left, top, width, height) = menu.frame;
        assert!(left >= 4.0 && top >= 4.0 && top + height <= 100.0, "{:?}", menu.frame);
        assert_eq!(menu.hit(left + 20.0, top + 10.0), MenuHit::Item(0));
        // Too narrow for labels and keys side by side (in a language of
        // long words, say): the keys are left out, and it is inside still.
        assert!(left + width <= 116.0 && width > 80.0, "{:?}", menu.frame);
        // Narrower than the labels alone: as wide as the window lets it be.
        let mut pixels = vec![0u32; 60 * 100];
        let mut canvas = Canvas::new(&mut pixels, 60, 100).unwrap();
        menu.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0);
        assert_eq!((menu.frame.0, menu.frame.2), (4.0, 52.0));
    }
}
