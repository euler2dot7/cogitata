package it.golovchenko.cogitata;

import android.net.Uri;
import java.io.File;
import java.io.IOException;

/**
 * Folders as plain files of the shared storage: for systems that have no chooser of folders
 * of their own (before Android 5.0), where the app is allowed to read that storage instead.
 * A tree is the address of a folder ("file:///..."), and a folder is listed by its path.
 */
final class FileFolders implements Folders {
    @Override
    public void list(String tree, String folder, Each each) throws IOException {
        File from = new File(folder == null ? Uri.parse(tree).getPath() : folder);
        File[] found = from.listFiles();
        if (found == null) {
            throw new IOException(from.getPath());
        }
        String real = from.getCanonicalPath();
        for (File one : found) {
            // (A link is passed over: see `PathList.own`.)
            if (!PathList.own(real, one.getName(), one.getCanonicalPath())) {
                continue;
            }
            if (!each.is(one.getPath(), one.getName(), one.isDirectory(), Uri.fromFile(one).toString())) {
                return;
            }
        }
    }
}
