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
        check("R19 the time and the battery stand beside the page number", () -> {
            same("12:34   57%", StatusLine.of("12:34", 57, 100));
            same("9:05 PM   0%", StatusLine.of("9:05 PM", 0, 100));
            same("12:34   100%", StatusLine.of("12:34", 100, 100));
        });
        check("R19 the battery is in hundredths, whatever it is counted in", () -> {
            same("12:34   50%", StatusLine.of("12:34", 128, 255));
            same("12:34   33%", StatusLine.of("12:34", 1, 3));
        });
        check("R19 a device that does not say how full its battery is shows the time alone", () -> {
            same("12:34", StatusLine.of("12:34", -1, 100));
            same("12:34", StatusLine.of("12:34", 57, 0));
            same("12:34", StatusLine.of("12:34", 57, -1));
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
}
