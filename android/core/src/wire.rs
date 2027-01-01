//! What the two languages of the app share, written once.
//!
//! The Java side sends numbers and gets text back: which thing is asked,
//! what came of it, in which order the fields of a record stand. Every
//! such number is here and nowhere else. `Wire.java` is written from this
//! file ([`java`]), and a test fails when the one in the repository is
//! not what this file would write:
//!
//! ```text
//! cd android/core && COGITATA_WRITE_WIRE=1 cargo test wire   # writes it anew
//! ```
//!
//! What goes to the Java side as text is cut into fields and records by
//! two characters that no title or sentence holds.

use cogitata_locale::{say, Text};

use crate::book::{ENDINGS, FORMATS};

/// Between the fields of a record.
pub const FIELD: char = '\u{1f}';
/// Between records.
pub const RECORD: char = '\u{1e}';

/// A record of fields. What could be taken for a cut (any control
/// character, a line break in a title) is made a space.
pub fn record<S: AsRef<str>>(fields: &[S]) -> String {
    let mut out = String::new();
    for (number, field) in fields.iter().enumerate() {
        if number > 0 {
            out.push(FIELD);
        }
        out.extend(field.as_ref().chars().map(|ch| if ch.is_control() { ' ' } else { ch }));
    }
    out
}

/// Records, one after another.
pub fn records(all: impl IntoIterator<Item = String>) -> String {
    let mut out = String::new();
    for (number, one) in all.into_iter().enumerate() {
        if number > 0 {
            out.push(RECORD);
        }
        out.push_str(&one);
    }
    out
}

