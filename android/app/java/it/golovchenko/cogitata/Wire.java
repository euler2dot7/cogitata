// Written by the core (android/core/src/wire.rs). Do not change it here: change wire.rs, then
//   cd android/core && COGITATA_WRITE_WIRE=1 cargo test wire
package it.golovchenko.cogitata;

/** What the app and its core share: the numbers they call things by. */
final class Wire {
    private Wire() {}

    /** Between the fields of a record, and between records. */
    static final String FIELD = "\u001f";
    static final String RECORD = "\u001e";

    /** What is asked of a book and what comes of it. `Core` has these as its own. */
    static class Numbers {
        Numbers() {}

        // What the app can ask of a book, by the number it sends.
        /** On by a page, or by what the screen shows of a strip of pages. */
        static final int NEXT = 1;
        static final int PREVIOUS = 2;
        static final int TAP = 3;
        /** Back from where a link led. */
        static final int BACK = 4;
        /** To a share of the book: `x` is 0 to 1. */
        static final int SLIDE = 5;
        /** To an entry of the contents: `id` is its number, depth first. */
        static final int CONTENTS = 6;
        static final int BOOKMARK = 7;
        /** To a bookmark or a highlight. */
        static final int TO_MARK = 8;
        static final int REMOVE_MARK = 9;
        /** Use a quiet moment: look through a little more of the book for the list of places (`PLACES`), count the pages of one more chapter, or draw the fixed page that will be wanted next. */
        static final int QUIET = 10;
        /** To a page by its number, from 1: `id`. */
        static final int PAGE = 11;
        static final int SELECT_WORD = 12;
        static final int SELECT_TO = 13;
        static final int DESELECT = 14;
        /** Highlight the selection: `id` is the colour, 0 to 3. */
        static final int HIGHLIGHT = 15;
        /** Another colour for a highlight: `x` is the colour. */
        static final int RECOLOUR = 16;
        /** To the place in the book of the note that is shown. */
        static final int TO_NOTE = 17;
        /** The reader's own font files have changed. */
        static final int NEW_FONT = 18;
        /** Start a selection at a point: it is drawn out from there. On fixed pages `id` says which end of the selection there is stays where it is, the other being drawn out anew: 1 its start, 2 its end (the lines of a page may be too low for a point to say it). */
        static final int SELECT_FROM = 19;
        /** Move what lies on a strip - fixed pages, or scrolled text - under the finger, by `x` and `y` pixels. */
        static final int MOVE = 20;
        /** Fixed pages larger (or smaller) by the factor `id` in thousandths, around the point `x`, `y`. */
        static final int LARGER = 21;
        /** Fixed pages as the reader has them fitted, after they were made larger. */
        static final int FIT = 22;
        /** The search is over: what it found is no longer marked. */
        static final int END_SEARCH = 23;
        /** The book is put aside for now (another app is in front): what was drawn to be at hand is let go, and drawn again when the page is painted again. */
        static final int REST = 24;
        /** Move the strip of scrolled text to where its travel (`field::TRAVEL`) is `id` hundredths of a pixel, as near as the book goes; the page is painted after it in any case. This is how the app has pictures of the strip painted where it wants them. */
        static final int STRIP = 25;
        /** From now on, list all the places where the words looked for stand (`list::FOUND`): the list is made in quiet moments. Nothing comes of it if no words are being looked for. */
        static final int PLACES = 26;
        /** To a place of that list: `id` is its number in it, from 0. The search goes on from there. */
        static final int TO_PLACE = 27;

        // What came of it: the lowest byte of the answer.
        /** Nothing to show for it. */
        static final int NOTHING = 0;
        /** The page looks different: paint it. */
        static final int CHANGED = 1;
        /** A link leads out of the book: the address can be asked for. */
        static final int OUTSIDE = 2;
        /** There is more to do in a quiet moment: ask again. */
        static final int MORE = 3;
        /** A highlight is at the point: its number is above the lowest byte. */
        static final int MARK = 4;
        /** A note of the book is ready to be shown where the reader is. */
        static final int NOTE = 5;
        /** The list of all the places found is worth asking for again: it has grown, or is complete. There may be more to do in a quiet moment. */
        static final int FOUND = 6;

        // Which list is asked for.
        static final int LIST_CONTENTS = 0;
        static final int LIST_BOOKMARKS = 1;
        static final int LIST_HIGHLIGHTS = 2;
        /** All the places where the words looked for stand, as far as the book has been looked through. A row: the page, from 1; 1 if the search is at this place; the words with the text around them. */
        static final int LIST_FOUND = 3;

        // Which text is asked for.
        static final int TEXT_SELECTED = 0;
        /** Where the link tapped last leads, outside the book. */
        static final int TEXT_ADDRESS = 1;
        /** The highlights, notes and bookmarks as a document. */
        static final int TEXT_NOTES_FILE = 2;
        /** The note written on a highlight. */
        static final int TEXT_NOTE = 3;
        /** The width and height of the note that is shown, in pixels. */
        static final int TEXT_NOTE_SIZE = 4;
        /** What there is to say about the list of places: 1 if it is complete, and a sentence with how many there are. Empty while there is no such list. */
        static final int TEXT_FOUND = 5;

