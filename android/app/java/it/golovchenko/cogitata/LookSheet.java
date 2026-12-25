package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Typeface;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.Locale;

/**
 * The sheet that changes how the page looks. It stays open while the
 * reader chooses, so that each choice is seen on the page behind it.
 */
final class LookSheet extends LinearLayout {
    private final Ui.Palette p;
    private final Shelf.Look look;
    private final Runnable changed;

    LookSheet(Context context, Ui.Palette palette, Shelf.Look look, int below, Runnable changed) {
        super(context);
        this.p = palette;
        this.look = look;
        this.changed = changed;
        setOrientation(VERTICAL);
        setBackground(Ui.box(p.surface, Ui.dp(context, 18)));
        setElevation(Ui.dp(context, 10));
        setPadding(Ui.dp(context, 18), Ui.dp(context, 14), Ui.dp(context, 18), Ui.dp(context, 14) + below);
        fill();
    }

    private void fill() {
        removeAllViews();
        String[] themes = {T.of(T.LIGHT), T.of(T.SEPIA), T.of(T.DARK)};
        row(T.THEME, choices(themes, look.theme, chosen -> look.theme = chosen));
        row(T.TEXT_SIZE, steps());
        row(T.FONT, choices(new String[] {T.of(T.SERIF), T.of(T.SANS)}, look.typeface, chosen -> look.typeface = chosen));
        // Numbers as the language of the device writes them: 1,4 or 1.4.
        String[] spacings = new String[3];
        for (int i = 0; i < 3; i++) {
            spacings[i] = String.format(Locale.getDefault(), "%.1f", 1.4f + 0.1f * i);
        }
        row(T.LINE_SPACING, choices(spacings, look.spacing, chosen -> look.spacing = chosen));
        String[] margins = {T.of(T.NARROW), T.of(T.MEDIUM), T.of(T.WIDE)};
        row(T.MARGINS, choices(margins, look.margins, chosen -> look.margins = chosen));
    }

    private void row(int name, LinearLayout control) {
        Context c = getContext();
        LinearLayout row = new LinearLayout(c);
        row.setGravity(Gravity.CENTER_VERTICAL);
        TextView label = Ui.line(c, T.of(name), 13.5f, p.muted);
        row.addView(label, new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 0.42f));
        row.addView(control, new LayoutParams(0, Ui.dp(c, 40), 0.58f));
        LayoutParams apart = new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        apart.topMargin = apart.bottomMargin = Ui.dp(c, 5);
        addView(row, apart);
    }

    private interface Choice {
        void of(int chosen);
    }

    /** Choices side by side in a trough; the one in force stands out of it, in the colour of the page. */
    private LinearLayout choices(String[] names, int inForce, Choice choice) {
        Context c = getContext();
        LinearLayout trough = new LinearLayout(c);
        trough.setBackground(Ui.box(Ui.mix(p.surface, p.ink, 0.09f), Ui.dp(c, 9)));
        int gap = Ui.dp(c, 3);
        trough.setPadding(gap, gap, gap, gap);
        for (int i = 0; i < names.length; i++) {
            int number = i;
            boolean on = i == inForce;
            TextView name = Ui.line(c, names[i], 13.5f, on ? p.ink : Ui.mix(p.ink, p.surface, 0.3f));
            name.setGravity(Gravity.CENTER);
            name.setTypeface(Typeface.create(Typeface.DEFAULT, on ? Typeface.BOLD : Typeface.NORMAL));
            name.setBackground(on ? Ui.box(p.paper, Ui.dp(c, 7)) : Ui.pressable(0, p.ink, Ui.dp(c, 7)));
            name.setOnClickListener(v -> {
                choice.of(number);
                fill();
                changed.run();
            });
            trough.addView(name, new LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        }
        return trough;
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
                new LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        trough.addView(size, new LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        trough.addView(Ui.icon(c, R.drawable.ic_plus, p.ink, "+", v -> step(1f)),
                new LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        return trough;
    }

    private void step(float by) {
        float size = Math.max(10f, Math.min(40f, Math.round(look.size) + by));
        if (size != look.size) {
            look.size = size;
            fill();
            changed.run();
        }
    }
}
