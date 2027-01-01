package it.golovchenko.cogitata;

import android.graphics.Bitmap;

import java.io.File;

/**
 * What the reading screen asks of the open book. Every question is
 * answered later, on the screen's own thread, in the order they were
 * asked: the screen never waits for a page.
 */
interface OpenBook {
    /** What the app writes in the system's diary, how long a page took above all, is under this name. */
    String TAG = "cogitata";

    /** Told, on the screen's thread, what the worker has made. */
    interface Watcher {
        /** A page was painted; `state` says where the reader is. */
        void shown(Bitmap page, State state);

        /**
         * The picture that was asked for with {@link OpenBook#strip} was painted: one for
         * every asking, in the order they were asked. (Other pictures come by themselves -
         * when the pages have been counted, say - and are no answer to anything.)
         */
        void stripped(Bitmap page, State state);

        /**
         * The book was laid out for another view or another look, and this is its page:
         * whatever pictures are kept of it as it was show it no longer.
         */
        void relaid(Bitmap page, State state);

        /** There is more in the list of all the places found, or it is complete: it can be asked for again. */
        void found();

        /** The book cannot be used any more. */
        void broken();
    }

    interface Opened {
        /** `uri`: where the book is from now on (it changes if it had to be copied). */
        void opened(String uri);

        void refused(int kind, String words);
    }

    interface Came {
        void of(int outcome, long mark);
    }

    interface Rows {
        void are(String[][] rows);
    }

    interface Words {
        void are(String words);
    }

    interface Picture {
        void is(Bitmap picture, int page);
    }

    void watch(Watcher watcher);

    /** Open a book for a view. `lent`: it was handed over for now only, and is copied to be kept. */
    void open(Shelf.Book entry, File notes, boolean lent, String view, int w, int h, String password, Opened then);

    /** The view has another size, or the reader chose another look. */
    void view(String view, int w, int h);

    /**
     * Ask something of the book. A page that changed is shown before `then` is told, and in
     * the same turn of the screen's thread: nothing is drawn between the two.
     */
    void act(int what, float x, float y, long id, Came then);

    /**
     * Have a picture taken with the strip of scrolled text moved to a place ({@code State.travel}),
     * as near as the book goes. It always comes, and says where it was taken.
     */
    void strip(double to);

    /**
     * Whoever moves pictures of the strip itself is told before anything else is asked of the
     * book, so that it can first have the strip put where the reader sees it.
     */
    void settler(Runnable settle);

    void find(String words, boolean forward, Runnable then);

    void list(int which, Rows then);

    void text(int which, long id, Words then);

    /** Write a note on a highlight. */
    void note(long id, String note, Runnable then);

    /** Move fixed pages under the finger. */
    void move(float dx, float dy);

    /** Make the small picture of the open book, if it has none yet. */
    void cover(File to, int w, int h, Runnable then);

    /** The note that a tap called up, painted on paper of its own size. */
    void notePaper(Picture then);

    /** A page that is no longer shown: it can be painted on again. */
    void give(Bitmap page);

    /** Close the book and end the worker. */
    /**
     * The book is put aside for now - another app is in front: what is kept only to be quick
     * (drawn pages, a spare picture) is let go. `show` paints the page again when the reader is back.
     */
    void rest();

    /** Paint the page as it is now. */
    void show();

    void quit();
}
