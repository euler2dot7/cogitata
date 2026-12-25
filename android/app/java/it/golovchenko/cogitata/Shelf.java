package it.golovchenko.cogitata;

import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

/**
 * What is kept between runs: the books read, the place in each, and the
 * look of the page. Small enough to be one file of preferences.
 */
final class Shelf {
    /** A book that was read. */
    static final class Book {
        /** What its marks and its cover are kept under. */
        String id = "";
        /** Where it is: a link from the system's file chooser, or a file. */
        String uri = "";
        /** The name of its file, which says its format. */
        String name = "";
        String title = "";
        String author = "";
        /** The place in the text where the reader stopped. */
        String place = "";
        /** How far into it that is, 0 to 1. */
        float share;
        /** When it was opened last, in milliseconds. */
        long opened;

        String format() {
            String lower = name.toLowerCase();
            if (lower.endsWith(".pdf")) return "PDF";
            if (lower.endsWith(".djvu") || lower.endsWith(".djv")) return "DjVu";
            if (lower.endsWith(".fb2") || lower.endsWith(".fb2.zip") || lower.endsWith(".fbz")) return "FB2";
            return "EPUB";
        }
    }

    /** How the page looks: the reader's choices. */
    static final class Look {
        int theme;
        /** Text size in points of the screen (dp), before the system's own scale. */
        float size = 18f;
        int spacing = 1;
        int margins = 1;
        int typeface;

        /** The line the core takes: the size of the view, the look, what the screen keeps. */
        String line(int width, int height, float density, float fontScale, int[] insets) {
            return width + " " + height + " " + density + " " + theme + " " + size * fontScale + " " + spacing + " "
                    + margins + " " + typeface + " " + insets[0] + " " + insets[1] + " " + insets[2] + " "
                    + insets[3];
        }
    }

    private static final int MOST_BOOKS = 200;
    private final SharedPreferences kept;
    private final Context context;

    Shelf(Context context) {
        this.context = context.getApplicationContext();
        kept = this.context.getSharedPreferences("shelf", Context.MODE_PRIVATE);
    }

    /** The books read, the last one first. */
    List<Book> books() {
        List<Book> books = new ArrayList<>();
        String all = kept.getString("books", "");
        if (all.isEmpty()) {
            return books;
        }
        for (String record : all.split(Core.RECORD, -1)) {
            String[] f = record.split(Core.FIELD, -1);
            if (f.length < 8) {
                continue;
            }
            Book book = new Book();
            book.id = f[0];
            book.uri = f[1];
            book.name = f[2];
            book.title = f[3];
            book.author = f[4];
            book.place = f[5];
            try {
                book.share = Float.parseFloat(f[6]);
                book.opened = Long.parseLong(f[7]);
            } catch (NumberFormatException e) {
                // A line that cannot be read keeps what it could give.
            }
            books.add(book);
        }
        return books;
    }

    Book byUri(String uri) {
        for (Book book : books()) {
            if (book.uri.equals(uri)) {
                return book;
            }
        }
        return null;
    }

    Book byId(String id) {
        for (Book book : books()) {
            if (book.id.equals(id)) {
                return book;
            }
        }
        return null;
    }

    /** Put a book first in the list, as it is now. */
    void keep(Book book) {
        List<Book> books = books();
        books.removeIf(other -> other.id.equals(book.id));
        books.add(0, book);
        while (books.size() > MOST_BOOKS) {
            forget(books.remove(books.size() - 1));
        }
        write(books);
    }

    void remove(Book book) {
        List<Book> books = books();
        books.removeIf(other -> other.id.equals(book.id));
        write(books);
        forget(book);
    }

    /** What was made for a book that is no longer listed. Its marks stay: they are the reader's work. */
    private void forget(Book book) {
        cover(book).delete();
        new File(new File(context.getFilesDir(), "books"), book.id).delete();
    }

    private void write(List<Book> books) {
        StringBuilder all = new StringBuilder();
        for (Book book : books) {
            if (all.length() > 0) {
                all.append(Core.RECORD);
            }
            String[] fields = {book.id, book.uri, book.name, book.title, book.author, book.place,
                    Float.toString(book.share), Long.toString(book.opened)};
            for (int i = 0; i < fields.length; i++) {
                all.append(i > 0 ? Core.FIELD : "").append(fields[i].replaceAll("[\\u0000-\\u001f]", " "));
            }
        }
        kept.edit().putString("books", all.toString()).apply();
    }

    /** A new entry for a file not read before. */
    static Book fresh(String uri, String name) {
        Book book = new Book();
        book.uri = uri;
        book.name = name;
        book.id = Integer.toHexString(uri.hashCode()) + Integer.toHexString(name.hashCode());
        return book;
    }

    /** Where a book's bookmarks, highlights and notes are kept. */
    File notes(Book book) {
        File folder = new File(context.getFilesDir(), "notes");
        folder.mkdirs();
        return new File(folder, book.id + ".tsv");
    }

    /** The small picture of a book's first page. */
    File cover(Book book) {
        File folder = new File(context.getFilesDir(), "covers");
        folder.mkdirs();
        return new File(folder, book.id + ".webp");
    }

    Look look() {
        Look look = new Look();
        boolean night = (context.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        look.theme = kept.getInt("theme", night ? 2 : 0);
        look.size = kept.getFloat("size", 18f);
        look.spacing = kept.getInt("spacing", 1);
        look.margins = kept.getInt("margins", 1);
        look.typeface = kept.getInt("typeface", 0);
        return look;
    }

    void keep(Look look) {
        kept.edit().putInt("theme", look.theme).putFloat("size", look.size).putInt("spacing", look.spacing)
                .putInt("margins", look.margins).putInt("typeface", look.typeface).apply();
    }
}
