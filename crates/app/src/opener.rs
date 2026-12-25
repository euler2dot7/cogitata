//! The screen a book is opened from: the books read before, and the
//! folders of the disk to look through for others.
//!
//! It has two parts. [`Listing`] is what is listed - rows and where
//! each leads - made from what a [`Library`] answers; it knows nothing
//! of pixels. [`Opener`] shows a listing: it draws the rows, keeps the
//! selection in view and says which row is at a point.

use std::path::{Path, PathBuf};

use cogitata_fonts::FontBackend;
use cogitata_locale::{say, trouble};
use cogitata_render::{draw_text, Canvas, Theme};

use crate::book;
use crate::chrome::{draw_panel_heading, elide, PANEL_PADDING, UI_BOLD, UI_FONT};
use crate::icons::{draw_icon, Icon, ICON_BOX};
use crate::library::Library;

/// Sizes in logical pixels.
const MAX_WIDTH: f32 = 760.0;
const ROW_PX: f32 = 14.5;
const SMALL_PX: f32 = 12.5;
const ROW_HEIGHT: f32 = 32.0;
/// What the second line of a row (where the book's file is) adds.
const SECOND_LINE: f32 = 17.0;
const ROW_PADDING: f32 = 10.0;

/// Where a row leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aim {
    /// The list of the books read before.
    Recent,
    /// What a folder holds.
    Folder(PathBuf),
    /// A book, to be opened.
    Book(PathBuf),
    /// A book whose file is gone: nowhere.
    Missing,
}

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    /// A second, smaller line: where the book's file is.
    pub below: Option<String>,
    /// At the right: the format, how long ago the book was read.
    pub detail: String,
    pub icon: Icon,
    pub aim: Aim,
}

/// What the screen lists: the recent books, or a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The folder listed; `None` for the recent books.
    pub folder: Option<PathBuf>,
    pub rows: Vec<Row>,
    /// How many rows at the top are ways elsewhere, before what is
    /// listed itself.
    pub ways: usize,
    /// Said under the rows: that there are none, or what went wrong.
    pub remark: Option<String>,
}

impl Listing {
    /// The books read before, with a way into the folders at the top.
    /// `reading` is the book in the window, which is left out.
    pub fn recent(library: &dyn Library, reading: Option<&Path>) -> Self {
        let home = library.home();
        let start = reading.and_then(Path::parent).map_or_else(|| home.clone(), Path::to_owned);
        let mut rows = vec![Row {
            title: say::BROWSE_FOLDERS.into(),
            below: None,
            detail: short(&start, &home),
            icon: Icon::Folder,
            aim: Aim::Folder(start),
        }];
        for recent in library.recent().into_iter().filter(|recent| Some(recent.path.as_path()) != reading) {
            let named = |title: String| if title.is_empty() { say::UNTITLED.into() } else { title };
            let title = match recent.title.trim() {
                "" => named(book::title_of(&recent.path)),
                title => title.to_owned(),
            };
            let format = book::named_format(&recent.path).map_or("", book::Format::label);
            let detail = match recent.missing {
                true => say::MISSING.into(),
                false => format!("{format}  ·  {}", ago(recent.age)),
            };
            let aim = if recent.missing { Aim::Missing } else { Aim::Book(recent.path.clone()) };
            rows.push(Row { title, below: Some(short(&recent.path, &home)), detail, icon: Icon::Page, aim });
        }
        let remark = (rows.len() == 1).then(|| say::NO_RECENT_BOOKS.into());
        Self { folder: None, rows, ways: 1, remark }
    }

