package it.golovchenko.cogitata;

import android.graphics.Rect;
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

    /**
     * Keep what a screen shows clear of the system's bars. From Android 15 on a window lies
     * under them whatever it asks for; before that the system keeps it clear itself, and what
     * is told here is nothing.
     */
    @SuppressWarnings("deprecation")
    static void clear(View root) {
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            view.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                    insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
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
        boolean other = camera(space, insets, now[1]);
        // (Hidden or shown, the bar is as high: the page is laid out for it before it is seen.)
        int bar = Newer.SYSTEM >= 30 ? insets.getInsetsIgnoringVisibility(WindowInsets.Type.statusBars()).top
                : insets.getStableInsetTop();
        other |= bar != space.bar;
        space.bar = bar;
        // Where a stroke from the edge is the system's: what it says itself (from Android 10
        // on), and no less than its bars are high, shown or not - a hidden bar is called by a
        // stroke from where it was.
        int strokesTop = bar, strokesBottom = Newer.SYSTEM >= 30
                ? insets.getInsetsIgnoringVisibility(WindowInsets.Type.navigationBars()).bottom
                : insets.getStableInsetBottom();
        if (Newer.SYSTEM >= 29) {
            strokesTop = Math.max(strokesTop, insets.getMandatorySystemGestureInsets().top);
            strokesBottom = Math.max(strokesBottom, insets.getMandatorySystemGestureInsets().bottom);
        }
        space.strokesTop = strokesTop;
        space.strokesBottom = strokesBottom;
        return space.cut(now) | other;
    }

    /** Where along the top of the screen the camera is, which reaches `down` so far. */
    private static boolean camera(Space space, WindowInsets insets, int down) {
        int left = 0, right = 0;
        if (Newer.SYSTEM >= 28 && down > 0) {
            for (Rect hole : insets.getDisplayCutout().getBoundingRects()) {
                if (hole.top < down && hole.bottom <= down && !hole.isEmpty()) {
                    left = right == 0 ? hole.left : Math.min(left, hole.left);
                    right = Math.max(right, hole.right);
                }
            }
        }
        boolean other = left != space.cameraLeft || right != space.cameraRight;
        space.cameraLeft = left;
        space.cameraRight = right;
        return other;
    }

    /** Show or hide the system's own bars as Android 11 and later do it. `top`: the one at the top stays. */
    static void bars(Window window, boolean shown, boolean top, boolean dark) {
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
        } else if (top) {
            bars.show(WindowInsets.Type.statusBars());
            bars.hide(WindowInsets.Type.navigationBars());
        } else {
            bars.hide(WindowInsets.Type.systemBars());
        }
    }
}
