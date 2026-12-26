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
                File file = new File(folder, name.replace('/', '_'));
                save(Uri.fromFile(file));
                if (file.length() > 0) {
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

    /** The reader has chosen where. */
    void save(Uri to) {
        try (OutputStream out = stage.screen().getContentResolver().openOutputStream(to, "wt")) {
            out.write(Core.bytes(notes));
        } catch (Exception e) {
            stage.tell(T.of(T.MISSING));
        }
        notes = "";
    }
}
