package it.golovchenko.cogitata;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/**
 * What a folder shows to a reader who is choosing in it: its folders first, then the files
 * of the kind that is wanted, each by name; nothing hidden. The chooser of our own, for
 * systems that have none, shows these rows.
 */
final class PathList {
    private PathList() {}

    /** What is being chosen. */
    static final int BOOK = 0, FOLDER = 1, FONT = 2;

    static final class Row implements Comparable<Row> {
        final String name;
        final boolean folder;

        Row(String name, boolean folder) {
            this.name = name;
            this.folder = folder;
        }

        @Override
        public int compareTo(Row other) {
            if (folder != other.folder) {
                return folder ? -1 : 1;
            }
            return name.compareToIgnoreCase(other.name);
        }
    }

    /**
     * Whether what a folder lists under a name is that folder's own, and not a way to
     * somewhere else (a link): `real` is where it truly is, `folder` where the folder truly
     * is. Links are not followed: they lead round in circles, and to the same books twice.
     */
    static boolean own(String folder, String name, String real) {
        String under = folder.endsWith("/") ? folder + name : folder + "/" + name;
        return under.equals(real);
    }

    /**
     * Whether the chooser may go up to a folder: not to the top of all files, where the
     * system's own things are and no books. (The cards of a device lie one below it.)
     */
    static boolean reachable(String folder) {
        return folder != null && !folder.isEmpty() && !folder.equals("/");
    }

    /** Whether a file of this name can be chosen as that. */
    static boolean wanted(String name, int what) {
        String lower = name.toLowerCase(Locale.ROOT);
        switch (what) {
            case BOOK:
            case FOLDER:
                // (Where a folder is chosen its books are shown too: by them the reader knows it.)
                return Shelf.isBook(name);
            case FONT:
                return lower.endsWith(".ttf") || lower.endsWith(".otf") || lower.endsWith(".ttc");
            default:
                return false;
        }
    }

    /** The rows of a folder that holds things of these names; `folders` says which of them are folders. */
    static List<Row> of(String[] names, boolean[] folders, int what) {
        List<Row> rows = new ArrayList<>();
        for (int i = 0; i < names.length; i++) {
            String name = names[i];
            if (name == null || name.isEmpty() || name.startsWith(".")) {
                continue;
            }
            if (folders[i] || wanted(name, what)) {
                rows.add(new Row(name, folders[i]));
            }
        }
        Collections.sort(rows);
        return rows;
    }
}
