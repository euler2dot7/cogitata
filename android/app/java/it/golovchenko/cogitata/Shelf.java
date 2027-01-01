package it.golovchenko.cogitata;

import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

/**
 * What is kept between runs: the books, the place in each, the folders
 * books are taken from, and the look of the page.
 *
 * The list of books changes seldom and the places in them often, so
 * they are kept apart: turning pages rewrites only a few short lines.
 *
 * It knows nothing of Android, so that its rules can be tested without
 * a device: it keeps through {@link Store} and looks through {@link Folders}.
 */
final class Shelf implements Library {
    /** A book that is known: read before, or found in a folder. */
    static final class Book {
        /** What its marks and its picture are kept under. */
        String id = "";
        /** Where it is: a link from the system's file chooser, or a file. */
        String uri = "";
        /** The name of its file, which says its format. */
        String name = "";
        String title = "";
        String author = "";
        /** A PDF is read as text laid out anew, not as its pages. */
        boolean asText;
        /** The place in the text where the reader stopped. */
        String place = "";
        /** How far into it that is, 0 to 1. */
        float share;
        /** When it was opened last, in milliseconds; 0 if never. */
        long opened;

        /** What its format is called. Which it is, the core's table says by the ending of the name. */
        String format() {
            return Wire.Format.NAMES[kind(name)];
        }

        /** Its pages are pictures, shown as printed (a PDF, a scan). */
        boolean fixed() {
            return Wire.Format.FIXED[kind(name)];
        }

        /** It can be read as text laid out anew, instead of as its pages. */
        boolean canBeText() {
            return Wire.Format.AS_TEXT[kind(name)];
        }

        /** What it is called in a list: its title, or the name of its file. */
        String shown() {
            return title.isEmpty() ? name : title;
        }
    }

    /** How the page looks and answers: the reader's choices. */
    static final class Look {
        /** -1: light by day and dark by night, as the system is; 0 light, 1 sepia, 2 dark, 3 black. */
        int theme = -1;
        /** Text size in points of the screen (dp), before the system's own scale. */
        float size = 18f;
        /** Which of the line spacings the core has, from 0 for the closest: a step of a slider. */
        int spacing = 3;
        /** Which of the margins, from 0 for the narrowest. */
        int margins = 4;
        /** 0 with serifs, 1 without, 2 the reader's own font files. */
        int typeface;
        /**
         * How lines end at the right: 0 at one edge where the words of the book can be broken and
         * as they fall where they cannot, 1 always at one edge, 2 always as they fall.
         */
        int align;
        boolean hyphens = true;
        /** Fixed pages are shown without their empty margins. */
        boolean trim = true;
        /** A fixed page is as wide as the screen, and moved up and down. */
        boolean fitWidth;
        /** The text of a book is one strip that moves under the finger; else its pages are turned. */
        boolean scroll = true;
        /** Fixed pages lie one after another on a strip that moves under the finger; else they are turned. */
        boolean scrollPages = true;
        /**
         * The same two for a tablet on its side. Two pages lie side by side there, like an
         * open book, and are turned - unless the reader has them scrolled there too.
         */
        boolean scrollWide, scrollPagesWide;
        /** The view is a tablet's on its side now. (Not a choice, and not kept: it is how the device is held.) */
        boolean wide;
        /** The columns of text side by side: 0 as many as are comfortable, 1 one, 2 two wherever they fit. */
        int columns;
        /** Which sides turn forward: 0 the right one, 1 both, 2 the left one. */
        int taps;
        /** The picture stays as it is when the phone is turned. */
        boolean locked;
        /** The keys of the volume turn the pages, unless the reader has them left alone. */
        boolean volume = true;
        /** How fast what is thrown goes on: 0 slowly, 1 as at first, 2 fast ({@link #thrown}). */
        int speed = 1;
        /** What is at the top of the screen while a book is read: one of {@link Top}'s. */
        int top = Top.INFO;
        /** How bright the screen is, 0.01 to 1; less than 0: as the system has it. */
        float brightness = -1f;

        /**
         * The look before the reader has chosen anything. What is read is scrolled, but on a
         * tablet on its side. On a `small` screen - a phone's - the text is a little smaller,
         * so that a line has its words, and a fixed page is as wide as the screen: whole, it
         * could not be read.
         */
        static Look fresh(boolean small) {
            Look look = new Look();
            if (small) {
                look.size = 17f;
                look.fitWidth = true;
            }
            return look;
        }