    /// What a folder holds, with the ways out of it at the top.
    pub fn folder(library: &dyn Library, folder: &Path) -> Self {
        let home = library.home();
        let mut rows = vec![Row {
            title: say::RECENT_BOOKS.into(),
            below: None,
            detail: String::new(),
            icon: Icon::Back,
            aim: Aim::Recent,
        }];
        if let Some(parent) = folder.parent() {
            rows.push(Row {
                title: say::FOLDER_UP.into(),
                below: None,
                detail: short(parent, &home),
                icon: Icon::Up,
                aim: Aim::Folder(parent.to_owned()),
            });
        }
        let ways = rows.len();
        let mut remark = None;
        match library.folder(folder) {
            Ok(items) => rows.extend(items.into_iter().map(|item| {
                let format = book::named_format(&item.path).map_or("", book::Format::label);
                Row {
                    title: item.name,
                    below: None,
                    detail: if item.folder { String::new() } else { format.to_owned() },
                    icon: if item.folder { Icon::Folder } else { Icon::Page },
                    aim: if item.folder { Aim::Folder(item.path) } else { Aim::Book(item.path) },
                }
            })),
            Err(error) => remark = Some(say::cannot_read_folder(trouble(&error))),
        }
        if rows.len() == ways && remark.is_none() {
            remark = Some(say::EMPTY_FOLDER.into());
        }
        Self { folder: Some(folder.to_owned()), rows, ways, remark }
    }

    /// What the list is of, for the line above it.
    fn heading(&self, home: &Path) -> String {
        match &self.folder {
            Some(folder) => short(folder, home),
            None => say::RECENTLY_READ.into(),
        }
    }

    /// The row of a folder or a book that is listed.
    fn row_of(&self, path: &Path) -> Option<usize> {
        let leads_there = |row: &Row| matches!(&row.aim, Aim::Folder(aim) | Aim::Book(aim) if aim == path);
        self.rows.iter().skip(self.ways).position(leads_there).map(|at| at + self.ways)
    }

    /// The first row of what is listed, or the last way elsewhere if
    /// nothing is.
    fn first(&self) -> usize {
        self.ways.min(self.rows.len().saturating_sub(1))
    }
}

/// A path as it is said to a person: with `~` for the home folder.
fn short(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) if home != Path::new("/") => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

/// How long ago, in words.
fn ago(seconds: u64) -> String {
    let seconds = usize::try_from(seconds).unwrap_or(usize::MAX);
    let (hours, days) = (seconds / 3_600, seconds / 86_400);
    match (hours, days) {
        (0, _) => say::JUST_NOW.into(),
        (_, 0) => say::hours_ago(hours),
        (_, 1) => say::YESTERDAY.into(),
        (_, 2..=13) => say::days_ago(days),
        (_, 14..=59) => say::weeks_ago(days / 7),
        (_, 60..=729) => say::months_ago(days / 30),
        _ => say::years_ago(days / 365),
    }
}

/// The screen: a listing, the row selected in it and how it is scrolled.
#[derive(Debug)]
pub struct Opener {
    listing: Listing,
    /// The book in the window.
    reading: Option<PathBuf>,
    home: PathBuf,
    selected: usize,
    hovered: Option<usize>,
    /// Index of the first row shown.
    top: usize,
    /// The list is scrolled by the selection (keys) rather than by the
    /// wheel: the selected row is then kept in view.
    follow_selection: bool,
    // Geometry of the last draw, for hit-testing: the column, and the
    // rows shown (which, where each begins, how tall it is).
    column: (f32, f32),
    slots: Vec<(usize, f32, f32)>,
}

impl Opener {
    /// The screen on the recent books. `reading`: the book in the window.
    pub fn new(library: &dyn Library, reading: Option<&Path>) -> Self {
        let listing = Listing::recent(library, reading);
        // The first book, if there is one: Enter opens the one read before.
        let selected = listing.first();
        Self {
            listing,
            reading: reading.map(Path::to_owned),
            home: library.home(),
            selected,
            hovered: None,
            top: 0,
            follow_selection: true,
            column: (0.0, 0.0),
            slots: Vec::new(),
        }
    }

    fn show(&mut self, listing: Listing, selected: usize) {
        self.selected = selected.min(listing.rows.len().saturating_sub(1));
        self.listing = listing;
        (self.top, self.hovered, self.follow_selection) = (0, None, true);
        self.slots.clear();
    }

    #[cfg(test)]
    pub fn listing(&self) -> &Listing {
        &self.listing
    }

    #[cfg(test)]
    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn select(&mut self, row: usize) {
        self.selected = row.min(self.listing.rows.len().saturating_sub(1));
        self.follow_selection = true;
    }

