package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.PorterDuff;
import android.os.Build;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.SeekBar;
import android.widget.TextView;

/**
 * The bars around the page: at the top, what is read and the way out; at
 * the bottom, in reach of a thumb, a slider through the book and what is
 * done. The system's own bars come and go with them.
 */
final class Bars {
    /** What the buttons ask for that is not the bars' own to do. */
    interface Asked {
        void leave();

        void toPage();

        void contents();

        void search();

        void look();
    }

    private final Stage stage;
    private final Asked asked;
    private View top, bottom;
    private TextView title, section, label;
    private ImageView bookmark;
    private SeekBar slider;
    private boolean dragging;

    Bars(Stage stage, Asked asked) {
        this.stage = stage;
        this.asked = asked;
    }

    /** Make the bars in the colours of the page. They are made anew when the theme changes. */
    void build() {
        if (top != null) {
            stage.root().removeView(top);
            stage.root().removeView(bottom);
        }
        top = above();
        stage.root().addView(top, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));
        bottom = below();
        stage.root().addView(bottom, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM));
    }

    /** The bar at the top: the way out, the title and the part of the book. */
    private View above() {
        Context c = stage.screen();
        Ui.Palette p = stage.palette();
        LinearLayout bar = new LinearLayout(c);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(p.surface);
        bar.setPadding(0, stage.space().above, 0, 0);
        bar.setClickable(true);
        bar.addView(Ui.icon(c, R.drawable.ic_back, p.ink, T.of(T.BACK), v -> asked.leave()));
        LinearLayout names = new LinearLayout(c);
        names.setOrientation(LinearLayout.VERTICAL);
        names.setPadding(0, 0, Ui.dp(c, 16), 0);
        title = Ui.line(c, "", 15f, p.ink);
        Ui.bold(title);
        section = Ui.line(c, "", 12f, p.muted);
        names.addView(title);
        names.addView(section);
        bar.addView(names, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return bar;
    }

    /** The bar at the bottom: the slider and the page, and under them the buttons. */
    private View below() {
        Context c = stage.screen();
        Ui.Palette p = stage.palette();
        LinearLayout foot = new LinearLayout(c);
        foot.setOrientation(LinearLayout.VERTICAL);
        foot.setBackgroundColor(p.surface);
        foot.setPadding(0, 0, 0, stage.space().below);
        foot.setClickable(true);
        LinearLayout through = new LinearLayout(c);
        through.setGravity(Gravity.CENTER_VERTICAL);
        slider = new SeekBar(c);
        slider.setMax(1000);
        slider.getProgressDrawable().setColorFilter(p.link, PorterDuff.Mode.SRC_IN);
        slider.getThumb().setColorFilter(p.link, PorterDuff.Mode.SRC_IN);
        slider.setOnSeekBarChangeListener(slid);
        LinearLayout.LayoutParams wide = new LinearLayout.LayoutParams(0, Ui.dp(c, 44), 1f);
        wide.leftMargin = Ui.dp(c, 4);
        through.addView(slider, wide);
        label = Ui.line(c, "", 13f, p.ink);
        label.setGravity(Gravity.CENTER);
        label.setMinWidth(Ui.dp(c, 84));
        label.setPadding(Ui.dp(c, 8), 0, Ui.dp(c, 14), 0);
        label.setMinHeight(Ui.dp(c, 44));
        label.setContentDescription(T.of(T.GO_TO_PAGE));
        label.setBackground(Ui.ripple(p.ink, false));
        label.setOnClickListener(v -> asked.toPage());
        through.addView(label);
        foot.addView(through);
        LinearLayout actions = new LinearLayout(c);
        bookmark = Ui.icon(c, R.drawable.ic_bookmark, p.ink, "",
                v -> stage.desk().act(Core.BOOKMARK, 0, 0, 0, null));
        View[] buttons = {
                Ui.icon(c, R.drawable.ic_contents, p.ink, T.of(T.CONTENTS), v -> asked.contents()),
                Ui.icon(c, R.drawable.ic_search, p.ink, T.of(T.SEARCH), v -> asked.search()), bookmark,
                Ui.icon(c, R.drawable.ic_look, p.ink, T.of(T.APPEARANCE), v -> asked.look())};
        for (View button : buttons) {
            ((ImageView) button).setScaleType(ImageView.ScaleType.CENTER);
            actions.addView(button, new LinearLayout.LayoutParams(0, Ui.dp(c, 52), 1f));
        }
        foot.addView(actions);
        return foot;
    }

    private final SeekBar.OnSeekBarChangeListener slid = new SeekBar.OnSeekBarChangeListener() {
        @Override
        public void onProgressChanged(SeekBar bar, int progress, boolean byHand) {
            // While the slider moves, the page it would lead to is named.
            State state = stage.state();
            if (byHand && state != null && state.pages > 0) {
                int at = state.pageAt(progress / (float) bar.getMax());
                // In the core's words, as every page is named.
                label.setText(Core.text(Core.label(at, state.pages, !state.counting)));
            }
        }

        @Override
        public void onStartTrackingTouch(SeekBar bar) {
            dragging = true;
        }

        @Override
        public void onStopTrackingTouch(SeekBar bar) {
            dragging = false;
            stage.desk().act(Core.SLIDE, bar.getProgress() / (float) bar.getMax(), 0, 0, null);
        }
    };

    /** Put what the state says on the bars. */
    void told() {
        State state = stage.state();
        if (top == null || state == null) {
            return;
        }
        title.setText(state.title);
        section.setText(state.section);
        section.setVisibility(state.section.isEmpty() ? View.GONE : View.VISIBLE);
        label.setText(state.label);
        bookmark.setImageResource(state.bookmarked ? R.drawable.ic_bookmark_on : R.drawable.ic_bookmark);
        bookmark.setContentDescription(T.of(state.bookmarked ? T.REMOVE_BOOKMARK : T.BOOKMARK_THIS_PAGE));
        if (!dragging) {
            slider.setProgress(Math.round(state.share * slider.getMax()));
        }
    }

    /** The system keeps more or less of the screen now. */
    void spaced() {
        if (top != null) {
            top.setPadding(0, stage.space().above, 0, 0);
            bottom.setPadding(0, 0, 0, stage.space().below);
        }
    }

    boolean shown() {
        return top != null && top.getVisibility() == View.VISIBLE;
    }

    /** Show the bars, or the page alone. The system's own bars come and go with ours. */
    void show(boolean shown) {
        system(shown);
        if (top == null) {
            return;
        }
        top.setVisibility(shown ? View.VISIBLE : View.GONE);
        bottom.setVisibility(shown ? View.VISIBLE : View.GONE);
        if (shown) {
            told();
        }
    }

    /** Make way for the bar that is searched with: only the system's own bars are shown. */
    void aside() {
        show(true);
        top.setVisibility(View.GONE);
        bottom.setVisibility(View.GONE);
    }

    /** Show or hide the system's own bars. The page lies under them either way, so it never jumps. */
    @SuppressWarnings("deprecation")
    private void system(boolean shown) {
        Window window = stage.screen().getWindow();
        boolean dark = stage.palette().dark;
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false);
            WindowInsetsController bars = window.getInsetsController();
            if (bars == null) {
                return;
            }
            // Hidden, they come for a moment when a finger is drawn in from the edge.
            bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            bars.setSystemBarsAppearance(dark ? 0 : light, light);
            if (shown) {
                bars.show(WindowInsets.Type.systemBars());
            } else {
                bars.hide(WindowInsets.Type.systemBars());
            }
            return;
        }
        int flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
        if (!shown) {
            flags |= View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        } else if (!dark) {
            flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        }
        window.getDecorView().setSystemUiVisibility(flags);
    }
}
