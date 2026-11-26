//! A small menu that drops from the top bar: choices with a mark for
//! the one in force and the key that makes the same choice.

use cogitata_fonts::FontBackend;
use cogitata_render::{draw_text, Canvas, Theme};

use crate::chrome::{border, surface, UI_FONT};
use crate::command::Command;
use crate::icons::fill_shape;

/// Sizes in logical pixels.
const ROW_HEIGHT: f32 = 28.0;
const ROW_PX: f32 = 13.5;
const PADDING: f32 = 12.0;
const MARK_WIDTH: f32 = 18.0;
const RULE_SPACE: f32 = 9.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub label: &'static str,
    /// The key that does the same.
    pub keys: &'static str,
    /// The choice is the one in force.
    pub on: bool,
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

#[derive(Debug)]
pub struct Menu {
    items: Vec<MenuItem>,
    selected: usize,
    /// Where it hangs: its right edge and its top.
    right: f32,
    top: f32,
    // Geometry of the last draw, for hit-testing: the box, and the top
    // of each item.
    frame: (f32, f32, f32, f32),
    tops: Vec<f32>,
    row_height: f32,
}

impl Menu {
    /// A menu whose right edge is at `right`, hanging from `top`. The
    /// item in force is selected to begin with.
    pub fn new(items: Vec<MenuItem>, right: f32, top: f32) -> Self {
        let selected = items.iter().position(|item| item.on).unwrap_or(0);
        Self { items, selected, right, top, frame: (0.0, 0.0, 0.0, 0.0), tops: Vec::new(), row_height: 1.0 }
    }

    pub fn move_by(&mut self, delta: isize) {
        let last = self.items.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    /// The command of an item.
    pub fn command(&self, item: usize) -> Option<Command> {
        self.items.get(item).map(|item| item.command)
    }

    pub fn selected(&self) -> usize {
        self.selected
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
            MenuHit::Item(item) if item != self.selected => {
                self.selected = item;
                true
            }
            _ => false,
        }
    }

    pub fn draw(&mut self, canvas: &mut Canvas<'_>, fonts: &dyn FontBackend, theme: &Theme, scale: f32) {
        let px = ROW_PX * scale;
        let (padding, mark) = (PADDING * scale, MARK_WIDTH * scale);
        let rule_space = (RULE_SPACE * scale).round();
        // In a short window the rows are made lower, so that all fit.
        let groups = self.items.iter().skip(1).filter(|item| item.new_group).count() as f32;
        let room = canvas.height() as f32 - self.top - groups * rule_space - 16.0 * scale;
        let row_height =
            (ROW_HEIGHT * scale).min(room / self.items.len().max(1) as f32).max(px * 1.25).round();
        let labels =
            self.items.iter().map(|item| fonts.text_width(UI_FONT, px, item.label)).fold(0.0, f32::max);
        let keys = self.items.iter().map(|item| fonts.text_width(UI_FONT, px, item.keys)).fold(0.0, f32::max);
        let width = (padding + mark + labels + 2.0 * px + keys + padding).round();
        let height = self.items.len() as f32 * row_height + groups * rule_space + 8.0 * scale;
        // Kept inside the window.
        let left =
            (self.right - width).min(canvas.width() as f32 - width - 4.0 * scale).max(4.0 * scale).round();
        self.frame = (left, self.top, width, height);
        self.row_height = row_height;
        let line = border(theme);
        canvas.fill_rect(left as i32 - 1, self.top as i32, width as u32 + 2, height as u32 + 1, line);
        canvas.fill_rect(left as i32, self.top as i32, width as u32, height as u32, surface(theme));
        self.tops.clear();
        let mut y = self.top + 4.0 * scale;
        for (index, item) in self.items.iter().enumerate() {
            if item.new_group && index > 0 {
                let rule = (y + rule_space / 2.0) as i32;
                canvas.fill_rect(left as i32 + padding as i32, rule, (width - 2.0 * padding) as u32, 1, line);
                y += rule_space;
            }
            self.tops.push(y);
            if index == self.selected {
                let shade = surface(theme).mix(theme.link, 52);
                canvas.fill_rect(left as i32, y as i32, width as u32, row_height as u32, shade);
            }
            let baseline = y + (row_height + px * 0.7) / 2.0;
            // The choice in force: a dot in the accent colour.
            if item.on {
                let radius = 3.4 * scale;
                let corner =
                    (left + padding + mark / 2.0 - radius - 2.0 * scale, y + row_height / 2.0 - radius);
                fill_shape(canvas, corner, (2.0 * radius, 2.0 * radius), theme.link, |x, y| {
                    (x - radius).hypot(y - radius) <= radius
                });
            }
            draw_text(canvas, fonts, UI_FONT, px, left + padding + mark, baseline, item.label, theme.text);
            let keys_x = left + width - padding - fonts.text_width(UI_FONT, px, item.keys);
            draw_text(canvas, fonts, UI_FONT, px, keys_x, baseline, item.keys, theme.muted);
            y += row_height;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::tests::BlockFont;

    fn item(label: &'static str, on: bool, command: Command, new_group: bool) -> MenuItem {
        MenuItem { label, keys: "K", on, command, new_group }
    }

    #[test]
    fn hangs_inside_the_window_and_finds_its_items() {
        let items = vec![
            item("Fit whole page", false, Command::FitPage, false),
            item("Fit width", true, Command::FitWidth, false),
            item("Trim margins", true, Command::Trim, true),
        ];
        let mut menu = Menu::new(items, 390.0, 40.0);
        assert_eq!(menu.selected(), 1, "the choice in force");
        let mut pixels = vec![0u32; 400 * 300];
        let mut canvas = Canvas::new(&mut pixels, 400, 300).unwrap();
        menu.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0);
        let (left, top, width, height) = menu.frame;
        assert!(left >= 4.0 && left + width <= 396.0 && top == 40.0 && height > 90.0);
        // Rows of 28 pixels; the third lies below a line.
        let x = left + 20.0;
        assert_eq!(menu.hit(x, 50.0), MenuHit::Item(0));
        assert_eq!(menu.hit(x, 78.0), MenuHit::Item(1));
        assert_eq!(menu.hit(x, 100.0 + 9.0 + 12.0), MenuHit::Item(2));
        assert_eq!((menu.hit(x, 104.0), menu.hit(x, 20.0)), (MenuHit::Inside, MenuHit::Outside));
        assert_eq!(menu.command(2), Some(Command::Trim));
        // The pointer and the keys move the selection.
        assert!(menu.hover(x, 50.0) && !menu.hover(x, 52.0));
        menu.move_by(5);
        assert_eq!(menu.selected(), 2);
        menu.move_by(-9);
        assert_eq!(menu.selected(), 0);
    }
}
