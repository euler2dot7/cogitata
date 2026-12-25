package it.golovchenko.cogitata;

import android.content.Context;

/** The one place where it is chosen what the screens are given to work with. */
final class Parts {
    private Parts() {}

    static Library library(Context context) {
        Context app = context.getApplicationContext();
        return new Shelf(new PrefStore(app.getSharedPreferences("shelf", Context.MODE_PRIVATE)),
                new PrefStore(app.getSharedPreferences("places", Context.MODE_PRIVATE)),
                new TreeFolders(app.getContentResolver()), app.getFilesDir());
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
