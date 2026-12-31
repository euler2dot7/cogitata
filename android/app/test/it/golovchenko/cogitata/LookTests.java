package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

/** The look of the page: how it is kept, and how the core is told of it. */
final class LookTests {
    private LookTests() {}

    static void all() {
        check("R7 R25 R31 the look at first, on a tablet", () -> same(
                "-1 18.0 3 4 0 0 true true false false false 0 0 false false 0 -1.0",
                words(new Fakes.Room().shelf().look())));
        check("R31 the look at first on a phone: smaller text, and fixed pages as wide as the screen on a strip", () -> {
            Fakes.Room room = new Fakes.Room();
            room.small = true;
            same("-1 17.0 3 4 0 0 true true true false true 0 0 false false 0 -1.0", words(room.shelf().look()));
            same(words(room.shelf().look()), words(room.shelf().freshLook()));
            // What the reader has chosen is not made a phone's: only what was never chosen is.
            Shelf.Look chosen = room.shelf().look();
            chosen.size = 20f;
            chosen.fitWidth = false;
            chosen.scrollPages = false;
            room.shelf().keep(chosen);
            same("-1 20.0 3 4 0 0 true true false false false 0 0 false false 0 -1.0", words(room.shelf().look()));
        });
        check("R7 R25 the look is there after the app is started again", () -> {
            Fakes.Room room = new Fakes.Room();
            room.shelf().keep(other());
            same("3 21.5 7 1 2 2 false false true true true 2 2 true true 3 0.37", words(room.shelf().look()));
        });
        check("R31 the look can be put back to what it was at first", () -> {
            Fakes.Room room = new Fakes.Room();
            Shelf.Look look = other();
            room.shelf().keep(look);
            look.set(room.shelf().freshLook());
            room.shelf().keep(look);
            same(words(new Shelf.Look()), words(look));
            same(words(new Shelf.Look()), words(room.shelf().look()));
            // ... and every choice is taken by it: none is left as it was.
            Shelf.Look taken = new Shelf.Look();
            taken.set(other());
            same(words(other()), words(taken));
        });
        check("R7 R25 a look that an earlier version kept as numbers and yes or no is read", () -> {
            Fakes.Room room = new Fakes.Room();
            Object[] old = {"theme", 3, "size", 21.5f, "spacing", 2, "margins", 0, "typeface", 2, "ragged", true,
                    "hyphens", false, "trim", false, "fitWidth", true, "taps", 2, "locked", true, "brightness", 0.37f};
            for (int i = 0; i < old.length; i += 2) {
                room.kept.values.put((String) old[i], old[i + 1]);
            }
            // (That version knew nothing of scrolling, of columns, or of the keys of the volume:
            // pages are turned, as it turned them, the text has as many columns as are
            // comfortable, and the keys are the volume's until the reader says otherwise. Its three line spacings
            // and margins are the steps that are the same, and its uneven edge stays uneven.)
            same("3 21.5 4 2 2 2 false false true false false 0 2 true false 0 0.37", words(room.shelf().look()));
            // Kept anew it is text, and says the same.
            room.shelf().keep(room.shelf().look());
            same("3", room.kept.values.get("theme"));
            same("3 21.5 4 2 2 2 false false true false false 0 2 true false 0 0.37", words(room.shelf().look()));
        });
        check("R31 three line spacings and three margins of an earlier version are the same on the page", () -> {
            // The core has 1.4, 1.5, 1.6 as its steps 2, 3, 4 and 14, 24, 40 points as its steps 2, 4, 6.
            for (int old = 0; old < 3; old++) {
                Fakes.Room room = new Fakes.Room();
                room.kept.values.put("spacing", String.valueOf(old));
                room.kept.values.put("margins", String.valueOf(old));
                Shelf.Look look = room.shelf().look();
                same((2 + old) + " " + (2 + 2 * old), look.spacing + " " + look.margins);
                // Kept anew, they are steps, and the old names are gone: they are not carried over twice.
                room.shelf().keep(look);
                same("null null", room.kept.values.get("spacing") + " " + room.kept.values.get("margins"));
                same((2 + old) + " " + (2 + 2 * old), room.shelf().look().spacing + " " + room.shelf().look().margins);
            }
            // A step that there is not is the nearest that there is; one that cannot be read is as at first.
            Fakes.Room room = new Fakes.Room();
            room.kept.values.put("lineStep", "40");
            room.kept.values.put("marginStep", "-2");
            same((Wire.Choices.SPACINGS - 1) + " 0", room.shelf().look().spacing + " " + room.shelf().look().margins);
            room.kept.values.put("lineStep", "wide");
            room.kept.values.put("spacing", "9");
            same(3, room.shelf().look().spacing);
        });
        check("R31 an uneven edge of an earlier version stays uneven; a straight one is as suits the book", () -> {
            Fakes.Room room = new Fakes.Room();
            room.kept.values.put("ragged", "true");
            same(2, room.shelf().look().align);
            room.kept.values.put("ragged", "false");
            same(0, room.shelf().look().align);
            room.kept.values.put("align", "1");
            same(1, room.shelf().look().align);
            room.kept.values.put("align", "8");
            same(2, room.shelf().look().align);
        });
        check("R31 scrolling was one choice for text and for fixed pages; it is carried over to both", () -> {
            Fakes.Room room = new Fakes.Room();
            room.small = true;
            room.kept.values.put("scroll", "false");
            // (On a phone fixed pages are scrolled at first: not for a reader who had them turned.)
            same("false false", room.shelf().look().scroll + " " + room.shelf().look().scrollPages);
            room.kept.values.put("scroll", "true");
            same("true true", room.shelf().look().scroll + " " + room.shelf().look().scrollPages);
            room.kept.values.put("scrollPages", "false");
            same("true false", room.shelf().look().scroll + " " + room.shelf().look().scrollPages);
        });
        check("R7 R25 what cannot be read of a look is as at first, the rest is as chosen", () -> {
            Fakes.Room room = new Fakes.Room();
            room.shelf().keep(other());
            room.kept.values.put("theme", "dark");
            room.kept.values.put("size", "");
            room.kept.values.put("hyphens", "perhaps");
            room.kept.values.put("align", "left");
            room.kept.values.put("volume", 1);
            same("-1 18.0 7 1 2 0 true false true true true 2 2 true false 3 0.37", words(room.shelf().look()));
        });
        check("R29 R23 a number of columns, or a side for taps, that there is not is the nearest that there is", () -> {
            Fakes.Room room = new Fakes.Room();
            room.shelf().keep(other());
            room.kept.values.put("columns", "7");
            room.kept.values.put("taps", "7");
            same("2 2", room.shelf().look().columns + " " + room.shelf().look().taps);
            room.kept.values.put("columns", "-3");
            room.kept.values.put("taps", "-3");
            same("0 0", room.shelf().look().columns + " " + room.shelf().look().taps);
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
            String[] n = new Shelf.Look().line(1080, 2400, 2.625f, 1f, false, false, new int[4], true).split(" ");
            same(Wire.Line.COUNT, n.length);
            same("1080 2400 2.625", n[Wire.Line.WIDTH] + " " + n[Wire.Line.HEIGHT] + " " + n[Wire.Line.DENSITY]);
            same("0 18 3 4 0", n[Wire.Line.THEME] + " " + n[Wire.Line.SIZE] + " " + n[Wire.Line.SPACING] + " "
                    + n[Wire.Line.MARGINS] + " " + n[Wire.Line.TYPEFACE]);
            same("0 1 1 0", n[Wire.Line.ALIGN] + " " + n[Wire.Line.HYPHENS] + " " + n[Wire.Line.TRIM] + " "
                    + n[Wire.Line.FIT_WIDTH]);
        });
        check("R7 R23 R25 D18 the line for the core has every choice in its place", () -> {
            String[] n = other().line(1080, 2400, 3f, 2f, false, false, new int[] {11, 12, 13, 14}, true).split(" ");
            same(Wire.Line.COUNT, n.length);
            same("3 3 43 7 1 2", n[Wire.Line.DENSITY] + " " + n[Wire.Line.THEME] + " " + n[Wire.Line.SIZE] + " "
                    + n[Wire.Line.SPACING] + " " + n[Wire.Line.MARGINS] + " " + n[Wire.Line.TYPEFACE]);
            same("11 12 13 14", n[Wire.Line.LEFT] + " " + n[Wire.Line.TOP] + " " + n[Wire.Line.RIGHT] + " "
                    + n[Wire.Line.BOTTOM]);
            same("2 0 0 1", n[Wire.Line.ALIGN] + " " + n[Wire.Line.HYPHENS] + " " + n[Wire.Line.TRIM] + " "
                    + n[Wire.Line.FIT_WIDTH]);
        });
        check("R26 R28 R31 D18 the core is told of scrolling by what the book is: text, or fixed pages", () -> {
            Shelf.Look look = new Shelf.Look();
            same("0 0", scroll(look, false) + " " + scroll(look, true));
            look.scroll = true;
            same("1 0", scroll(look, false) + " " + scroll(look, true));
            look.scroll = false;
            look.scrollPages = true;
            same("0 1", scroll(look, false) + " " + scroll(look, true));
        });
        check("R29 text is set in as many columns as are comfortable at first; the reader's choice is told", () -> {
            same("0", new Shelf.Look().line(1, 1, 1f, 1f, false, false, new int[4], true).split(" ")[Wire.Line.COLUMNS]);
            same("2", other().line(1, 1, 1f, 1f, false, false, new int[4], true).split(" ")[Wire.Line.COLUMNS]);
        });
        check("R7 the line for the core has the dark theme by night", () -> same("2",
                new Shelf.Look().line(1, 1, 1f, 1f, true, false, new int[4], true).split(" ")[Wire.Line.THEME]));
        check("R7 a size that is no whole number keeps its part", () -> {
            Shelf.Look look = new Shelf.Look();
            look.size = 17.5f;
            same("17.5", look.line(1, 1, 1f, 1f, false, false, new int[4], true).split(" ")[Wire.Line.SIZE]);
        });
        check("R7 two fingers make the text no smaller and no larger than the core sets it", () -> {
            Shelf.Look look = new Shelf.Look();
            same(true, look.pinched(0.1f));
            same((float) Wire.Choices.SMALLEST, look.size);
            same(false, look.pinched(0.5f));
            same(true, look.pinched(100f));
            same((float) Wire.Choices.LARGEST, look.size);
        });
        check("R25 font files of the reader's own are chosen when there are none, and each time their own is taken anew", () -> {
            Shelf.Look look = new Shelf.Look();
            same("false 1", look.take(1, false) + " " + look.typeface);
            // None yet: they are chosen. Some there: they are used ...
            same("true 2", look.take(2, false) + " " + look.typeface);
            look.typeface = 0;
            same("false 2", look.take(2, true) + " " + look.typeface);
            // ... and taken again, others are chosen.
            same("true 2", look.take(2, true) + " " + look.typeface);
            same("false 0", look.take(0, true) + " " + look.typeface);
            same("false 2", look.take(9, true) + " " + look.typeface);
        });
        check("R32 the keys of the volume turn the pages only if the reader has it so, and nothing sounds", () -> {
            Shelf.Look look = new Shelf.Look();
            same("false false", look.keysTurn(false) + " " + look.keysTurn(true));
            look.volume = true;
            same("true false", look.keysTurn(false) + " " + look.keysTurn(true));
        });
    }

    private static String scroll(Shelf.Look look, boolean pictures) {
        return look.line(1, 1, 1f, 1f, false, pictures, new int[4], true).split(" ")[Wire.Line.SCROLL];
    }

    /** A look with every choice other than at first. */
    private static Shelf.Look other() {
        Shelf.Look look = new Shelf.Look();
        look.theme = 3;
        look.size = 21.5f;
        look.spacing = 7;
        look.margins = 1;
        look.typeface = 2;
        look.align = 2;
        look.hyphens = false;
        look.trim = false;
        look.fitWidth = true;
        look.scroll = true;
        look.scrollPages = true;
        look.columns = 2;
        look.taps = 2;
        look.locked = true;
        look.volume = true;
        look.top = Top.WHOLE;
        look.brightness = 0.37f;
        return look;
    }

    private static String words(Shelf.Look look) {
        return look.theme + " " + look.size + " " + look.spacing + " " + look.margins + " " + look.typeface + " "
                + look.align + " " + look.hyphens + " " + look.trim + " " + look.fitWidth + " " + look.scroll + " "
                + look.scrollPages + " " + look.columns + " " + look.taps + " " + look.locked + " " + look.volume + " "
                + look.top + " " + look.brightness;
    }
}
