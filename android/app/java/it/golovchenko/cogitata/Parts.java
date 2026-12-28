package it.golovchenko.cogitata;

import android.content.Context;

/** The one place where it is chosen what the screens are given to work with. */
final class Parts {
    private Parts() {}

    static Library library(Context context) {
        Context app = context.getApplicationContext();
        return new Shelf(new PrefStore(app.getSharedPreferences("shelf", Context.MODE_PRIVATE)),
                new PrefStore(app.getSharedPreferences("places", Context.MODE_PRIVATE)),
                folders(app), app.getFilesDir(), small(app));
    }

    /** Whether the screen is a phone's: less than 600 points at its shorter side. */
    private static boolean small(Context app) {
        return app.getResources().getConfiguration().smallestScreenWidthDp < 600;
    }

    /**
     * The folders of books: trees of documents the reader opened with the system's chooser,
     * or, where the system has no such chooser (before Android 5.0), plain folders of the
     * shared storage.
     */
    private static Folders folders(Context app) {
        return Newer.choosesFolders() ? new TreeFolders(app.getContentResolver()) : new FileFolders();
    }

    /** The desk a screen has its open book on, with a worker of its own. */
    static OpenBook desk(Context context) {
        return new Desk(context, true);
    }

    /** Who makes the small pictures for the list of books: a desk of its own, with no book open on it. */
    static Portraits portraits(Context context) {
        return new Desk(context, false);
    }
}
