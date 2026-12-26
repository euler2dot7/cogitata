package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Typeface;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;

/**
 * The panel at the side: the contents of the book, its bookmarks and its
 * highlights, each a list under a tab. It shows rows and says which was
 * chosen; what a row leads to is for whoever opened the panel.
 */
final class Lists extends LinearLayout {
    interface Chosen {
        /** An entry of the contents, by its number. */
        void entry(int number);

        void mark(long id);

        void export();
    }

    private static final int[] TABS = {T.CONTENTS, T.BOOKMARKS, T.HIGHLIGHTS};
    private static final int[] EMPTY = {T.NO_CONTENTS, T.NO_BOOKMARKS, T.NO_HIGHLIGHTS};

    private final Ui.Palette p;
    private final OpenBook desk;
    private final Chosen chosen;
    private final LinearLayout tabs;
    private final ListView list;
    private final TextView empty;
    private final View export;
    private int tab;
    private String[][] rows = new String[0][];

    Lists(Context context, Ui.Palette palette, OpenBook desk, int tab, int above, int below, Chosen chosen) {
        super(context);
        this.p = palette;
        this.desk = desk;
        this.chosen = chosen;
        setOrientation(VERTICAL);
        setBackgroundColor(p.surface);
        Newer.lift(this, Ui.dp(context, 8));
        setPadding(0, above, 0, below);

        LinearLayout head = new LinearLayout(context);
        head.setGravity(Gravity.CENTER_VERTICAL);
        tabs = new LinearLayout(context);
        head.addView(tabs, new LayoutParams(0, Ui.dp(context, 52), 1f));
        export = Ui.icon(context, R.drawable.ic_export, p.ink, T.of(T.EXPORT_NOTES), v -> chosen.export());
        head.addView(export);
        addView(head);
        View rule = new View(context);
        rule.setBackgroundColor(p.line);
        addView(rule, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, Ui.dp(context, 1) / 2)));

        empty = Ui.text(context, "", 14f, p.muted);
        empty.setPadding(Ui.dp(context, 20), Ui.dp(context, 24), Ui.dp(context, 20), 0);
        addView(empty);
        list = new ListView(context);
        list.setDivider(null);
        list.setSelector(Ui.ripple(p.ink, false));
        list.setAdapter(adapter);
        list.setOnItemClickListener((parent, view, position, id) -> {
            if (this.tab == Core.LIST_CONTENTS) {
                chosen.entry(position);
            } else {
                chosen.mark(number(rows[position], 0));
            }
        });
        // A bookmark or a highlight held is taken away.
        list.setOnItemLongClickListener((parent, view, position, id) -> {
            if (this.tab == Core.LIST_CONTENTS) {
                return false;
            }
            desk.act(Core.REMOVE_MARK, 0, 0, number(rows[position], 0), (outcome, mark) -> show(this.tab));
            return true;
        });
        addView(list, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        show(tab);
    }

    private void show(int which) {
        tab = which;
        tabs.removeAllViews();
        for (int i = 0; i < TABS.length; i++) {
            int other = i;
            TextView name = Ui.line(getContext(), T.of(TABS[i]), 14f, i == tab ? p.ink : p.muted);
            name.setTypeface(Typeface.create(Typeface.DEFAULT, i == tab ? Typeface.BOLD : Typeface.NORMAL));
            name.setGravity(Gravity.CENTER);
            name.setPadding(Ui.dp(getContext(), 14), 0, Ui.dp(getContext(), 10), 0);
            name.setBackground(Ui.ripple(p.ink, false));
            name.setOnClickListener(v -> show(other));
            tabs.addView(name, new LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.MATCH_PARENT));
        }
        export.setVisibility(tab == Core.LIST_CONTENTS ? INVISIBLE : VISIBLE);
        desk.list(which, found -> {
            if (which != tab) {
                return;
            }
            rows = found;
            adapter.notifyDataSetChanged();
            empty.setText(T.of(EMPTY[tab]));
            empty.setVisibility(rows.length == 0 ? VISIBLE : GONE);
            list.setVisibility(rows.length == 0 ? GONE : VISIBLE);
            if (tab == Core.LIST_CONTENTS) {
                // The part the reader is in, with a few before it in view.
                for (int i = 0; i < rows.length; i++) {
                    if (rows[i].length > 2 && rows[i][2].equals("1")) {
                        list.setSelection(Math.max(0, i - 3));
                    }
                }
            }
        });
    }

    private static long number(String[] row, int field) {
        try {
            return Long.parseLong(row[field]);
        } catch (RuntimeException e) {
            return 0;
        }
    }

    private static String field(String[] row, int field) {
        return field < row.length ? row[field] : "";
    }

    private final BaseAdapter adapter = new BaseAdapter() {
        @Override
        public int getCount() {
            return rows.length;
        }

        @Override
        public Object getItem(int position) {
            return rows[position];
        }

        @Override
        public long getItemId(int position) {
            return position;
        }

        @Override
        public View getView(int position, View old, ViewGroup parent) {
            Context c = getContext();
            String[] row = rows[position];
            LinearLayout line = new LinearLayout(c);
            line.setGravity(Gravity.CENTER_VERTICAL);
            line.setMinimumHeight(Ui.dp(c, 48));
            boolean contents = tab == Core.LIST_CONTENTS;
            // Contents: depth, page, here, title. Marks: id, page, colour, words, note.
            int depth = contents ? (int) Math.min(4, number(row, 0)) : 0;
            boolean here = contents && field(row, 2).equals("1");
            line.setPadding(Ui.dp(c, 18 + 16 * depth), Ui.dp(c, 9), Ui.dp(c, 16), Ui.dp(c, 9));
            if (here) {
                line.setBackgroundColor(Ui.mix(p.surface, p.link, 0.16f));
            }
            if (tab == Core.LIST_HIGHLIGHTS) {
                View stripe = new View(c);
                stripe.setBackground(Ui.box(Ui.MARKERS[(int) Math.min(3, number(row, 2))], Ui.dp(c, 2)));
                LayoutParams tall = new LayoutParams(Ui.dp(c, 4), Ui.dp(c, 36));
                tall.rightMargin = Ui.dp(c, 12);
                line.addView(stripe, tall);
            }
            LinearLayout words = new LinearLayout(c);
            words.setOrientation(VERTICAL);
            TextView text = Ui.text(c, field(row, 3), 14.5f, p.ink);
            text.setMaxLines(contents ? 2 : 3);
            text.setEllipsize(TextUtils.TruncateAt.END);
            if (here) {
                Ui.bold(text);
            }
            words.addView(text);
            if (!contents && !field(row, 4).trim().isEmpty()) {
                TextView note = Ui.text(c, field(row, 4), 13f, p.muted);
                note.setTypeface(Typeface.create(Typeface.DEFAULT, Typeface.ITALIC));
                note.setMaxLines(2);
                note.setEllipsize(TextUtils.TruncateAt.END);
                words.addView(note);
            }
            line.addView(words, new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            TextView number = Ui.text(c, field(row, 1), 12.5f, p.muted);
            number.setPadding(Ui.dp(c, 12), 0, 0, 0);
            line.addView(number);
            return line;
        }
    };
}
