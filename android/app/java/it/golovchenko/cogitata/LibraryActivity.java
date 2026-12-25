package it.golovchenko.cogitata;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.text.Editable;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.util.LruCache;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.PopupMenu;
import android.widget.TextView;

import java.io.File;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * The first screen: the reader's books, and the ways to more of them -
 * one file, or a whole folder. The book that was being read when the
 * app was left is opened again at once.
 *
 * Nothing of a book is read here but its small picture, and that on the
 * worker, a book at a time, for the rows in view.
 */
public final class LibraryActivity extends Activity {
    private static final int CHOOSE = 1, FOLDER = 2;
    /** A line to look for books by is offered from this many books on. */
    private static final int MANY = 8;

    private Shelf shelf;
    private Desk desk;
    private Ui.Palette p;
    /** All the books, and those of them that are listed now. */
    private List<Shelf.Book> all = new ArrayList<>();
    private List<Shelf.Book> books = new ArrayList<>();
    private ListView list;
    private TextView empty;
    private EditText wanted;
    private ImageView sort;
    private final LruCache<String, Bitmap> pictures = new LruCache<>(48);
    /** The books whose picture was asked for, so that it is asked for once. */
    private final Set<String> asked = new HashSet<>();

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        T.load(this);
        shelf = new Shelf(this);
        desk = new Desk(this);
        p = Ui.Palette.of(this);

        FrameLayout root = new FrameLayout(this);
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        LinearLayout head = new LinearLayout(this);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.setPadding(Ui.dp(this, 20), Ui.dp(this, 14), Ui.dp(this, 8), Ui.dp(this, 2));
        TextView title = Ui.line(this, T.of(T.BOOKS), 22f, p.ink);
        Ui.bold(title);
        head.addView(title, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        sort = Ui.icon(this, R.drawable.ic_sort, p.ink, T.of(T.SORT_BY_NAME), v -> {
            shelf.byName(!shelf.byName());
            fill();
        });
        head.addView(sort);
        head.addView(Ui.icon(this, R.drawable.ic_folder_add, p.ink, T.of(T.ADD_A_FOLDER), v -> folder()));
        column.addView(head);

        wanted = new EditText(this);
        wanted.setHint(T.of(T.SEARCH));
        wanted.setHintTextColor(p.muted);
        wanted.setTextColor(p.ink);
        wanted.setSingleLine(true);
        wanted.setTextSize(15f);
        wanted.setBackground(Ui.box(Ui.mix(p.paper, p.ink, 0.06f), Ui.dp(this, 10)));
        wanted.setPadding(Ui.dp(this, 14), Ui.dp(this, 9), Ui.dp(this, 14), Ui.dp(this, 9));
        wanted.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence text, int start, int count, int after) {}

            @Override
            public void onTextChanged(CharSequence text, int start, int before, int count) {}

