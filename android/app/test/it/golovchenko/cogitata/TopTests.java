package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

import java.util.Arrays;

/** What is at the top of the screen while a book is read, and how much of it the page has. */
final class TopTests {
    private TopTests() {}

    static void all() {
        check("R36 Android's bar stays, and the page begins under it and under the camera", () -> {
            same("63 false false", of(Top.STATUS, 0, 63, true));
            same("96 false false", of(Top.STATUS, 96, 63, true));
            // (A choice that there is not is this one.)
            same("96 false false", of(9, 96, 63, true));
        });
        check("R36 the time and the page stand at the top where they have room, else at the foot", () -> {
            same("96 true true", of(Top.INFO, 96, 63, true));
            same("40 true true", of(Top.INFO, 0, 63, true));
            same("96 false true", of(Top.INFO, 96, 63, false));
        });
        check("R36 nothing at the top, or the page over the whole screen", () -> {
            same("96 false true", of(Top.EMPTY, 96, 63, true));
            same("0 false true", of(Top.EMPTY, 0, 63, true));
            same("0 false true", of(Top.WHOLE, 96, 63, true));
        });
        check("R36 the line stands on both sides of a camera in the middle, and beside one in a corner", () -> {
            same("[20.0, 980.0]", at(0, 0));
            same("[20.0, 980.0]", at(460, 540));
            same("[110.0, 980.0]", at(20, 100));
            same("[20.0, 890.0]", at(900, 980));
            // A wide notch leaves no room.
            same("null", at(250, 750));
        });
    }

    private static String of(int chosen, int camera, int bar, boolean fits) {
        Top top = Top.of(chosen, camera, bar, fits, 40);
        return top.kept + " " + top.line + " " + top.clock;
    }

    /** Parts 300 and 250 wide on a screen of 1000, 20 from its sides. */
    private static String at(float left, float right) {
        return Arrays.toString(Top.place(300, 250, 20, 980, left, right, 10));
    }
}