        /**
         * The share of the finger's speed at which what it has thrown goes on. At the
         * finger's own - the fast one, and the only one at first - the lines went by faster
         * than the eye follows them, and further than was meant: three quarters is the usual.
         */
        float thrown() {
            return speed <= 0 ? 0.5f : speed == 1 ? 0.75f : 1f;
        }

        /** The view has this size: so the device is held. */
        void held(int width, int height, float density) {
            wide = width > height && height / density >= Wire.Choices.WIDE_FROM;
        }

        /** Take every choice of another look. */
        void set(Look other) {
            theme = other.theme;
            size = other.size;
            spacing = other.spacing;
            margins = other.margins;
            typeface = other.typeface;
            align = other.align;
            hyphens = other.hyphens;
            trim = other.trim;
            fitWidth = other.fitWidth;
            scroll = other.scroll;
            scrollPages = other.scrollPages;
            scrollWide = other.scrollWide;
            scrollPagesWide = other.scrollPagesWide;
            columns = other.columns;
            taps = other.taps;
            locked = other.locked;
            volume = other.volume;
            speed = other.speed;
            top = other.top;
            brightness = other.brightness;
        }

        /**
         * The reader chooses how many columns the text stands in. Columns are of pages that are
         * turned: scrolled text is one strip, so the choice ends the scrolling. (Else the
         * reader would choose two and see one, and not know why.)
         */
        void choose(int chosen) {
            columns = Math.max(0, Math.min(2, chosen));
            scroll(false, false);
        }

        /** The choice of columns that is in force, or -1 while the text is scrolled: then none is. */
        int columnsInForce() {
            return scrolled(false) ? -1 : columns;
        }

        /**
         * The reader takes a typeface: 0 with serifs, 1 without, 2 their own. Returns whether font
         * files of their own are to be chosen now: each time their own is taken anew - that is
         * how others are chosen - and when there are no `files` yet.
         */
        boolean take(int which, boolean files) {
            boolean choose = which == 2 && (typeface == 2 || !files);
            typeface = Math.max(0, Math.min(2, which));
            return choose;
        }

        /**
         * Whether what is read moves as one strip, as the device is held now: `pictures` says
         * that its pages are fixed ones.
         */
        boolean scrolled(boolean pictures) {
            if (wide) {
                return pictures ? scrollPagesWide : scrollWide;
            }
            return pictures ? scrollPages : scroll;
        }

        /** The reader has what is read scrolled, or turned: as the device is held now, and from now on so held. */
        void scroll(boolean pictures, boolean on) {
            if (wide && pictures) {
                scrollPagesWide = on;
            } else if (wide) {
                scrollWide = on;
            } else if (pictures) {
                scrollPages = on;
            } else {
                scroll = on;
            }
        }

        /**
         * Whether a key of the volume turns the page now. While something is `sounding` - music,
         * a book read aloud by another app - the keys are the volume's, as everywhere else.
         */
        boolean keysTurn(boolean sounding) {
            return volume && !sounding;
        }

        /** The theme in force: the one chosen, or the system's day or `night`. */
        int theme(boolean night) {
            if (theme >= 0) {
                return theme;
            }
            return night ? 2 : 0;
        }

        /** Make the screen so much brighter (less than 0 is darker), never quite dark. */
        void brighter(float by) {
            // From what the system has it at, the first time: about the middle.
            float now = brightness < 0 ? 0.5f : brightness;
            brightness = Math.max(0.01f, Math.min(1f, now + by));
        }

        /** Make the text larger or smaller by a factor, in whole points. Returns whether it is another size now. */
        boolean pinched(float factor) {
            float now = Math.max(Wire.Choices.SMALLEST, Math.min(Wire.Choices.LARGEST, Math.round(size * factor)));
            boolean other = now != size;
            size = now;
            return other;
        }

