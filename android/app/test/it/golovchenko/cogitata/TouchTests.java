package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

/** What a tap means, where the tools are put, how the light and the size answer the hand, and the line under the page. */
final class TouchTests {
    private static final int RIGHT = 0, BOTH = 1, LEFT = 2;

    private TouchTests() {}

    static void all() {
        zones();
        tools();
        look();
        stretch();
        check("R19 how full the battery is stands beside the time, in hundredths, whatever it is counted in", () -> {
            same("57 0 100", StatusLine.charge(57, 100) + " " + StatusLine.charge(0, 100) + " " + StatusLine.charge(100, 100));
            same("50 33", StatusLine.charge(128, 255) + " " + StatusLine.charge(1, 3));
            // (Never more than full, whatever a device says.)
            same(100, StatusLine.charge(300, 200));
        });
        check("R19 a device that does not say how full its battery is shows the time alone", () -> {
            same("-1 -1 -1", StatusLine.charge(-1, 100) + " " + StatusLine.charge(57, 0) + " " + StatusLine.charge(57, -1));
        });
        check("R2 D54 a stroke that begins in the system's strip at the top or the bottom of the screen is the system's", () -> {
            // A screen 2400 high; the bar is called down from the first 90 rows, the app left from the last 60.
            same("true true false", Zones.systems(0f, 2400, 90, 60) + " " + Zones.systems(89f, 2400, 90, 60) + " "
                    + Zones.systems(90f, 2400, 90, 60));
            same("false true true", Zones.systems(2339f, 2400, 90, 60) + " " + Zones.systems(2340f, 2400, 90, 60) + " "
                    + Zones.systems(2399f, 2400, 90, 60));
            // A system that keeps no strip has none.
            same("false false", Zones.systems(0f, 2400, 0, 0) + " " + Zones.systems(2399f, 2400, 0, 0));
        });
        check("R6 the slider leads from the first page to the last", () -> {
            State state = pages(340);
            same("1 340", state.pageAt(0f) + " " + state.pageAt(1f));
            same(171, state.pageAt(0.5f));
        });
        check("R6 a book of one page has no other for the slider", () -> {
            State state = pages(1);
            same("1 1 1", state.pageAt(0f) + " " + state.pageAt(0.5f) + " " + state.pageAt(1f));
        });
    }

    private static void zones() {
        check("R2 a tap at the right turns forward, at the left back, in the middle it calls the bars", () -> {
            same("BACK BARS FORWARD", three(1000, RIGHT));
            same("BACK BARS FORWARD", three(1, RIGHT));
        });
        check("R24 for one hand both sides turn forward; for the left hand the left one does", () -> {
            same("FORWARD BARS FORWARD", three(1000, BOTH));
            same("FORWARD BARS BACK", three(1000, LEFT));
        });
        check("R2 R24 each side has three tenths of the width, and the middle has its edges", () -> {
            for (int taps : new int[] {RIGHT, BOTH, LEFT}) {
                same(true, at(299.9f, 1000, taps) != Zones.Tap.BARS);
                same(Zones.Tap.BARS, at(300.1f, 1000, taps));
                same(Zones.Tap.BARS, at(699.9f, 1000, taps));
                same(true, at(700.1f, 1000, taps) != Zones.Tap.BARS);
            }
        });
        check("R10 R24 on enlarged pages a tap anywhere calls the bars", () -> {
            for (int taps : new int[] {RIGHT, BOTH, LEFT}) {
                for (float x : new float[] {0f, 100f, 500f, 900f, 1000f}) {
                    same(Zones.Tap.BARS, Zones.at(x, 1000, taps, true));
                }
            }
        });
        check("R2 a tap beside the page counts for the side it is on", () -> {
            same(Zones.Tap.BACK, at(-5f, 1000, RIGHT));
            same(Zones.Tap.FORWARD, at(1200f, 1000, RIGHT));
            same(Zones.Tap.FORWARD, at(-5f, 1000, LEFT));
        });
        check("N6 a page without a width yet is tapped without a fault", () -> {
            same(Zones.Tap.BARS, at(0f, 0, RIGHT));
            same(Zones.Tap.BACK, at(-1f, 0, RIGHT));
            same(Zones.Tap.FORWARD, at(1f, 0, RIGHT));
            same(Zones.Tap.BARS, at(Float.NaN, 1000, RIGHT));
        });
    }

    private static void tools() {
        // At a density of 1 a selection has tools 104 high, a highlight 52; a line of text is taken for 44.
        check("R21 the tools for a selection are under its last line", () -> {
            State state = selection("10 300 200 400");
            same(444, ToolsPlace.top(350f, true, state, 2000, 1f));
        });
        check("R21 without room under the words the tools are over their first line", () -> {
            State state = selection("10 1500 200 1900");
            same(1500 - 44 - 104 - 12, ToolsPlace.top(1800f, true, state, 2000, 1f));
        });
        check("R21 a selection that fills the screen has its tools at the foot", () -> {
            State state = selection("10 60 200 1950");
            same(2000 - 104 - 72, ToolsPlace.top(1000f, true, state, 2000, 1f));
        });
        check("R21 the room under the words ends 56 points above the foot", () -> {
            // 44 under the words and 104 high: 1796 is the first that does not fit into 2000 - 56.
            same(1839, ToolsPlace.top(0f, true, selection("10 1700 200 1795"), 2000, 1f));
            same(1700 - 44 - 104 - 12, ToolsPlace.top(0f, true, selection("10 1700 200 1796"), 2000, 1f));
        });
        check("R21 an end of the selection that is not in view is taken to be at the finger", () -> {
            same(700 + 44, ToolsPlace.top(700f, true, selection("10 300 -1 -1"), 2000, 1f));
            same(1900 - 44 - 104 - 12, ToolsPlace.top(1900f, true, selection("-1 -1 10 1950"), 2000, 1f));
        });
        check("R14 the tools for a highlight are at the finger, whatever is selected", () -> {
            same(744, ToolsPlace.top(700f, false, selection("10 100 200 200"), 2000, 1f));
            same(1900 - 44 - 52 - 12, ToolsPlace.top(1900f, false, null, 2000, 1f));
        });
        check("R12 R21 the tools keep their distance in points on a screen with more pixels", () -> {
            same(400 + 132, ToolsPlace.top(350f, true, selection("10 300 200 400"), 6000, 3f));
        });
        check("N6 tools are placed without a fault before the book has said anything", () -> {
            same(144, ToolsPlace.top(100f, true, null, 2000, 1f));
            same(144, ToolsPlace.top(100f, true, new State(""), 2000, 1f));
        });
    }

