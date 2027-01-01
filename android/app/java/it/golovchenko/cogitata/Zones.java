package it.golovchenko.cogitata;

/**
 * What a tap on nothing in particular means: the sides of the page turn
 * it, its middle calls the bars. Which side turns forward is the reader's
 * choice: the right one, both (for one hand), or the left one.
 */
final class Zones {
    enum Tap { BARS, FORWARD, BACK }

    /** The share of the width that each side has. */
    private static final float SIDE = 0.3f;

    private Zones() {}

    /**
     * `taps`: which sides turn forward, as {@link Shelf.Look#taps} has it. `enlarged`: fixed pages
     * are larger or smaller than the reader has them fitted; they are moved then, not turned.
     */
    static Tap at(float x, int width, int taps, boolean enlarged) {
        float side = width * SIDE;
        boolean left = x < side, right = x > width - side;
        if (enlarged || !(left || right)) {
            return Tap.BARS;
        }
        boolean forward = taps == 1 || (taps == 0 ? right : left);
        return forward ? Tap.FORWARD : Tap.BACK;
    }

    /**
     * Whether a stroke that begins so far down a screen of a height is the system's: within
     * the strips at its top and bottom where a stroke calls the system's bar down, or leaves
     * the app. Such a stroke does not move what is read - it once threw the text on while the
     * bar came down. (A tap there is still a tap.)
     */
    static boolean systems(float y, int height, int top, int bottom) {
        return y < top || y >= height - bottom;
    }
}
