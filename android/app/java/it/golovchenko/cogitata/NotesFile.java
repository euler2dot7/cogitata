package it.golovchenko.cogitata;

import java.io.File;
import android.os.Environment;
import android.app.Activity;
import android.content.Intent;
import android.net.Uri;

import java.io.OutputStream;

/** The highlights, notes and bookmarks, written to a file the reader chooses. */
final class NotesFile {
    private final Stage stage;
    private final int request;
    /** What is to be written, while the reader chooses where. */
    private String notes = "";

    /** `request`: the number the screen knows the answer of the file chooser by. */
    NotesFile(Stage stage, int request) {
        this.stage = stage;
        this.request = request;
    }

    /** Write the highlights, notes and bookmarks to a file the reader chooses. */
    void export() {
        Activity screen = stage.screen();
        stage.desk().text(Core.TEXT_NOTES_FILE, 0, text -> {
            if (text.isEmpty()) {
                stage.tell(T.of(T.NOTHING_TO_EXPORT));
                return;
            }
            notes = text;
            String name = stage.state().title + " - notes.md";
            if (!Newer.choosesFiles()) {
                // A system without a chooser of places: among the documents of the shared storage.
                File folder = new File(Environment.getExternalStorageDirectory(), "Documents");
                folder.mkdirs();
                // (A title may hold what the name of a file on a memory card may not.)
                File file = free(folder, name.replaceAll("[\\\\/:*?\"<>|]", "_"), Core.bytes(text));
                if (save(Uri.fromFile(file))) {
                    stage.tell(file.getPath());
                }
                return;
            }
            Intent save = Newer.placeWanted("text/markdown", name);
            try {
                screen.startActivityForResult(save, request);
            } catch (Exception e) {
                // No app to choose a place with: hand the text to any app that takes text.
                screen.startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain")
                        .putExtra(Intent.EXTRA_TEXT, text), null));
            }
        });
    }

    /**
     * The file to write notes into, in a folder: the one of that name, unless there is one
     * already that says something else - notes of another book of the same title, or notes
     * the reader has written on in the meantime. Then the next of that name with a number.
     */
    private static File free(File folder, String name, byte[] notes) {
        int dot = name.lastIndexOf('.');
        for (int number = 1; number < 100; number++) {
            File file = new File(folder,
                    number == 1 ? name : name.substring(0, dot) + " (" + number + ")" + name.substring(dot));
            if (!file.exists() || same(file, notes)) {
                return file;
            }
        }
        return new File(folder, name);
    }

    private static boolean same(File file, byte[] notes) {
        if (file.length() != notes.length) {
            return false;
        }
        byte[] kept = new byte[notes.length];
        try (java.io.FileInputStream in = new java.io.FileInputStream(file)) {
            int read = 0;
            while (read < kept.length) {
                int more = in.read(kept, read, kept.length - read);
                if (more < 0) {
                    return false;
                }
                read += more;
            }
        } catch (Exception e) {
            return false;
        }
        return java.util.Arrays.equals(kept, notes);
    }

    /** The reader has chosen where. Returns whether the notes are there now; if not, the reader is told. */
    boolean save(Uri to) {
        boolean written = true;
        try (OutputStream out = stage.screen().getContentResolver().openOutputStream(to, "wt")) {
            out.write(Core.bytes(notes));
        } catch (Exception e) {
            written = false;
            stage.tell(T.of(T.MISSING));
        }
        notes = "";
        return written;
    }
}
