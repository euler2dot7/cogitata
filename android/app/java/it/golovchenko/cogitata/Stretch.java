package it.golovchenko.cogitata;

/**
 * The picture of fixed pages, stretched under two fingers.
 *
 * Pages that are made larger are drawn anew by the core, which takes a moment. Until they
 * are, the picture in hand is shown stretched, so that the pages follow the fingers at
 * once. This class says by how much, and when that is over: when the core has answered -
 * with pages of the size asked for, or with the pages as they were, where they can be no
 * larger or smaller - and not before, whatever picture comes in between. (The stretching
 * once ended with the next touch instead: the new pages were shown stretched a second
 * time, and changed their size under the finger that began to move them.)
 */
final class Stretch {
    /** The picture in hand is shown no smaller and no larger than this, whatever the fingers do. */
    static final float LEAST = 0.3f, MOST = 8f;
    /** Less of a change than this is two fingers that rest on the page: nothing is asked for it. */
    static final float SLIGHT = 0.05f;

    private float by = 1f, x, y;
    /** Two fingers are on the pages. */
    private boolean held;
    /** The core was asked for pages of the size the fingers left, and has not answered yet. */
    private boolean awaited;

    /** Two fingers are put on the pages. */
    void hold() {
        held = true;
    }

    /** They have stretched the picture by a factor, around a point of the view. */
    void to(float factor, float x, float y) {
        if (!held || Float.isNaN(factor)) {
            return;
        }
        by = Math.max(LEAST, Math.min(MOST, factor));
        this.x = x;
        this.y = y;
    }

    /**
     * The fingers are lifted. Returns whether pages of another size are to be asked for:
     * the picture stays stretched until {@link #answered()}. Where the fingers hardly
     * moved, nothing is asked, and the picture is as it was.
     */
    boolean let() {
        held = false;
        if (Math.abs(by - 1f) <= SLIGHT) {
            by = 1f;
            return false;
        }
        awaited = true;
        return true;
    }

    /** The core has answered: what is shown now is what it painted, and is not stretched. */
    void answered() {
        awaited = false;
        if (!held) {
            by = 1f;
        }
    }

    /** A picture came by itself. It ends a stretching that nobody holds and nothing is awaited for. */
    void shown() {
        if (!held && !awaited) {
            by = 1f;
        }
    }

    /** Whether the picture is shown stretched now. */
    boolean on() {
        return by != 1f;
    }

    float by() {
        return by;
    }

    float x() {
        return x;
    }

    float y() {
        return y;
    }
}
