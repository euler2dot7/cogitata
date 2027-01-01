package it.golovchenko.cogitata;

import android.content.Context;

/** What the system keeps of the screen for itself: bars at the top and bottom, and a camera's cut-out. */
final class Space {
    int above, below;
    /** How high the system's bar at the top is, shown or not. */
    int bar;
    /**
     * How far from the top of the screen, and from its bottom, a stroke that begins there is
     * the system's: it calls the system's bar down, or leaves the app. The page is not moved by it.
     */
    int strokesTop, strokesBottom;
    /** Between which points of the screen's top the camera is; the same twice where there is none. */
    int cameraLeft, cameraRight;
    /** The cut-out: left, top, right, bottom. */
    final int[] cut = new int[4];

    /** The cut-out is this now. Returns whether it is another one than before. */
    boolean cut(int[] now) {
        boolean other = false;
        for (int i = 0; i < 4; i++) {
            other |= now[i] != cut[i];
            cut[i] = now[i];
        }
        return other;
    }

    /**
     * On a system that does not tell what it keeps (before Android 5.0): the bar at the top
     * is as high as the system says its bar is, and nothing is kept below.
     */
    void old(Context context) {
        int height = context.getResources().getIdentifier("status_bar_height", "dimen", "android");
        above = bar = height > 0 ? context.getResources().getDimensionPixelSize(height) : 0;
        below = 0;
        strokesTop = bar;
        strokesBottom = 0;
    }
}