    pub fn move_by(&mut self, delta: isize) {
        self.select(self.selected.saturating_add_signed(delta));
    }

    /// Rows that fit on screen (known after the first draw).
    pub fn page_len(&self) -> usize {
        self.slots.len().max(1)
    }

    /// Scroll the list by rows, leaving the selection where it is.
    pub fn scroll_by(&mut self, rows: isize) {
        self.top = self.top.saturating_add_signed(rows).min(self.listing.rows.len().saturating_sub(1));
        self.follow_selection = false;
    }

    /// Go where the selected row leads. A book is returned, to be
    /// opened; a folder or the recent books are listed in place of
    /// what is shown.
    pub fn enter(&mut self, library: &dyn Library) -> Option<PathBuf> {
        match self.listing.rows.get(self.selected)?.aim.clone() {
            Aim::Book(path) => return Some(path),
            Aim::Missing => {}
            Aim::Recent => self.show(Listing::recent(library, self.reading.as_deref()), 0),
            Aim::Folder(folder) => {
                // Going up, the folder come from is the one selected;
                // going in, the first thing in the folder.
                let from = self.listing.folder.take();
                let listing = Listing::folder(library, &folder);
                let came_from = from.and_then(|from| listing.row_of(&from));
                let selected = came_from.unwrap_or(listing.first());
                self.show(listing, selected);
            }
        }
        None
    }

    /// Step out: from a folder to the one it is in, and from the top
    /// of the disk to the recent books. `false` when there is nowhere
    /// to step out to (the caller then closes the screen).
    pub fn leave(&mut self, library: &dyn Library) -> bool {
        let Some(folder) = self.listing.folder.clone() else {
            return false;
        };
        let way_out = self.listing.rows.iter().position(|row| match &row.aim {
            Aim::Folder(aim) => folder.parent() == Some(aim.as_path()),
            _ => false,
        });
        self.select(way_out.unwrap_or(0));
        self.enter(library);
        true
    }

