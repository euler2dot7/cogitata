package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Fakes.book;
import static it.golovchenko.cogitata.Fakes.books;
import static it.golovchenko.cogitata.Fakes.names;
import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

import java.util.List;

/** The order of the list of books, and the search in it. */
final class CatalogueTests {
    private CatalogueTests() {}

    static void all() {
        check("R4 the book read last is first", () -> same("new, middle, old",
                order(false, book("a", "old", "", 1), book("b", "new", "", 3), book("c", "middle", "", 2))));
        check("R4 books never opened come after those read, by name", () -> same("Zola, Austen, Mann",
                order(false, book("a", "Mann", "", 0), book("b", "Zola", "", 5), book("c", "Austen", "", 0))));
        check("R4 books opened at the same time are in the order of their names", () -> same("a, B, c",
                order(false, book("1", "c", "", 7), book("2", "a", "", 7), book("3", "B", "", 7))));
        check("R4 times further apart than an int are compared rightly", () -> same("now, long ago",
                order(false, book("a", "long ago", "", 1), book("b", "now", "", 1_800_000_000_000L))));
        check("R22 by name, when it was read does not count", () -> same("Austen, Mann, Zola",
                order(true, book("a", "Mann", "", 9), book("b", "Zola", "", 5), book("c", "Austen", "", 0))));
        check("R22 by name, capitals do not count", () -> same("alpha, Beta, gamma",
                order(true, book("a", "gamma", "", 0), book("b", "Beta", "", 0), book("c", "alpha", "", 0))));
        check("R22 by name, Cyrillic capitals do not count", () -> same("анна, Бесы, вий",
                order(true, book("a", "вий", "", 0), book("b", "Бесы", "", 0), book("c", "анна", "", 0))));
        check("R22 a book without a title is ordered by the name of its file", () -> same("Alpha, book.epub, Gamma",
                order(true, book("a", "Gamma", "", 0), book("book.epub", "", "", 0), book("c", "Alpha", "", 0))));
        check("R4 R22 no books at all can be ordered and searched", () -> {
            same("", order(false));
            same("", order(true));
            same("", found("word"));
        });

        Shelf.Book anna = book("tolstoy1.fb2", "Анна Каренина", "Лев Толстой", 0);
        Shelf.Book hume = book("hume.epub", "A Treatise of Human Nature", "David Hume", 0);
        Shelf.Book scan = book("Scan_042.PDF", "", "", 0);
        check("R22 a book is found by its title", () -> same("A Treatise of Human Nature", found("treatise", anna, hume, scan)));
        check("R22 a book is found by its author", () -> same("A Treatise of Human Nature", found("david", anna, hume, scan)));
        check("R22 a book is found by the name of its file", () -> {
            same("Анна Каренина", found("tolstoy1", anna, hume, scan));
            same("Scan_042.PDF", found("scan_042.pdf", anna, hume, scan));
        });
        check("R22 capitals do not count in a search", () -> same("A Treatise of Human Nature", found("HUMAN", anna, hume, scan)));
        check("R22 Cyrillic capitals do not count in a search", () -> {
            same("Анна Каренина", found("КАРЕНИНА", anna, hume, scan));
            same("Анна Каренина", found("толстой", anna, hume, scan));
        });
        check("R22 spaces around the word do not count", () -> same("Анна Каренина", found("  анна ", anna, hume, scan)));
        check("R22 without a word every book is listed, in the same order", () -> {
            same(names(books(anna, hume, scan)), found("", anna, hume, scan));
            same(names(books(anna, hume, scan)), found("   ", anna, hume, scan));
        });
        check("R22 a word no book has finds none", () -> same("", found("Dickens", anna, hume, scan)));
        check("R22 a search leaves the list it was given as it was", () -> {
            List<Shelf.Book> all = books(anna, hume, scan);
            Catalogue.having("hume", all).clear();
            same(3, all.size());
        });
    }

    private static String order(boolean byName, Shelf.Book... books) {
        List<Shelf.Book> all = books(books);
        Catalogue.order(all, byName);
        return names(all);
    }

    private static String found(String words, Shelf.Book... books) {
        return names(Catalogue.having(words, books(books)));
    }
}
