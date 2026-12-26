package it.golovchenko.cogitata;

import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;

/**
 * The edges of the screen as newer Androids tell of them: what the system keeps for its bars
 * (from 5.0), a camera's cut-out (from 9), and the bars as Android 11 has them shown and
 * hidden. A system before 5.0 never loads this class: it has none of what is named here.
 */
final class Edges {
    private Edges() {}

    /** Told when the system keeps something else of the screen; `cut`: the cut-out is another one. */
    interface Kept {
        void kept(boolean cut);
    }

    /** Have `space` follow what the system keeps of the screen `root` fills. */
    static void follow(View root, Space space, Kept then) {
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            then.kept(take(space, insets));
            return insets;
        });
    }

    @SuppressWarnings("deprecation")
    private static boolean take(Space space, WindowInsets insets) {
        space.above = insets.getSystemWindowInsetTop();
        space.below = insets.getSystemWindowInsetBottom();
        int[] now = new int[4];
        if (Newer.SYSTEM >= 28 && insets.getDisplayCutout() != null) {
            now[0] = insets.getDisplayCutout().getSafeInsetLeft();
            now[1] = insets.getDisplayCutout().getSafeInsetTop();
            now[2] = insets.getDisplayCutout().getSafeInsetRight();
            now[3] = insets.getDisplayCutout().getSafeInsetBottom();
        }
        return space.cut(now);
    }

    /** Show or hide the system's own bars as Android 11 and later do it. */
    static void bars(Window window, boolean shown, boolean dark) {
        window.setDecorFitsSystemWindows(false);
        WindowInsetsController bars = window.getInsetsController();
        if (bars == null) {
            return;
        }
        // Hidden, they come for a moment when a finger is drawn in from the edge.
        bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        bars.setSystemBarsAppearance(dark ? 0 : light, light);
        if (shown) {
            bars.show(WindowInsets.Type.systemBars());
        } else {
            bars.hide(WindowInsets.Type.systemBars());
        }
    }
}