/// A name, its number, and what is said about it.
pub type Shared = (&'static str, i32, &'static [&'static str]);

/// Numbers with names, as constants here and as a list for the Java side.
macro_rules! numbers {
    ($(#[doc = $about:literal])* $module:ident { $($(#[doc = $doc:literal])* $name:ident = $value:literal,)* }) => {
        $(#[doc = $about])*
        pub mod $module {
            $($(#[doc = $doc])* pub const $name: i32 = $value;)*
            /// Every name here, for the Java side.
            pub const ALL: &[super::Shared] = &[$((stringify!($name), $value, &[$($doc),*])),*];
            /// What this group of numbers is.
            pub const ABOUT: &[&str] = &[$($about),*];
        }
    };
}

numbers! {
    /// What the app can ask of a book, by the number it sends.
    ask {
        /// On by a page, or by what the screen shows of a strip of pages.
        NEXT = 1,
        PREVIOUS = 2,
        TAP = 3,
        /// Back from where a link led.
        BACK = 4,
        /// To a share of the book: `x` is 0 to 1.
        SLIDE = 5,
        /// To an entry of the contents: `id` is its number, depth first.
        CONTENTS = 6,
        BOOKMARK = 7,
        /// To a bookmark or a highlight.
        TO_MARK = 8,
        REMOVE_MARK = 9,
        /// Use a quiet moment: look through a little more of the book
        /// for the list of places (`PLACES`), count the pages of one more
        /// chapter, or draw the fixed page that will be wanted next.
        QUIET = 10,
        /// To a page by its number, from 1: `id`.
        PAGE = 11,
        SELECT_WORD = 12,
        SELECT_TO = 13,
        DESELECT = 14,
        /// Highlight the selection: `id` is the colour, 0 to 3.
        HIGHLIGHT = 15,
        /// Another colour for a highlight: `x` is the colour.
        RECOLOUR = 16,
        /// To the place in the book of the note that is shown.
        TO_NOTE = 17,
        /// The reader's own font files have changed.
        NEW_FONT = 18,
        /// Start a selection at a point: it is drawn out from there. On
        /// fixed pages `id` says which end of the selection there is stays
        /// where it is, the other being drawn out anew: 1 its start, 2 its
        /// end (the lines of a page may be too low for a point to say it).
        SELECT_FROM = 19,
        /// Move what lies on a strip - fixed pages, or scrolled text -
        /// under the finger, by `x` and `y` pixels.
        MOVE = 20,
        /// Fixed pages larger (or smaller) by the factor `id` in
        /// thousandths, around the point `x`, `y`.
        LARGER = 21,
        /// Fixed pages as the reader has them fitted, after they were
        /// made larger.
        FIT = 22,
        /// The search is over: what it found is no longer marked.
        END_SEARCH = 23,
        /// The book is put aside for now (another app is in front): what
        /// was drawn to be at hand is let go, and drawn again when the
        /// page is painted again.
        REST = 24,
        /// Move the strip of scrolled text to where its travel
        /// (`field::TRAVEL`) is `id` hundredths of a pixel, as near as the
        /// book goes; the page is painted after it in any case. This is
        /// how the app has pictures of the strip painted where it wants
        /// them.
        STRIP = 25,
        /// From now on, list all the places where the words looked for
        /// stand (`list::FOUND`): the list is made in quiet moments.
        /// Nothing comes of it if no words are being looked for.
        PLACES = 26,
        /// To a place of that list: `id` is its number in it, from 0. The
        /// search goes on from there.
        TO_PLACE = 27,
    }
}

numbers! {
    /// What came of it: the lowest byte of the answer.
    came {
        /// Nothing to show for it.
        NOTHING = 0,
        /// The page looks different: paint it.
        CHANGED = 1,
        /// A link leads out of the book: the address can be asked for.
        OUTSIDE = 2,
        /// There is more to do in a quiet moment: ask again.
        MORE = 3,
        /// A highlight is at the point: its number is above the lowest byte.
        MARK = 4,
        /// A note of the book is ready to be shown where the reader is.
        NOTE = 5,
        /// The list of all the places found is worth asking for again: it
        /// has grown, or is complete. There may be more to do in a quiet
        /// moment.
        FOUND = 6,
    }
}

numbers! {
    /// Which list is asked for.
    list {
        CONTENTS = 0,
        BOOKMARKS = 1,
        HIGHLIGHTS = 2,
        /// All the places where the words looked for stand, as far as the
        /// book has been looked through. A row: the page, from 1; 1 if the
        /// search is at this place; the words with the text around them.
        FOUND = 3,
    }
}

numbers! {
    /// Which text is asked for.
    text {
        SELECTED = 0,
        /// Where the link tapped last leads, outside the book.
        ADDRESS = 1,
        /// The highlights, notes and bookmarks as a document.
        NOTES_FILE = 2,
        /// The note written on a highlight.
        NOTE = 3,
        /// The width and height of the note that is shown, in pixels.
        NOTE_SIZE = 4,
        /// What there is to say about the list of places: 1 if it is
        /// complete, and a sentence with how many there are. Empty while
        /// there is no such list.
        FOUND = 5,
    }
}

numbers! {
    /// Why a book was not opened: the digit before the words.
    refused {
        UNREADABLE = 0,
        WANTS_PASSWORD = 1,
        WRONG_PASSWORD = 2,
    }
}

numbers! {
    /// The fields of the record that says where the reader is, in order.
    field {
        /// The pages in view and how many there are: "12 / 340".
        LABEL = 0,
        /// How far into the book that is, 0 to 1.
        SHARE = 1,
        /// The part of the book the page is in.
        SECTION = 2,
        /// Yes and no, a bit each.
        FLAGS = 3,
        /// The place in the text, to come back to: four numbers.
        PLACE = 4,
        /// Something to tell the reader once.
        NOTICE = 5,
        /// The theme's paper, ink, muted, link and selection colours.
        COLOURS = 6,
        TITLE = 7,
        AUTHOR = 8,
        /// Pages in the book.
        PAGES = 9,
        /// The first page in view, from 0.
        FIRST_PAGE = 10,
        /// Pages of the part still to read, this one counted; empty
        /// where that is not known.
        LEFT = 11,
        /// Where the selection begins and ends on the screen: "x y x y",
        /// -1 for an end that is not in view; empty without a selection.
        SELECTION = 12,
        /// How far a tap at a side moves a strip (scrolled text, or
        /// fixed pages on one), in pixels; 0 where pages are turned.
        STEP = 13,
        /// The rows of the picture through which a strip of text shows,
        /// whole: the first and how many, "top rows". A picture taken
        /// with the strip moved on by as many rows goes on where this one
        /// ends, so the app can keep pictures and move them itself
        /// instead of having one painted for every frame. Empty where
        /// there is no such strip.
        WINDOW = 14,
        /// How far the strip has been moved in all since the book was
        /// opened, in pixels: where a picture of it belongs among others.
        TRAVEL = 15,
    }
}

numbers! {
    /// The bits of the flags.
    flag {
        CAN_GO_BACK = 1,
        BOOKMARKED = 2,
        /// The pages are pictures (a PDF, a scan), not text laid out.
        FIXED = 4,
        /// The pages of the book are still being counted.
        COUNTING = 8,
        SELECTING = 16,
        TWO_PAGES = 32,
        HAS_CONTENTS = 64,
        /// Fixed pages are larger than the reader has them fitted.
        ENLARGED = 128,
        /// What is read lies on a strip that moves under the finger:
        /// fixed pages not shown one whole page at a time, or scrolled text.
        MOVES = 256,
        /// There is something to do in a quiet moment.
        WORK = 512,
    }
}

numbers! {
    /// The numbers of the line that says how large the view is and how
    /// the reader wants the page, in order.
    line {
        /// In pixels.
        WIDTH = 0,
        HEIGHT = 1,
        /// Pixels to a density-independent pixel.
        DENSITY = 2,
        /// 0 light, 1 sepia, 2 dark, 3 black.
        THEME = 3,
        /// Text size in density-independent pixels.
        SIZE = 4,
        SPACING = 5,
        MARGINS = 6,
        /// 0 with serifs, 1 without, 2 the reader's own font files.
        TYPEFACE = 7,
        /// What the screen keeps for itself at each side, in pixels.
        LEFT = 8,
        TOP = 9,
        RIGHT = 10,
        BOTTOM = 11,
        /// How lines end at the right: 0 at one edge where words can be
        /// broken and as the words fall where they cannot, 1 always at one
        /// edge, 2 always as the words fall.
        ALIGN = 12,
        /// 1: words are broken at the ends of lines.
        HYPHENS = 13,
        /// 1: fixed pages are shown without their empty margins.
        TRIM = 14,
        /// 1: a fixed page is as wide as the view, not whole in it.
        FIT_WIDTH = 15,
        /// 1: what is read is scrolled as one strip - the text of a book,
        /// or its pages one after another - not turned page by page.
        SCROLL = 16,
        /// How many columns the text of a book is set in, side by side:
        /// 0 as many as are comfortable to read, 1 one, 2 two wherever
        /// two fit.
        COLUMNS = 17,
        /// 1: the line with the page number stands at the foot of the page;
        /// 0: it stands at the top, in what the screen keeps there.
        FOOT = 18,
    }
}

numbers! {
    /// What there is to choose from, where both sides have to know how much.
    choices {
        /// The smallest and the largest text, in density-independent pixels.
        SMALLEST = 10,
        LARGEST = 40,
        /// How many line spacings there are, and how many margins: each a
        /// step, from 0.
        SPACINGS = 9,
        MARGINS = 10,
        /// The least height of a screen on its side, in density-independent
        /// pixels, at which it is wide as an open book is - a tablet's, not a
        /// phone's: two pictures of pages are shown side by side there, and
        /// the reader's choice of scrolling is one of its own.
        WIDE_FROM = 520,
    }
}

/// The texts of the interface, by the names the Java side has for them,
/// in the order of their numbers.
pub const TEXTS: &[(&str, Text)] = &[
    ("OPEN_A_BOOK", say::OPEN_A_BOOK),
    ("RECENTLY_READ", say::RECENTLY_READ),
    ("NO_RECENT_BOOKS", say::NO_RECENT_BOOKS),
    ("CONTENTS", say::CONTENTS),
    ("BOOKMARKS", say::BOOKMARKS),
    ("HIGHLIGHTS", say::HIGHLIGHTS),
    ("NO_CONTENTS", say::NO_CONTENTS),
    ("NO_BOOKMARKS", say::NO_BOOKMARKS),
    ("NO_HIGHLIGHTS", say::NO_HIGHLIGHTS),
    ("SEARCH", say::SEARCH),
    ("APPEARANCE", say::APPEARANCE),
    ("THEME", say::LOOK_THEME),
    ("LIGHT", say::THEME_LIGHT),
    ("SEPIA", say::THEME_SEPIA),
    ("DARK", say::THEME_DARK),
    ("TEXT_SIZE", say::LOOK_TEXT_SIZE),
    ("FONT", say::LOOK_FONT),
    ("SERIF", say::FONT_SERIF),
    ("SANS", say::FONT_SANS),
    ("LINE_SPACING", say::LOOK_LINE_SPACING),
    ("MARGINS", say::LOOK_MARGINS),
    ("NARROW", say::MARGINS_NARROW),
    ("MEDIUM", say::MARGINS_MEDIUM),
    ("WIDE", say::MARGINS_WIDE),
    ("BACK", say::BACK),
    ("GO_TO_PAGE", say::GO_TO_PAGE),
    ("BOOKMARK_THIS_PAGE", say::BOOKMARK_THIS_PAGE),
    ("REMOVE_BOOKMARK", say::REMOVE_BOOKMARK),
    ("COPY", say::COPY),
    ("HIGHLIGHT", say::HIGHLIGHT),
    ("WRITE_NOTE", say::WRITE_NOTE),
    ("EDIT_NOTE", say::EDIT_NOTE),
    ("REMOVE_HIGHLIGHT", say::REMOVE_HIGHLIGHT),
    ("SEARCH_FOR_THIS", say::SEARCH_FOR_THIS),
    ("EXPORT_NOTES", say::EXPORT_NOTES),
    ("NOTHING_TO_EXPORT", say::NOTHING_TO_EXPORT),
    ("WRONG_PASSWORD", say::BOOK_WRONG_PASSWORD),
    ("MISSING", say::MISSING),
    ("REMOVE_FROM_LIST", say::REMOVE_FROM_LIST),
    ("BLACK", say::THEME_BLACK),
    ("AUTO", say::PAGES_AUTO),
    ("FONT_OWN", say::FONT_OWN),
    ("ALIGNMENT", say::LOOK_ALIGNMENT),
    ("JUSTIFIED", say::ALIGN_JUSTIFIED),
    ("LEFT", say::ALIGN_LEFT),
    ("HYPHENATION", say::LOOK_HYPHENATION),
    ("ON", say::SWITCH_ON),
    ("OFF", say::SWITCH_OFF),
    ("TAPS", say::LOOK_TAPS),
    ("ROTATION", say::LOOK_ROTATION),
    ("LOCKED", say::ROTATION_LOCKED),
    ("FIT", say::LOOK_FIT),
    ("FIT_PAGE", say::FIT_PAGE),
    ("FIT_WIDTH", say::FIT_WIDTH),
    ("WHOLE", say::MARGINS_WHOLE),
    ("TRIMMED", say::MARGINS_TRIMMED),
    ("SHOW_AS", say::LOOK_SHOW_AS),
    ("PAGES", say::LOOK_PAGES),
    ("TEXT", say::SHOW_TEXT),
    ("ADD_A_FOLDER", say::ADD_A_FOLDER),
    ("SORT_BY_NAME", say::SORT_BY_NAME),
    ("SHARE", say::SHARE),
    ("BRIGHTNESS", say::LOOK_BRIGHTNESS),
    ("OTHER_APPS", say::OTHER_APPS),
    ("BOOKS", say::BOOKS),
    ("SCROLLING", say::LOOK_SCROLLING),
    ("ONE", say::PAGE_ONE),
    ("TWO", say::PAGE_TWO),
    ("FOLDER_UP", say::FOLDER_UP),
    ("EMPTY_FOLDER", say::EMPTY_FOLDER),
    ("ALL_SETTINGS", say::ALL_SETTINGS),
    ("CONTROLS", say::SETTINGS_CONTROLS),
    ("COLUMNS", say::LOOK_COLUMNS),
    ("ONE_COLUMN", say::COLUMNS_ONE),
    ("TWO_COLUMNS", say::COLUMNS_TWO),
    ("TAPS_USUAL", say::TAPS_USUAL),
    ("TAPS_BOTH", say::TAPS_BOTH),
    ("TAPS_SWAPPED", say::TAPS_SWAPPED),
    ("VOLUME_KEYS", say::VOLUME_KEYS),
    ("LOCK_ROTATION", say::LOCK_ROTATION),
    ("CROP_MARGINS", say::CROP_MARGINS),
    ("RESET_DEFAULTS", say::RESET_DEFAULTS),
    ("FOUND_PLACES", say::DO_FOUND_PLACES),
    ("PRIVACY_POLICY", say::PRIVACY_POLICY),
    ("TOP", say::LOOK_TOP),
    ("TOP_STATUS", say::TOP_STATUS),
    ("TOP_INFO", say::TOP_INFO),
    ("TOP_EMPTY", say::TOP_EMPTY),
    ("TOP_WHOLE", say::TOP_WHOLE),
    ("SCROLL_SPEED", say::SCROLL_SPEED),
    ("SPEED_SLOW", say::SPEED_SLOW),
    ("SPEED_NORMAL", say::SPEED_NORMAL),
    ("SPEED_FAST", say::SPEED_FAST),
];

/// The texts of the interface in the language spoken, in the order of
/// their numbers. A text that goes on in a second line for the desktop's
/// keys is cut at its first: a phone has no such keys.
pub fn texts() -> String {
    records(TEXTS.iter().map(|(_, text)| text.text().lines().next().unwrap_or_default().to_owned()))
}

/// `Wire.java`, as it is to be.
pub fn java() -> String {
    let mut out = String::from(
        "// Written by the core (android/core/src/wire.rs). Do not change it here: change wire.rs, then\n\
         //   cd android/core && COGITATA_WRITE_WIRE=1 cargo test wire\n\
         package it.golovchenko.cogitata;\n\n\
         /** What the app and its core share: the numbers they call things by. */\n\
         final class Wire {\n    private Wire() {}\n\n",
    );
    let character = |ch: char| format!("\\u{:04x}", ch as u32);
    out.push_str("    /** Between the fields of a record, and between records. */\n");
    out.push_str(&format!("    static final String FIELD = \"{}\";\n", character(FIELD)));
    out.push_str(&format!("    static final String RECORD = \"{}\";\n\n", character(RECORD)));

    let said = |lines: &[&str]| lines.iter().map(|line| line.trim()).collect::<Vec<_>>().join(" ");
    let group = |out: &mut String, about: &[&str], prefix: &str, all: &[Shared]| {
        out.push_str(&format!("        // {}\n", said(about)));
        for (name, value, doc) in all {
            if !doc.is_empty() {
                out.push_str(&format!("        /** {} */\n", said(doc)));
            }
            out.push_str(&format!("        static final int {prefix}{name} = {value};\n"));
        }
    };

    out.push_str("    /** What is asked of a book and what comes of it. `Core` has these as its own. */\n");
    out.push_str("    static class Numbers {\n        Numbers() {}\n\n");
    group(&mut out, ask::ABOUT, "", ask::ALL);
    out.push('\n');
    group(&mut out, came::ABOUT, "", came::ALL);
    out.push('\n');
    group(&mut out, list::ABOUT, "LIST_", list::ALL);
    out.push('\n');
    group(&mut out, text::ABOUT, "TEXT_", text::ALL);
    out.push('\n');
    group(&mut out, refused::ABOUT, "REFUSED_", refused::ALL);
    out.push_str("    }\n\n");

    out.push_str("    /** The texts of the interface, by number. `T` has these as its own. */\n");
    out.push_str("    static class Texts {\n        Texts() {}\n\n");
    for (number, (name, _)) in TEXTS.iter().enumerate() {
        out.push_str(&format!("        static final int {name} = {number};\n"));
    }
    out.push_str(&format!("        static final int COUNT = {};\n    }}\n\n", TEXTS.len()));

    for (class, about, all, counted) in [
        ("Field", field::ABOUT, field::ALL, true),
        ("Flag", flag::ABOUT, flag::ALL, false),
        ("Line", line::ABOUT, line::ALL, true),
        ("Choices", choices::ABOUT, choices::ALL, false),
    ] {
        out.push_str(&format!("    static final class {class} {{\n        private {class}() {{}}\n\n"));
        group(&mut out, about, "", all);
        if counted {
            out.push_str(&format!("        static final int COUNT = {};\n", all.len()));
        }
        out.push_str("    }\n\n");
    }

    out.push_str(
        "    /** The formats of books: what each is called, and which endings of a file's name say it. */\n",
    );
    out.push_str("    static final class Format {\n        private Format() {}\n\n");
    for (number, (_, name, _, _)) in FORMATS.iter().enumerate() {
        let constant: String = name.to_uppercase();
        out.push_str(&format!("        static final int {constant} = {number};\n"));
    }
    let list = |items: Vec<String>| items.join(", ");
    let names = list(FORMATS.iter().map(|(_, name, _, _)| format!("\"{name}\"")).collect());
    let fixed = list(FORMATS.iter().map(|(_, _, fixed, _)| fixed.to_string()).collect());
    let as_text = list(FORMATS.iter().map(|(_, _, _, as_text)| as_text.to_string()).collect());
    let endings = list(ENDINGS.iter().map(|(ending, _)| format!("\"{ending}\"")).collect());
    let of = |wanted| FORMATS.iter().position(|(format, ..)| *format == wanted).unwrap_or(0).to_string();
    let formats = list(ENDINGS.iter().map(|(_, format)| of(*format)).collect());
    out.push_str(&format!("        static final String[] NAMES = {{{names}}};\n"));
    out.push_str("        /** Its pages are pictures, shown as printed. */\n");
    out.push_str(&format!("        static final boolean[] FIXED = {{{fixed}}};\n"));
    out.push_str("        /** It can be read as text laid out anew instead. */\n");
    out.push_str(&format!("        static final boolean[] AS_TEXT = {{{as_text}}};\n"));
    out.push_str("        /** The endings of files that are books, and the format each says. */\n");
    out.push_str(&format!("        static final String[] ENDINGS = {{{endings}}};\n"));
    out.push_str(&format!("        static final int[] OF_ENDING = {{{formats}}};\n"));
    out.push_str("    }\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_and_records_cannot_be_broken_by_what_is_in_them() {
        assert_eq!(record(&["a\tb", "two\nlines", "c\u{1f}d"]), "a b\u{1f}two lines\u{1f}c d");
        assert_eq!(records(["1".to_owned(), "2".to_owned()]), "1\u{1e}2");
        assert_eq!(records(Vec::new()), "");
    }

    #[test]
    fn the_numbers_of_the_wire_are_sound() {
        // Fields and the numbers of a line count from 0 without a gap, in the order written.
        for all in [field::ALL, line::ALL, list::ALL, text::ALL, came::ALL, refused::ALL] {
            assert!(all.iter().enumerate().all(|(number, (_, value, _))| *value == number as i32), "{all:?}");
        }
        // A flag is one bit, and no two are the same.
        let bits: i32 = flag::ALL.iter().map(|(_, value, _)| value).sum();
        assert!(flag::ALL.iter().all(|(_, value, _)| value.count_ones() == 1));
        assert_eq!(bits.count_ones() as usize, flag::ALL.len());
        // No two things to ask have one number, and what comes of them fits a byte.
        let mut asks: Vec<i32> = ask::ALL.iter().map(|(_, value, _)| *value).collect();
        asks.dedup();
        assert_eq!(asks.len(), ask::ALL.len());
        assert!(came::ALL.iter().all(|(_, value, _)| (0..256).contains(value)));
        // No two texts have one name.
        let mut names: Vec<&str> = TEXTS.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), TEXTS.len());
        // The texts are whole, one for each number, in the language spoken.
        assert_eq!(texts().split(RECORD).count(), TEXTS.len());
        assert!(texts().starts_with("Open a book") && texts().contains("No bookmarks yet.\u{1e}"));
    }

    /// D18: the Java side has the numbers the core has.
    #[test]
    fn the_java_side_of_the_wire_is_written_from_here() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../app/java/it/golovchenko/cogitata/Wire.java");
        if std::env::var_os("COGITATA_WRITE_WIRE").is_some() {
            std::fs::write(&file, java()).unwrap();
        }
        let there = std::fs::read_to_string(&file).unwrap_or_default();
        assert!(
            there == java(),
            "{} is not what wire.rs says. Write it anew:\n  cd android/core && COGITATA_WRITE_WIRE=1 cargo test wire",
            file.display()
        );
    }
}
