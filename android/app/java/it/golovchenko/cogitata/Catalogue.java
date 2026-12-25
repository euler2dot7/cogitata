package it.golovchenko.cogitata;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** How the books are listed: in which order, and which of them. */
final class Catalogue {
    private Catalogue() {}

    /** The last read first; among those never opened, and when asked, by what they are called. */
    static void order(List<Shelf.Book> books, boolean byName) {
        books.sort((a, b) -> {
            if (!byName && a.opened != b.opened) {
                return Long.compare(b.opened, a.opened);
            }
            return a.shown().compareToIgnoreCase(b.shown());
        });
    }

    /** The books that have the words the reader typed in their title, author or file name. */
    static List<Shelf.Book> having(String typed, List<Shelf.Book> books) {
        String words = typed.trim().toLowerCase(Locale.ROOT);
        List<Shelf.Book> found = new ArrayList<>();
        for (Shelf.Book book : books) {
            String called = (book.title + " " + book.author + " " + book.name).toLowerCase(Locale.ROOT);
            if (words.isEmpty() || called.contains(words)) {
                found.add(book);
            }
        }
        return found;
    }
}
