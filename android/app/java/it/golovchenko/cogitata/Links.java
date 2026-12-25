package it.golovchenko.cogitata;

import android.content.ContentResolver;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;

/** What Android says of a file by its link. */
final class Links {
    private Links() {}

    /** The name of a file as the reader knows it: it says the format. */
    static String nameOf(ContentResolver files, Uri uri) {
        if ("content".equals(uri.getScheme())) {
            try (Cursor cursor = files.query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
                if (cursor != null && cursor.moveToFirst() && !cursor.isNull(0)) {
                    return cursor.getString(0);
                }
            } catch (Exception e) {
                // The name its address ends in will do.
            }
        }
        String last = uri.getLastPathSegment();
        return last == null ? "" : last.substring(last.lastIndexOf('/') + 1);
    }
}
