package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.PorterDuff;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.Switch;
import android.widget.TextView;

import java.io.File;

/**
 * The short sheet over the foot of the page, with what a reader changes
 * often: the theme, the light, how large and how close the text is set,
 * its typeface, and whether it is scrolled; for fixed pages, how they are
 * fitted and whether they are scrolled. Each is seen on the page above
 * as it is changed. Everything else is a row further, on the screen of
 * all settings ({@link Settings}), which has the choices of the last
 * rows here too: this sheet is the short way to them.
 */
final class LookSheet extends ScrollView {
    /** What a choice asks of the screen that opened the sheet. */
    interface Chosen {
        /** The page is to be laid out or painted anew. */
        int PAGE = 0;
        /** Nothing of the page changes (which side turns it, say). */
        int NOTHING = 1;
        int BRIGHTNESS = 2;
        int ROTATION = 3;
        /** A fixed page is shown whole, or as wide as the screen. */
        int FIT = 4;
        /** The reader's own font files are wanted: let them be chosen. */
        int OWN_FONT = 5;
        /** A PDF is shown the other way: as pages, or as text. */
        int SHOW_AS = 6;
        /** Every setting is wanted: the screen that lists them. */
        int ALL = 7;
        /** Every setting is to be as it was at first. */
        int RESET = 8;
        /** Not a setting: what is said of the reader's privacy is to be shown. */
        int PRIVACY = 9;
        /** What is at the top of the screen: the page is laid out anew, and the system's bar comes or goes. */
        int TOP = 10;

        void look(int what);
    }

    /** The paper and ink of the themes, as the core has them (view.rs). */
    private static final int[][] THEMES = {{0xFFFBFAF7, 0xFF1E1E1E}, {0xFFF4ECD8, 0xFF433422},
            {0xFF1B1C1E, 0xFFD6D3CD}, {0xFF000000, 0xFFB4B1AB}};

    private final Ui.Palette p;
    private final Shelf.Look look;
    private final Chosen chosen;
    private final LinearLayout rows;
    private final int most;
    /** How wide what stands after a slider is: the same in every row, so that the sliders end in one line. */
    private final int after;

    /**
     * `fonts`: the folder of the reader's own font files. `fixed`: the book is shown as fixed
     * pages. `most`: the sheet is never higher than this.
     */
    LookSheet(Context context, Ui.Palette palette, Shelf.Look look, File fonts, boolean fixed, int below, int most,
            Chosen chosen) {
        super(context);
        this.p = palette;
        this.look = look;
        this.chosen = chosen;
        this.most = most;
        setBackground(Ui.box(p.surface, Ui.dp(context, 18)));
        Newer.lift(this, Ui.dp(context, 10));
        Newer.clip(this);
        rows = new LinearLayout(context);
        rows.setOrientation(LinearLayout.VERTICAL);
        rows.setPadding(0, 0, 0, below);
        addView(rows);
        TextView auto = Ui.line(context, T.of(T.AUTO), 13.5f, p.ink);
        after = Math.max(Ui.dp(context, 44), Math.round(auto.getPaint().measureText(T.of(T.AUTO))) + Ui.dp(context, 22));

        handle();
        themes();
        brightness(auto);
        if (!fixed) {
            int smallest = Wire.Choices.SMALLEST;
            slider(R.drawable.ic_look, T.TEXT_SIZE, Wire.Choices.LARGEST - smallest, Math.round(look.size) - smallest,
                    smallest, step -> look.size = smallest + step);
            slider(R.drawable.ic_spacing, T.LINE_SPACING, Wire.Choices.SPACINGS - 1, look.spacing, 1,
                    step -> look.spacing = step);
            slider(R.drawable.ic_margins, T.MARGINS, Wire.Choices.MARGINS - 1, look.margins, 1,
                    step -> look.margins = step);
            choice(T.FONT, new int[] {T.SERIF, T.SANS, T.FONT_OWN}, look.typeface, which -> {
                String[] files = fonts.list();
                boolean choose = look.take(which, files != null && files.length > 0);
                chosen.look(Chosen.PAGE);
                if (choose) {
                    post(() -> chosen.look(Chosen.OWN_FONT));
                }
            });
            toggle(T.SCROLLING, look.scrolled(false), on -> look.scroll(false, on));
        } else {
            choice(T.FIT, new int[] {T.FIT_PAGE, T.FIT_WIDTH}, look.fitWidth ? 1 : 0, which -> {
                look.fitWidth = which == 1;
                chosen.look(Chosen.FIT);
            });
            toggle(T.SCROLLING, look.scrolled(true), on -> look.scroll(true, on));
        }
        further();
    }

