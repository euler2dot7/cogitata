package it.golovchenko.cogitata;

import java.io.File;
import java.util.List;

/** What the screens ask of the books kept between runs. */
interface Library {
    /** The books, in no order. */
    List<Shelf.Book> books();

    /** The book at a link, or null. */
    Shelf.Book byUri(String uri);

    Shelf.Book byId(String id);

    /** Keep a book as it is now: where the reader is in it, and what is known of it. */
    void keep(Shelf.Book book);

    /** Take a book out of the list. It is not taken in again from its folder. */
    void remove(Shelf.Book book);

    /** Take in a folder the reader chose, by its link: its books are listed from now on. */
    void addFolder(String tree);

    /**
     * Look through the folders for books that are not listed yet, and list
     * them. This reads the storage: not for the screen's own thread.
     * Returns whether any were found.
     */
    boolean scan();

    /** Where a book's bookmarks, highlights and notes are kept. */
    File notes(Shelf.Book book);

    /** The small picture of a book. */
    File cover(Shelf.Book book);

    /** Where the reader's own font files are kept, each under its own name. */
    File fonts();

    /** The book that was being read when the app was left; empty if the reader had put it away. */
    String reading();

    void reading(String id);

    /** Whether the books are listed by their names, not by when they were read. */
    boolean byName();

    void byName(boolean sorted);

    /** The look of the page, as the reader left it. */
    Shelf.Look look();

    /** The look before the reader has chosen anything, on this device. */
    Shelf.Look freshLook();

    void keep(Shelf.Look look);
}
