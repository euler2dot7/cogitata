package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

/** What the core says of where the reader is, as the screens read it; and which files are books. */
final class StateTests {
    private StateTests() {}

    /** A record with each field where the core puts it. */
    static String record(String label, int flags, String selection) {
        String[] f = new String[Wire.Field.COUNT];
        java.util.Arrays.fill(f, "");
        f[Wire.Field.LABEL] = label;
        f[Wire.Field.SHARE] = "0.25";
        f[Wire.Field.SECTION] = "Part One";
        f[Wire.Field.FLAGS] = Integer.toString(flags);
        f[Wire.Field.PLACE] = "3 14 0 159";
        f[Wire.Field.NOTICE] = "Told once";
        f[Wire.Field.COLOURS] = "4294967295 4278190080 4287137928 4279918516 4289775848";
        f[Wire.Field.TITLE] = "A Book";
        f[Wire.Field.AUTHOR] = "Ann Author";
        f[Wire.Field.PAGES] = "340";
        f[Wire.Field.FIRST_PAGE] = "11";
        f[Wire.Field.LEFT] = "7";
        f[Wire.Field.SELECTION] = selection;
        f[Wire.Field.STEP] = "0";
        return String.join(Wire.FIELD, f);
    }

    static void all() {
        check("R6 D18 where the reader is, read from the record of the core", () -> {
            State state = new State(record("12 / 340", Wire.Flag.BOOKMARKED | Wire.Flag.HAS_CONTENTS, ""));
            same("12 / 340", state.label);
            same(0.25f, state.share);
            same("Part One|3 14 0 159|Told once|A Book|Ann Author",
                    state.section + "|" + state.place + "|" + state.notice + "|" + state.title + "|" + state.author);
            same("340 11 7", state.pages + " " + state.firstPage + " " + state.left);
            same(0xFFFFFFFF, state.paper);
            same(0xFF000000, state.ink);
            same(true, state.bookmarked && state.hasContents);
            same(false, state.canGoBack || state.fixedPages || state.counting || state.selecting || state.twoPages
                    || state.enlarged || state.moves || state.work);
        });
        check("R10 R23 D21 fixed pages say whether they are enlarged, and whether they move under the finger", () -> {
            State whole = new State(record("3 / 12", Wire.Flag.FIXED | Wire.Flag.WORK, ""));
            same("true false false true", whole.fixedPages + " " + whole.enlarged + " " + whole.moves + " " + whole.work);
            State large = new State(record("3 / 12", Wire.Flag.FIXED | Wire.Flag.ENLARGED | Wire.Flag.MOVES, ""));
            same("true true", large.enlarged + " " + large.moves);
        });
        check("R26 scrolled text moves under the finger, and a tap moves it by the step the core gives", () -> {
            String turned = record("3 / 12", 0, "");
            same("false 0", new State(turned).moves + " " + new State(turned).step);
            String[] f = record("3 / 12", Wire.Flag.MOVES, "").split(Wire.FIELD, -1);
            f[Wire.Field.STEP] = "1830";
            State scrolled = new State(String.join(Wire.FIELD, f));
            same("true false 1830", scrolled.moves + " " + scrolled.fixedPages + " " + scrolled.step);
            f[Wire.Field.STEP] = "-5";
            same(0, new State(String.join(Wire.FIELD, f)).step);
        });
        check("R21 the ends of a selection, for its handles; none without one", () -> {
            State chosen = new State(record("1 / 2", Wire.Flag.SELECTING, "10 20 -1 -1"));
            same("true 10 20 -1 -1",
                    chosen.selecting + " " + chosen.fromX + " " + chosen.fromY + " " + chosen.toX + " " + chosen.toY);
            State none = new State(record("1 / 2", 0, ""));
            same("-1 -1", none.fromX + " " + none.toY);
        });
        check("N6 a record that is short or not numbers is read without a fault", () -> {
            State empty = new State("");
            same("|0|0", empty.label + "|" + empty.pages + "|" + empty.left);
            same(0xFFFBFAF7, empty.paper);
            State odd = new State(record("x", 0, "a b").replace("340", "many").replace("0.25", "half"));
            same("0 0.0 0", odd.pages + " " + odd.share + " " + odd.fromX);
            State over = new State(record("1 / 1", 0, "") + Wire.FIELD + "one field more than is known");
            same("1 / 1", over.label);
        });
        check("R1 D18 D19 which files are books, and of which format: by the endings the core has", () -> {
            String[][] names = {
                {"a.epub", "EPUB"}, {"A.EPUB", "EPUB"}, {"b.fb2", "FB2"}, {"b.fb2.zip", "FB2"}, {"b.fbz", "FB2"},
                {"c.pdf", "PDF"}, {"d.djvu", "DjVu"}, {"d.DjV", "DjVu"},
            };
            for (String[] name : names) {
                same(true, Shelf.isBook(name[0]));
                same(name[1], Shelf.fresh("file:///" + name[0], name[0]).format());
            }
            for (String name : new String[] {"notes.txt", "pdf", "", "book.epub.part", "zip.zip", ".pdf.txt"}) {
                same(false, Shelf.isBook(name));
            }
            // A book handed over without an ending is taken for an EPUB, as the core takes it.
            same("EPUB", Shelf.fresh("content://x", "download").format());
            same(Wire.Format.ENDINGS.length, Wire.Format.OF_ENDING.length);
        });
        check("R23 a PDF and a DjVu are pages as printed; only a PDF can be read as text", () -> {
            Shelf.Book pdf = Shelf.fresh("file:///a.pdf", "a.pdf"), djvu = Shelf.fresh("file:///a.djvu", "a.djvu");
            Shelf.Book epub = Shelf.fresh("file:///a.epub", "a.epub");
            same("true true", pdf.fixed() + " " + pdf.canBeText());
            same("true false", djvu.fixed() + " " + djvu.canBeText());
            same("false false", epub.fixed() + " " + epub.canBeText());
        });
    }
}
