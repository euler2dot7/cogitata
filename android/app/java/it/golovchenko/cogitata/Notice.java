package it.golovchenko.cogitata;

import android.content.Context;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.TextView;

/** A few words to the reader over the foot of the page, for a moment. */
final class Notice {
    private final Stage stage;
    private TextView notice;

    Notice(Stage stage) {
        this.stage = stage;
    }

    /** Make it in the colours of the page; it is made anew when the theme changes. */
    void build() {
        if (notice != null) {
            stage.root().removeView(notice);
        }
        Context c = stage.screen();
        Ui.Palette p = stage.palette();
        notice = Ui.text(c, "", 13f, p.paper);
        notice.setBackground(Ui.box(p.ink & 0x00FFFFFF | 0xE6000000, Ui.dp(c, 18)));
        notice.setPadding(Ui.dp(c, 16), Ui.dp(c, 9), Ui.dp(c, 16), Ui.dp(c, 9));
        FrameLayout.LayoutParams low = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        low.bottomMargin = Ui.dp(c, 148);
        low.leftMargin = low.rightMargin = Ui.dp(c, 24);
        stage.root().addView(notice, low);
        notice.setVisibility(View.GONE);
    }

    void show(String words) {
        if (notice == null) {
            return;
        }
        notice.setText(words);
        notice.setVisibility(View.VISIBLE);
        notice.removeCallbacks(hide);
        notice.postDelayed(hide, 2600);
    }

    private final Runnable hide = () -> {
        if (notice != null) {
            notice.setVisibility(View.GONE);
        }
    };
}