            @Override
            public void afterTextChanged(Editable text) {
                show();
            }
        });
        LinearLayout.LayoutParams line = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT);
        line.setMargins(Ui.dp(this, 20), Ui.dp(this, 6), Ui.dp(this, 20), Ui.dp(this, 6));
        column.addView(wanted, line);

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

        // Started from its icon while a book was being read: on with that book.
        Shelf.Book reading = saved == null && Intent.ACTION_MAIN.equals(getIntent().getAction())
                ? shelf.byId(shelf.reading()) : null;
        if (reading != null) {
            read(reading);
        }
        look();
    }

    @Override
    protected void onResume() {
        super.onResume();
        fill();
    }

    @Override
    protected void onPause() {
        super.onPause();
        titles();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        desk.quit();
    }

    /** Look through the reader's folders for books not listed yet, away from the screen's thread. */
    private void look() {
        new Thread(() -> {
            if (shelf.scan()) {
                runOnUiThread(this::fill);
            }
        }, "cogitata-folders").start();
    }

    /** Read the books from the shelf and list them. */
    private void fill() {
        all = shelf.books();
        boolean byName = shelf.byName();
        all.sort((a, b) -> {
            // The last read first; among those never opened, and when asked, by what they are called.
            if (!byName && a.opened != b.opened) {
                return Long.compare(b.opened, a.opened);
            }
            return a.shown().compareToIgnoreCase(b.shown());
        });
        sort.setColorFilter(byName ? p.link : p.ink);
        wanted.setVisibility(all.size() >= MANY ? View.VISIBLE : View.GONE);
        show();
    }

    /** List the books that have the words the reader typed in what they are called. */
    private void show() {
        String words = wanted.getVisibility() == View.VISIBLE
                ? wanted.getText().toString().trim().toLowerCase(Locale.ROOT) : "";
        books = new ArrayList<>();
        for (Shelf.Book book : all) {
            String called = (book.title + " " + book.author + " " + book.name).toLowerCase(Locale.ROOT);
            if (words.isEmpty() || called.contains(words)) {
                books.add(book);
            }
        }
        adapter.notifyDataSetChanged();
        empty.setVisibility(all.isEmpty() ? View.VISIBLE : View.GONE);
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

    /** Let the reader choose a folder: all the books in it are listed, now and when more come into it. */
    private void folder() {
        Intent choose = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        try {
            startActivityForResult(choose, FOLDER);
        } catch (Exception e) {
            // No chooser of folders on this device.
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (result != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        if (request == CHOOSE) {
            startActivity(new Intent(Intent.ACTION_VIEW, data.getData(), this, ReaderActivity.class)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
        } else if (request == FOLDER) {
            try {
                getContentResolver().takePersistableUriPermission(data.getData(),
                        Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (Exception e) {
                // Without it the folder is ours until the app ends: its books are listed all the same.
            }
            shelf.addFolder(data.getData());
            look();
        }
    }

    /**
     * The small picture of a book: from memory, from its file, or asked
     * of the worker, which also says what a book never opened is called.
     */
    private Bitmap picture(Shelf.Book book) {
        Bitmap known = pictures.get(book.id);
        if (known != null) {
            return known;
        }
        File file = shelf.cover(book);
        Bitmap kept = file.exists() ? BitmapFactory.decodeFile(file.getPath()) : null;
        if (kept != null) {
            pictures.put(book.id, kept);
            return kept;
        }
        if (asked.add(book.id)) {
            int width = Ui.dp(this, 96);
            desk.portrait(book, file, width, width * 3 / 2, told -> {
                String[] names = told.split(Core.FIELD, -1);
                if (names.length == 2 && book.title.isEmpty()) {
                    book.title = names[0];
                    book.author = names[1];
                    renamed = true;
                }
                adapter.notifyDataSetChanged();
            });
        }
        return null;
    }

    private boolean renamed;

    /** Keep what was found out about books never opened: once, not a book at a time. */
    private void titles() {
        if (renamed) {
            renamed = false;
            for (Shelf.Book book : all) {
                if (!book.title.isEmpty()) {
                    shelf.keep(book);
                }
            }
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

            // The cover of the book, or its first page, small; a sheet of paper until it is made.
            ImageView cover = new ImageView(c);
            cover.setScaleType(ImageView.ScaleType.CENTER_CROP);
            cover.setBackground(Ui.box(Ui.mix(p.paper, p.ink, 0.07f), Ui.dp(c, 3)));
            cover.setClipToOutline(true);
            // A fine line around it: a page of the paper's own colour would not be seen.
            GradientDrawable edge = Ui.box(0, Ui.dp(c, 3));
            edge.setStroke(Math.max(1, Ui.dp(c, 1) / 2), Ui.mix(p.paper, p.ink, 0.22f));
            cover.setForeground(edge);
            Bitmap picture = picture(book);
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
            TextView title = Ui.text(c, book.shown(), 16f, p.ink);
            title.setTypeface(Typeface.create(Typeface.DEFAULT, Typeface.BOLD));
            title.setMaxLines(2);
            title.setEllipsize(TextUtils.TruncateAt.END);
            words.addView(title);
            if (!book.author.isEmpty()) {
                words.addView(Ui.line(c, book.author, 13.5f, p.muted));
            }
            String facts = book.format();
            if (book.opened > 0) {
                long ago = Math.max(0, (System.currentTimeMillis() - book.opened) / 1000);
                facts += "  \u00b7  " + Math.round(book.share * 100) + "%  \u00b7  " + Core.text(Core.ago(ago));
            }
            TextView meta = Ui.line(c, facts, 12.5f, p.muted);
            meta.setPadding(0, Ui.dp(c, 4), 0, Ui.dp(c, 6));
            words.addView(meta);
            if (book.opened > 0) {
                // How far the book is read, as a line.
                FrameLayout track = new FrameLayout(c);
                track.setBackground(Ui.box(Ui.mix(p.paper, p.ink, 0.1f), Ui.dp(c, 2)));
                View done = new View(c);
                done.setBackground(Ui.box(p.link, Ui.dp(c, 2)));
                track.addView(done, new FrameLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT));
                track.post(() -> {
                    float share = Math.max(0f, Math.min(1f, book.share));
                    done.getLayoutParams().width = Math.round(track.getWidth() * share);
                    done.requestLayout();
                });
                words.addView(track, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(c, 3)));
            }
            row.addView(words, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            return row;
        }
    };
}