        /**
         * The line the core takes: the size of the view, the look, what the screen keeps.
         * `density`, `scale` and `night` are the system's: pixels to a point, how much larger
         * the reader wants all text, and whether it is dark now. `pictures`: the pages of the
         * book are fixed ones. `foot`: the line with the page number stands under the page.
         */
        String line(int width, int height, float density, float scale, boolean night, boolean pictures,
                int[] insets, boolean foot) {
            // Each number where the core looks for it.
            held(width, height, density);
            float[] n = new float[Wire.Line.COUNT];
            n[Wire.Line.WIDTH] = width;
            n[Wire.Line.HEIGHT] = height;
            n[Wire.Line.DENSITY] = density;
            n[Wire.Line.THEME] = theme(night);
            n[Wire.Line.SIZE] = size * scale;
            n[Wire.Line.SPACING] = spacing;
            n[Wire.Line.MARGINS] = margins;
            n[Wire.Line.TYPEFACE] = typeface;
            n[Wire.Line.LEFT] = insets[0];
            n[Wire.Line.TOP] = insets[1];
            n[Wire.Line.RIGHT] = insets[2];
            n[Wire.Line.BOTTOM] = insets[3];
            n[Wire.Line.ALIGN] = align;
            n[Wire.Line.HYPHENS] = hyphens ? 1 : 0;
            n[Wire.Line.TRIM] = trim ? 1 : 0;
            n[Wire.Line.FIT_WIDTH] = fitWidth ? 1 : 0;
            n[Wire.Line.SCROLL] = scrolled(pictures) ? 1 : 0;
            n[Wire.Line.COLUMNS] = columns;
            n[Wire.Line.FOOT] = foot ? 1 : 0;
            StringBuilder line = new StringBuilder();
            for (float number : n) {
                // Whole numbers without a point: they are sizes and choices.
                boolean whole = number == Math.rint(number) && Math.abs(number) < 1e9f;
                line.append(line.length() > 0 ? " " : "").append(whole ? Long.toString((long) number) : Float.toString(number));
            }
            return line.toString();
        }
    }

    /** No more books than this are listed: a folder of a whole disk is not a library. */
    private static final int MOST_BOOKS = 3000;
    private static final int DEEPEST_FOLDER = 6;
    private final Store kept, places;
    private final Folders folders;
    /** The folder of the app's own files. */
    private final File home;
    /** The screen is a phone's: the look at first is made for it. */
    private final boolean small;

    /** `kept`: the list of books and the look. `places`: the place in each book, by its id. */
    Shelf(Store kept, Store places, Folders folders, File home, boolean small) {
        this.small = small;
        this.kept = kept;
        this.places = places;
        this.folders = folders;
        this.home = home;
    }

    @Override
    public List<Book> books() {
        List<Book> books = new ArrayList<>();
        String all = kept.get("books", "");
        if (all.isEmpty()) {
            return books;
        }
        for (String record : all.split(Wire.RECORD, -1)) {
            String[] f = record.split(Wire.FIELD, -1);
            if (f.length < 5) {
                continue;
            }
            Book book = new Book();
            book.id = f[0];
            book.uri = f[1];
            book.name = f[2];
            book.title = f[3];
            book.author = f[4];
            book.asText = f.length > 5 && f[5].equals("1");
            String[] place = places.get(book.id, "").split(Wire.FIELD, -1);
            if (place.length == 3) {
                book.place = place[0];
                try {
                    book.share = Float.parseFloat(place[1]);
                    book.opened = Long.parseLong(place[2]);
                } catch (NumberFormatException e) {
                    // A line that cannot be read keeps what it could give.
                }
            }
            books.add(book);
        }
        return books;
    }

    @Override
    public Book byUri(String uri) {
        for (Book book : books()) {
            if (book.uri.equals(uri)) {
                return book;
            }
        }
        return null;
    }

    @Override
    public Book byId(String id) {
        for (Book book : books()) {
            if (book.id.equals(id)) {
                return book;
            }
        }
        return null;
    }

    @Override
    public void keep(Book book) {
        places.put(book.id, book.place + Wire.FIELD + book.share + Wire.FIELD + book.opened);
        List<Book> books = books();
        for (Book other : books) {
            if (other.id.equals(book.id)) {
                boolean same = other.uri.equals(book.uri) && other.title.equals(book.title)
                        && other.author.equals(book.author) && other.asText == book.asText;
                if (same) {
                    return;
                }
            }
        }
        without(books, book.id);
        books.add(book);
        write(books);
    }

    @Override
    public void remove(Book book) {
        List<Book> books = books();
        without(books, book.id);
        write(books);
        places.remove(book.id);
        Set<String> removed = links("removed");
        removed.add(book.uri);
        links("removed", removed);
        cover(book).delete();
        new File(new File(home, "books"), book.id).delete();
    }

    private void write(List<Book> books) {
        StringBuilder all = new StringBuilder();
        for (Book book : books) {
            if (all.length() > 0) {
                all.append(Wire.RECORD);
            }
            String[] fields = {book.id, book.uri, book.name, book.title, book.author, book.asText ? "1" : "0"};
            for (int i = 0; i < fields.length; i++) {
                all.append(i > 0 ? Wire.FIELD : "").append(fields[i].replaceAll("[\\u0000-\\u001f]", " "));
            }
        }
        kept.put("books", all.toString());
    }

