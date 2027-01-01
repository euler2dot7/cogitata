package it.golovchenko.cogitata;

import android.content.Context;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;

import java.io.File;

/**
 * The screen of all settings: a list of rows under headings, as the
 * system's own settings are. A row is a name with what is chosen under
 * it - a touch asks which of a few it shall be - or a name with a
 * switch. A book of text and a book of fixed pages have different rows.
 *
 * What is changed often, and is to be seen on the page while it is
 * changed, is not here but on the short sheet ({@link LookSheet}).
 */
final class Settings extends LinearLayout {
    private final Ui.Palette p;
    private final Shelf.Look look;
    private final Shelf.Book book;
    private final File fonts;
    private final LookSheet.Chosen chosen;
    private final LinearLayout rows;

    /**
     * `fonts`: the folder of the reader's own font files. `fixed`: the book is shown as fixed
     * pages. `width`: how wide the rows are at most. `above`, `below`: what the system keeps of
     * the screen. `back`: the reader leaves the screen.
     */
    Settings(Context context, Ui.Palette palette, Shelf.Look look, Shelf.Book book, File fonts, boolean fixed,
            int width, int above, int below, LookSheet.Chosen chosen, Runnable back) {
        super(context);
        this.p = palette;
        this.look = look;
        this.book = book;
        this.fonts = fonts;
        this.chosen = chosen;
        setOrientation(VERTICAL);
        setBackgroundColor(p.paper);
        setPadding(0, above, 0, below);

        LinearLayout head = new LinearLayout(context);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.setPadding(Ui.dp(context, 4), 0, Ui.dp(context, 16), 0);
        head.addView(Ui.icon(context, R.drawable.ic_back, p.ink, T.of(T.BACK), v -> back.run()));
        TextView title = Ui.line(context, T.of(T.ALL_SETTINGS), 19f, p.ink);
        title.setPadding(Ui.dp(context, 12), 0, 0, 0);
        head.addView(title, new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        addView(head, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(context, 56)));
        addView(rule(), new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, Ui.dp(context, 1) / 2)));

        rows = new LinearLayout(context);
        rows.setOrientation(VERTICAL);
        rows.setPadding(0, 0, 0, Ui.dp(context, 16));
        ScrollView scrolled = new ScrollView(context);
        scrolled.addView(rows, new FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER_HORIZONTAL));
        addView(scrolled, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        if (fixed) {
            heading(T.PAGES);
            choice(T.FIT, new int[] {T.FIT_PAGE, T.FIT_WIDTH}, look.fitWidth ? 1 : 0, LookSheet.Chosen.FIT, false,
                    which -> look.fitWidth = which == 1);
            toggle(T.CROP_MARGINS, look.trim, LookSheet.Chosen.PAGE, on -> look.trim = on);
            toggle(T.SCROLLING, look.scrolled(true), LookSheet.Chosen.PAGE, on -> look.scroll(true, on));
        } else {
            heading(T.TEXT);
            // (The typeface that is in force can be taken again: that is how other files of the
            // reader's own are chosen.)
            choice(T.FONT, new int[] {T.SERIF, T.SANS, T.FONT_OWN}, look.typeface, LookSheet.Chosen.PAGE, true,
                    this::font);
            choice(T.ALIGNMENT, new int[] {T.AUTO, T.JUSTIFIED, T.LEFT}, look.align, LookSheet.Chosen.PAGE, false,
                    which -> look.align = which);
            toggle(T.HYPHENATION, look.hyphens, LookSheet.Chosen.PAGE, on -> look.hyphens = on);
            heading(T.PAGES);
            // Columns are of pages that are turned: scrolled text is one strip. The row is
            // there all the same, with nothing chosen in it, and a choice made in it has the
            // pages turned again: or the reader would choose two and see one.
            Switch[] scrolling = new Switch[1];
            Choice[] columns = new Choice[1];
            scrolling[0] = toggle(T.SCROLLING, look.scrolled(false), LookSheet.Chosen.PAGE, on -> {
                look.scroll(false, on);
                columns[0].show(look.columnsInForce());
            });
            columns[0] = choice(T.COLUMNS, new int[] {T.AUTO, T.ONE_COLUMN, T.TWO_COLUMNS}, look.columnsInForce(),
                    LookSheet.Chosen.PAGE, false, which -> {
                        look.choose(which);
                        scrolling[0].setChecked(false);
                    });
        }
        choice(T.TOP, new int[] {T.TOP_STATUS, T.TOP_INFO, T.TOP_EMPTY, T.TOP_WHOLE}, look.top,
                LookSheet.Chosen.TOP, false, which -> look.top = which);
        if (book.canBeText()) {
            choice(T.SHOW_AS, new int[] {T.PAGES, T.TEXT}, book.asText ? 1 : 0, LookSheet.Chosen.SHOW_AS, false,
                    which -> book.asText = which == 1);
        }
        heading(T.CONTROLS);
        choice(T.TAPS, new int[] {T.TAPS_USUAL, T.TAPS_BOTH, T.TAPS_SWAPPED}, look.taps, LookSheet.Chosen.NOTHING,
                false, which -> look.taps = which);
        toggle(T.VOLUME_KEYS, look.volume, LookSheet.Chosen.NOTHING, on -> look.volume = on);
        choice(T.SCROLL_SPEED, new int[] {T.SPEED_SLOW, T.SPEED_NORMAL, T.SPEED_FAST}, look.speed,
                LookSheet.Chosen.NOTHING, false, which -> look.speed = which);
        toggle(T.LOCK_ROTATION, look.locked, LookSheet.Chosen.ROTATION, on -> look.locked = on);
        rows.addView(rule(), apart());
        TextView reset = name(T.RESET_DEFAULTS);
        LinearLayout last = row(reset);
        last.setOnClickListener(v -> Dialogs.sure(getContext(), p.dark, T.of(T.RESET_DEFAULTS),
                () -> chosen.look(LookSheet.Chosen.RESET)));
        row(name(T.PRIVACY_POLICY)).setOnClickListener(v -> chosen.look(LookSheet.Chosen.PRIVACY));
    }

    private interface Which {
        void of(int which);
    }

    private interface Switched {
        void to(boolean on);
    }

    /** The reader takes a typeface; font files of their own are chosen when that asks for it. */
    private void font(int which) {
        String[] files = fonts.list();
        if (look.take(which, files != null && files.length > 0)) {
            post(() -> chosen.look(LookSheet.Chosen.OWN_FONT));
        }
    }

    // ----- What the list is made of -------------------------------------------

    private View rule() {
        View rule = new View(getContext());
        rule.setBackgroundColor(p.line);
        return rule;
    }

    private LayoutParams apart() {
        LayoutParams apart = new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, Ui.dp(getContext(), 1) / 2));
        apart.topMargin = apart.bottomMargin = Ui.dp(getContext(), 8);
        return apart;
    }

    /** A word over the rows that belong together, with a line between them and those before. */
    private void heading(int words) {
        Context c = getContext();
        if (rows.getChildCount() > 0) {
            rows.addView(rule(), apart());
        }
        TextView heading = Ui.line(c, T.of(words), 13f, p.muted);
        Ui.bold(heading);
        heading.setPadding(Ui.dp(c, 20), Ui.dp(c, 16), Ui.dp(c, 20), Ui.dp(c, 6));
        rows.addView(heading);
    }

    private TextView name(int words) {
        return Ui.text(getContext(), T.of(words), 16f, p.ink);
    }

    /** A row of the list, with what it says at its left. It answers a touch once it is given something to do. */
    private LinearLayout row(View says) {
        Context c = getContext();
        LinearLayout row = new LinearLayout(c);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(Ui.dp(c, 56));
        row.setPadding(Ui.dp(c, 20), Ui.dp(c, 8), Ui.dp(c, 16), Ui.dp(c, 8));
        row.setBackground(Ui.ripple(p.ink, false));
        row.addView(says, new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        rows.addView(row, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return row;
    }

    /** What is chosen in a row, of a few things: shown under the name of the row. */
    private static final class Choice {
        private final String[] names;
        private final TextView value;
        /** Which is chosen, from 0; less: none. */
        private int now;

        Choice(String[] names, TextView value) {
            this.names = names;
            this.value = value;
        }

        void show(int which) {
            now = which < names.length ? which : names.length - 1;
            value.setText(now < 0 ? "" : names[now]);
            value.setVisibility(now < 0 ? GONE : VISIBLE);
        }
    }

    /**
     * A row with one of a few things chosen: its name, and under it what is chosen. A touch
     * asks which it shall be; `what` is asked of the screen once it is another - or the same
     * `again`, where taking that anew means something.
     */
    private Choice choice(int words, int[] choices, int inForce, int what, boolean again, Which which) {
        Context c = getContext();
        String[] names = new String[choices.length];
        for (int i = 0; i < choices.length; i++) {
            names[i] = T.of(choices[i]);
        }
        LinearLayout says = new LinearLayout(c);
        says.setOrientation(VERTICAL);
        says.addView(name(words));
        TextView value = Ui.text(c, "", 13.5f, p.muted);
        value.setPadding(0, Ui.dp(c, 2), 0, 0);
        says.addView(value);
        Choice choice = new Choice(names, value);
        choice.show(inForce);
        row(says).setOnClickListener(v -> Dialogs.choose(c, p.dark, T.of(words), names, choice.now, chose -> {
            if (again || chose != choice.now) {
                choice.show(chose);
                which.of(chose);
                chosen.look(what);
            }
        }));
        return choice;
    }

    /** A row with a switch: a touch anywhere on it turns the switch. */
    private Switch toggle(int words, boolean on, int what, Switched switched) {
        Context c = getContext();
        LinearLayout row = row(name(words));
        Switch turn = new Switch(c);
        turn.setChecked(on);
        Newer.colour(turn, p.ink, Ui.mix(p.paper, p.ink, 0.45f));
        // The row is what is touched, and what is named to those who cannot see it.
        turn.setClickable(false);
        turn.setFocusable(false);
        row.addView(turn);
        row.setContentDescription(T.of(words));
        row.setOnClickListener(v -> {
            turn.setChecked(!turn.isChecked());
            switched.to(turn.isChecked());
            chosen.look(what);
        });
        return turn;
    }
}