        // Why a book was not opened: the digit before the words.
        static final int REFUSED_UNREADABLE = 0;
        static final int REFUSED_WANTS_PASSWORD = 1;
        static final int REFUSED_WRONG_PASSWORD = 2;
    }

    /** The texts of the interface, by number. `T` has these as its own. */
    static class Texts {
        Texts() {}

        static final int OPEN_A_BOOK = 0;
        static final int RECENTLY_READ = 1;
        static final int NO_RECENT_BOOKS = 2;
        static final int CONTENTS = 3;
        static final int BOOKMARKS = 4;
        static final int HIGHLIGHTS = 5;
        static final int NO_CONTENTS = 6;
        static final int NO_BOOKMARKS = 7;
        static final int NO_HIGHLIGHTS = 8;
        static final int SEARCH = 9;
        static final int APPEARANCE = 10;
        static final int THEME = 11;
        static final int LIGHT = 12;
        static final int SEPIA = 13;
        static final int DARK = 14;
        static final int TEXT_SIZE = 15;
        static final int FONT = 16;
        static final int SERIF = 17;
        static final int SANS = 18;
        static final int LINE_SPACING = 19;
        static final int MARGINS = 20;
        static final int NARROW = 21;
        static final int MEDIUM = 22;
        static final int WIDE = 23;
        static final int BACK = 24;
        static final int GO_TO_PAGE = 25;
        static final int BOOKMARK_THIS_PAGE = 26;
        static final int REMOVE_BOOKMARK = 27;
        static final int COPY = 28;
        static final int HIGHLIGHT = 29;
        static final int WRITE_NOTE = 30;
        static final int EDIT_NOTE = 31;
        static final int REMOVE_HIGHLIGHT = 32;
        static final int SEARCH_FOR_THIS = 33;
        static final int EXPORT_NOTES = 34;
        static final int NOTHING_TO_EXPORT = 35;
        static final int WRONG_PASSWORD = 36;
        static final int MISSING = 37;
        static final int REMOVE_FROM_LIST = 38;
        static final int BLACK = 39;
        static final int AUTO = 40;
        static final int FONT_OWN = 41;
        static final int ALIGNMENT = 42;
        static final int JUSTIFIED = 43;
        static final int LEFT = 44;
        static final int HYPHENATION = 45;
        static final int ON = 46;
        static final int OFF = 47;
        static final int TAPS = 48;
        static final int ROTATION = 49;
        static final int LOCKED = 50;
        static final int FIT = 51;
        static final int FIT_PAGE = 52;
        static final int FIT_WIDTH = 53;
        static final int WHOLE = 54;
        static final int TRIMMED = 55;
        static final int SHOW_AS = 56;
        static final int PAGES = 57;
        static final int TEXT = 58;
        static final int ADD_A_FOLDER = 59;
        static final int SORT_BY_NAME = 60;
        static final int SHARE = 61;
        static final int BRIGHTNESS = 62;
        static final int OTHER_APPS = 63;
        static final int BOOKS = 64;
        static final int SCROLLING = 65;
        static final int ONE = 66;
        static final int TWO = 67;
        static final int FOLDER_UP = 68;
        static final int EMPTY_FOLDER = 69;
        static final int ALL_SETTINGS = 70;
        static final int CONTROLS = 71;
        static final int COLUMNS = 72;
        static final int ONE_COLUMN = 73;
        static final int TWO_COLUMNS = 74;
        static final int TAPS_USUAL = 75;
        static final int TAPS_BOTH = 76;
        static final int TAPS_SWAPPED = 77;
        static final int VOLUME_KEYS = 78;
        static final int LOCK_ROTATION = 79;
        static final int CROP_MARGINS = 80;
        static final int RESET_DEFAULTS = 81;
        static final int FOUND_PLACES = 82;
        static final int PRIVACY_POLICY = 83;
        static final int TOP = 84;
        static final int TOP_STATUS = 85;
        static final int TOP_INFO = 86;
        static final int TOP_EMPTY = 87;
        static final int TOP_WHOLE = 88;
        static final int SCROLL_SPEED = 89;
        static final int SPEED_SLOW = 90;
        static final int SPEED_NORMAL = 91;
        static final int SPEED_FAST = 92;
        static final int COUNT = 93;
    }

    static final class Field {
        private Field() {}

