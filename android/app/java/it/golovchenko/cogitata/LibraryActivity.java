package it.golovchenko.cogitata;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Typeface;
import android.os.Bundle;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.PopupMenu;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

/**
 * The first screen: the books read, the last one first, and the way to
 * open another. Nothing of a book is read here but its small picture.
 */
public final class LibraryActivity extends Activity {
    private static final int CHOOSE = 1;

    private Shelf shelf;
    private Ui.Palette p;
    private List<Shelf.Book> books = new ArrayList<>();
    private ListView list;
    private TextView empty;
    private int above, below;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        T.load(this);
        shelf = new Shelf(this);
        p = Ui.Palette.of(this);

        FrameLayout root = new FrameLayout(this);
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        TextView head = Ui.line(this, T.of(T.RECENTLY_READ), 22f, p.ink);
        Ui.bold(head);
        head.setPadding(Ui.dp(this, 20), Ui.dp(this, 22), Ui.dp(this, 20), Ui.dp(this, 10));
        column.addView(head);

        list = new ListView(this);
        list.setDivider(null);
        list.setSelector(Ui.ripple(p.ink, false));
        list.setClipToPadding(false);
        list.setPadding(0, 0, 0, Ui.dp(this, 96));
        list.setAdapter(adapter);
        list.setOnItemClickListener((parent, view, position, id) -> read(books.get(position)));
        list.setOnItemLongClickListener((parent, view, position, id) -> {
            PopupMenu menu = new PopupMenu(this, view, Gravity.END);
            menu.getMenu().add(T.of(T.REMOVE_FROM_LIST));
            menu.setOnMenuItemClickListener(item -> {
                shelf.remove(books.get(position));
                fill();
                return true;
            });
            menu.show();
            return true;
        });
        column.addView(list, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        root.addView(column);

        empty = Ui.text(this, T.of(T.NO_RECENT_BOOKS), 15f, p.muted);
        empty.setGravity(Gravity.CENTER);
        empty.setPadding(Ui.dp(this, 32), 0, Ui.dp(this, 32), 0);
        root.addView(empty, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));

