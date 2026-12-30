package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Typeface;
import android.os.SystemClock;
import android.text.TextUtils;
import android.util.Log;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.AbsListView;
import android.widget.BaseAdapter;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;

/**
 * The panel with all the places a search found: at its head how many there
 * are, under it a row for each - the words with the text around them, and
 * the page. It looks as {@link Lists} does. The core makes the list in quiet
 * moments; whoever opened the panel says when there is more to show.
 */
final class Places extends LinearLayout {
    interface Chosen {
        /** A place of the list, by its number. */
        void place(int number);
    }

    private final Ui.Palette p;
    private final OpenBook desk;
    private final TextView summary;
    private final ListView list;
    private final long asked = SystemClock.uptimeMillis();
    private String[][] rows = new String[0][];
    /** The list was brought to the place the search is at, or moved by the reader: it stays where it is. */
    private boolean placed;
    private boolean complete;

    Places(Context context, Ui.Palette palette, OpenBook desk, int above, int below, Chosen chosen) {
        super(context);
        this.p = palette;
        this.desk = desk;
        setOrientation(VERTICAL);
        setBackgroundColor(p.surface);
        Newer.lift(this, Ui.dp(context, 8));
        setPadding(0, above, 0, below);

        summary = Ui.text(context, "", 14f, p.ink);
        Ui.bold(summary);
        summary.setMaxLines(2);
        summary.setEllipsize(TextUtils.TruncateAt.END);
        summary.setGravity(Gravity.CENTER_VERTICAL);
        summary.setMinHeight(Ui.dp(context, 52));
        summary.setPadding(Ui.dp(context, 18), Ui.dp(context, 6), Ui.dp(context, 16), Ui.dp(context, 6));
        addView(summary);
        View rule = new View(context);
        rule.setBackgroundColor(p.line);
        addView(rule, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, Ui.dp(context, 1) / 2)));

        list = new ListView(context);
        list.setDivider(null);
        list.setSelector(Ui.ripple(p.ink, false));
        list.setAdapter(adapter);
        list.setOnItemClickListener((parent, view, position, id) -> chosen.place(position));
        list.setOnScrollListener(new AbsListView.OnScrollListener() {
            @Override
            public void onScrollStateChanged(AbsListView view, int state) {
                placed |= state != SCROLL_STATE_IDLE;
            }

            @Override
            public void onScroll(AbsListView view, int first, int shown, int all) {}
        });
        addView(list, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        more();
    }

    /** There is more in the list, or other pages: show it as it is now. */
    void more() {
        desk.text(Core.TEXT_FOUND, 0, said -> {
            String[] told = said.split(Core.FIELD, -1);
            if (told.length < 2) {
                return;
            }
            summary.setText(told[1]);
            if (!complete && told[0].equals("1")) {
                complete = true;
                if (Log.isLoggable(OpenBook.TAG, Log.DEBUG)) {
                    Log.d(OpenBook.TAG, "all places listed after " + (SystemClock.uptimeMillis() - asked) + " ms");
                }
            }
        });
        desk.list(Core.LIST_FOUND, found -> {
            rows = found;
            adapter.notifyDataSetChanged();
            for (int i = 0; i < rows.length && !placed; i++) {
                if (here(rows[i])) {
                    // The place the search is at, with a few before it in view.
                    list.setSelection(Math.max(0, i - 3));
                    placed = true;
                }
            }
        });
    }

    // A row: the page, whether the search is there, the words.
    private static boolean here(String[] row) {
        return Lists.field(row, 1).equals("1");
    }

    /** The two texts of a row, kept with it: there may be a thousand rows, and a view is used again. */
    private static final class Line {
        final TextView words, page;

        Line(TextView words, TextView page) {
            this.words = words;
            this.page = page;
        }
    }

    private View line() {
        Context c = getContext();
        LinearLayout line = new LinearLayout(c);
        line.setGravity(Gravity.CENTER_VERTICAL);
        line.setMinimumHeight(Ui.dp(c, 48));
        line.setPadding(Ui.dp(c, 18), Ui.dp(c, 9), Ui.dp(c, 16), Ui.dp(c, 9));
        TextView words = Ui.text(c, "", 14.5f, p.ink);
        words.setMaxLines(3);
        words.setEllipsize(TextUtils.TruncateAt.END);
        line.addView(words, new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        TextView page = Ui.text(c, "", 12.5f, p.muted);
        page.setPadding(Ui.dp(c, 12), 0, 0, 0);
        line.addView(page);
        line.setTag(new Line(words, page));
        return line;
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
            View view = old == null ? line() : old;
            Line line = (Line) view.getTag();
            String[] row = rows[position];
            boolean here = here(row);
            line.page.setText(Lists.field(row, 0));
            line.words.setText(Lists.field(row, 2));
            line.words.setTypeface(Typeface.create(Typeface.DEFAULT, here ? Typeface.BOLD : Typeface.NORMAL));
            view.setBackgroundColor(here ? Ui.mix(p.surface, p.link, 0.16f) : 0);
            return view;
        }
    };
}
