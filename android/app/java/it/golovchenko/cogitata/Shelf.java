package it.golovchenko.cogitata;

import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;

import java.io.File;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * What is kept between runs: the books, the place in each, the folders
 * books are taken from, and the look of the page.
 *
 * The list of books changes seldom and the places in them often, so
 * they are kept apart: turning pages rewrites only a few short lines.
 */
final class Shelf {
    /** A book that is known: read before, or found in a folder. */
    static final class Book {
        /** What its marks and its picture are kept under. */
        String id = "";
        /** Where it is: a link from the system's file chooser, or a file. */
        String uri = "";
        /** The name of its file, which says its format. */
        String name = "";
        String title = "";
        String author = "";
        /** A PDF is read as text laid out anew, not as its pages. */
        boolean asText;
        /** The place in the text where the reader stopped. */
        String place = "";
        /** How far into it that is, 0 to 1. */
        float share;
        /** When it was opened last, in milliseconds; 0 if never. */
        long opened;

        String format() {
            String lower = name.toLowerCase();
            if (lower.endsWith(".pdf")) return "PDF";
            if (lower.endsWith(".djvu") || lower.endsWith(".djv")) return "DjVu";
            if (lower.endsWith(".fb2") || lower.endsWith(".fb2.zip") || lower.endsWith(".fbz")) return "FB2";
            return "EPUB";
        }

        /** What it is called in a list: its title, or the name of its file. */
        String shown() {
            return title.isEmpty() ? name : title;
        }
    }

    /** How the page looks and answers: the reader's choices. */
    static final class Look {
        /** -1: light by day and dark by night, as the system is; 0 light, 1 sepia, 2 dark, 3 black. */
        int theme = -1;
        /** Text size in points of the screen (dp), before the system's own scale. */
        float size = 18f;
        int spacing = 1;
        int margins = 1;
        /** 0 with serifs, 1 without, 2 the reader's own font files. */
        int typeface;
        /** The right edge of the text is left uneven. */
        boolean ragged;
        boolean hyphens = true;
        /** Fixed pages are shown without their empty margins. */
        boolean trim = true;
        /** A fixed page is as wide as the screen, and moved up and down. */
        boolean fitWidth;
        /** Which sides turn forward: 0 the right one, 1 both, 2 the left one. */
        int taps;
        /** The picture stays as it is when the phone is turned. */
        boolean locked;
        /** How bright the screen is, 0.01 to 1; less than 0: as the system has it. */
        float brightness = -1f;

        /** The theme in force: the one chosen, or the system's day or night. */
        int theme(Context context) {
            if (theme >= 0) {
                return theme;
            }
            boolean night = (context.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                    == Configuration.UI_MODE_NIGHT_YES;
            return night ? 2 : 0;
        }

        /** The line the core takes: the size of the view, the look, what the screen keeps. */
        String line(Context context, int width, int height, int[] insets) {
            float density = context.getResources().getDisplayMetrics().density;
            float scale = context.getResources().getConfiguration().fontScale;
            return width + " " + height + " " + density + " " + theme(context) + " " + size * scale + " " + spacing
                    + " " + margins + " " + typeface + " " + insets[0] + " " + insets[1] + " " + insets[2] + " "
                    + insets[3] + " " + (ragged ? 1 : 0) + " " + (hyphens ? 1 : 0) + " " + (trim ? 1 : 0);
        }
    }

    /** No more books than this are listed: a folder of a whole disk is not a library. */
    private static final int MOST_BOOKS = 3000;
    private static final int DEEPEST_FOLDER = 6;
    private final SharedPreferences kept, places;
    private final Context context;

    Shelf(Context context) {
        this.context = context.getApplicationContext();
        kept = this.context.getSharedPreferences("shelf", Context.MODE_PRIVATE);
        places = this.context.getSharedPreferences("places", Context.MODE_PRIVATE);
    }

