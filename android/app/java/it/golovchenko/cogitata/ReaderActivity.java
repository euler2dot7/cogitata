package it.golovchenko.cogitata;

import android.app.Activity;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.SystemClock;
import android.text.TextUtils;
import android.util.Log;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.FrameLayout;

/**
 * The reading screen: the page, and around it what the reader calls up.
 *
 * It is the presentation of one open book. What a touch means for the
 * book is the core's to say (through {@link OpenBook}); here it is decided
 * only what is on the screen: the page alone, or the bars, a panel, a
 * sheet over it. Each of these is a class of its own, which knows the
 * screen as its {@link Stage}; here they are put together.
 */
public final class ReaderActivity extends Activity implements OpenBook.Watcher, PageView.Hand, Stage {
    /** The id of a book of the shelf to open, when it is not handed over as a file. */
    static final String BOOK = "book";
    private static final int SAVE_NOTES = 1, FONT = 2;

    private Library shelf;
    private OpenBook desk;
    private Shelf.Book book;
    private Shelf.Look look;
    private boolean lent, opened, opening;
    private State state;
    private Ui.Palette palette;

    private FrameLayout root;
    private PageView page;
    private View over;
    private final Space space = new Space();
    private final Ambient ambient = new Ambient(this);
    private final Bars bars = new Bars(this, new Bars.Asked() {
        @Override
        public void leave() {
            ReaderActivity.this.leave();
        }

        @Override
        public void toPage() {
            ReaderActivity.this.toPage();
        }

        @Override
        public void contents() {
            sheets.panel(Core.LIST_CONTENTS);
        }

        @Override
        public void search() {
            search.open("");
        }

        @Override
        public void look() {
            sheets.look();
        }
    });
    private final SearchBar search = new SearchBar(this, bars);
    private final Notice notice = new Notice(this);
    private final Tools tools = new Tools(this, search::open);
    private final NoteSheet noteSheet = new NoteSheet(this);
    private final NotesFile notesFile = new NotesFile(this, SAVE_NOTES);
    private final OwnFonts ownFonts = new OwnFonts(this, FONT);
    private final Sheets sheets = new Sheets(this, bars, ambient, ownFonts, notesFile, new Sheets.Asked() {
        @Override
        public void relay() {
            ReaderActivity.this.relay();
        }

        @Override
        public void again() {
            ReaderActivity.this.again();
        }

        @Override
        public void outside(String address) {
            ReaderActivity.this.outside(address);
        }
    });

    private long started;
    /** Where to go once the book is open again, shown the other way (a PDF as text, or as pages). */
    private float goTo = -1f;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        started = SystemClock.uptimeMillis();
        T.load(this);
        shelf = Parts.library(this);
        look = shelf.look();
        palette = Ui.Palette.of(this);
        if (!find(getIntent())) {
            finish();
            return;
        }
        desk = Parts.desk(this);
        desk.watch(this);

