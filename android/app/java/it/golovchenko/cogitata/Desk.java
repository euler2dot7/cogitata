package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Process;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.util.Log;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayDeque;

/**
 * The desk the open book lies on. All work on the book is done here, by
 * one worker, in the order it was asked for; the screen's own thread
 * only asks, and is told when something is ready. So the screen never
 * waits for a page, and the core is used by one thread, as it must be.
 */
final class Desk implements OpenBook, Portraits {
    private final Context context;
    private final Handler work;
    private final Handler screen = new Handler(Looper.getMainLooper());
    private final HandlerThread thread;
    /** Bitmaps of the size of the view that are not shown now. */
    private final ArrayDeque<Bitmap> spare = new ArrayDeque<>();
    private Runnable settler;
    private Watcher watcher;

    /** How many times another view was asked for: counted on the screen's thread, read on the worker's. */
    private volatile int views;
    // The worker's own; nothing else reads or writes these.
    private long book;
    private ParcelFileDescriptor file;
    private String path = "", name = "";
    private int width, height;
    private boolean working;
    /** How far the finger has moved fixed pages since they were last moved; and whether that is on its way. */
    private final float[] moved = new float[2];
    private boolean moving;

    /**
     * `shown`: what this desk paints is on the screen at once, and follows the reader's
     * finger. Its worker then has the rank of what draws the screen: left at the rank of work
     * in the background, a phone runs it on its slow cores, and a moving page stutters.
     */
    Desk(Context context, boolean shown) {
        this.context = context.getApplicationContext();
        int rank = shown ? Process.THREAD_PRIORITY_DISPLAY : Process.THREAD_PRIORITY_DEFAULT;
        thread = new HandlerThread("cogitata-desk", rank);
        thread.start();
        work = new Handler(thread.getLooper());
    }

    @Override
    public void watch(Watcher watcher) {
        this.watcher = watcher;
    }

    /** Open a book for a view. `lent`: it was handed over for now only, and is copied to be kept. */
    @Override
    public void open(Shelf.Book entry, File notes, boolean lent, String view, int w, int h, String password,
            Opened then) {
        work.post(() -> {
            shut();
            width = w;
            height = h;
            String uri = entry.uri;
            String refused = "";
            int kind = 0;
            try {
                uri = find(entry, lent);
                book = Core.open(Core.bytes(path), Core.bytes(entry.name), Core.bytes(notes.getPath()),
                        Core.bytes(view), Core.bytes(entry.place), Core.bytes(password), entry.asText);
                if (book == 0) {
                    String error = Core.text(Core.error());
                    kind = error.isEmpty() ? Core.REFUSED_UNREADABLE : error.charAt(0) - '0';
                    refused = error.isEmpty() ? "" : error.substring(1);
                }
            } catch (Exception e) {
                // The file is gone, or may not be read any more.
                refused = T.of(T.MISSING);
            }
            if (book == 0) {
                shut();
                int why = kind;
                String words = refused;
                screen.post(() -> then.refused(why, words));
                return;
            }
            name = entry.name;
            String where = uri;
            screen.post(() -> then.opened(where));
            paint();
        });
    }

    /**
     * Find the file of a book and say where the book is from now on.
     * Android gives a descriptor, not a path; the core opens it by its
     * number. Where that is not a plain file, or it was only lent, the
     * book is copied first.
     */
    private String find(Shelf.Book entry, boolean lent) throws Exception {
        Uri uri = Uri.parse(entry.uri);
        if ("file".equals(uri.getScheme())) {
            path = uri.getPath();
            return entry.uri;
        }
        file = context.getContentResolver().openFileDescriptor(uri, "r");
        String direct = "/proc/self/fd/" + file.getFd();
        // (A system before Android 5.0 cannot say what kind of file it is: the book is copied.)
        boolean plain = Newer.SYSTEM >= 21 && Handles.plain(file) && readable(direct);
        if (Log.isLoggable(TAG, Log.DEBUG)) {
            Log.d(TAG, plain && !lent ? "the book is read where it is" : "the book is copied first");
        }
        if (plain && !lent) {
            path = direct;
            return entry.uri;
        }
        // Kept with the app's own files if it was lent; else only for as long as there is room.
        File folder = new File(lent ? context.getFilesDir() : context.getCacheDir(), "books");
        folder.mkdirs();
        File copy = new File(folder, entry.id);
        if (!lent) {
            File[] others = folder.listFiles();
            for (File other : others == null ? new File[0] : others) {
                if (!other.equals(copy)) {
                    other.delete();
                }
            }
        }
        // The book read last is not copied again: its copy is as long as the book and no older.
        // (Before Android 5.0 only its length is known: as long is taken for the same.)
        long[] is = Newer.SYSTEM >= 21 ? Handles.lengthAndTime(file) : new long[] {file.getStatSize(), 0};
        boolean same = !lent && copy.length() == is[0] && is[0] > 0 && copy.lastModified() / 1000 >= is[1];
        if (same) {
            file.close();
        } else {
            copy(file, copy);
        }
        file = null;
        path = copy.getPath();
        return lent ? Uri.fromFile(copy).toString() : entry.uri;
    }