    /** A new entry for a file not known before. */
    static Book fresh(String uri, String name) {
        Book book = new Book();
        book.uri = uri;
        book.name = name;
        book.id = Integer.toHexString(uri.hashCode()) + Integer.toHexString(name.hashCode());
        return book;
    }

    // ----- Folders of books -------------------------------------------------

    @Override
    public void addFolder(String tree) {
        Set<String> trees = links("folders");
        trees.add(tree);
        links("folders", trees);
        // What was taken out of the list by hand may come back when its folder is added again.
        kept.remove("removed");
    }

    /** A set of links, kept as records. */
    private Set<String> links(String name) {
        String all = kept.get(name, "");
        return all.isEmpty() ? new LinkedHashSet<>() : new LinkedHashSet<>(Arrays.asList(all.split(Wire.RECORD, -1)));
    }

    private void links(String name, Set<String> links) {
        StringBuilder all = new StringBuilder();
        for (String link : links) {
            all.append(all.length() > 0 ? Wire.RECORD : "").append(link);
        }
        kept.put(name, all.toString());
    }

    /** Take the book of an id out of a list. */
    private static void without(List<Book> books, String id) {
        for (java.util.Iterator<Book> each = books.iterator(); each.hasNext();) {
            if (each.next().id.equals(id)) {
                each.remove();
            }
        }
    }

    @Override
    public boolean scan() {
        Set<String> trees = links("folders");
        if (trees.isEmpty()) {
            return false;
        }
        List<Book> books = books();
        Set<String> known = links("removed");
        for (Book book : books) {
            known.add(book.uri);
        }
        int before = books.size();
        for (String tree : trees) {
            look(tree, null, 0, known, books);
        }
        if (books.size() == before) {
            return false;
        }
        write(books);
        return true;
    }

    private void look(String tree, String folder, int depth, Set<String> known, List<Book> books) {
        List<String> inside = new ArrayList<>();
        try {
            folders.list(tree, folder, (id, name, isFolder, link) -> {
                if (books.size() >= MOST_BOOKS) {
                    return false;
                }
                if (name == null || name.startsWith(".")) {
                    return true;
                }
                if (isFolder) {
                    inside.add(id);
                } else if (isBook(name) && known.add(link)) {
                    books.add(fresh(link, name));
                }
                return true;
            });
        } catch (Exception e) {
            // A folder that is gone, or may not be read any more, has no more to give. What it
            // gave before that is kept, and the folders beside it are looked through all the same.
        }
        if (depth < DEEPEST_FOLDER) {
            for (String id : inside) {
                look(tree, id, depth + 1, known, books);
            }
        }
    }

    /** Whether the name of a file ends as a book's does: the endings are the core's. */
    static boolean isBook(String name) {
        return ending(name) >= 0;
    }

    /** Which of the core's endings a name has; -1 if none. */
    private static int ending(String name) {
        String lower = name.toLowerCase();
        for (int i = 0; i < Wire.Format.ENDINGS.length; i++) {
            if (lower.endsWith(Wire.Format.ENDINGS[i])) {
                return i;
            }
        }
        return -1;
    }

    /** The format the name of a file says. What says nothing is taken for an EPUB, as the core takes it. */
    static int kind(String name) {
        int ending = ending(name);
        return ending < 0 ? Wire.Format.EPUB : Wire.Format.OF_ENDING[ending];
    }

    // ----- Files of the app's own -------------------------------------------

    @Override
    public File notes(Book book) {
        File folder = new File(home, "notes");
        folder.mkdirs();
        return new File(folder, book.id + ".tsv");
    }

    @Override
    public File cover(Book book) {
        File folder = new File(home, "covers");
        folder.mkdirs();
        return new File(folder, book.id + ".webp");
    }

    @Override
    public File fonts() {
        File folder = new File(home, "fonts");
        folder.mkdirs();
        return folder;
    }

    // ----- Small things remembered ------------------------------------------

    @Override
    public String reading() {
        return kept.get("reading", "");
    }

    @Override
    public void reading(String id) {
        kept.put("reading", id);
    }

    @Override
    public boolean byName() {
        return is("byName", false);
    }

    @Override
    public void byName(boolean sorted) {
        kept.put("byName", String.valueOf(sorted));
    }

