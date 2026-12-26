package it.golovchenko.cogitata;

import android.content.ContentResolver;
import android.content.Intent;
import android.net.Uri;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

/** The font files of the reader's own: they are chosen, and copied to where the core looks for them. */
final class OwnFonts {
    private final Stage stage;
    private final int request;

    /** `request`: the number the screen knows the answer of the file chooser by. */
    OwnFonts(Stage stage, int request) {
        this.stage = stage;
        this.request = request;
    }

    /** Let the reader choose font files of their own: one, or the four faces of a family. */
    void choose() {
        if (!Newer.choosesFiles()) {
            // A system without a chooser of files: ours, and one file at a time.
            PathChooser.show(stage.screen(), stage.palette(), PathList.FONT,
                    file -> take(new Intent().setData(Uri.fromFile(file))));
            return;
        }
        try {
            stage.screen().startActivityForResult(Newer.fileWanted(true), request);
        } catch (Exception e) {
            // No file chooser on this device: the font stays what it was.
        }
    }

    /** Take the files chosen as the reader's own font, each as the face its name says it is. */
    void take(Intent chosen) {
        List<Uri> files = new ArrayList<>();
        if (chosen.getClipData() != null) {
            for (int i = 0; i < chosen.getClipData().getItemCount(); i++) {
                files.add(chosen.getClipData().getItemAt(i).getUri());
            }
        } else if (chosen.getData() != null) {
            files.add(chosen.getData());
        }
        File folder = stage.shelf().fonts();
        File[] old = folder.listFiles();
        for (File file : old == null ? new File[0] : old) {
            file.delete();
        }
        ContentResolver from = stage.screen().getContentResolver();
        int number = 0;
        for (Uri file : files) {
            // Under its own name: by that the core knows which face it is, and whether it is a font at all.
            File to = new File(folder, number++ + "-" + Links.nameOf(from, file).replace('/', '_'));
            try (InputStream in = from.openInputStream(file); OutputStream out = new FileOutputStream(to)) {
                byte[] buffer = new byte[1 << 16];
                for (int read = in.read(buffer); read > 0; read = in.read(buffer)) {
                    out.write(buffer, 0, read);
                }
            } catch (Exception e) {
                to.delete();
            }
        }
        stage.desk().act(Core.NEW_FONT, 0, 0, 0, null);
    }
}
