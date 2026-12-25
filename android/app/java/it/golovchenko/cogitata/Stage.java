package it.golovchenko.cogitata;

import android.app.Activity;
import android.view.View;
import android.widget.FrameLayout;

/**
 * What a part of the reading screen may ask of the screen it is on. The
 * parts (the bars, the tools, the note of the book) know the screen only
 * as this, and not each other but where one is handed to another.
 */
interface Stage {
    /**
     * The screen as Android knows it: views are made with it, other apps
     * started from it, its window is lit by it. What this screen does
     * besides is not reached through it.
     */
    Activity screen();

    /** What everything lies on: the page, and what is around and over it. */
    FrameLayout root();

    PageView page();

    /** What the system keeps of the screen for itself. */
    Space space();

    /** The colours of everything around the page. They change with the theme. */
    Ui.Palette palette();

    /** The open book. */
    OpenBook desk();

    /** Where the reader is in it; null until its first page is shown. */
    State state();

    /** The book as it is kept in the library. */
    Shelf.Book book();

    Library shelf();

    Shelf.Look look();

    /** Put something over the page; a touch beside it takes it away. The layer it lies on comes back. */
    View over(View what, FrameLayout.LayoutParams where, boolean dim);

    /** Take away what lies over the page. Returns whether there was anything. */
    boolean close();

    /** Show the page alone, without the bars, if nothing is being searched for. */
    void alone();

    /** Tell the reader something, for a moment. */
    void tell(String words);
}