        Newer.underCutOut(this);
        root = new FrameLayout(this);
        page = new PageView(this);
        page.setHand(this);
        page.setSpare(desk::give);
        desk.settler(page::settleNow);
        ambient.brightness();
        ambient.rotation();
        root.addView(page, match());
        setContentView(root);
        if (Newer.SYSTEM >= 21) {
            Edges.follow(root, space, this::kept);
        } else {
            // A system that does not say what it keeps of the screen: the height of its bar is known.
            space.old(this);
            kept(false);
        }
        page.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            if (r - l != or - ol || b - t != ob - ot) {
                resized();
                // What lies over the page of the look was made for the size the screen had:
                // turned, it is made anew, once the screen is laid out.
                if (sheets.shown() != Sheets.NONE) {
                    page.post(() -> sheets.show(sheets.shown()));
                }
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
            book = Shelf.fresh(uri.toString(), Links.nameOf(getContentResolver(), uri));
        }
        // A file handed over by another app is ours for now only, unless it lets us keep the way to it.
        if (!Newer.keep(this, uri)) {
            lent = "content".equals(uri.getScheme());
        }
        return true;
    }

    private static FrameLayout.LayoutParams match() {
        return new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
    }

    private void kept(boolean other) {
        page.setKept(space.cut[0], space.cut[2], space.cut[3]);
        page.setStrokes(space.strokesTop, space.strokesBottom);
        bars.spaced();
        search.spaced();
        if (other && opened) {
            resized();
        }
    }

    private String line() {
        Configuration system = getResources().getConfiguration();
        boolean night = (system.uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        // (Asked of the book, not of what is shown: this is said before anything is.)
        boolean pictures = book.fixed() && !book.asText;
        Top top = top();
        page.setTop(top, space.cameraLeft, space.cameraRight);
        int[] keeps = {space.cut[0], top.kept, space.cut[2], space.cut[3]};
        return look.line(page.getWidth(), page.getHeight(), getResources().getDisplayMetrics().density,
                system.fontScale, night, pictures, keeps, !top.line);
    }

    /** What is at the top of the screen now: as the reader has it, beside the camera there is. */
    private Top top() {
        boolean fits = page.lineFits(page.getWidth(), space.cut[0], space.cut[2], space.cameraLeft, space.cameraRight);
        return Top.of(look.top, space.cut[1], space.bar, fits, page.lineHeight());
    }

    @Override
    protected void onStart() {
        super.onStart();
        ambient.start();
        // Back from another app: the page is painted again, and what it rested from is at hand again.
        if (desk != null && opened) {
            desk.show();
        }
    }

    @Override
    protected void onStop() {
        super.onStop();
        ambient.stop();
        // Another app is in front: what was kept only to be quick is given back.
        if (desk != null) {
            desk.rest();
        }
    }

    /**
     * Another book is to be read, while one is open here: this screen takes it. There is one
     * reading screen, and one open book, however a book is opened - from the list, from another
     * app, from a second "open with" - so no book stays open behind another.
     */
    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        Intent now = getIntent();
        boolean same = TextUtils.equals(intent.getDataString(), now.getDataString())
                && TextUtils.equals(intent.getStringExtra(BOOK), now.getStringExtra(BOOK));
        if (!same) {
            setIntent(intent);
            recreate();
        }
    }

    // ----- Opening the book -------------------------------------------------

    /** The page has a size, or another one: open the book for it, or lay it out anew. */
    private void resized() {
        if (page.getWidth() <= 0 || page.getHeight() <= 0) {
            return;
        }
        if (opened) {
            relay();
        } else if (!opening) {
            open("");
        }
    }

    /** Lay the book out for the page as it is now, and with the look as it is now. */
    private void relay() {
        desk.view(line(), page.getWidth(), page.getHeight());
    }

    private void open(String password) {
        opening = true;
        String view = line();
        desk.open(book, shelf.notes(book), lent, view, page.getWidth(), page.getHeight(), password,
                new OpenBook.Opened() {
                    @Override
                    public void opened(String uri) {
                        opened = true;
                        opening = false;
                        // The view got another size, or the screen keeps another part of it,
                        // while the book was opened: nobody was there to be told. It is now.
                        if (!line().equals(view)) {
                            relay();
                        }
                        lent = false;
                        book.uri = uri;
                        book.opened = System.currentTimeMillis();
                        // Kept at once: an app that is stopped is not asked first.
                        shelf.keep(book);
                        shelf.reading(book.id);
                        if (goTo >= 0) {
                            desk.act(Core.SLIDE, goTo, 0, 0, null);
                            goTo = -1f;
                        }
                        int width = Ui.dp(ReaderActivity.this, 96);
                        desk.cover(shelf.cover(book), width, width * 3 / 2, null);
                    }

                    @Override
                    public void refused(int kind, String words) {
                        opening = false;
                        ReaderActivity.this.refused(kind, words);
                    }
                });
    }

    private void refused(int kind, String words) {
        if (kind == Core.REFUSED_WANTS_PASSWORD || kind == Core.REFUSED_WRONG_PASSWORD) {
            Dialogs.password(this, kind == Core.REFUSED_WRONG_PASSWORD ? T.capital(T.WRONG_PASSWORD)
                    : T.capital(words), this::open, this::finish);
        } else {
            Dialogs.refused(this, book.name, T.capital(words), this::finish);
        }
    }

    /** Open the book again, shown the other way (a PDF as text, or as its pages), about where it was. */
    private void again() {
        close();
        goTo = state == null ? 0f : state.share;
        book.place = "";
        shelf.keep(book);
        opened = false;
        open("");
    }

    // ----- The desk tells ---------------------------------------------------

    @Override
    public void stripped(Bitmap next, State now) {
        shown(next, now, true);
    }

    @Override
    public void shown(Bitmap next, State now) {
        shown(next, now, false);
    }

    @Override
    public void relaid(Bitmap next, State now) {
        page.relaid();
        shown(next, now, false);
    }

    private void shown(Bitmap next, State now, boolean answer) {
        boolean first = state == null;
        if (first && Log.isLoggable(OpenBook.TAG, Log.DEBUG)) {
            Log.d(OpenBook.TAG, "first page " + (SystemClock.uptimeMillis() - started) + " ms after the screen was made");
        }
        boolean recoloured = first || now.paper != state.paper;
        boolean counted = !first && state.counting && !now.counting;
        state = now;
        page.show(next, now, answer);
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
            boolean shown = bars.shown();
            int sheet = sheets.shown();
            build();
            if (shown) {
                bars.show(true);
            } else {
                alone();
            }
            // The reader is choosing a theme: what they choose on stays, in the new colours.
            sheets.show(sheet);
        }
        ambient.awake();
        bars.told();
        if (counted) {
            // The places found have their pages by the count, as everything has.
            search.found();
        }
        if (!now.notice.isEmpty()) {
            tell(now.notice);
        }
    }

    private final Runnable keepPlace = this::keep;

    /** Keep the place in the book, if it is open. */
    private void keep() {
        if (opened && book != null) {
            shelf.keep(book);
        }
    }

    @Override
    public void found() {
        search.found();
    }

    @Override
    public void broken() {
        finish();
    }

    /** Make what is around the page in the colours of the page: anew when the theme changes. */
    private void build() {
        close();
        getWindow().getDecorView().setBackgroundColor(palette.paper);
        bars.build();
        search.build();
        notice.build();
    }

    // ----- What the parts ask of the screen ---------------------------------

    @Override
    public Activity screen() {
        return this;
    }

    @Override
    public FrameLayout root() {
        return root;
    }

    @Override
    public PageView page() {
        return page;
    }

    @Override
    public Space space() {
        return space;
    }

    @Override
    public Ui.Palette palette() {
        return palette;
    }

    @Override
    public OpenBook desk() {
        return desk;
    }

    @Override
    public State state() {
        return state;
    }

    @Override
    public Shelf.Book book() {
        return book;
    }

    @Override
    public Library shelf() {
        return shelf;
    }

    @Override
    public Shelf.Look look() {
        return look;
    }

    @Override
    public void alone() {
        if (!search.shown()) {
            bars.show(false);
        }
    }

    @Override
    public void tell(String words) {
        notice.show(words);
    }

    @Override
    public View over(View what, FrameLayout.LayoutParams where, boolean dim) {
        close();
        FrameLayout layer = new FrameLayout(this);
        layer.setBackgroundColor(dim ? 0x66000000 : 0);
        layer.setOnClickListener(v -> close());
        what.setClickable(true);
        layer.addView(what, where);
        over = layer;
        root.addView(layer, match());
        return layer;
    }

    @Override
    public boolean close() {
        if (over == null) {
            return false;
        }
        root.removeView(over);
        over = null;
        return true;
    }

    // ----- What is asked of the reader, and answered ------------------------

    private void toPage() {
        if (state != null) {
            Dialogs.page(this, state.pages, number -> desk.act(Core.PAGE, 0, 0, number, null));
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (result != RESULT_OK || data == null) {
            return;
        }
        if (request == FONT) {
            ownFonts.take(data);
        } else if (request == SAVE_NOTES && data.getData() != null) {
            notesFile.save(data.getData());
        }
    }

    // ----- The hand on the page ---------------------------------------------

    @Override
    public void tap(float x, float y) {
        if (close()) {
            if (state != null && state.selecting) {
                desk.act(Core.DESELECT, 0, 0, 0, null);
            }
            return;
        }
        if (bars.shown()) {
            bars.show(false);
            return;
        }
        desk.act(Core.TAP, x, y, 0, (outcome, mark) -> {
            if (outcome == Core.MARK) {
                tools.show(mark, y);
            } else if (outcome == Core.NOTE) {
                desk.notePaper((paper, none) -> noteSheet.show(paper));
            } else if (outcome == Core.OUTSIDE) {
                desk.text(Core.TEXT_ADDRESS, 0, this::outside);
            } else if (outcome == Core.NOTHING) {
                zone(x);
            }
        });
    }

    /** A tap on nothing in particular: where on the page it was says what it means. */
    private void zone(float x) {
        Zones.Tap meant = Zones.at(x, page.getWidth(), look.taps, state != null && state.enlarged);
        if (meant == Zones.Tap.BARS) {
            bars.show(true);
            return;
        }
        step(meant == Zones.Tap.FORWARD);
    }

    /**
     * On by what the reader takes in at once, or back: a page is turned, a
     * strip of fixed pages moved down (the core moves down a page taller
     * than the screen before it turns it), and scrolled text glides by the
     * step the core gives, so that the eye can follow the line it was on.
     */
    private void step(boolean forward) {
        if (state != null && state.step > 0) {
            page.glide(forward ? -state.step : state.step);
        } else {
            desk.act(forward ? Core.NEXT : Core.PREVIOUS, 0, 0, 0, null);
        }
    }

    private void outside(String address) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(address)));
        } catch (Exception e) {
            tell(address);
        }
    }

    @Override
    public void turn(boolean forward) {
        if (over != null || bars.shown()) {
            return;
        }
        step(forward);
    }

    @Override
    public void hold(float x, float y) {
        if (over == null) {
            desk.act(Core.SELECT_WORD, x, y, 0, null);
        }
    }

    @Override
    public void from(float x, float y, int stays) {
        close();
        desk.act(Core.SELECT_FROM, x, y, stays, null);
    }

    @Override
    public void brighter(float by) {
        ambient.brighter(by);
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
                tools.show(0, y);
            }
        });
    }

    @Override
    public void pinched(float factor) {
        if (look.pinched(factor)) {
            shelf.keep(look);
            relay();
        }
    }

    @Override
    public void moved(float dx, float dy) {
        desk.move(dx, dy);
    }

    @Override
    public void strip(double to) {
        desk.strip(to);
    }

    @Override
    public void larger(float factor, float x, float y, Runnable then) {
        desk.act(Core.LARGER, x, y, Math.round(factor * 1000f), then == null ? null : (outcome, mark) -> then.run());
    }

    @Override
    public float thrown() {
        return look.thrown();
    }

    @Override
    public void fit() {
        desk.act(Core.FIT, 0, 0, 0, null);
    }

    // ----- Keys, and leaving ------------------------------------------------

    /** A key of the volume is held that turns the page: its release is not the volume's either. */
    private boolean turning;

    @Override
    public boolean onKeyDown(int key, KeyEvent event) {
        boolean volume = key == KeyEvent.KEYCODE_VOLUME_DOWN || key == KeyEvent.KEYCODE_VOLUME_UP;
        if (over == null && !search.shown() && opened && (!volume || turns(event))) {
            switch (key) {
                case KeyEvent.KEYCODE_VOLUME_DOWN:
                case KeyEvent.KEYCODE_PAGE_DOWN:
                case KeyEvent.KEYCODE_DPAD_RIGHT:
                case KeyEvent.KEYCODE_SPACE:
                    step(true);
                    return true;
                case KeyEvent.KEYCODE_VOLUME_UP:
                case KeyEvent.KEYCODE_PAGE_UP:
                case KeyEvent.KEYCODE_DPAD_LEFT:
                    step(false);
                    return true;
                default:
                    break;
            }
        }
        return super.onKeyDown(key, event);
    }

    /**
     * Whether a key of the volume turns the page: if the reader has it so, and nothing is
     * sounding whose volume the key could be meant for. Asked as the key goes down, and the
     * same for as long as it is held.
     */
    private boolean turns(KeyEvent event) {
        if (event.getRepeatCount() == 0) {
            turning = look.keysTurn(ambient.sounding());
        }
        return turning;
    }

    @Override
    public boolean onKeyUp(int key, KeyEvent event) {
        // A key of the volume that turned the page does not also ring.
        boolean volume = key == KeyEvent.KEYCODE_VOLUME_DOWN || key == KeyEvent.KEYCODE_VOLUME_UP;
        if (volume && turning) {
            turning = false;
            return true;
        }
        return super.onKeyUp(key, event);
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        boolean listing = search.listing();
        if (close()) {
            // (What a search found stays marked under the list of places: the search goes on from it.)
            if (!listing) {
                desk.act(Core.DESELECT, 0, 0, 0, null);
            }
        } else if (search.shown()) {
            search.end();
        } else if (bars.shown()) {
            bars.show(false);
        } else if (state != null && state.enlarged) {
            fit();
        } else if (state != null && state.canGoBack) {
            // Back from a link that was followed, as in a browser.
            desk.act(Core.BACK, 0, 0, 0, null);
        } else {
            leave();
        }
    }

    /** The reader puts the book away: the app starts with the list of books next time, not with this one. */
    private void leave() {
        shelf.reading("");
        finish();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused && !bars.shown()) {
            alone();
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        keep();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (desk != null) {
            desk.quit();
        }
    }
}
