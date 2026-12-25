package it.golovchenko.cogitata;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.PorterDuff;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.SystemClock;
import android.provider.OpenableColumns;
import android.text.InputType;
import android.util.Log;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.SeekBar;
import android.widget.TextView;

import java.io.OutputStream;

/**
 * The reading screen: the page, and around it what the reader calls up.
 *
 * It is the presentation of one open book. What a touch means for the
 * book is the core's to say (through {@link Desk}); here it is decided
 * only what is on the screen: the page alone, or the bars, a panel, a
 * sheet over it.
 */
public final class ReaderActivity extends Activity implements Desk.Watcher, PageView.Hand {
    /** The id of a book of the shelf to open, when it is not handed over as a file. */
    static final String BOOK = "book";
    private static final int SAVE_NOTES = 1;

    private Shelf shelf;
    private Desk desk;
    private Shelf.Book book;
    private Shelf.Look look;
    private boolean lent, opened, opening;
    private State state;
    private Ui.Palette palette;

    private FrameLayout root;
    private PageView page;
    private View top, bottom, search, over;
    private TextView title, section, label, notice;
    private ImageView bookmark;
    private SeekBar slider;
    private EditText searchWords;
    private String notes = "";

    // What the screen keeps for itself: bars at the top and bottom, and a camera's cut-out.
    private int barTop, barBottom;
    private final int[] cut = new int[4];
    private boolean dragging;
    private long started;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        started = SystemClock.uptimeMillis();
        T.load(this);
        shelf = new Shelf(this);
        look = shelf.look();
        palette = Ui.Palette.of(this);
        if (!find(getIntent())) {
            finish();
            return;
        }
        desk = new Desk(this);
        desk.watch(this);

