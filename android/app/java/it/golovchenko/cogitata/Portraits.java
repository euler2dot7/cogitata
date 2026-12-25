package it.golovchenko.cogitata;

import java.io.File;

/** What the list of books asks for: the small pictures of books that are not open. */
interface Portraits {
    /**
     * Make the small picture of a book, and say what the book is called
     * and by whom: a record of title and author; empty if the file cannot
     * be read.
     */
    void portrait(Shelf.Book entry, File to, int w, int h, OpenBook.Words then);

    /** End the worker. */
    void quit();
}