        // The one thing to do here that is not in the list.
        LinearLayout open = new LinearLayout(this);
        open.setGravity(Gravity.CENTER_VERTICAL);
        open.setBackground(Ui.pressable(p.link, p.paper, Ui.dp(this, 28)));
        open.setElevation(Ui.dp(this, 6));
        open.setPadding(Ui.dp(this, 18), 0, Ui.dp(this, 24), 0);
        ImageView folder = new ImageView(this);
        folder.setImageResource(R.drawable.ic_open);
        folder.setColorFilter(p.paper);
        open.addView(folder, new LinearLayout.LayoutParams(Ui.dp(this, 24), Ui.dp(this, 24)));
        TextView words = Ui.line(this, T.of(T.OPEN_A_BOOK), 15f, p.paper);
        Ui.bold(words);
        words.setPadding(Ui.dp(this, 10), 0, 0, 0);
        open.addView(words);
        open.setOnClickListener(v -> choose());
        FrameLayout.LayoutParams corner = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT,
                Ui.dp(this, 56), Gravity.BOTTOM | Gravity.END);
        corner.rightMargin = Ui.dp(this, 20);
        corner.bottomMargin = Ui.dp(this, 24);
        root.addView(open, corner);
        setContentView(root);
    }

    @Override
    protected void onResume() {
        super.onResume();
        fill();
    }

    private void fill() {
        books = shelf.books();
        adapter.notifyDataSetChanged();
        empty.setVisibility(books.isEmpty() ? View.VISIBLE : View.GONE);
    }

    private void read(Shelf.Book book) {
        startActivity(new Intent(this, ReaderActivity.class).putExtra(ReaderActivity.BOOK, book.id));
    }

    /** Let the reader choose a file with the system's own chooser: no permission is needed for that. */
    private void choose() {
        Intent choose = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        try {
            startActivityForResult(choose, CHOOSE);
        } catch (Exception e) {
            // A device without a file chooser: nothing can be opened from here.
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (request == CHOOSE && result == RESULT_OK && data != null && data.getData() != null) {
            startActivity(new Intent(Intent.ACTION_VIEW, data.getData(), this, ReaderActivity.class)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
        }
    }

    private final BaseAdapter adapter = new BaseAdapter() {
        @Override
        public int getCount() {
            return books.size();
        }

        @Override
        public Object getItem(int position) {
            return books.get(position);
        }

        @Override
        public long getItemId(int position) {
            return position;
        }

        @Override
        public View getView(int position, View old, ViewGroup parent) {
            Activity c = LibraryActivity.this;
            Shelf.Book book = books.get(position);
            LinearLayout row = new LinearLayout(c);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(Ui.dp(c, 20), Ui.dp(c, 10), Ui.dp(c, 20), Ui.dp(c, 10));

            // The first page of the book, small; a sheet of paper until it is made.
            ImageView cover = new ImageView(c);
            cover.setScaleType(ImageView.ScaleType.CENTER_CROP);
            android.graphics.drawable.GradientDrawable sheet = Ui.box(Ui.mix(p.paper, p.ink, 0.07f), Ui.dp(c, 3));
            cover.setBackground(sheet);
            cover.setClipToOutline(true);
            // A fine line around it: a page of the paper's own colour would not be seen.
            android.graphics.drawable.GradientDrawable edge = Ui.box(0, Ui.dp(c, 3));
            edge.setStroke(Math.max(1, Ui.dp(c, 1) / 2), Ui.mix(p.paper, p.ink, 0.22f));
            cover.setForeground(edge);
            Bitmap picture = BitmapFactory.decodeFile(shelf.cover(book).getPath());
            if (picture != null) {
                cover.setImageBitmap(picture);
            } else {
                cover.setScaleType(ImageView.ScaleType.CENTER);
                boolean pages = book.format().equals("PDF") || book.format().equals("DjVu");
                cover.setImageResource(pages ? R.drawable.ic_page : R.drawable.ic_book);
                cover.setColorFilter(p.muted);
            }
            row.addView(cover, new LinearLayout.LayoutParams(Ui.dp(c, 52), Ui.dp(c, 78)));

            LinearLayout words = new LinearLayout(c);
            words.setOrientation(LinearLayout.VERTICAL);
            words.setPadding(Ui.dp(c, 16), 0, 0, 0);
            TextView title = Ui.text(c, book.title.isEmpty() ? book.name : book.title, 16f, p.ink);
            title.setTypeface(Typeface.create(Typeface.DEFAULT, Typeface.BOLD));
            title.setMaxLines(2);
            title.setEllipsize(TextUtils.TruncateAt.END);
            words.addView(title);
            if (!book.author.isEmpty()) {
                words.addView(Ui.line(c, book.author, 13.5f, p.muted));
            }
            long ago = Math.max(0, (System.currentTimeMillis() - book.opened) / 1000);
            String facts = book.format() + "  \u00b7  " + Math.round(book.share * 100) + "%  \u00b7  "
                    + Core.text(Core.ago(ago));
            TextView meta = Ui.line(c, facts, 12.5f, p.muted);
            meta.setPadding(0, Ui.dp(c, 4), 0, Ui.dp(c, 6));
            words.addView(meta);
            // How far the book is read, as a line.
            FrameLayout track = new FrameLayout(c);
            track.setBackground(Ui.box(Ui.mix(p.paper, p.ink, 0.1f), Ui.dp(c, 2)));
            View done = new View(c);
            done.setBackground(Ui.box(p.link, Ui.dp(c, 2)));
            track.addView(done, new FrameLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT));
            track.post(() -> {
                done.getLayoutParams().width = Math.round(track.getWidth() * Math.max(0f, Math.min(1f, book.share)));
                done.requestLayout();
            });
            words.addView(track, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(c, 3)));
            row.addView(words, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            return row;
        }
    };
}