        if (Build.VERSION.SDK_INT >= 28) {
            getWindow().getAttributes().layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }
        root = new FrameLayout(this);
        page = new PageView(this);
        page.setHand(this);
        root.addView(page, match());
        setContentView(root);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            kept(insets);
            return insets;
        });
        page.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            if (r - l != or - ol || b - t != ob - ot) {
                resized();
            }
        });
        alone();
    }

    /** Which book the screen was started for. */
    private boolean find(Intent intent) {
        String id = intent.getStringExtra(BOOK);
        if (id != null) {
            book = shelf.byId(id);
            return book != null;
        }
        Uri uri = intent.getData();
        if (uri == null) {
            return false;
        }
        book = shelf.byUri(uri.toString());
        if (book == null) {
            book = Shelf.fresh(uri.toString(), nameOf(uri));
        }
        // A file handed over by another app is ours for now only, unless it lets us keep the way to it.
        try {
            getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } catch (Exception e) {
            lent = "content".equals(uri.getScheme());
        }
        return true;
    }

    /** The name of a file as the reader knows it: it says the format. */
    private String nameOf(Uri uri) {
        if ("content".equals(uri.getScheme())) {
            try (Cursor cursor = getContentResolver().query(uri, new String[] {OpenableColumns.DISPLAY_NAME},
                    null, null, null)) {
                if (cursor != null && cursor.moveToFirst() && !cursor.isNull(0)) {
                    return cursor.getString(0);
                }
            } catch (Exception e) {
                // The name its address ends in will do.
            }
        }
        String last = uri.getLastPathSegment();
        return last == null ? "" : last.substring(last.lastIndexOf('/') + 1);
    }

    private static FrameLayout.LayoutParams match() {
        return new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
    }

    @SuppressWarnings("deprecation")
    private void kept(WindowInsets insets) {
        barTop = insets.getSystemWindowInsetTop();
        barBottom = insets.getSystemWindowInsetBottom();
        int[] now = new int[4];
        if (Build.VERSION.SDK_INT >= 28 && insets.getDisplayCutout() != null) {
            now[0] = insets.getDisplayCutout().getSafeInsetLeft();
            now[1] = insets.getDisplayCutout().getSafeInsetTop();
            now[2] = insets.getDisplayCutout().getSafeInsetRight();
            now[3] = insets.getDisplayCutout().getSafeInsetBottom();
        }
        boolean other = false;
        for (int i = 0; i < 4; i++) {
            other |= now[i] != cut[i];
            cut[i] = now[i];
        }
        page.setBelow(cut[3]);
        if (top != null) {
            top.setPadding(0, barTop, 0, 0);
            search.setPadding(0, barTop, 0, 0);
            bottom.setPadding(0, 0, 0, barBottom);
        }
        if (other && opened) {
            resized();
        }
    }

    private String line() {
        float density = getResources().getDisplayMetrics().density;
        float scale = getResources().getConfiguration().fontScale;
        return look.line(page.getWidth(), page.getHeight(), density, scale, cut);
    }

    /** The page has a size, or another one: open the book for it, or lay it out anew. */
    private void resized() {
        if (page.getWidth() <= 0 || page.getHeight() <= 0) {
            return;
        }
        if (opened) {
            desk.view(line(), page.getWidth(), page.getHeight());
        } else if (!opening) {
            open("");
        }
    }

    private void open(String password) {
        opening = true;
        desk.open(book, shelf.notes(book), lent, line(), page.getWidth(), page.getHeight(), password,
                new Desk.Opened() {
                    @Override
                    public void opened(String uri) {
                        opened = true;
                        opening = false;
                        lent = false;
                        book.uri = uri;
                        book.opened = System.currentTimeMillis();
                        // Kept at once: an app that is stopped is not asked first.
                        shelf.keep(book);
                        int width = Ui.dp(ReaderActivity.this, 96);
                        desk.cover(shelf.cover(book), width, width * 3 / 2, null);
                    }

                    @Override
                    public void refused(int kind, String words) {
                        opening = false;
                        if (kind == 1 || kind == 2) {
                            password(kind == 2 ? T.capital(T.WRONG_PASSWORD) : capital(words));
                        } else {
                            new AlertDialog.Builder(ReaderActivity.this).setTitle(book.name)
                                    .setMessage(capital(words))
                                    .setPositiveButton(android.R.string.ok, (d, w) -> finish())
                                    .setOnCancelListener(d -> finish()).show();
                        }
                    }
                });
    }

    private static String capital(String words) {
        return words.isEmpty() ? words : words.substring(0, 1).toUpperCase() + words.substring(1);
    }

    private void password(String why) {
        EditText field = new EditText(this);
        // (Not `setSingleLine`: it would show the password as it is typed.)
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        FrameLayout box = padded(field);
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle(why).setView(box)
                .setPositiveButton(android.R.string.ok, (d, w) -> open(field.getText().toString()))
                .setNegativeButton(android.R.string.cancel, (d, w) -> finish())
                .setOnCancelListener(d -> finish()).create();
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE);
        dialog.show();
        field.requestFocus();
    }

    private FrameLayout padded(View inside) {
        FrameLayout box = new FrameLayout(this);
        int side = Ui.dp(this, 20);
        box.setPadding(side, Ui.dp(this, 8), side, 0);
        box.addView(inside);
        return box;
    }

    // ----- The desk tells ---------------------------------------------------

    @Override
    public void shown(Bitmap next, State now) {
        boolean first = state == null;
        if (first && Log.isLoggable(Desk.TAG, Log.DEBUG)) {
            Log.d(Desk.TAG, "first page " + (SystemClock.uptimeMillis() - started) + " ms after the screen was made");
        }
        boolean recoloured = first || now.paper != state.paper;
        state = now;
        desk.give(page.show(next, now));
        if (!now.place.equals(book.place)) {
            // The place is kept a moment after the reader stops turning pages, not at every page.
            page.removeCallbacks(keepPlace);
            page.postDelayed(keepPlace, 1500);
        }
        book.place = now.place;
        book.share = now.share;
        if (!now.title.isEmpty() && !now.title.equals(book.title)) {
            book.title = now.title;
            book.author = now.author;
            shelf.keep(book);
        }
        if (recoloured) {
            palette = new Ui.Palette(now.paper, now.ink, now.muted, now.link, now.selection);
            boolean bars = top != null && top.getVisibility() == View.VISIBLE;
            build();
            if (bars) {
                bars(true);
            } else {
                alone();
            }
        }
        told();
        if (!now.notice.isEmpty()) {
            notice(now.notice);
        }
    }

    private final Runnable keepPlace = () -> {
        if (opened && book != null) {
            shelf.keep(book);
        }
    };

    @Override
    public void broken() {
        finish();
    }

    /** Put what the state says on the bars. */
    private void told() {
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

    // ----- The bars ---------------------------------------------------------

    /** Make the bars in the colours of the page. They are made anew when the theme changes. */
    private void build() {
        close();
        for (View old : new View[] {top, bottom, search, notice}) {
            if (old != null) {
                root.removeView(old);
            }
        }
        Ui.Palette p = palette;
        getWindow().getDecorView().setBackgroundColor(p.paper);

        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(p.surface);
        bar.setPadding(0, barTop, 0, 0);
        bar.setClickable(true);
        bar.addView(Ui.icon(this, R.drawable.ic_back, p.ink, T.of(T.BACK), v -> finish()));
        LinearLayout names = new LinearLayout(this);
        names.setOrientation(LinearLayout.VERTICAL);
        title = Ui.line(this, "", 15f, p.ink);
        Ui.bold(title);
        section = Ui.line(this, "", 12f, p.muted);
        names.addView(title);
        names.addView(section);
        bar.addView(names, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        bar.addView(Ui.icon(this, R.drawable.ic_search, p.ink, T.of(T.SEARCH), v -> searching("")));
        bookmark = Ui.icon(this, R.drawable.ic_bookmark, p.ink, "", v -> desk.act(Core.BOOKMARK, 0, 0, 0, null));
        bar.addView(bookmark);
        bar.addView(Ui.icon(this, R.drawable.ic_contents, p.ink, T.of(T.CONTENTS), v -> panel(Core.LIST_CONTENTS)));
        bar.addView(Ui.icon(this, R.drawable.ic_look, p.ink, T.of(T.APPEARANCE), v -> sheet()));
        top = bar;
        root.addView(top, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));

        LinearLayout foot = new LinearLayout(this);
        foot.setGravity(Gravity.CENTER_VERTICAL);
        foot.setBackgroundColor(p.surface);
        foot.setPadding(0, 0, 0, barBottom);
        foot.setClickable(true);
        slider = new SeekBar(this);
        slider.setMax(1000);
        slider.getProgressDrawable().setColorFilter(p.link, PorterDuff.Mode.SRC_IN);
        slider.getThumb().setColorFilter(p.link, PorterDuff.Mode.SRC_IN);
        slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar bar, int progress, boolean byHand) {
                // While the slider moves, the page it would lead to is named.
                if (byHand && state != null && state.pages > 0) {
                    int at = Math.round(progress / (float) bar.getMax() * (state.pages - 1)) + 1;
                    label.setText((state.counting ? "~" : "") + at + " / " + state.pages);
                }
            }

            @Override
            public void onStartTrackingTouch(SeekBar bar) {
                dragging = true;
            }

            @Override
            public void onStopTrackingTouch(SeekBar bar) {
                dragging = false;
                desk.act(Core.SLIDE, bar.getProgress() / (float) bar.getMax(), 0, 0, null);
            }
        });
        LinearLayout.LayoutParams wide = new LinearLayout.LayoutParams(0, Ui.dp(this, 48), 1f);
        wide.leftMargin = Ui.dp(this, 4);
        foot.addView(slider, wide);
        label = Ui.line(this, "", 13f, p.ink);
        label.setGravity(Gravity.CENTER);
        label.setMinWidth(Ui.dp(this, 84));
        label.setPadding(Ui.dp(this, 8), 0, Ui.dp(this, 14), 0);
        label.setMinHeight(Ui.dp(this, 48));
        label.setContentDescription(T.of(T.GO_TO_PAGE));
        label.setBackground(Ui.ripple(p.ink, false));
        label.setOnClickListener(v -> toPage());
        foot.addView(label);
        bottom = foot;
        root.addView(bottom, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM));

        search = searchBar();
        root.addView(search, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));
        search.setVisibility(View.GONE);

        notice = Ui.text(this, "", 13f, p.paper);
        notice.setBackground(Ui.box(p.ink & 0x00FFFFFF | 0xE6000000, Ui.dp(this, 18)));
        notice.setPadding(Ui.dp(this, 16), Ui.dp(this, 9), Ui.dp(this, 16), Ui.dp(this, 9));
        FrameLayout.LayoutParams low = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        low.bottomMargin = Ui.dp(this, 96);
        low.leftMargin = low.rightMargin = Ui.dp(this, 24);
        root.addView(notice, low);
        notice.setVisibility(View.GONE);
    }

    private View searchBar() {
        Ui.Palette p = palette;
        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(p.surface);
        bar.setPadding(0, barTop, 0, 0);
        bar.setClickable(true);
        bar.addView(Ui.icon(this, R.drawable.ic_close, p.ink, T.of(T.BACK), v -> searched()));
        searchWords = new EditText(this);
        searchWords.setHint(T.of(T.SEARCH));
        searchWords.setHintTextColor(p.muted);
        searchWords.setTextColor(p.ink);
        searchWords.setSingleLine(true);
        searchWords.setBackground(null);
        searchWords.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        searchWords.setOnEditorActionListener((view, action, event) -> {
            look(true);
            return true;
        });
        bar.addView(searchWords, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        bar.addView(Ui.icon(this, R.drawable.ic_up, p.ink, T.of(T.SEARCH), v -> look(false)));
        bar.addView(Ui.icon(this, R.drawable.ic_down, p.ink, T.of(T.SEARCH), v -> look(true)));
        return bar;
    }

    private boolean barsShown() {
        return top != null && top.getVisibility() == View.VISIBLE;
    }

    /** Show the bars, or the page alone. The system's own bars come and go with ours. */
    @SuppressWarnings("deprecation")
    private void bars(boolean shown) {
        if (top == null) {
            return;
        }
        top.setVisibility(shown ? View.VISIBLE : View.GONE);
        bottom.setVisibility(shown ? View.VISIBLE : View.GONE);
        int flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
        if (!shown) {
            flags |= View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        } else if (!palette.dark) {
            flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        }
        getWindow().getDecorView().setSystemUiVisibility(flags);
        if (shown) {
            told();
        }
    }

    private void alone() {
        if (search != null && search.getVisibility() == View.VISIBLE) {
            return;
        }
        bars(false);
    }

    private void notice(String words) {
        if (notice == null) {
            return;
        }
        notice.setText(words);
        notice.setVisibility(View.VISIBLE);
        notice.removeCallbacks(hideNotice);
        notice.postDelayed(hideNotice, 2600);
    }

    private final Runnable hideNotice = () -> {
        if (notice != null) {
            notice.setVisibility(View.GONE);
        }
    };

    // ----- What lies over the page: a panel, a sheet, the tools ---------------

    /** Put something over the page; a touch beside it takes it away. */
    private void over(View what, FrameLayout.LayoutParams where, boolean dim) {
        close();
        FrameLayout layer = new FrameLayout(this);
        layer.setBackgroundColor(dim ? 0x66000000 : 0);
        layer.setOnClickListener(v -> close());
        what.setClickable(true);
        layer.addView(what, where);
        over = layer;
        root.addView(layer, match());
    }

    private boolean close() {
        if (over == null) {
            return false;
        }
        root.removeView(over);
        over = null;
        return true;
    }

    private void panel(int tab) {
        bars(false);
        int width = Math.min(Ui.dp(this, 360), Math.round(root.getWidth() * 0.88f));
        Lists lists = new Lists(this, palette, desk, tab, barTop, barBottom, new Lists.Chosen() {
            @Override
            public void entry(int number) {
                close();
                desk.act(Core.CONTENTS, 0, 0, number, null);
            }

            @Override
            public void mark(long id) {
                close();
                desk.act(Core.TO_MARK, 0, 0, id, null);
            }

            @Override
            public void export() {
                close();
                ReaderActivity.this.export();
            }
        });
        over(lists, new FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.MATCH_PARENT, Gravity.START), true);
    }

    private void sheet() {
        bars(false);
        LookSheet sheet = new LookSheet(this, palette, look, barBottom, () -> {
            shelf.keep(look);
            desk.view(line(), page.getWidth(), page.getHeight());
        });
        int width = Math.min(root.getWidth(), Ui.dp(this, 520));
        over(sheet, new FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL), false);
    }

    /**
     * The tools for marked text, near the finger: for a selection (`mark`
     * is 0) or for a highlight that is there already.
     */
    private void tools(long mark, float y) {
        Ui.Palette p = palette;
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setBackground(Ui.box(p.surface, Ui.dp(this, 26)));
        row.setElevation(Ui.dp(this, 6));
        row.setPadding(Ui.dp(this, 6), 0, Ui.dp(this, 6), 0);
        for (int colour = 0; colour < Ui.MARKERS.length; colour++) {
            int chosen = colour;
            ImageView dot = new ImageView(this);
            dot.setImageDrawable(Ui.box(Ui.MARKERS[colour], Ui.dp(this, 12)));
            int pad = Ui.dp(this, 12);
            dot.setPadding(pad, pad, pad, pad);
            dot.setContentDescription(T.of(T.HIGHLIGHT));
            dot.setBackground(Ui.ripple(p.ink, true));
            dot.setOnClickListener(v -> {
                close();
                if (mark == 0) {
                    desk.act(Core.HIGHLIGHT, 0, 0, chosen, null);
                } else {
                    desk.act(Core.RECOLOUR, chosen, 0, mark, null);
                }
            });
            row.addView(dot, new LinearLayout.LayoutParams(Ui.dp(this, 48), Ui.dp(this, 48)));
        }
        row.addView(Ui.icon(this, R.drawable.ic_note, p.ink, T.of(mark == 0 ? T.WRITE_NOTE : T.EDIT_NOTE), v -> {
            close();
            if (mark == 0) {
                // A note is on a highlight: make one, then write on it.
                desk.act(Core.HIGHLIGHT, 0, 0, 0, (outcome, made) -> {
                    if (outcome == Core.MARK) {
                        note(made);
                    }
                });
            } else {
                note(mark);
            }
        }));
        if (mark == 0) {
            row.addView(Ui.icon(this, R.drawable.ic_copy, p.ink, T.of(T.COPY), v -> {
                close();
                desk.text(Core.TEXT_SELECTED, 0, words -> {
                    ClipboardManager clipboard = getSystemService(ClipboardManager.class);
                    clipboard.setPrimaryClip(ClipData.newPlainText(book.title, words));
                    desk.act(Core.DESELECT, 0, 0, 0, null);
                });
            }));
            row.addView(Ui.icon(this, R.drawable.ic_search, p.ink, T.of(T.SEARCH_FOR_THIS), v -> {
                close();
                desk.text(Core.TEXT_SELECTED, 0, this::searching);
            }));
        } else {
            row.addView(Ui.icon(this, R.drawable.ic_delete, p.ink, T.of(T.REMOVE_HIGHLIGHT), v -> {
                close();
                desk.act(Core.REMOVE_MARK, 0, 0, mark, null);
            }));
        }
        FrameLayout.LayoutParams where = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        // Above the finger, or below it near the top of the page.
        int above = Math.round(y) - Ui.dp(this, 96);
        where.topMargin = above > Ui.dp(this, 40) ? above : Math.round(y) + Ui.dp(this, 40);
        over(row, where, false);
        if (mark == 0) {
            // Taking the tools away takes the selection away with them.
            over.setOnClickListener(v -> {
                close();
                desk.act(Core.DESELECT, 0, 0, 0, null);
            });
        }
    }

    private void note(long mark) {
        desk.text(Core.TEXT_NOTE, mark, written -> {
            EditText field = new EditText(this);
            field.setText(written);
            field.setSelection(written.length());
            field.setMinLines(3);
            field.setGravity(Gravity.TOP);
            field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                    | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
            AlertDialog dialog = new AlertDialog.Builder(this)
                    .setTitle(T.of(written.isEmpty() ? T.WRITE_NOTE : T.EDIT_NOTE)).setView(padded(field))
                    .setPositiveButton(android.R.string.ok,
                            (d, w) -> desk.note(mark, field.getText().toString(), this::alone))
                    .setNegativeButton(android.R.string.cancel, null).create();
            dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE);
            dialog.setOnDismissListener(d -> alone());
            dialog.show();
            field.requestFocus();
        });
    }

    private void toPage() {
        if (state == null) {
            return;
        }
        EditText field = new EditText(this);
        field.setInputType(InputType.TYPE_CLASS_NUMBER);
        field.setHint("1\u2013" + state.pages);
        field.setSingleLine(true);
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle(T.of(T.GO_TO_PAGE)).setView(padded(field))
                .setPositiveButton(android.R.string.ok, (d, w) -> {
                    try {
                        desk.act(Core.PAGE, 0, 0, Long.parseLong(field.getText().toString().trim()), null);
                    } catch (NumberFormatException e) {
                        // Nothing typed: nowhere to go.
                    }
                }).setNegativeButton(android.R.string.cancel, null).create();
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE);
        dialog.show();
        field.requestFocus();
    }

    // ----- Searching --------------------------------------------------------

    private void searching(String words) {
        close();
        bars(true);
        top.setVisibility(View.GONE);
        bottom.setVisibility(View.GONE);
        search.setVisibility(View.VISIBLE);
        searchWords.setText(words);
        searchWords.setSelection(words.length());
        if (words.isEmpty()) {
            searchWords.requestFocus();
            getSystemService(InputMethodManager.class).showSoftInput(searchWords, 0);
        } else {
            look(true);
        }
    }

    private void look(boolean forward) {
        String words = searchWords.getText().toString();
        if (words.trim().isEmpty()) {
            return;
        }
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(searchWords.getWindowToken(), 0);
        desk.find(words, forward, null);
    }

    private void searched() {
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(searchWords.getWindowToken(), 0);
        search.setVisibility(View.GONE);
        desk.act(Core.DESELECT, 0, 0, 0, null);
        bars(false);
    }

    // ----- Notes out of the app ---------------------------------------------

    /** Write the highlights, notes and bookmarks to a file the reader chooses. */
    private void export() {
        desk.text(Core.TEXT_NOTES_FILE, 0, text -> {
            if (text.isEmpty()) {
                notice(T.of(T.NOTHING_TO_EXPORT));
                return;
            }
            notes = text;
            Intent save = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("text/markdown").putExtra(Intent.EXTRA_TITLE, state.title + " - notes.md");
            try {
                startActivityForResult(save, SAVE_NOTES);
            } catch (Exception e) {
                // No app to choose a place with: hand the text to any app that takes text.
                startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain")
                        .putExtra(Intent.EXTRA_TEXT, text), null));
            }
        });
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (request != SAVE_NOTES || result != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        try (OutputStream out = getContentResolver().openOutputStream(data.getData(), "wt")) {
            out.write(Core.bytes(notes));
        } catch (Exception e) {
            notice(T.of(T.MISSING));
        }
        notes = "";
    }

    // ----- The hand on the page ---------------------------------------------

    @Override
    public void tap(float x, float y) {
        if (close()) {
            return;
        }
        if (barsShown()) {
            bars(false);
            return;
        }
        desk.act(Core.TAP, x, y, 0, (outcome, mark) -> {
            if (outcome == Core.MARK) {
                tools(mark, y);
            } else if (outcome == Core.OUTSIDE) {
                desk.text(Core.TEXT_ADDRESS, 0, this::outside);
            } else if (outcome == Core.NOTHING) {
                // The sides of the page turn it; its middle calls the bars.
                float third = page.getWidth() * 0.3f;
                if (page.zoomed() || (x >= third && x <= page.getWidth() - third)) {
                    bars(true);
                } else {
                    desk.act(x < third ? Core.PREVIOUS : Core.NEXT, 0, 0, 0, null);
                }
            }
        });
    }

    private void outside(String address) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(address)));
        } catch (Exception e) {
            notice(address);
        }
    }

    @Override
    public void turn(boolean forward) {
        if (over != null || barsShown()) {
            return;
        }
        desk.act(forward ? Core.NEXT : Core.PREVIOUS, 0, 0, 0, null);
    }

    @Override
    public void hold(float x, float y) {
        if (over == null) {
            desk.act(Core.SELECT_WORD, x, y, 0, null);
        }
    }

    @Override
    public void drag(float x, float y) {
        desk.act(Core.SELECT_TO, x, y, 0, null);
    }

    @Override
    public void lift(float x, float y) {
        // The last of the dragging is done before the tools are shown.
        desk.act(Core.SELECT_TO, x, y, 0, (outcome, mark) -> {
            if (state != null && state.selecting) {
                tools(0, y);
            }
        });
    }

    @Override
    public void pinched(float factor) {
        float size = Math.max(10f, Math.min(40f, Math.round(look.size * factor)));
        if (size != look.size) {
            look.size = size;
            shelf.keep(look);
            desk.view(line(), page.getWidth(), page.getHeight());
        }
    }

    @Override
    public void larger(int number, int width, int height) {
        desk.picture(number, width, height, page::sharp);
    }

    // ----- Keys, and leaving ------------------------------------------------

    @Override
    public boolean onKeyDown(int key, KeyEvent event) {
        boolean plain = over == null && (search == null || search.getVisibility() != View.VISIBLE);
        if (plain && opened) {
            switch (key) {
                case KeyEvent.KEYCODE_VOLUME_DOWN:
                case KeyEvent.KEYCODE_PAGE_DOWN:
                case KeyEvent.KEYCODE_DPAD_RIGHT:
                case KeyEvent.KEYCODE_SPACE:
                    desk.act(Core.NEXT, 0, 0, 0, null);
                    return true;
                case KeyEvent.KEYCODE_VOLUME_UP:
                case KeyEvent.KEYCODE_PAGE_UP:
                case KeyEvent.KEYCODE_DPAD_LEFT:
                    desk.act(Core.PREVIOUS, 0, 0, 0, null);
                    return true;
                default:
                    break;
            }
        }
        return super.onKeyDown(key, event);
    }

    @Override
    public boolean onKeyUp(int key, KeyEvent event) {
        // The keys of the volume turned the page: they do not also ring.
        boolean volume = key == KeyEvent.KEYCODE_VOLUME_DOWN || key == KeyEvent.KEYCODE_VOLUME_UP;
        return (volume && over == null && opened) || super.onKeyUp(key, event);
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (close()) {
            desk.act(Core.DESELECT, 0, 0, 0, null);
        } else if (search != null && search.getVisibility() == View.VISIBLE) {
            searched();
        } else if (barsShown()) {
            bars(false);
        } else if (page.zoomed()) {
            page.unzoom();
        } else if (state != null && state.canGoBack) {
            // Back from a link that was followed, as in a browser.
            desk.act(Core.BACK, 0, 0, 0, null);
        } else {
            super.onBackPressed();
        }
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused && !barsShown()) {
            alone();
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (opened && book != null) {
            shelf.keep(book);
        }
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (desk != null) {
            desk.quit();
        }
    }
}
