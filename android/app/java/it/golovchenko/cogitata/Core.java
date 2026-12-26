package it.golovchenko.cogitata;

import android.graphics.Bitmap;


/**
 * The core of cogitata, in Rust (android/core): the only door to it.
 *
 * Text crosses as UTF-8 bytes. A book is a number; it is used on one
 * thread only, the worker of {@link Desk}. The numbers things are called
 * by are the core's ({@link Wire}), and are this class's own by descent.
 */
final class Core extends Wire.Numbers {
    static {
        System.loadLibrary("cogitata");
    }

    private Core() {}

    /**
     * Speak the language of a locale ("ru-RU"); the texts of the interface come back.
     * `fonts`: the folder where the reader's own font files are kept.
     */
    static native byte[] init(byte[] locale, byte[] fonts);

    /** How long ago, in words. */
    static native byte[] ago(long seconds);

    /** How a page is named among all the pages of a book ("12 / 340"); `exact`: they are all counted. */
    static native byte[] label(int page, int pages, boolean exact);

    /** Open a book; 0 if it cannot be read, and {@link #error} says why. */
    static native long open(byte[] path, byte[] name, byte[] notes, byte[] view, byte[] at, byte[] password,
            boolean asText);

    /** A digit (0 cannot be read, 1 wants a password, 2 wrong password), then words. */
    static native byte[] error();

    static native void close(long book);

    static native void view(long book, byte[] view);

    /** 1 painted, 0 not, -1 the book cannot be used any more. */
    static native int paint(long book, Bitmap page);

    static native byte[] state(long book);

    static native long act(long book, int what, float x, float y, long id);

    static native byte[] list(long book, int which);

    static native byte[] text(long book, int which, long id);

    static native int note(long book, long id, byte[] note);

    static native int find(long book, byte[] words, boolean forward);

    /** Paint the note that a tap called up. */
    static native int paintNote(long book, Bitmap paper);

    /** Paint a small picture of a book: its cover or first page. Its title and author come back; null if it is no book. */
    static native byte[] cover(byte[] path, byte[] name, Bitmap picture);

    /** Between the fields of a record, and between records. */
    static final String FIELD = Wire.FIELD, RECORD = Wire.RECORD;

    /** (By its name: the class that has it ready came with Android 4.4.) */
    private static final java.nio.charset.Charset UTF_8 = java.nio.charset.Charset.forName("UTF-8");

    static byte[] bytes(String text) {
        return (text == null ? "" : text).getBytes(UTF_8);
    }

    static String text(byte[] bytes) {
        return bytes == null ? "" : new String(bytes, UTF_8);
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
