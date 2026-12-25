package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Bitmap;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;

/** A note of the book, shown over the foot of the page it belongs to. */
final class NoteSheet {
    private final Stage stage;

    NoteSheet(Stage stage) {
        this.stage = stage;
    }

    /** `paper`: the note, painted by the core. */
    void show(Bitmap paper) {
        Context c = stage.screen();
        Ui.Palette p = stage.palette();
        LinearLayout sheet = new LinearLayout(c);
        sheet.setOrientation(LinearLayout.VERTICAL);
        sheet.setBackground(Ui.box(p.paper, Ui.dp(c, 16)));
        sheet.setElevation(Ui.dp(c, 12));
        int side = Ui.dp(c, 22);
        ImageView words = new ImageView(c);
        words.setImageBitmap(paper);
        words.setAdjustViewBounds(true);
        ScrollView scroll = new ScrollView(c);
        scroll.setPadding(side, Ui.dp(c, 16), side, Ui.dp(c, 4));
        scroll.addView(words, new FrameLayout.LayoutParams(paper.getWidth(), paper.getHeight()));
        int most = Math.round(stage.root().getHeight() * 0.5f);
        int high = Math.min(most, paper.getHeight() + Ui.dp(c, 20));
        sheet.addView(scroll, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, high));
        // On to where the note stands in the book; "back" returns from there.
        ImageView there = Ui.icon(c, R.drawable.ic_forward, p.muted, T.of(T.GO_TO_PAGE), v -> {
            stage.close();
            stage.desk().act(Core.TO_NOTE, 0, 0, 0, null);
        });
        LinearLayout.LayoutParams end = new LinearLayout.LayoutParams(Ui.dp(c, 48), Ui.dp(c, 44));
        end.gravity = Gravity.END;
        end.bottomMargin = stage.space().below;
        sheet.addView(there, end);
        int width = Math.min(stage.root().getWidth(), paper.getWidth() + 2 * side);
        stage.over(sheet, new FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL), false);
    }
}
