package it.golovchenko.cogitata;

import android.app.Activity;
import android.app.Dialog;
import android.os.Environment;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.widget.BaseAdapter;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;
import java.io.File;
import java.util.ArrayList;
import java.util.List;

/**
 * A chooser of our own for a book, a folder of books or a font file, among the files of the
 * shared storage. Only systems that have no chooser of their own are given it: files before
 * Android 4.4, folders before 5.0. There the app is allowed to read that storage.
 */
final class PathChooser {
    interface Chosen {
        void chosen(File what);
    }

    private final Activity screen;
    private final Ui.Palette p;
    private final int what;
    private final Chosen then;
    private final Dialog dialog;
    private final TextView where;
    private final List<PathList.Row> rows = new ArrayList<>();
    private File folder;
    /** Whether the first row leads to the folder this one is in. */
    private boolean up;

    private final BaseAdapter adapter = new BaseAdapter() {
        @Override
        public int getCount() {
            return rows.size() + (up ? 1 : 0) + (rows.isEmpty() ? 1 : 0);
        }

        @Override
        public Object getItem(int position) {
            return position;
        }

        @Override
        public long getItemId(int position) {
            return position;
        }

        @Override
        public boolean isEnabled(int position) {
            PathList.Row row = row(position);
            // (Where a folder is chosen, its books are shown and cannot be taken.)
            return row != null && (row.folder || what != PathList.FOLDER) || up && position == 0;
        }

        @Override
        public View getView(int position, View old, ViewGroup parent) {
            LinearLayout line = new LinearLayout(screen);
            line.setGravity(Gravity.CENTER_VERTICAL);
            line.setMinimumHeight(Ui.dp(screen, 52));
            line.setPadding(Ui.dp(screen, 18), 0, Ui.dp(screen, 18), 0);
            PathList.Row row = row(position);
            boolean back = up && position == 0;
            if (row == null && !back) {
                line.addView(Ui.text(screen, T.of(T.EMPTY_FOLDER), 15f, p.muted));
                return line;
            }
            ImageView sign = new ImageView(screen);
            int picture = back ? R.drawable.ic_up : row.folder ? R.drawable.ic_open
                    : what == PathList.FONT ? R.drawable.ic_look : R.drawable.ic_book;
            sign.setImageDrawable(Icon.of(screen, picture));
            boolean shown = !back && !row.folder && what == PathList.FOLDER;
            sign.setColorFilter(back || row.folder || shown ? p.muted : p.ink);
            line.addView(sign, new LinearLayout.LayoutParams(Ui.dp(screen, 24), Ui.dp(screen, 24)));
            TextView name = Ui.line(screen, back ? T.of(T.FOLDER_UP) : row.name, 16f, shown ? p.muted : p.ink);
            name.setEllipsize(TextUtils.TruncateAt.MIDDLE);
            name.setPadding(Ui.dp(screen, 14), 0, 0, 0);
            line.addView(name);
            return line;
        }
    };

    private PathChooser(Activity screen, Ui.Palette p, int what, Chosen then) {
        this.screen = screen;
        this.p = p;
        this.what = what;
        this.then = then;
        dialog = new Dialog(screen);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        LinearLayout column = new LinearLayout(screen);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setBackgroundColor(p.paper);
        where = Ui.line(screen, "", 13f, p.muted);
        where.setEllipsize(TextUtils.TruncateAt.START);
        where.setPadding(Ui.dp(screen, 18), Ui.dp(screen, 14), Ui.dp(screen, 18), Ui.dp(screen, 10));
        column.addView(where);
        ListView list = new ListView(screen);
        list.setDivider(null);
        list.setSelector(Ui.ripple(p.ink, false));
        list.setAdapter(adapter);
        list.setOnItemClickListener((parent, view, position, id) -> tapped(position));
        column.addView(list, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        if (what == PathList.FOLDER) {
            // The folder that is shown is the one that is taken.
            TextView take = Ui.line(screen, T.of(T.ADD_A_FOLDER), 15f, p.paper);
            Ui.bold(take);
            take.setGravity(Gravity.CENTER);
            take.setBackground(Ui.pressable(p.link, p.paper, Ui.dp(screen, 24)));
            take.setOnClickListener(v -> done(folder));
            LinearLayout.LayoutParams foot = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                    Ui.dp(screen, 48));
            foot.setMargins(Ui.dp(screen, 18), Ui.dp(screen, 8), Ui.dp(screen, 18), Ui.dp(screen, 14));
            column.addView(take, foot);
        }
        dialog.setContentView(column, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));
        dialog.getWindow().setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
    }

    /** Let the reader choose a book, a folder or a font file (`PathList.BOOK`, `FOLDER`, `FONT`). */
    static void show(Activity screen, Ui.Palette p, int what, Chosen then) {
        PathChooser chooser = new PathChooser(screen, p, what, then);
        chooser.open(Environment.getExternalStorageDirectory());
        chooser.dialog.show();
    }

    private PathList.Row row(int position) {
        int at = position - (up ? 1 : 0);
        return at >= 0 && at < rows.size() ? rows.get(at) : null;
    }

    private void open(File next) {
        File[] found = next.listFiles();
        String[] names = new String[found == null ? 0 : found.length];
        boolean[] folders = new boolean[names.length];
        for (int i = 0; i < names.length; i++) {
            names[i] = found[i].getName();
            folders[i] = found[i].isDirectory();
        }
        folder = next;
        File parent = next.getParentFile();
        up = parent != null && parent.canRead() && PathList.reachable(parent.getPath());
        rows.clear();
        rows.addAll(PathList.of(names, folders, what));
        where.setText(next.getPath());
        adapter.notifyDataSetChanged();
    }

    private void tapped(int position) {
        PathList.Row row = row(position);
        if (row == null) {
            if (up && position == 0) {
                open(folder.getParentFile());
            }
        } else if (row.folder) {
            open(new File(folder, row.name));
        } else if (what != PathList.FOLDER) {
            done(new File(folder, row.name));
        }
    }

    private void done(File chosen) {
        dialog.dismiss();
        then.chosen(chosen);
    }
}