    /// The row at a point of the view.
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (left, width) = self.column;
        if x < left || x >= left + width {
            return None;
        }
        self.slots.iter().find(|&&(_, top, height)| y >= top && y < top + height).map(|&(row, ..)| row)
    }

    /// The pointer moved. Returns whether the screen looks different now.
    pub fn hover(&mut self, x: f32, y: f32) -> bool {
        let hovered = self.hit(x, y);
        std::mem::replace(&mut self.hovered, hovered) != hovered
    }

    pub fn draw(&mut self, canvas: &mut Canvas<'_>, fonts: &dyn FontBackend, theme: &Theme, scale: f32) {
        let (x, width, rule_y) =
            draw_panel_heading(canvas, fonts, theme, scale, MAX_WIDTH, say::OPEN_A_BOOK.text());
        self.column = (x, width);
        let (px, small) = (ROW_PX * scale, SMALL_PX * scale);
        let padding = ROW_PADDING * scale;
        let row_height = (ROW_HEIGHT * scale).round();
        let second = (SECOND_LINE * scale).round();
        let icon_room = (ICON_BOX + 8.0) * scale;

        // What is listed: the folder, its end kept if it is too long.
        let heading = self.listing.heading(&self.home);
        let heading_y = rule_y + row_height * 0.5 + small;
        let shown = keep_end(fonts, small, &heading, width);
        draw_text(canvas, fonts, UI_FONT, small, x, heading_y, &shown, theme.muted);

        let list_y = (heading_y + small * 0.9).round();
        let footer = small * 2.4;
        let list_bottom = canvas.height() as f32 - PANEL_PADDING * scale - footer;
        let rows = &self.listing.rows;
        let tall = |row: &Row| row_height + if row.below.is_some() { second } else { 0.0 };

        // Keep the selection in view: start no later than it, and no
        // earlier than lets it fit.
        self.top = self.top.min(rows.len().saturating_sub(1));
        if self.follow_selection {
            self.top = self.top.min(self.selected);
            while self.top < self.selected {
                let needed: f32 = rows[self.top..=self.selected].iter().map(tall).sum();
                if list_y + needed <= list_bottom {
                    break;
                }
                self.top += 1;
            }
        }

        self.slots.clear();
        let mut y = list_y;
        for (index, row) in rows.iter().enumerate().skip(self.top) {
            let height = tall(row);
            if y + height > list_bottom && index > self.top {
                break;
            }
            let shade = if index == self.selected {
                Some(theme.background.mix(theme.link, 44))
            } else if Some(index) == self.hovered {
                Some(theme.background.mix(theme.text, 14))
            } else {
                None
            };
            if let Some(shade) = shade {
                canvas.fill_rect(x as i32, y as i32, width as u32, height as u32, shade);
            }
            let gone = row.aim == Aim::Missing;
            let ink = if gone { theme.muted } else { theme.text };
            let quiet = theme.text.mix(theme.background, 110);
            let icon_at = (x + padding + ICON_BOX * scale / 2.0, y + row_height / 2.0);
            draw_icon(canvas, row.icon, icon_at, scale, if gone { theme.muted } else { quiet });
            let left = x + padding + icon_room;
            // What is said at the right has at most two fifths of the
            // row: the title is not given up for it.
            let detail = keep_end(fonts, small, &row.detail, (x + width - padding - left) * 0.4);
            let detail_width = fonts.text_width(UI_FONT, small, &detail);
            let baseline = y + (row_height + px * 0.7) / 2.0;
            let detail_x = x + width - padding - detail_width;
            draw_text(canvas, fonts, UI_FONT, small, detail_x, baseline, &detail, theme.muted);
            let room = (detail_x - left - px).max(px);
            // Books read before are named by their titles, which stand out.
            let font = if row.below.is_some() { UI_BOLD } else { UI_FONT };
            let title = elide(fonts, font, px, &row.title, room);
            draw_text(canvas, fonts, font, px, left, baseline, &title, ink);
            if let Some(below) = &row.below {
                let below = keep_end(fonts, small, below, x + width - padding - left);
                draw_text(canvas, fonts, UI_FONT, small, left, baseline + second, &below, theme.muted);
            }
            self.slots.push((index, y, height));
            y += height;
        }
        if let Some(remark) = &self.listing.remark {
            let remark = elide(fonts, UI_FONT, px, remark, width - 2.0 * padding);
            draw_text(canvas, fonts, UI_FONT, px, x + padding, y + row_height * 0.9, &remark, theme.muted);
        }

        // Scroll indicator.
        let shown = self.slots.len();
        if rows.len() > shown && shown > 0 {
            let track = list_bottom - list_y;
            let thumb = (track * shown as f32 / rows.len() as f32).max(16.0 * scale);
            let offset = (track - thumb) * self.top as f32 / (rows.len() - shown).max(1) as f32;
            let bar = (4.0 * scale).max(3.0);
            canvas.fill_rect(
                (x + width + 4.0 * scale) as i32,
                (list_y + offset.min(track - thumb)) as i32,
                bar as u32,
                thumb as u32,
                theme.muted,
            );
        }

        let hint = match self.listing.folder {
            Some(_) => say::KEYS_OPEN_FOLDER,
            None => say::KEYS_OPEN_RECENT,
        };
        let baseline = canvas.height() as f32 - PANEL_PADDING * scale;
        draw_text(canvas, fonts, UI_FONT, small, x, baseline, hint.text(), theme.muted);
    }
}

/// A path cut to a width at its start, where it says least: "…/a/b.pdf".
fn keep_end(fonts: &dyn FontBackend, px: f32, text: &str, width: f32) -> String {
    if fonts.text_width(UI_FONT, px, text) <= width {
        return text.to_owned();
    }
    let mut starts = text.char_indices().map(|(at, _)| at).skip(1);
    let fits = |from: &usize| fonts.text_width(UI_FONT, px, &text[*from..]) + px <= width;
    starts.find(fits).map_or_else(|| "\u{2026}".to_owned(), |from| format!("\u{2026}{}", &text[from..]))
}

#[cfg(test)]
pub mod tests {
    use std::io;

