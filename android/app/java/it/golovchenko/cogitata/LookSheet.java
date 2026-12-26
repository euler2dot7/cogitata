package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.PorterDuff;
import android.graphics.Typeface;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;

import java.io.File;
import java.util.Locale;

/**
 * The sheet that changes how the page looks and answers. It stays open
 * while the reader chooses, so that each choice is seen on the page
 * behind it. A book of text and a book of fixed pages have different
 * things to choose.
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

        void look(int what);
    }

    /** The paper and ink of the themes, as the core has them (view.rs). */
    private static final int[][] THEMES = {{0xFFFBFAF7, 0xFF1E1E1E}, {0xFFF4ECD8, 0xFF433422},
            {0xFF1B1C1E, 0xFFD6D3CD}, {0xFF000000, 0xFFB4B1AB}};

    private final Ui.Palette p;
    private final Shelf.Look look;
    private final Shelf.Book book;
    private final File fonts;
    private final boolean fixed;
    private final Chosen chosen;
    private final LinearLayout rows;
    private final int most;

    /**
     * `fonts`: the folder of the reader's own font files. `fixed`: the book is shown as fixed pages.
     * `most`: the sheet is never higher than this.
     */
    LookSheet(Context context, Ui.Palette palette, Shelf.Look look, Shelf.Book book, File fonts, boolean fixed,
            int below, int most, Chosen chosen) {
        super(context);
        this.p = palette;
        this.look = look;
        this.book = book;
        this.fonts = fonts;
        this.fixed = fixed;
        this.chosen = chosen;
        this.most = most;
        setBackground(Ui.box(p.surface, Ui.dp(context, 18)));
        Newer.lift(this, Ui.dp(context, 10));
        Newer.clip(this);
        rows = new LinearLayout(context);
        rows.setOrientation(LinearLayout.VERTICAL);
        rows.setPadding(Ui.dp(context, 18), Ui.dp(context, 12), Ui.dp(context, 18), Ui.dp(context, 12) + below);
        addView(rows);
        fill();
    }

    @Override
    protected void onMeasure(int width, int height) {
        super.onMeasure(width, MeasureSpec.makeMeasureSpec(most, MeasureSpec.AT_MOST));
    }

    private void fill() {
        rows.removeAllViews();
        themes();
        brightness();
        boolean pdf = book.canBeText();
        if (fixed) {
            row(T.FIT, choices(names(T.FIT_PAGE, T.FIT_WIDTH), look.fitWidth ? 1 : 0, Chosen.FIT,
                    choice -> look.fitWidth = choice == 1));
            row(T.MARGINS, choices(names(T.WHOLE, T.TRIMMED), look.trim ? 1 : 0, Chosen.PAGE,
                    choice -> look.trim = choice == 1));
        } else {
            row(T.TEXT_SIZE, steps());
            row(T.FONT, choices(names(T.SERIF, T.SANS, T.FONT_OWN), look.typeface, Chosen.PAGE, choice -> {
                // The reader's own font is chosen each time it is tapped anew.
                boolean again = choice == 2 && (look.typeface == 2 || !fonts.exists() || fonts.list().length == 0);
                look.typeface = choice;
                if (choice == 2 && again) {
                    post(() -> chosen.look(Chosen.OWN_FONT));
                }
            }));
            // Numbers as the language of the device writes them: 1,4 or 1.4.
            String[] spacings = new String[3];
            for (int i = 0; i < 3; i++) {
                spacings[i] = String.format(Locale.getDefault(), "%.1f", 1.4f + 0.1f * i);
            }
            row(T.LINE_SPACING, choices(spacings, look.spacing, Chosen.PAGE, choice -> look.spacing = choice));
            row(T.MARGINS, choices(names(T.NARROW, T.MEDIUM, T.WIDE), look.margins, Chosen.PAGE,
                    choice -> look.margins = choice));
            row(T.ALIGNMENT, choices(names(T.JUSTIFIED, T.LEFT), look.ragged ? 1 : 0, Chosen.PAGE,
                    choice -> look.ragged = choice == 1));
            row(T.HYPHENATION, choices(names(T.ON, T.OFF), look.hyphens ? 0 : 1, Chosen.PAGE,
                    choice -> look.hyphens = choice == 0));
        }
        // One strip that moves under the finger - the text, or the pages one after another -
        // or pages that are turned.
        row(T.SCROLLING, choices(names(T.ON, T.OFF), look.scroll ? 0 : 1, Chosen.PAGE,
                choice -> look.scroll = choice == 0));
        if (!fixed) {
            // Columns of text side by side: as many as are comfortable, one, or two wherever
            // they fit - on a tablet held upright too. Scrolled text is one strip: none is
            // marked then, and one that is chosen has the pages turned again.
            row(T.PAGES, choices(names(T.AUTO, T.ONE, T.TWO), look.columnsInForce(), Chosen.PAGE, look::choose));
        }
        if (pdf) {
            row(T.SHOW_AS, choices(names(T.PAGES, T.TEXT), book.asText ? 1 : 0, Chosen.SHOW_AS,
                    choice -> book.asText = choice == 1));
        }
        // Which sides of the page turn it forward: the right one, both, or the left one.
        String[] sides = {"\u2190  \u2192", "\u2192  \u2192", "\u2192  \u2190"};
        row(T.TAPS, choices(sides, look.taps, Chosen.NOTHING, choice -> look.taps = choice));
        row(T.ROTATION, choices(names(T.AUTO, T.LOCKED), look.locked ? 1 : 0, Chosen.ROTATION,
                choice -> look.locked = choice == 1));
    }

    private static String[] names(int... texts) {
        String[] names = new String[texts.length];
        for (int i = 0; i < texts.length; i++) {
            names[i] = T.of(texts[i]);
        }
        return names;
    }

    private void row(int name, View control) {
        Context c = getContext();
        LinearLayout row = new LinearLayout(c);
        row.setGravity(Gravity.CENTER_VERTICAL);
        TextView label = Ui.line(c, T.of(name), 13.5f, p.muted);
        row.addView(label, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 0.4f));
        row.addView(control, new LinearLayout.LayoutParams(0, Ui.dp(c, 40), 0.6f));
        LinearLayout.LayoutParams apart = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT);
        apart.topMargin = apart.bottomMargin = Ui.dp(c, 4);
        rows.addView(row, apart);
    }

    private interface Choice {
        void of(int chosen);
    }

    /** Choices side by side in a trough; the one in force stands out of it, in the colour of the page. */
    private LinearLayout choices(String[] names, int inForce, int what, Choice choice) {
        Context c = getContext();
        LinearLayout trough = new LinearLayout(c);
        trough.setBackground(Ui.box(Ui.mix(p.surface, p.ink, 0.09f), Ui.dp(c, 9)));
        int gap = Ui.dp(c, 3);
        trough.setPadding(gap, gap, gap, gap);
        for (int i = 0; i < names.length; i++) {
            int number = i;
            boolean on = i == inForce;
            // Signs in place of words (which side turns the page) are set larger, to be seen.
            float size = names[i].isEmpty() || Character.isLetterOrDigit(names[i].charAt(0)) ? 13.5f : 20f;
            TextView name = Ui.line(c, names[i], size, on ? p.ink : Ui.mix(p.ink, p.surface, 0.3f));
            name.setGravity(Gravity.CENTER);
            name.setTypeface(Typeface.create(Typeface.DEFAULT, on ? Typeface.BOLD : Typeface.NORMAL));
            name.setBackground(on ? Ui.box(p.paper, Ui.dp(c, 7)) : Ui.pressable(0, p.ink, Ui.dp(c, 7)));
            name.setOnClickListener(v -> {
                choice.of(number);
                fill();
                chosen.look(what);
            });
            trough.addView(name, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        }
        return trough;
    }

    /** The themes as what they are: a round of their paper with a letter in their ink. */
    private void themes() {
        Context c = getContext();
        LinearLayout row = new LinearLayout(c);
        row.setGravity(Gravity.CENTER);
        int[] names = {T.AUTO, T.LIGHT, T.SEPIA, T.DARK, T.BLACK};
        for (int i = 0; i < names.length; i++) {
            int theme = i - 1;
            Swatch swatch = new Swatch(c, theme, look.theme == theme);
            swatch.setContentDescription(T.of(T.THEME) + ": " + T.of(names[i]));
            swatch.setOnClickListener(v -> {
                look.theme = theme;
                fill();
                chosen.look(Chosen.PAGE);
            });
            row.addView(swatch, new LinearLayout.LayoutParams(0, Ui.dp(c, 52), 1f));
        }
        LinearLayout.LayoutParams apart = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT);
        apart.bottomMargin = Ui.dp(c, 4);
        rows.addView(row, apart);
    }

    /** One theme to choose: -1 is the system's own day and night. */
    private final class Swatch extends View {
        private final int theme;
        private final boolean on;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF round = new RectF();

        Swatch(Context context, int theme, boolean on) {
            super(context);
            this.theme = theme;
            this.on = on;
            setBackground(Ui.ripple(p.ink, true));
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float cx = getWidth() / 2f, cy = getHeight() / 2f, r = Ui.dp(getContext(), 17);
            int[] day = THEMES[Math.max(0, theme)], night = THEMES[theme < 0 ? 2 : theme];
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(day[0]);
            round.set(cx - r, cy - r, cx + r, cy + r);
            canvas.drawArc(round, 90, 180, true, paint);
            paint.setColor(night[0]);
            canvas.drawArc(round, 270, 180, true, paint);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(Ui.dp(getContext(), on ? 2.5f : 1f));
            paint.setColor(on ? p.link : p.line);
            canvas.drawCircle(cx, cy, r + (on ? Ui.dp(getContext(), 3) : 0), paint);
            paint.setStyle(Paint.Style.FILL);
            paint.setTextAlign(Paint.Align.CENTER);
            paint.setTextSize(Ui.dp(getContext(), 15));
            paint.setTypeface(Typeface.create(Typeface.SERIF, Typeface.BOLD));
            paint.setColor(theme < 0 ? day[1] : night[1]);
            canvas.drawText("A", theme < 0 ? cx - r / 2.2f : cx, cy + Ui.dp(getContext(), 5.5f), paint);
            if (theme < 0) {
                paint.setColor(night[1]);
                canvas.drawText("A", cx + r / 2.2f, cy + Ui.dp(getContext(), 5.5f), paint);
            }
        }
    }

    /** How bright the screen is while reading; at the far left it is as the system has it. */
    private void brightness() {
        Context c = getContext();
        SeekBar bar = new SeekBar(c);
        bar.setMax(100);
        bar.setProgress(look.brightness < 0 ? 0 : Math.max(1, Math.round(look.brightness * 100)));
        bar.getProgressDrawable().setColorFilter(p.link, PorterDuff.Mode.SRC_IN);
        bar.getThumb().setColorFilter(p.link, PorterDuff.Mode.SRC_IN);
        bar.setContentDescription(T.of(T.BRIGHTNESS));
        bar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar seek, int progress, boolean byHand) {
                if (byHand) {
                    look.brightness = progress == 0 ? -1f : progress / 100f;
                    chosen.look(Chosen.BRIGHTNESS);
                }
            }

            @Override
            public void onStartTrackingTouch(SeekBar seek) {}

            @Override
            public void onStopTrackingTouch(SeekBar seek) {}
        });
        row(T.BRIGHTNESS, bar);
    }

    /** The text size: smaller, what it is, larger. */
    private LinearLayout steps() {
        Context c = getContext();
        LinearLayout trough = new LinearLayout(c);
        trough.setBackground(Ui.box(Ui.mix(p.surface, p.ink, 0.09f), Ui.dp(c, 9)));
        trough.setGravity(Gravity.CENTER_VERTICAL);
        TextView size = Ui.line(c, String.valueOf(Math.round(look.size)), 14f, p.ink);
        size.setGravity(Gravity.CENTER);
        Ui.bold(size);
        trough.addView(Ui.icon(c, R.drawable.ic_minus, p.ink, "\u2212", v -> step(-1f)),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        trough.addView(size, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        trough.addView(Ui.icon(c, R.drawable.ic_plus, p.ink, "+", v -> step(1f)),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        return trough;
    }

    private void step(float by) {
        float size = Math.max(10f, Math.min(40f, Math.round(look.size) + by));
        if (size != look.size) {
            look.size = size;
            fill();
            chosen.look(Chosen.PAGE);
        }
    }
}