        // The fields of the record that says where the reader is, in order.
        /** The pages in view and how many there are: "12 / 340". */
        static final int LABEL = 0;
        /** How far into the book that is, 0 to 1. */
        static final int SHARE = 1;
        /** The part of the book the page is in. */
        static final int SECTION = 2;
        /** Yes and no, a bit each. */
        static final int FLAGS = 3;
        /** The place in the text, to come back to: four numbers. */
        static final int PLACE = 4;
        /** Something to tell the reader once. */
        static final int NOTICE = 5;
        /** The theme's paper, ink, muted, link and selection colours. */
        static final int COLOURS = 6;
        static final int TITLE = 7;
        static final int AUTHOR = 8;
        /** Pages in the book. */
        static final int PAGES = 9;
        /** The first page in view, from 0. */
        static final int FIRST_PAGE = 10;
        /** Pages of the part still to read, this one counted; empty where that is not known. */
        static final int LEFT = 11;
        /** Where the selection begins and ends on the screen: "x y x y", -1 for an end that is not in view; empty without a selection. */
        static final int SELECTION = 12;
        /** How far a tap at a side moves a strip (scrolled text, or fixed pages on one), in pixels; 0 where pages are turned. */
        static final int STEP = 13;
        /** The rows of the picture through which a strip of text shows, whole: the first and how many, "top rows". A picture taken with the strip moved on by as many rows goes on where this one ends, so the app can keep pictures and move them itself instead of having one painted for every frame. Empty where there is no such strip. */
        static final int WINDOW = 14;
        /** How far the strip has been moved in all since the book was opened, in pixels: where a picture of it belongs among others. */
        static final int TRAVEL = 15;
        static final int COUNT = 16;
    }

    static final class Flag {
        private Flag() {}

        // The bits of the flags.
        static final int CAN_GO_BACK = 1;
        static final int BOOKMARKED = 2;
        /** The pages are pictures (a PDF, a scan), not text laid out. */
        static final int FIXED = 4;
        /** The pages of the book are still being counted. */
        static final int COUNTING = 8;
        static final int SELECTING = 16;
        static final int TWO_PAGES = 32;
        static final int HAS_CONTENTS = 64;
        /** Fixed pages are larger than the reader has them fitted. */
        static final int ENLARGED = 128;
        /** What is read lies on a strip that moves under the finger: fixed pages not shown one whole page at a time, or scrolled text. */
        static final int MOVES = 256;
        /** There is something to do in a quiet moment. */
        static final int WORK = 512;
    }

    static final class Line {
        private Line() {}

        // The numbers of the line that says how large the view is and how the reader wants the page, in order.
        /** In pixels. */
        static final int WIDTH = 0;
        static final int HEIGHT = 1;
        /** Pixels to a density-independent pixel. */
        static final int DENSITY = 2;
        /** 0 light, 1 sepia, 2 dark, 3 black. */
        static final int THEME = 3;
        /** Text size in density-independent pixels. */
        static final int SIZE = 4;
        static final int SPACING = 5;
        static final int MARGINS = 6;
        /** 0 with serifs, 1 without, 2 the reader's own font files. */
        static final int TYPEFACE = 7;
        /** What the screen keeps for itself at each side, in pixels. */
        static final int LEFT = 8;
        static final int TOP = 9;
        static final int RIGHT = 10;
        static final int BOTTOM = 11;
        /** How lines end at the right: 0 at one edge where words can be broken and as the words fall where they cannot, 1 always at one edge, 2 always as the words fall. */
        static final int ALIGN = 12;
        /** 1: words are broken at the ends of lines. */
        static final int HYPHENS = 13;
        /** 1: fixed pages are shown without their empty margins. */
        static final int TRIM = 14;
        /** 1: a fixed page is as wide as the view, not whole in it. */
        static final int FIT_WIDTH = 15;
        /** 1: what is read is scrolled as one strip - the text of a book, or its pages one after another - not turned page by page. */
        static final int SCROLL = 16;
        /** How many columns the text of a book is set in, side by side: 0 as many as are comfortable to read, 1 one, 2 two wherever two fit. */
        static final int COLUMNS = 17;
        /** 1: the line with the page number stands at the foot of the page; 0: it stands at the top, in what the screen keeps there. */
        static final int FOOT = 18;
        static final int COUNT = 19;
    }

    static final class Choices {
        private Choices() {}

        // What there is to choose from, where both sides have to know how much.
        /** The smallest and the largest text, in density-independent pixels. */
        static final int SMALLEST = 10;
        static final int LARGEST = 40;
        /** How many line spacings there are, and how many margins: each a step, from 0. */
        static final int SPACINGS = 9;
        static final int MARGINS = 10;
        /** The least height of a screen on its side, in density-independent pixels, at which it is wide as an open book is - a tablet's, not a phone's: two pictures of pages are shown side by side there, and the reader's choice of scrolling is one of its own. */
        static final int WIDE_FROM = 520;
    }

    /** The formats of books: what each is called, and which endings of a file's name say it. */
    static final class Format {
        private Format() {}

        static final int EPUB = 0;
        static final int FB2 = 1;
        static final int PDF = 2;
        static final int DJVU = 3;
        static final String[] NAMES = {"EPUB", "FB2", "PDF", "DjVu"};
        /** Its pages are pictures, shown as printed. */
        static final boolean[] FIXED = {false, false, true, true};
        /** It can be read as text laid out anew instead. */
        static final boolean[] AS_TEXT = {false, false, true, false};
        /** The endings of files that are books, and the format each says. */
        static final String[] ENDINGS = {".fb2", ".fb2.zip", ".fbz", ".djvu", ".djv", ".pdf", ".epub"};
        static final int[] OF_ENDING = {1, 1, 1, 3, 3, 2, 0};
    }
}