    use super::*;
    use crate::chrome::tests::BlockFont;
    use crate::library::{Item, Recent};

    /// A library of folders and books that are only names: `/home/me`
    /// with `books` (two books and a folder `old` with one) in it.
    #[derive(Debug, Default)]
    pub struct Shelves {
        pub recent: Vec<Recent>,
    }

    impl Library for Shelves {
        fn recent(&self) -> Vec<Recent> {
            self.recent.clone()
        }
        fn folder(&self, path: &Path) -> io::Result<Vec<Item>> {
            let item = |name: &str, folder| Item { name: name.into(), path: path.join(name), folder };
            match path.to_str() {
                Some("/") => Ok(vec![item("home", true)]),
                Some("/home") => Ok(vec![item("me", true)]),
                Some("/home/me") => Ok(vec![item("books", true)]),
                Some("/home/me/books") => {
                    Ok(vec![item("old", true), item("a.epub", false), item("b.pdf", false)])
                }
                Some("/home/me/books/old") => Ok(vec![item("c.djvu", false)]),
                Some("/home/me/books/empty") => Ok(Vec::new()),
                _ => Err(io::Error::new(io::ErrorKind::NotFound, "no such folder")),
            }
        }
        fn home(&self) -> PathBuf {
            "/home/me".into()
        }
    }

    pub fn read_before(path: &str, title: &str, age: u64, missing: bool) -> Recent {
        Recent { path: path.into(), title: title.into(), age, missing }
    }

    fn titles(opener: &Opener) -> Vec<&str> {
        opener.listing.rows.iter().map(|row| row.title.as_str()).collect()
    }

    #[test]
    fn recent_books_are_listed_without_the_one_being_read() {
        let library = Shelves {
            recent: vec![
                read_before("/home/me/books/a.epub", "Meditations", 30, false),
                read_before("/home/me/books/b.pdf", "", 3 * 86_400, false),
                read_before("/mnt/usb/Gone_book.fb2", "", 400 * 86_400, true),
                // No name of its own, and none to be made of its file's.
                read_before("/home/me/books/___.pdf", "", 500 * 86_400, false),
            ],
        };
        let opener = Opener::new(&library, Some(Path::new("/home/me/books/a.epub")));
        assert_eq!(titles(&opener), ["Browse folders", "b", "Gone book", "Untitled"]);
        assert_eq!(opener.selected(), 1, "the book read before this one");
        let rows = &opener.listing.rows;
        assert_eq!(rows[0].aim, Aim::Folder("/home/me/books".into()), "where the book being read is");
        assert_eq!((rows[0].detail.as_str(), rows[1].below.as_deref()), ("~/books", Some("~/books/b.pdf")));
        assert_eq!(rows[1].detail, "PDF  ·  3 days ago");
        assert_eq!((rows[2].detail.as_str(), &rows[2].aim), ("not found", &Aim::Missing));
        // With nothing read, the folders are the way, from home.
        let opener = Opener::new(&Shelves::default(), None);
        assert_eq!((titles(&opener), opener.selected()), (vec!["Browse folders"], 0));
        assert_eq!(opener.listing.rows[0].aim, Aim::Folder("/home/me".into()));
        assert!(opener.listing.remark.is_some());
    }