    private static void look() {
        check("R20 the first stroke along the edge begins at the middle; the next goes on from there", () -> {
            Shelf.Look look = new Shelf.Look();
            look.brighter(0.25f);
            same(0.75f, look.brightness);
            look.brighter(-0.5f);
            same(0.25f, look.brightness);
        });
        check("R20 the screen is never brighter than it can be, and never quite dark", () -> {
            Shelf.Look look = new Shelf.Look();
            look.brighter(3f);
            same(1f, look.brightness);
            look.brighter(-3f);
            same(0.01f, look.brightness);
        });
        check("R7 two fingers change the size in whole points, from 10 to 40", () -> {
            Shelf.Look look = new Shelf.Look();
            same("true 27.0", look.pinched(1.5f) + " " + look.size);
            same("true 40.0", look.pinched(9f) + " " + look.size);
            same("false 40.0", look.pinched(2f) + " " + look.size);
            same("true 10.0", look.pinched(0f) + " " + look.size);
        });
        check("R7 two fingers that hardly moved leave the size as it was", () -> {
            Shelf.Look look = new Shelf.Look();
            same("false 18.0", look.pinched(1.01f) + " " + look.size);
        });
    }

    private static Zones.Tap at(float x, int width, int taps) {
        return Zones.at(x, width, taps, false);
    }

    /** What a tap at the left edge, in the middle and at the right edge means. */
    private static String three(int width, int taps) {
        return at(0f, width, taps) + " " + at(width / 2f, width, taps) + " " + at(width, width, taps);
    }

    private static State selection(String ends) {
        return new State(StateTests.record("1 / 2", Wire.Flag.SELECTING, ends));
    }

    private static State pages(int count) {
        return new State(StateTests.record("1", 0, "").replace("340", Integer.toString(count)));
    }

    /** Two fingers on fixed pages: how long the picture in hand is shown stretched. */
    private static void stretch() {
        check("R10 two fingers stretch the picture in hand, and it stays so until the core has painted the pages", () -> {
            Stretch stretch = new Stretch();
            same(false, stretch.on());
            stretch.hold();
            stretch.to(1.5f, 300f, 700f);
            same("1.5 300.0 700.0", stretch.by() + " " + stretch.x() + " " + stretch.y());
            // A picture that comes while the fingers are down (a page drawn beside the
            // reading) is shown stretched like the one before it.
            stretch.shown();
            same(true, stretch.on());
            same(true, stretch.let());
            // So is one that comes before the core has answered.
            stretch.shown();
            same(1.5f, stretch.by());
        });
        check("R10 the pages the core painted at the new size are not stretched again (they once were, until the next touch)", () -> {
            Stretch stretch = new Stretch();
            stretch.hold();
            stretch.to(1.5f, 300f, 700f);
            stretch.let();
            // The answer: the picture of the larger pages, and the word that it is that.
            stretch.shown();
            stretch.answered();
            same(false, stretch.on());
            same(1f, stretch.by());
        });
        check("R10 pages that can be no smaller are shown as they were once the core has said so (they once stayed small until they were moved)", () -> {
            Stretch stretch = new Stretch();
            stretch.hold();
            stretch.to(0.6f, 300f, 700f);
            same(true, stretch.let());
            // No picture comes: nothing changed. The answer alone ends it.
            stretch.answered();
            same(false, stretch.on());
        });
        check("R10 two fingers that hardly moved ask for nothing, and the picture is as it was", () -> {
            Stretch stretch = new Stretch();
            stretch.hold();
            stretch.to(1.03f, 10f, 10f);
            same(false, stretch.let());
            same(false, stretch.on());
        });
        check("R10 the picture is stretched within bounds, and by fingers only", () -> {
            Stretch stretch = new Stretch();
            // (Nothing is held: a factor from elsewhere stretches nothing.)
            stretch.to(2f, 0f, 0f);
            same(false, stretch.on());
            stretch.hold();
            stretch.to(100f, 0f, 0f);
            same(Stretch.MOST, stretch.by());
            stretch.to(0.01f, 0f, 0f);
            same(Stretch.LEAST, stretch.by());
            stretch.to(Float.NaN, 0f, 0f);
            same(Stretch.LEAST, stretch.by());
        });
        check("R10 fingers put down again before the core has answered keep the picture stretched when it does", () -> {
            Stretch stretch = new Stretch();
            stretch.hold();
            stretch.to(1.5f, 0f, 0f);
            stretch.let();
            stretch.hold();
            stretch.to(1.2f, 0f, 0f);
            stretch.answered();
            same(1.2f, stretch.by());
            same(true, stretch.let());
            stretch.answered();
            same(false, stretch.on());
        });
    }
}
