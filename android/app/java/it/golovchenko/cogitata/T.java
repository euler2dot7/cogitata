package it.golovchenko.cogitata;

import android.content.Context;

/**
 * The texts of the interface. They are the desktop's, in its ten
 * languages: the core gives them in the language of the device, in the
 * order of the numbers here (reading.rs, `texts`).
 */
final class T {
    static final int OPEN_A_BOOK = 0, RECENTLY_READ = 1, NO_RECENT_BOOKS = 2, CONTENTS = 3, BOOKMARKS = 4,
            HIGHLIGHTS = 5, NO_CONTENTS = 6, NO_BOOKMARKS = 7, NO_HIGHLIGHTS = 8, SEARCH = 9,
            APPEARANCE = 10, THEME = 11, LIGHT = 12, SEPIA = 13, DARK = 14, TEXT_SIZE = 15, FONT = 16,
            SERIF = 17, SANS = 18, LINE_SPACING = 19, MARGINS = 20, NARROW = 21, MEDIUM = 22, WIDE = 23,
            BACK = 24, GO_TO_PAGE = 25, BOOKMARK_THIS_PAGE = 26, REMOVE_BOOKMARK = 27, COPY = 28,
            HIGHLIGHT = 29, WRITE_NOTE = 30, EDIT_NOTE = 31, REMOVE_HIGHLIGHT = 32, SEARCH_FOR_THIS = 33,
            EXPORT_NOTES = 34, NOTHING_TO_EXPORT = 35, WRONG_PASSWORD = 36, MISSING = 37,
            REMOVE_FROM_LIST = 38, BLACK = 39, AUTO = 40, FONT_OWN = 41, ALIGNMENT = 42, JUSTIFIED = 43,
            LEFT = 44, HYPHENATION = 45, ON = 46, OFF = 47, TAPS = 48, ROTATION = 49, LOCKED = 50, FIT = 51,
            FIT_PAGE = 52, FIT_WIDTH = 53, WHOLE = 54, TRIMMED = 55, SHOW_AS = 56, PAGES = 57, TEXT = 58,
            ADD_A_FOLDER = 59, SORT_BY_NAME = 60, SHARE = 61, BRIGHTNESS = 62, OTHER_APPS = 63, BOOKS = 64;
    private static final int COUNT = 65;

    private static String[] texts;

    private T() {}

    /** Load the core and the texts, once in the life of the process. */
    static synchronized void load(Context context) {
        if (texts != null) {
            return;
        }
        String locale = context.getResources().getConfiguration().getLocales().get(0).toLanguageTag();
        String fonts = Shelf.fonts(context).getPath();
        String[] given = Core.text(Core.init(Core.bytes(locale), Core.bytes(fonts))).split(Core.RECORD, -1);
        String[] all = new String[COUNT];
        for (int i = 0; i < COUNT; i++) {
            all[i] = i < given.length ? given[i] : "";
        }
        texts = all;
    }

    static String of(int text) {
        return texts == null || text < 0 || text >= texts.length ? "" : texts[text];
    }

    /** A text with a capital letter first: some are written to follow others. */
    static String capital(int text) {
        String words = of(text);
        return words.isEmpty() ? words : words.substring(0, 1).toUpperCase() + words.substring(1);
    }
}