    /** Copy what a descriptor gives into a file of the app's own, and close the descriptor. */
    private static void copy(ParcelFileDescriptor from, File to) throws Exception {
        try (InputStream in = new ParcelFileDescriptor.AutoCloseInputStream(from);
                OutputStream out = new FileOutputStream(to)) {
            byte[] buffer = new byte[1 << 16];
            for (int read = in.read(buffer); read > 0; read = in.read(buffer)) {
                out.write(buffer, 0, read);
            }
        }
    }

    private static boolean readable(String path) {
        try (FileInputStream in = new FileInputStream(path)) {
            return in.read() >= 0;
        } catch (Exception e) {
            return false;
        }
    }

    /** The view has another size, or the reader chose another look. */
    @Override
    public void view(String view, int w, int h) {
        settle();
        // A slider that is moved asks for many looks one after another: only the last is
        // laid out, not each on the way to it.
        int asked = ++views;
        work.post(() -> {
            if (book == 0 || asked != views) {
                return;
            }
            width = w;
            height = h;
            Core.view(book, Core.bytes(view));
            paint(RELAID, null);
        });
    }

    @Override
    public void settler(Runnable settle) {
        settler = settle;
    }

    /** What is asked next is asked of the book as the reader sees it: the strip is put there first. */
    private void settle() {
        if (settler != null) {
            settler.run();
        }
    }

    @Override
    public void strip(double to) {
        work.post(() -> {
            if (book == 0) {
                return;
            }
            if (Log.isLoggable(TAG, Log.DEBUG)) {
                Log.d(TAG, "strip to " + to);
            }
            if (Core.act(book, Core.STRIP, 0, 0, Math.round(to * 100.0)) < 0) {
                broke();
                return;
            }
            paint(OF_THE_STRIP, null);
        });
    }

    /** Ask something of the book. A page that changed is painted before `then` is told. */
    @Override
    public void act(int what, float x, float y, long id, Came then) {
        settle();
        work.post(() -> {
            if (book == 0) {
                return;
            }
            long came = Core.act(book, what, x, y, id);
            if (came < 0) {
                broke();
                return;
            }
            int outcome = (int) (came & 0xFF);
            Runnable told = then == null ? null : () -> then.of(outcome, came >> 8);
            // A new highlight comes back as a mark, and shows on the page.
            boolean shown = false;
            if (outcome == Core.CHANGED || (outcome == Core.MARK && what == Core.HIGHLIGHT)) {
                shown = paint(SHOWN, told);
            } else if (outcome == Core.MORE) {
                // Something was asked for that is made in quiet moments.
                quietly(4);
            }
            if (told != null && !shown) {
                screen.post(told);
            }
        });
    }

    @Override
    public void find(String words, boolean forward, Runnable then) {
        settle();
        work.post(() -> {
            if (book == 0) {
                return;
            }
            if (Core.find(book, Core.bytes(words), forward) < 0) {
                broke();
                return;
            }
            // Found or not, there is something to show: the place, or a notice.
            paint();
            if (then != null) {
                screen.post(then);
            }
        });
    }

    @Override
    public void list(int which, Rows then) {
        work.post(() -> {
            String[][] rows = book == 0 ? new String[0][] : Core.rows(Core.list(book, which));
            screen.post(() -> then.are(rows));
        });
    }

    @Override
    public void text(int which, long id, Words then) {
        work.post(() -> {
            String words = book == 0 ? "" : Core.text(Core.text(book, which, id));
            screen.post(() -> then.are(words));
        });
    }

    @Override
    public void note(long id, String note, Runnable then) {
        settle();
        work.post(() -> {
            if (book != 0) {
                Core.note(book, id, Core.bytes(note));
                paint();
            }
            screen.post(then);
        });
    }

