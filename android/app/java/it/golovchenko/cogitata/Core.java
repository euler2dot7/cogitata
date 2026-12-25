package it.golovchenko.cogitata;

import android.graphics.Bitmap;

import java.nio.charset.StandardCharsets;

/**
 * The core of cogitata, in Rust (android/core): the only door to it.
 *
 * Text crosses as UTF-8 bytes. A book is a number; it is used on one
 * thread only, the worker of {@link Desk}.
 */
final class Core {
    static {
        System.loadLibrary("cogitata");
    }

    private Core() {}

    /** Speak the language of a locale ("ru-RU"); the texts of the interface come back. */
    static native byte[] init(byte[] locale);

    /** How long ago, in words. */
    static native byte[] ago(long seconds);

    /** Open a book; 0 if it cannot be read, and {@link #error} says why. */
    static native long open(byte[] path, byte[] name, byte[] notes, byte[] view, byte[] at, byte[] password);

    /** A digit (0 cannot be read, 1 wants a password, 2 wrong password), then words. */
    static native byte[] error();

    static native void close(long book);

    static native void view(long book, byte[] view);

    /** 1 painted, 0 not, -1 the book cannot be used any more. */
    static native int paint(long book, Bitmap page);

    static native int paintPage(long book, int page, Bitmap picture);

    static native byte[] state(long book);

    static native long act(long book, int what, float x, float y, long id);

    static native byte[] list(long book, int which);

    static native byte[] text(long book, int which, long id);

    static native int note(long book, long id, byte[] note);

    static native int find(long book, byte[] words, boolean forward);

    /** Paint the first page of a book small. */
    static native int cover(byte[] path, byte[] name, Bitmap picture);

    // What can be asked of a book (reading.rs, `ask`).
    static final int NEXT = 1, PREVIOUS = 2, TAP = 3, BACK = 4, SLIDE = 5, CONTENTS = 6, BOOKMARK = 7,
            TO_MARK = 8, REMOVE_MARK = 9, COUNT = 10, PAGE = 11, SELECT_WORD = 12, SELECT_TO = 13,
            DESELECT = 14, HIGHLIGHT = 15, RECOLOUR = 16;
    // What comes of it (`Outcome`).
    static final int NOTHING = 0, CHANGED = 1, OUTSIDE = 2, MORE = 3, MARK = 4;
    // Lists and texts (`which`).
    static final int LIST_CONTENTS = 0, LIST_BOOKMARKS = 1, LIST_HIGHLIGHTS = 2;
    static final int TEXT_SELECTED = 0, TEXT_ADDRESS = 1, TEXT_NOTES_FILE = 2, TEXT_NOTE = 3;

    /** Between the fields of a record, and between records. */
    static final String FIELD = "\u001f", RECORD = "\u001e";

    static byte[] bytes(String text) {
        return (text == null ? "" : text).getBytes(StandardCharsets.UTF_8);
    }

    static String text(byte[] bytes) {
        return bytes == null ? "" : new String(bytes, StandardCharsets.UTF_8);
    }

    /** The records of a list, each cut into its fields. */
    static String[][] rows(byte[] list) {
        String all = text(list);
        if (all.isEmpty()) {
            return new String[0][];
        }
        String[] records = all.split(RECORD, -1);
        String[][] rows = new String[records.length][];
        for (int i = 0; i < records.length; i++) {
            rows[i] = records[i].split(FIELD, -1);
        }
        return rows;
    }
}