    @Override
    protected void onMeasure(int width, int height) {
        super.onMeasure(width, MeasureSpec.makeMeasureSpec(most, MeasureSpec.AT_MOST));
    }

    private static LinearLayout.LayoutParams wide(int height) {
        return new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, height);
    }

    /** The short bar at the top that says: this is a sheet, and it goes away. */
    private void handle() {
        Context c = getContext();
        View bar = new View(c);
        bar.setBackground(Ui.box(p.line, Ui.dp(c, 2)));
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(Ui.dp(c, 32), Ui.dp(c, 4));
        place.gravity = Gravity.CENTER_HORIZONTAL;
        place.topMargin = Ui.dp(c, 8);
        place.bottomMargin = Ui.dp(c, 10);
        rows.addView(bar, place);
    }

    // ----- The themes ---------------------------------------------------------

    /** The themes as what they are: a small page of each, in its paper and ink, with its name under it. */
    private void themes() {
        Context c = getContext();
        LinearLayout row = new LinearLayout(c);
        row.setPadding(Ui.dp(c, 14), 0, Ui.dp(c, 14), Ui.dp(c, 4));
        themes(row);
        rows.addView(row, wide(ViewGroup.LayoutParams.WRAP_CONTENT));
    }

    private void themes(LinearLayout row) {
        Context c = getContext();
        row.removeAllViews();
        int[] names = {T.AUTO, T.LIGHT, T.SEPIA, T.DARK, T.BLACK};
        for (int i = 0; i < names.length; i++) {
            int theme = i - 1;
            boolean on = look.theme == theme;
            LinearLayout one = new LinearLayout(c);
            one.setOrientation(LinearLayout.VERTICAL);
            one.setPadding(Ui.dp(c, 6), Ui.dp(c, 4), Ui.dp(c, 6), Ui.dp(c, 4));
            one.setBackground(Ui.pressable(0, p.ink, Ui.dp(c, 8)));
            one.addView(new SmallPage(c, theme, on), wide(Ui.dp(c, 40)));
            TextView name = Ui.line(c, T.of(names[i]), 12f, on ? p.ink : p.muted);
            name.setGravity(Gravity.CENTER);
            name.setPadding(0, Ui.dp(c, 5), 0, 0);
            one.addView(name, wide(ViewGroup.LayoutParams.WRAP_CONTENT));
            one.setContentDescription(T.of(T.THEME) + ": " + T.of(names[i]));
            one.setOnClickListener(v -> {
                if (look.theme != theme) {
                    // The page is painted in the new colours. If they are others, the whole
                    // sheet is made anew in them; if not (light by day is light), this row is.
                    look.theme = theme;
                    themes(row);
                    chosen.look(Chosen.PAGE);
                }
            });
            row.addView(one, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        }
    }

    /** One theme to choose, as a small page: -1 is the system's own day and night, half of each. */
    private final class SmallPage extends View {
        private final int theme;
        private final boolean on;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF page = new RectF();

        SmallPage(Context context, int theme, boolean on) {
            super(context);
            this.theme = theme;
            this.on = on;
            paint.setTypeface(Typeface.SERIF);
            paint.setTextAlign(Paint.Align.CENTER);
            paint.setTextSize(Ui.dp(context, 16));
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float edge = Ui.dp(getContext(), on ? 2f : 1f), half = edge / 2f, round = Ui.dp(getContext(), 6);
            page.set(half, half, getWidth() - half, getHeight() - half);
            int[] day = THEMES[Math.max(0, theme)], night = THEMES[theme < 0 ? 2 : theme];
            float middle = getWidth() / 2f, line = getHeight() / 2f - (paint.ascent() + paint.descent()) / 2f;
            for (int side = 0; side < 2; side++) {
                int[] colours = side == 0 ? day : night;
                canvas.save();
                canvas.clipRect(side == 0 ? 0 : middle, 0, side == 0 ? middle : getWidth(), getHeight());
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(colours[0]);
                canvas.drawRoundRect(page, round, round, paint);
                paint.setColor(colours[1]);
                canvas.drawText("Aa", middle, line, paint);
                canvas.restore();
            }
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(edge);
            paint.setColor(on ? p.ink : p.line);
            canvas.drawRoundRect(page, round, round, paint);
        }
    }

    // ----- The sliders --------------------------------------------------------

    private interface Step {
        void to(int step);
    }

    /** A row of the sheet: a sign that says what it is of, a slider, and what stands after it. */
    private SeekBar row(int sign, String name, int steps, int at, View last) {
        Context c = getContext();
        LinearLayout row = new LinearLayout(c);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(Ui.dp(c, 20), 0, Ui.dp(c, 16), 0);
        ImageView picture = new ImageView(c);
        picture.setImageDrawable(Icon.of(c, sign));
        picture.setColorFilter(p.muted, PorterDuff.Mode.SRC_IN);
        row.addView(picture, new LinearLayout.LayoutParams(Ui.dp(c, 24), Ui.dp(c, 24)));
        SeekBar bar = new SeekBar(c);
        bar.setMax(steps);
        bar.setProgress(Math.max(0, Math.min(steps, at)));
        // One colour: the ink of the page.
        bar.getProgressDrawable().setColorFilter(p.ink, PorterDuff.Mode.SRC_IN);
        bar.getThumb().setColorFilter(p.ink, PorterDuff.Mode.SRC_IN);
        bar.setContentDescription(name);
        row.addView(bar, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(last, new LinearLayout.LayoutParams(after, ViewGroup.LayoutParams.WRAP_CONTENT));
        rows.addView(row, wide(Ui.dp(c, 48)));
        return bar;
    }

    /**
     * A slider of so many steps, from 0, that changes the text on the page as it is moved.
     * After it stands the step it is at, counted from `first`: a number to come back to.
     */
    private void slider(int sign, int name, int steps, int at, int first, Step step) {
        TextView number = Ui.line(getContext(), "", 13.5f, p.muted);
        number.setGravity(Gravity.END);
        SeekBar bar = row(sign, T.of(name), steps, at, number);
        number.setText(String.valueOf(first + bar.getProgress()));
        bar.setOnSeekBarChangeListener(new Moved() {
            @Override
            public void onProgressChanged(SeekBar seek, int progress, boolean byHand) {
                if (byHand) {
                    number.setText(String.valueOf(first + progress));
                    step.to(progress);
                    chosen.look(Chosen.PAGE);
                }
            }
        });
    }

    /**
     * How bright the screen is while reading. As the system has it, until the slider is moved;
     * "Auto" gives it back to the system.
     */
    private void brightness(TextView auto) {
        Context c = getContext();
        auto.setGravity(Gravity.CENTER);
        auto.setMinHeight(Ui.dp(c, 32));
        auto.setContentDescription(T.of(T.BRIGHTNESS) + ": " + T.of(T.AUTO));
        SeekBar bar = row(R.drawable.ic_light, T.of(T.BRIGHTNESS), 99,
                look.brightness < 0 ? 49 : Math.round(look.brightness * 100) - 1, auto);
        Runnable shown = () -> {
            boolean system = look.brightness < 0;
            // In force, "Auto" stands filled; the slider is pale then: it is not what lights the screen.
            auto.setTextColor(system ? p.surface : p.muted);
            auto.setBackground(system ? Ui.box(p.ink, Ui.dp(c, 6)) : Ui.pressable(0, p.ink, Ui.dp(c, 6)));
            bar.setAlpha(system ? 0.4f : 1f);
        };
        shown.run();
        auto.setOnClickListener(v -> {
            look.brightness = -1f;
            shown.run();
            chosen.look(Chosen.BRIGHTNESS);
        });
        bar.setOnSeekBarChangeListener(new Moved() {
            @Override
            public void onProgressChanged(SeekBar seek, int progress, boolean byHand) {
                if (byHand) {
                    look.brightness = (progress + 1) / 100f;
                    shown.run();
                    chosen.look(Chosen.BRIGHTNESS);
                }
            }
        });
    }

    /** A slider tells only where it is moved to. */
    private abstract static class Moved implements SeekBar.OnSeekBarChangeListener {
        @Override
        public void onStartTrackingTouch(SeekBar seek) {}

        @Override
        public void onStopTrackingTouch(SeekBar seek) {}
    }

    // ----- Rows of words -------------------------------------------------------

    private interface Which {
        void of(int which);
    }

    private interface Switched {
        void to(boolean on);
    }

    /** A row with words at its left, and something after them; it is as high as a finger needs. */
    private LinearLayout words(int name, View last) {
        Context c = getContext();
        LinearLayout row = new LinearLayout(c);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(Ui.dp(c, 20), 0, Ui.dp(c, 16), 0);
        row.setBackground(Ui.ripple(p.ink, false));
        row.addView(Ui.line(c, T.of(name), 15f, p.ink),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(last);
        rows.addView(row, wide(Ui.dp(c, 48)));
        return row;
    }

    /**
     * A row with one of a few things chosen, which stands at its right. A touch asks which it
     * shall be; the one that is taken is told, the one in force too.
     */
    private void choice(int name, int[] choices, int inForce, Which which) {
        Context c = getContext();
        String[] names = new String[choices.length];
        for (int i = 0; i < choices.length; i++) {
            names[i] = T.of(choices[i]);
        }
        int[] now = {Math.max(0, Math.min(names.length - 1, inForce))};
        TextView value = Ui.line(c, names[now[0]], 14f, p.muted);
        words(name, value).setOnClickListener(v -> Dialogs.choose(c, p.dark, T.of(name), names, now[0], chose -> {
            now[0] = chose;
            value.setText(names[chose]);
            which.of(chose);
        }));
    }

    /** A row with a switch: a touch anywhere on it turns the switch, and the page follows. */
    private void toggle(int name, boolean on, Switched switched) {
        Switch turn = new Switch(getContext());
        turn.setChecked(on);
        Newer.colour(turn, p.ink, Ui.mix(p.surface, p.ink, 0.45f));
        // The row is what is touched, and what is named to those who cannot see it.
        turn.setClickable(false);
        turn.setFocusable(false);
        LinearLayout row = words(name, turn);
        row.setContentDescription(T.of(name));
        row.setOnClickListener(v -> {
            turn.setChecked(!turn.isChecked());
            switched.to(turn.isChecked());
            chosen.look(Chosen.PAGE);
        });
    }

    // ----- The way to everything else ----------------------------------------

    /** The row that leads to the screen of all settings. */
    private void further() {
        Context c = getContext();
        View rule = new View(c);
        rule.setBackgroundColor(p.line);
        LinearLayout.LayoutParams under = wide(Math.max(1, Ui.dp(c, 1) / 2));
        under.topMargin = Ui.dp(c, 6);
        rows.addView(rule, under);
        LinearLayout row = new LinearLayout(c);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(Ui.dp(c, 20), 0, Ui.dp(c, 14), 0);
        row.setBackground(Ui.ripple(p.ink, false));
        row.addView(Ui.line(c, T.of(T.ALL_SETTINGS), 15f, p.ink),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        ImageView sign = new ImageView(c);
        sign.setImageDrawable(Icon.of(c, R.drawable.ic_further));
        sign.setColorFilter(p.muted, PorterDuff.Mode.SRC_IN);
        row.addView(sign, new LinearLayout.LayoutParams(Ui.dp(c, 24), Ui.dp(c, 24)));
        row.setOnClickListener(v -> chosen.look(Chosen.ALL));
        rows.addView(row, wide(Ui.dp(c, 52)));
    }
}