    /**
     * Move fixed pages under the finger. A finger moves more often than a
     * page is painted: what it moved by in the meantime is added up, and
     * the pages are moved by all of it at once.
     */
    @Override
    public void move(float dx, float dy) {
        synchronized (moved) {
            moved[0] += dx;
            moved[1] += dy;
            if (moving) {
                return;
            }
            moving = true;
        }
        work.post(() -> {
            float x, y;
            synchronized (moved) {
                x = moved[0];
                y = moved[1];
                moved[0] = moved[1] = 0f;
                moving = false;
            }
            if (book == 0) {
                return;
            }
            if (Log.isLoggable(TAG, Log.DEBUG)) {
                Log.d(TAG, "moved by " + x + " " + y);
            }
            long came = Core.act(book, Core.MOVE, x, y, 0);
            if (came < 0) {
                broke();
            } else if ((came & 0xFF) == Core.CHANGED) {
                paint();
            }
        });
    }

    /** Make the small picture of the book on the desk, if it has none yet. */
    @Override
    public void cover(File to, int w, int h, Runnable then) {
        work.post(() -> {
            if (book == 0 || to.exists()) {
                return;
            }
            Bitmap picture = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
            if (Core.cover(Core.bytes(path), Core.bytes(name), picture) != null) {
                save(picture, to);
            }
            picture.recycle();
            if (then != null) {
                screen.post(then);
            }
        });
    }

    /**
     * Make the small picture of a book that is not on the desk (for the
     * list of books), and say what the book is called and by whom: a
     * record of title and author; empty if the file cannot be read.
     */
    @Override
    public void portrait(Shelf.Book entry, File to, int w, int h, Words then) {
        work.post(() -> {
            String told = "";
            ParcelFileDescriptor own = null;
            // Where the system does not let the file be read in its place, it is copied for the moment.
            File copy = new File(context.getCacheDir(), "portrait");
            try {
                Uri uri = Uri.parse(entry.uri);
                String where = uri.getPath();
                if (!"file".equals(uri.getScheme())) {
                    own = context.getContentResolver().openFileDescriptor(uri, "r");
                    where = "/proc/self/fd/" + own.getFd();
                    if (!readable(where)) {
                        copy(own, copy);
                        own = null;
                        where = copy.getPath();
                    }
                }
                Bitmap picture = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
                byte[] said = Core.cover(Core.bytes(where), Core.bytes(entry.name), picture);
                if (said != null) {
                    save(picture, to);
                    told = Core.text(said);
                }
                picture.recycle();
            } catch (Exception e) {
                // A book that cannot be opened now has no picture; it is still listed.
            }
            if (own != null) {
                try {
                    own.close();
                } catch (Exception e) {
                    // Nothing to do about a file that does not close.
                }
            }
            copy.delete();
            String words = told;
            screen.post(() -> then.are(words));
        });
    }

    private static void save(Bitmap picture, File to) {
        File part = new File(to.getPath() + ".part");
        try (OutputStream out = new FileOutputStream(part)) {
            picture.compress(Bitmap.CompressFormat.WEBP, 80, out);
        } catch (Exception e) {
            part.delete();
        }
        part.renameTo(to);
    }

    /** The note that a tap called up, painted on paper of its own size. */
    @Override
    public void notePaper(Picture then) {
        work.post(() -> {
            if (book == 0) {
                return;
            }
            String[] size = Core.text(Core.text(book, Core.TEXT_NOTE_SIZE, 0)).split(" ");
            try {
                int w = Integer.parseInt(size[0]), h = Integer.parseInt(size[1]);
                Bitmap paper = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
                if (Core.paintNote(book, paper) == 1) {
                    screen.post(() -> then.is(paper, 0));
                } else {
                    paper.recycle();
                }
            } catch (RuntimeException e) {
                // No note to show after all.
            }
        });
    }

    /** Paint the page as it is now (a look that changes nothing of the text, say). */
    @Override
    public void show() {
        work.post(this::paint);
    }

    @Override
    public void rest() {
        settle();
        work.post(() -> {
            if (book != 0 && Core.act(book, Core.REST, 0, 0, 0) < 0) {
                broke();
            }
            synchronized (spare) {
                for (Bitmap bitmap : spare) {
                    bitmap.recycle();
                }
                spare.clear();
            }
        });
    }

    /** What a picture is given to the screen as: a page, one of the strip that was asked for, the page of another view. */
    private static final int SHOWN = 0, OF_THE_STRIP = 1, RELAID = 2;