    /** The books, in no order. */
    List<Book> books() {
        List<Book> books = new ArrayList<>();
        String all = kept.getString("books", "");
        if (all.isEmpty()) {
            return books;
        }
        for (String record : all.split(Core.RECORD, -1)) {
            String[] f = record.split(Core.FIELD, -1);
            if (f.length < 5) {
                continue;
            }
            Book book = new Book();
            book.id = f[0];
            book.uri = f[1];
            book.name = f[2];
            book.title = f[3];
            book.author = f[4];
            book.asText = f.length > 5 && f[5].equals("1");
            String[] place = places.getString(book.id, "").split(Core.FIELD, -1);
            if (place.length == 3) {
                book.place = place[0];
                try {
                    book.share = Float.parseFloat(place[1]);
                    book.opened = Long.parseLong(place[2]);
                } catch (NumberFormatException e) {
                    // A line that cannot be read keeps what it could give.
                }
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

    /** Keep a book as it is now: where the reader is in it, and what is known of it. */
    void keep(Book book) {
        places.edit().putString(book.id, book.place + Core.FIELD + book.share + Core.FIELD + book.opened).apply();
        List<Book> books = books();
        for (Book other : books) {
            if (other.id.equals(book.id)) {
                boolean same = other.uri.equals(book.uri) && other.title.equals(book.title)
                        && other.author.equals(book.author) && other.asText == book.asText;
                if (same) {
                    return;
                }
            }
        }
        books.removeIf(other -> other.id.equals(book.id));
        books.add(book);
        write(books);
    }

    /** Take a book out of the list. It is not taken in again from its folder. */
    void remove(Book book) {
        List<Book> books = books();
        books.removeIf(other -> other.id.equals(book.id));
        write(books);
        places.edit().remove(book.id).apply();
        Set<String> removed = new HashSet<>(kept.getStringSet("removed", new HashSet<>()));
        removed.add(book.uri);
        kept.edit().putStringSet("removed", removed).apply();
        cover(book).delete();
        new File(new File(context.getFilesDir(), "books"), book.id).delete();
    }

    private void write(List<Book> books) {
        StringBuilder all = new StringBuilder();
        for (Book book : books) {
            if (all.length() > 0) {
                all.append(Core.RECORD);
            }
            String[] fields = {book.id, book.uri, book.name, book.title, book.author, book.asText ? "1" : "0"};
            for (int i = 0; i < fields.length; i++) {
                all.append(i > 0 ? Core.FIELD : "").append(fields[i].replaceAll("[\\u0000-\\u001f]", " "));
            }
        }
        kept.edit().putString("books", all.toString()).apply();
    }

    /** A new entry for a file not known before. */
    static Book fresh(String uri, String name) {
        Book book = new Book();
        book.uri = uri;
        book.name = name;
        book.id = Integer.toHexString(uri.hashCode()) + Integer.toHexString(name.hashCode());
        return book;
    }

    // ----- Folders of books -------------------------------------------------

    /** Take in a folder the reader chose: its books are listed from now on. */
    void addFolder(Uri tree) {
        Set<String> folders = new HashSet<>(kept.getStringSet("folders", new HashSet<>()));
        folders.add(tree.toString());
        // What was taken out of the list by hand may come back when its folder is added again.
        kept.edit().putStringSet("folders", folders).remove("removed").apply();
    }

    /**
     * Look through the folders for books that are not listed yet, and list
     * them. This reads the storage: not for the screen's own thread.
     * Returns whether any were found.
     */
    boolean scan() {
        Set<String> folders = kept.getStringSet("folders", new HashSet<>());
        if (folders.isEmpty()) {
            return false;
        }
        List<Book> books = books();
        Set<String> known = new HashSet<>(kept.getStringSet("removed", new HashSet<>()));
        for (Book book : books) {
            known.add(book.uri);
        }
        int before = books.size();
        for (String folder : folders) {
            try {
                Uri tree = Uri.parse(folder);
                look(tree, DocumentsContract.getTreeDocumentId(tree), 0, known, books);
            } catch (Exception e) {
                // A folder that is gone, or may not be read any more, has no books to give.
            }
        }
        if (books.size() == before) {
            return false;
        }
        write(books);
        return true;
    }

    private void look(Uri tree, String folder, int depth, Set<String> known, List<Book> books) {
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder);
        String[] wanted = {DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE};
        List<String> inside = new ArrayList<>();
        try (Cursor cursor = context.getContentResolver().query(children, wanted, null, null, null)) {
            while (cursor != null && cursor.moveToNext() && books.size() < MOST_BOOKS) {
                String id = cursor.getString(0), name = cursor.getString(1), kind = cursor.getString(2);
                if (name == null || name.startsWith(".")) {
                    continue;
                }
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(kind)) {
                    inside.add(id);
                } else if (isBook(name)) {
                    String uri = DocumentsContract.buildDocumentUriUsingTree(tree, id).toString();
                    if (known.add(uri)) {
                        books.add(fresh(uri, name));
                    }
                }
            }
        }
        if (depth < DEEPEST_FOLDER) {
            for (String id : inside) {
                look(tree, id, depth + 1, known, books);
            }
        }
    }

    static boolean isBook(String name) {
        String lower = name.toLowerCase();
        for (String ending : new String[] {".epub", ".fb2", ".fb2.zip", ".fbz", ".pdf", ".djvu", ".djv"}) {
            if (lower.endsWith(ending)) {
                return true;
            }
        }
        return false;
    }

    // ----- Files of the app's own -------------------------------------------

    /** Where a book's bookmarks, highlights and notes are kept. */
    File notes(Book book) {
        File folder = new File(context.getFilesDir(), "notes");
        folder.mkdirs();
        return new File(folder, book.id + ".tsv");
    }

    /** The small picture of a book. */
    File cover(Book book) {
        File folder = new File(context.getFilesDir(), "covers");
        folder.mkdirs();
        return new File(folder, book.id + ".webp");
    }

    /** Where the reader's own font files are kept: "Regular", "Bold", "Italic", "BoldItalic". */
    static File fonts(Context context) {
        File folder = new File(context.getFilesDir(), "fonts");
        folder.mkdirs();
        return folder;
    }

    // ----- Small things remembered ------------------------------------------

    /** The book that was being read when the app was left; empty if the reader had put it away. */
    String reading() {
        return kept.getString("reading", "");
    }

    void reading(String id) {
        kept.edit().putString("reading", id).apply();
    }

    boolean byName() {
        return kept.getBoolean("byName", false);
    }

    void byName(boolean sorted) {
        kept.edit().putBoolean("byName", sorted).apply();
    }

    Look look() {
        Look look = new Look();
        look.theme = kept.getInt("theme", -1);
        look.size = kept.getFloat("size", 18f);
        look.spacing = kept.getInt("spacing", 1);
        look.margins = kept.getInt("margins", 1);
        look.typeface = kept.getInt("typeface", 0);
        look.ragged = kept.getBoolean("ragged", false);
        look.hyphens = kept.getBoolean("hyphens", true);
        look.trim = kept.getBoolean("trim", true);
        look.fitWidth = kept.getBoolean("fitWidth", false);
        look.taps = kept.getInt("taps", 0);
        look.locked = kept.getBoolean("locked", false);
        look.brightness = kept.getFloat("brightness", -1f);
        return look;
    }

    void keep(Look look) {
        kept.edit().putInt("theme", look.theme).putFloat("size", look.size).putInt("spacing", look.spacing)
                .putInt("margins", look.margins).putInt("typeface", look.typeface)
                .putBoolean("ragged", look.ragged).putBoolean("hyphens", look.hyphens)
                .putBoolean("trim", look.trim).putBoolean("fitWidth", look.fitWidth).putInt("taps", look.taps)
                .putBoolean("locked", look.locked).putFloat("brightness", look.brightness).apply();
    }
}
