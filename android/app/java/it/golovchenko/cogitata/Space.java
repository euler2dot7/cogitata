package it.golovchenko.cogitata;

import android.os.Build;
import android.view.WindowInsets;

/** What the system keeps of the screen for itself: bars at the top and bottom, and a camera's cut-out. */
final class Space {
    int above, below;
    /** The cut-out: left, top, right, bottom. */
    final int[] cut = new int[4];

    /** Take what the system keeps now. Returns whether the cut-out is another one than before. */
    @SuppressWarnings("deprecation")
    boolean take(WindowInsets insets) {
        above = insets.getSystemWindowInsetTop();
        below = insets.getSystemWindowInsetBottom();
        int[] now = new int[4];
        if (Build.VERSION.SDK_INT >= 28 && insets.getDisplayCutout() != null) {
            now[0] = insets.getDisplayCutout().getSafeInsetLeft();
            now[1] = insets.getDisplayCutout().getSafeInsetTop();
            now[2] = insets.getDisplayCutout().getSafeInsetRight();
            now[3] = insets.getDisplayCutout().getSafeInsetBottom();
        }
        boolean other = false;
        for (int i = 0; i < 4; i++) {
            other |= now[i] != cut[i];
            cut[i] = now[i];
        }
        return other;
    }
}