    private void paint() {
        paint(SHOWN, null);
    }

    /**
     * `as`: what the picture is given as. `with`: what is told together with the picture,
     * in the same turn of the screen's thread, so that nothing is drawn between the two.
     * Returns whether it will be: if not - nothing was painted - it is the caller's to tell.
     */
    private boolean paint(int as, Runnable with) {
        if (book == 0 || width <= 0 || height <= 0) {
            return false;
        }
        Bitmap page = take(width, height);
        long began = System.nanoTime();
        int painted = Core.paint(book, page);
        if (Log.isLoggable(TAG, Log.DEBUG)) {
            // For measuring: adb shell setprop log.tag.cogitata DEBUG
            Log.d(TAG, "page painted in " + (System.nanoTime() - began) / 1000 + " us");
        }
        if (painted < 0) {
            give(page);
            broke();
            return false;
        }
        State state = new State(Core.text(Core.state(book)));
        if (painted == 0) {
            give(page);
            return false;
        }
        screen.post(() -> {
            if (watcher == null) {
                give(page);
            } else if (as == OF_THE_STRIP) {
                watcher.stripped(page, state);
            } else if (as == RELAID) {
                watcher.relaid(page, state);
            } else {
                watcher.shown(page, state);
            }
            if (with != null) {
                with.run();
            }
        });
        if (state.work) {
            quietly(60);
        }
        return true;
    }

    /** Use the quiet moments from now on, the first after so many milliseconds; if they are not used already. */
    private void quietly(int after) {
        if (!working) {
            working = true;
            work.postDelayed(this::quiet, after);
        }
    }

    /**
     * Let the core use a quiet moment, a piece of work at a time between
     * what the reader asks for: it lists the places a search found, once
     * that is asked for, counts the pages of a book of text, a chapter
     * at a time, or draws the fixed page that will be wanted next. What
     * is asked waits for one such piece at most.
     */
    private void quiet() {
        if (book == 0) {
            working = false;
            return;
        }
        long began = System.nanoTime();
        long came = Core.act(book, Core.QUIET, 0, 0, 0);
        long took = (System.nanoTime() - began) / 1000;
        if (took > 1000 && Log.isLoggable(TAG, Log.DEBUG)) {
            // For measuring: so long would a page that is asked for now have waited.
            Log.d(TAG, "quiet work of " + took + " us");
        }
        if (came < 0) {
            working = false;
            broke();
        } else if ((came & 0xFF) == Core.MORE || (came & 0xFF) == Core.FOUND) {
            if ((came & 0xFF) == Core.FOUND) {
                screen.post(() -> {
                    if (watcher != null) {
                        watcher.found();
                    }
                });
            }
            work.postDelayed(this::quiet, 4);
        } else {
            working = false;
            if ((came & 0xFF) == Core.CHANGED) {
                // The page numbers are exact now, or the margins are cut otherwise: show it.
                paint();
            }
        }
    }

    private void broke() {
        shut();
        screen.post(() -> {
            if (watcher != null) {
                watcher.broken();
            }
        });
    }

    private void shut() {
        if (book != 0) {
            Core.close(book);
            book = 0;
        }
        working = false;
        if (file != null) {
            try {
                file.close();
            } catch (Exception e) {
                // Nothing to do about a file that does not close.
            }
            file = null;
        }
    }

    /** Close the book and end the worker. */
    @Override
    public void quit() {
        watcher = null;
        work.post(() -> {
            shut();
            synchronized (spare) {
                for (Bitmap bitmap : spare) {
                    bitmap.recycle();
                }
                spare.clear();
            }
            thread.quitSafely();
        });
    }

    private Bitmap take(int w, int h) {
        synchronized (spare) {
            while (!spare.isEmpty()) {
                Bitmap bitmap = spare.poll();
                if (bitmap.getWidth() == w && bitmap.getHeight() == h && !bitmap.isRecycled()) {
                    return bitmap;
                }
                bitmap.recycle();
            }
        }
        return Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
    }

    /** A page that is no longer shown: it can be painted on again. */
    @Override
    public void give(Bitmap page) {
        if (page == null || page.isRecycled()) {
            return;
        }
        synchronized (spare) {
            // One is enough: with the page on the screen that is two, and a third is never needed at once.
            if (spare.isEmpty()) {
                spare.add(page);
            } else {
                page.recycle();
            }
        }
    }
}
