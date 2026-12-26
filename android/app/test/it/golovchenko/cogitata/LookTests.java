package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

/** The look of the page: how it is kept, and how the core is told of it. */
final class LookTests {
    private LookTests() {}

    static void all() {
        check("R7 R25 the look at first", () -> same("-1 18.0 1 1 0 false true true false false 0 0 false -1.0",
                words(new Fakes.Room().shelf().look())));
        check("R7 R25 the look is there after the app is started again", () -> {
            Fakes.Room room = new Fakes.Room();
            room.shelf().keep(other());
            same("3 21.5 2 0 2 true false false true true 2 2 true 0.37", words(room.shelf().look()));
        });
        check("R7 R25 the look can be put back to what it was at first", () -> {
            Fakes.Room room = new Fakes.Room();
            room.shelf().keep(other());
            room.shelf().keep(new Shelf.Look());
            same(words(new Shelf.Look()), words(room.shelf().look()));
        });
        check("R7 R25 a look that an earlier version kept as numbers and yes or no is read", () -> {
            Fakes.Room room = new Fakes.Room();
            Object[] old = {"theme", 3, "size", 21.5f, "spacing", 2, "margins", 0, "typeface", 2, "ragged", true,
                    "hyphens", false, "trim", false, "fitWidth", true, "taps", 2, "locked", true, "brightness", 0.37f};
            for (int i = 0; i < old.length; i += 2) {
                room.kept.values.put((String) old[i], old[i + 1]);
            }
            // (That version knew nothing of scrolling, or of columns: pages are turned, as it
            // turned them, and the text has as many columns as are comfortable.)
            Shelf.Look then = other();
            then.scroll = false;
            then.columns = 0;
            same(words(then), words(room.shelf().look()));
            // Kept anew it is text, and says the same.
            room.shelf().keep(room.shelf().look());
            same("3", room.kept.values.get("theme"));
            same(words(then), words(room.shelf().look()));
        });
        check("R7 R25 what cannot be read of a look is as at first, the rest is as chosen", () -> {
            Fakes.Room room = new Fakes.Room();
            room.shelf().keep(other());
            room.kept.values.put("theme", "dark");
            room.kept.values.put("size", "");
            room.kept.values.put("hyphens", "perhaps");
            room.kept.values.put("ragged", 1);
            same("-1 18.0 2 0 2 false true false true true 2 2 true 0.37", words(room.shelf().look()));
        });
        check("R29 scrolled text has no columns: none is in force, and one that is chosen turns the pages again", () -> {
            Shelf.Look look = new Shelf.Look();
            same(0, look.columnsInForce());
            look.scroll = true;
            look.columns = 2;
            same(-1, look.columnsInForce());
            look.choose(2);
            same("false 2 2", look.scroll + " " + look.columns + " " + look.columnsInForce());
            // Scrolled again, the choice is kept for when the pages are turned.
            look.scroll = true;
            same("-1 2", look.columnsInForce() + " " + look.columns);
            look.choose(9);
            same(2, look.columns);
        });
        check("R29 a number of columns that there is not is the nearest that there is", () -> {
            Fakes.Room room = new Fakes.Room();
            room.shelf().keep(other());
            room.kept.values.put("columns", "7");
            same(2, room.shelf().look().columns);
            room.kept.values.put("columns", "-3");
            same(0, room.shelf().look().columns);
            room.kept.values.put("columns", "many");
            same(0, room.shelf().look().columns);
        });
        check("R7 the theme of the system is light by day and dark by night; a chosen one stays", () -> {
            Shelf.Look look = new Shelf.Look();
            same(0, look.theme(false));
            same(2, look.theme(true));
            for (int theme = 0; theme <= 3; theme++) {
                look.theme = theme;
                same(theme, look.theme(false));
                same(theme, look.theme(true));
            }
        });
        check("R7 R25 D18 the line for the core at first: each number where the core looks for it", () -> {
            String[] n = new Shelf.Look().line(1080, 2400, 2.625f, 1f, false, new int[4]).split(" ");
            same(Wire.Line.COUNT, n.length);
            same("1080 2400 2.625", n[Wire.Line.WIDTH] + " " + n[Wire.Line.HEIGHT] + " " + n[Wire.Line.DENSITY]);
            same("0 18 1 1 0", n[Wire.Line.THEME] + " " + n[Wire.Line.SIZE] + " " + n[Wire.Line.SPACING] + " "
                    + n[Wire.Line.MARGINS] + " " + n[Wire.Line.TYPEFACE]);
            same("0 1 1 0", n[Wire.Line.RAGGED] + " " + n[Wire.Line.HYPHENS] + " " + n[Wire.Line.TRIM] + " "
                    + n[Wire.Line.FIT_WIDTH]);
        });
        check("R7 R23 R25 D18 the line for the core has every choice in its place", () -> {
            String[] n = other().line(1080, 2400, 3f, 2f, false, new int[] {11, 12, 13, 14}).split(" ");
            same(Wire.Line.COUNT, n.length);
            same("3 3 43 2 0 2", n[Wire.Line.DENSITY] + " " + n[Wire.Line.THEME] + " " + n[Wire.Line.SIZE] + " "
                    + n[Wire.Line.SPACING] + " " + n[Wire.Line.MARGINS] + " " + n[Wire.Line.TYPEFACE]);
            same("11 12 13 14", n[Wire.Line.LEFT] + " " + n[Wire.Line.TOP] + " " + n[Wire.Line.RIGHT] + " "
                    + n[Wire.Line.BOTTOM]);
            same("1 0 0 1", n[Wire.Line.RAGGED] + " " + n[Wire.Line.HYPHENS] + " " + n[Wire.Line.TRIM] + " "
                    + n[Wire.Line.FIT_WIDTH]);
        });
        check("R26 D18 pages are turned at first; scrolling is told to the core where it looks for it", () -> {
            same("0", new Shelf.Look().line(1, 1, 1f, 1f, false, new int[4]).split(" ")[Wire.Line.SCROLL]);
            same("1", other().line(1, 1, 1f, 1f, false, new int[4]).split(" ")[Wire.Line.SCROLL]);
        });
        check("R29 text is set in as many columns as are comfortable at first; the reader's choice is told", () -> {
            same("0", new Shelf.Look().line(1, 1, 1f, 1f, false, new int[4]).split(" ")[Wire.Line.COLUMNS]);
            same("2", other().line(1, 1, 1f, 1f, false, new int[4]).split(" ")[Wire.Line.COLUMNS]);
        });
        check("R7 the line for the core has the dark theme by night", () -> same("2",
                new Shelf.Look().line(1, 1, 1f, 1f, true, new int[4]).split(" ")[Wire.Line.THEME]));
        check("R7 a size that is no whole number keeps its part", () -> {
            Shelf.Look look = new Shelf.Look();
            look.size = 17.5f;
            same("17.5", look.line(1, 1, 1f, 1f, false, new int[4]).split(" ")[Wire.Line.SIZE]);
        });
    }

    /** A look with every choice other than at first. */
    private static Shelf.Look other() {
        Shelf.Look look = new Shelf.Look();
        look.theme = 3;
        look.size = 21.5f;
        look.spacing = 2;
        look.margins = 0;
        look.typeface = 2;
        look.ragged = true;
        look.hyphens = false;
        look.trim = false;
        look.fitWidth = true;
        look.scroll = true;
        look.columns = 2;
        look.taps = 2;
        look.locked = true;
        look.brightness = 0.37f;
        return look;
    }

    private static String words(Shelf.Look look) {
        return look.theme + " " + look.size + " " + look.spacing + " " + look.margins + " " + look.typeface + " "
                + look.ragged + " " + look.hyphens + " " + look.trim + " " + look.fitWidth + " " + look.scroll + " "
                + look.columns + " " + look.taps + " " + look.locked + " " + look.brightness;
    }
}