    #[test]
    fn folders_are_gone_into_and_out_of_and_a_book_is_what_comes_back() {
        let library = Shelves::default();
        let mut opener = Opener::new(&library, Some(Path::new("/home/me/books/a.epub")));
        assert_eq!(opener.enter(&library), None);
        assert_eq!(titles(&opener), ["Recent books", "Up", "old", "a.epub", "b.pdf"]);
        assert_eq!(opener.selected(), 2, "the first thing in the folder");
        assert_eq!(opener.enter(&library), None);
        assert_eq!((titles(&opener), opener.selected()), (vec!["Recent books", "Up", "c.djvu"], 2));
        assert_eq!(opener.enter(&library), Some("/home/me/books/old/c.djvu".into()));
        // Out again: the folder left is the one selected.
        assert!(opener.leave(&library));
        assert_eq!(
            (opener.listing.folder.as_deref(), opener.selected()),
            (Some(Path::new("/home/me/books")), 2)
        );
        assert!(opener.leave(&library) && opener.leave(&library) && opener.leave(&library));
        assert_eq!((titles(&opener), opener.selected()), (vec!["Recent books", "home"], 1));
        // From the top of the disk the way out is to the recent books,
        // and from those there is none.
        assert!(opener.leave(&library));
        assert_eq!(opener.listing.folder, None);
        assert!(!opener.leave(&library));
        // A folder that cannot be read says so, and can be left.
        opener.show(Listing::folder(&library, Path::new("/nowhere/at/all")), 0);
        assert!(opener.listing.remark.as_deref().unwrap().starts_with("This folder cannot be read"));
        assert_eq!(titles(&opener), ["Recent books", "Up"]);
        opener.show(Listing::folder(&library, Path::new("/home/me/books/empty")), 0);
        assert_eq!(opener.listing.remark.as_deref(), Some("No books and no folders here."));
    }

    #[test]
    fn rows_are_drawn_in_a_column_and_found_under_the_pointer() {
        let recent =
            (0..40).map(|n| read_before(&format!("/home/me/books/{n}.epub"), "", 60, false)).collect();
        let library = Shelves { recent };
        let mut opener = Opener::new(&library, None);
        let draw = |opener: &mut Opener| {
            let mut pixels = vec![0u32; 1000 * 600];
            let mut canvas = Canvas::new(&mut pixels, 1000, 600).unwrap();
            opener.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0);
        };
        draw(&mut opener);
        // A column 760 wide in the middle of the window.
        assert_eq!(opener.column, (120.0, 760.0));
        let (first, top, height) = opener.slots[0];
        assert_eq!((first, height), (0, 32.0));
        assert_eq!(opener.hit(500.0, top + 5.0), Some(0));
        assert_eq!(opener.hit(500.0, top + 32.0 + 40.0), Some(1), "a book's row has two lines");
        assert_eq!((opener.hit(50.0, top + 5.0), opener.hit(500.0, 10.0)), (None, None));
        assert!(opener.hover(500.0, top + 5.0) && !opener.hover(510.0, top + 6.0));
        // The selection is kept in view; the wheel moves the list alone.
        opener.select(30);
        draw(&mut opener);
        let shown: Vec<usize> = opener.slots.iter().map(|slot| slot.0).collect();
        assert!(shown.contains(&30) && !shown.contains(&0), "{shown:?}");
        assert_eq!(opener.page_len(), shown.len());
        opener.scroll_by(-100);
        draw(&mut opener);
        assert_eq!((opener.slots[0].0, opener.selected()), (0, 30));
    }

    #[test]
    fn times_and_paths_are_said_shortly() {
        let said: Vec<String> = [59, 3_600, 7_300, 86_400, 172_800, 14 * 86_400, 90 * 86_400, 800 * 86_400]
            .into_iter()
            .map(ago)
            .collect();
        let expected = [
            "just now",
            "1 hour ago",
            "2 hours ago",
            "yesterday",
            "2 days ago",
            "2 weeks ago",
            "3 months ago",
            "2 years ago",
        ];
        assert_eq!(said, expected);
        let home = Path::new("/home/me");
        assert_eq!(short(Path::new("/home/me"), home), "~");
        assert_eq!(short(Path::new("/home/me/a/b.pdf"), home), "~/a/b.pdf");
        assert_eq!(short(Path::new("/home/meme/b.pdf"), home), "/home/meme/b.pdf");
        assert_eq!(short(Path::new("/mnt/b.pdf"), Path::new("/")), "/mnt/b.pdf");
        // Seven pixels a character at 14: the end of a path is what is kept.
        assert_eq!(keep_end(&BlockFont, 14.0, "/a/b.pdf", 500.0), "/a/b.pdf");
        let cut = keep_end(&BlockFont, 14.0, "/very/long/way/down/to/the/book.pdf", 120.0);
        assert!(cut.starts_with('\u{2026}') && cut.ends_with("book.pdf") && cut.len() < 22, "{cut}");
    }
}