    @Override
    public Look look() {
        Look look = freshLook();
        look.theme = whole("theme", look.theme);
        look.size = number("size", look.size);
        // Earlier versions had three line spacings and three margins: they are among the steps
        // there are now, so what the reader chose then is the same on the page.
        look.spacing = step("lineStep", "spacing", 2, 1, look.spacing, Wire.Choices.SPACINGS);
        look.margins = step("marginStep", "margins", 2, 2, look.margins, Wire.Choices.MARGINS);
        look.typeface = whole("typeface", look.typeface);
        // ... and an edge that was straight or uneven: uneven stays so, straight is as suits the book.
        look.align = has("align") ? within(whole("align", look.align), 3) : is("ragged", false) ? 2 : look.align;
        look.hyphens = is("hyphens", look.hyphens);
        look.trim = is("trim", look.trim);
        look.fitWidth = is("fitWidth", look.fitWidth);
        look.scroll = is("scroll", look.scroll);
        // ... and one choice of scrolling for text and for fixed pages: it was for both.
        look.scrollPages = is(has("scrollPages") ? "scrollPages" : "scroll", look.scrollPages);
        look.scrollWide = is("scrollWide", look.scrollWide);
        look.scrollPagesWide = is("scrollPagesWide", look.scrollPagesWide);
        look.columns = within(whole("columns", look.columns), 3);
        look.taps = within(whole("taps", look.taps), 3);
        look.locked = is("locked", look.locked);
        look.volume = is("volume", look.volume);
        look.speed = within(whole("speed", look.speed), 3);
        look.top = within(whole("top", look.top), Top.CHOICES);
        look.brightness = number("brightness", look.brightness);
        return look;
    }

    @Override
    public Look freshLook() {
        return Look.fresh(small);
    }

    @Override
    public void keep(Look look) {
        kept.put("theme", String.valueOf(look.theme));
        kept.put("size", String.valueOf(look.size));
        kept.put("lineStep", String.valueOf(look.spacing));
        kept.put("marginStep", String.valueOf(look.margins));
        kept.put("typeface", String.valueOf(look.typeface));
        kept.put("align", String.valueOf(look.align));
        kept.put("hyphens", String.valueOf(look.hyphens));
        kept.put("trim", String.valueOf(look.trim));
        kept.put("fitWidth", String.valueOf(look.fitWidth));
        kept.put("scroll", String.valueOf(look.scroll));
        kept.put("scrollPages", String.valueOf(look.scrollPages));
        kept.put("scrollWide", String.valueOf(look.scrollWide));
        kept.put("scrollPagesWide", String.valueOf(look.scrollPagesWide));
        kept.put("columns", String.valueOf(look.columns));
        kept.put("taps", String.valueOf(look.taps));
        kept.put("locked", String.valueOf(look.locked));
        kept.put("volume", String.valueOf(look.volume));
        kept.put("speed", String.valueOf(look.speed));
        kept.put("top", String.valueOf(look.top));
        kept.put("brightness", String.valueOf(look.brightness));
        // What earlier versions kept under other names is kept under the new ones now.
        kept.remove("spacing");
        kept.remove("margins");
        kept.remove("ragged");
    }

    private boolean has(String name) {
        return kept.get(name, null) != null;
    }

    /** A choice among so many, from 0: one that there is not is the nearest that there is. */
    private static int within(int choice, int count) {
        return Math.max(0, Math.min(count - 1, choice));
    }

    /**
     * A step of a slider, kept under `name`. An earlier version kept one of three choices under
     * `old`: they are the steps `first`, and each `apart` from the one before.
     */
    private int step(String name, String old, int first, int apart, int fallback, int count) {
        if (has(name)) {
            return within(whole(name, fallback), count);
        }
        int before = whole(old, -1);
        return before < 0 || before > 2 ? fallback : first + before * apart;
    }

    // A value that cannot be read is as one never kept: the look is then as at first.

    private int whole(String name, int fallback) {
        try {
            return Integer.parseInt(kept.get(name, ""));
        } catch (NumberFormatException e) {
            return fallback;
        }
    }

    private float number(String name, float fallback) {
        try {
            return Float.parseFloat(kept.get(name, ""));
        } catch (NumberFormatException e) {
            return fallback;
        }
    }

    private boolean is(String name, boolean fallback) {
        String said = kept.get(name, "");
        return said.equals("true") || !said.equals("false") && fallback;
    }
}
