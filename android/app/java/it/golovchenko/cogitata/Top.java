package it.golovchenko.cogitata;

/**
 * What is at the top of the screen while a book is read, where a camera may be cut out of it:
 * the reader's choice, how much of the screen it keeps from the page, and where the line with
 * the time and the page stands. In pixels. It knows no screen; what is there it is told.
 */
final class Top {
    /** Android's own bar stays. */
    static final int STATUS = 0;
    /** The time, the battery and the page stand there, beside the camera. */
    static final int INFO = 1;
    /** Nothing: the page begins below the camera. */
    static final int EMPTY = 2;
    /** The page has the whole screen, under the camera too. */
    static final int WHOLE = 3;
    static final int CHOICES = 4;

    /** How much is kept from the page. */
    final int kept;
    /** The line of the time and the page is there; else it is at the foot of the page. */
    final boolean line;
    /** The time is said by the line: Android's bar does not say it. */
    final boolean clock;

    private Top(int kept, boolean line, boolean clock) {
        this.kept = kept;
        this.line = line;
        this.clock = clock;
    }

    /**
     * `chosen`: one of the above. `camera`: how far down the camera reaches, `bar`: how high
     * Android's bar is. `fits`: the line has room beside the camera; `high`: how high it is.
     */
    static Top of(int chosen, int camera, int bar, boolean fits, int high) {
        switch (chosen) {
            case INFO:
                // Where the camera leaves no room for the line it stays at the foot.
                return new Top(fits ? Math.max(camera, high) : camera, fits, true);
            case EMPTY:
                return new Top(camera, false, true);
            case WHOLE:
                return new Top(0, false, true);
            default:
                return new Top(Math.max(camera, bar), false, false);
        }
    }

    /**
     * Where the two parts of the line stand between `from` and `to`, with the camera between
     * `left` and `right` (the same twice: there is none): where the first begins and where the
     * second ends. Null if there is no room for them. `gap` is kept between them, and to the camera.
     */
    static float[] place(float first, float second, float from, float to, float left, float right, float gap) {
        boolean camera = right > left;
        if (!camera) {
            return first + gap + second <= to - from ? new float[] {from, to} : null;
        }
        float before = left - gap - from, after = to - right - gap;
        if (first <= before && second <= after) {
            return new float[] {from, to};
        }
        // A camera in a corner: both on the other side of it.
        if (first + gap + second <= after) {
            return new float[] {right + gap, to};
        }
        return first + gap + second <= before ? new float[] {from, left - gap} : null;
    }
}
