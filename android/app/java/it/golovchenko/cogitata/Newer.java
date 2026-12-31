package it.golovchenko.cogitata;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.app.AlertDialog;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.os.Build;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.widget.PopupMenu;
import android.widget.Switch;
import java.util.Locale;

/**
 * What Android has learnt since 4.3, asked for only where the system has it.
 *
 * Every method here can be called on any system: it looks at the system's number first. It
 * names no class that an old system lacks - those are in {@link Edges}, {@link Handles},
 * {@link Ripples} and {@link TreeFolders}, which an old system never loads - so the old
 * system's check of the code it loads finds nothing here to refuse.
 */
final class Newer {
    private Newer() {}

    /** The system's number: Android 4.4 is 19, 5.0 is 21, 6.0 is 23, 7.0 is 24, 8.0 is 26, 9 is 28, 11 is 30. */
    static final int SYSTEM = Build.VERSION.SDK_INT;

    /** Whether the system has its own chooser of files (from 4.4) and of folders (from 5.0). */
    static boolean choosesFiles() {
        return SYSTEM >= 19;
    }

    static boolean choosesFolders() {
        return SYSTEM >= 21;
    }

    /** The question to the system's chooser for a file to read: one, or `many`. */
    static Intent fileWanted(boolean many) {
        Intent choose = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        return many ? choose.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true) : choose;
    }

    static Intent folderWanted() {
        return new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
    }

    /** The question to the system's chooser for a place to write a file of a kind and a name. */
    static Intent placeWanted(String kind, String name) {
        return new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(kind)
                .putExtra(Intent.EXTRA_TITLE, name);
    }

    /**
     * Keep the way to a file or folder the reader chose, beyond the life of the app. `false`:
     * it is ours until the app ends, and no longer.
     */
    static boolean keep(Context context, Uri chosen) {
        if (SYSTEM < 19) {
            return false;
        }
        try {
            context.getContentResolver().takePersistableUriPermission(chosen, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            return true;
        } catch (Exception e) {
            return false;
        }
    }

    /** The question to the apps that take words (a dictionary, a translator), from Android 6.0. */
    static Intent wordsTaken() {
        return new Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain");
    }

    static Intent wordsFor(String words, String app, String screen) {
        return wordsTaken().putExtra(Intent.EXTRA_PROCESS_TEXT, words)
                .putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, true).setClassName(app, screen);
    }

    /** A shadow under what lies above the page, where the system casts shadows (from 5.0). */
    static void lift(View view, int by) {
        if (SYSTEM >= 21) {
            view.setElevation(by);
        }
    }

    /** Cut a view to the round corners of its background (from 5.0; before it, its corners are square). */
    static void clip(View view) {
        if (SYSTEM >= 21) {
            view.setClipToOutline(true);
        }
    }

    /** Draw something over a view (from 6.0). */
    static void over(View view, Drawable drawn) {
        if (SYSTEM >= 23) {
            view.setForeground(drawn);
        }
    }

    /**
     * The colours of a switch: of its knob when it is on and when it is off, and paler of what
     * the knob slides in. From 5.0; before it a switch is as the system draws it.
     */
    static void colour(Switch turn, int on, int off) {
        if (SYSTEM < 21) {
            return;
        }
        int[][] when = {{android.R.attr.state_checked}, {}};
        turn.getThumbDrawable().setTintList(new ColorStateList(when, new int[] {on, off}));
        turn.getTrackDrawable().setTintList(new ColorStateList(when,
                new int[] {on & 0x00FFFFFF | 0x66000000, off & 0x00FFFFFF | 0x4D000000}));
    }

    /**
     * How a box that asks something looks: light or dark as the page is, with the ink of the
     * page for what is marked in it (from 5.0; before it, the system's own light or dark box).
     */
    @SuppressWarnings("deprecation")
    static int box(boolean dark) {
        if (SYSTEM >= 21) {
            return dark ? R.style.AskDark : R.style.Ask;
        }
        return dark ? AlertDialog.THEME_HOLO_DARK : AlertDialog.THEME_HOLO_LIGHT;
    }

    /** The language the reader has the device speak, as a tag: "it-IT". */
    static String language(Context context) {
        Configuration system = context.getResources().getConfiguration();
        if (SYSTEM >= 24) {
            return system.getLocales().get(0).toLanguageTag();
        }
        @SuppressWarnings("deprecation")
        Locale locale = system.locale;
        if (SYSTEM >= 21) {
            return locale.toLanguageTag();
        }
        // (Java called Indonesian by a name of its own until it could say tags.)
        String language = "in".equals(locale.getLanguage()) ? "id" : locale.getLanguage();
        return locale.getCountry().isEmpty() ? language : language + "-" + locale.getCountry();
    }

    /** A menu that opens at a view: at its end, where the system can put it there (from Android 4.4). */
    static PopupMenu menu(Context context, View at) {
        return SYSTEM >= 19 ? new PopupMenu(context, at, Gravity.END) : new PopupMenu(context, at);
    }

    /** Let the page reach under a camera's cut-out at the short edges (from Android 9). */
    static void underCutOut(Activity screen) {
        if (SYSTEM >= 28) {
            screen.getWindow().getAttributes().layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }
    }

    /**
     * Show or hide the system's own bars, by the flags that systems before Android 11 know.
     * The page lies under the bars either way, so it never jumps. Before 4.4 a hidden bar at
     * the foot comes back at the first touch and takes it: there it is only dimmed. Before
     * 5.0 the app is not told how high that bar is, so the page does not reach under it and
     * it is never hidden: or the app's own buttons would lie under the system's. `top`: the
     * bar at the top stays when the others go.
     */
    @SuppressWarnings("deprecation")
    static void bars(Window window, boolean shown, boolean top, boolean dark) {
        int flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN;
        if (SYSTEM >= 21) {
            flags |= View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
        }
        if (!shown && SYSTEM >= 21) {
            flags |= (top ? 0 : View.SYSTEM_UI_FLAG_FULLSCREEN) | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        } else if (!shown && !top) {
            flags |= View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_LOW_PROFILE;
        }
        if ((shown || top) && !dark) {
            flags |= (SYSTEM >= 23 ? View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR : 0)
                    | (SYSTEM >= 26 ? View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR : 0);
        }
        window.getDecorView().setSystemUiVisibility(flags);
        // The system's signs are white where it cannot be told to make them dark: at the
        // top before Android 6.0, at the foot before 8.0. Over a light page its bars are
        // given a shade of their own there, or the signs could not be seen.
        boolean light = shown && !dark;
        if (SYSTEM >= 21 && SYSTEM < 23) {
            window.setStatusBarColor((shown || top) && !dark ? SHADE : 0);
        }
        if (SYSTEM >= 21 && SYSTEM < 26) {
            window.setNavigationBarColor(light ? SHADE : 0);
        }
    }

    /** What lies under the system's white signs on a light page, where they cannot be made dark. */
    private static final int SHADE = 0x66000000;
}
