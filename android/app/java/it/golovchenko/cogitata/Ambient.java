package it.golovchenko.cogitata;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ActivityInfo;
import android.media.AudioManager;
import android.view.Window;
import android.view.WindowManager;

import java.util.Date;

/**
 * What is around the reading, not of it: the time and the battery under
 * the page, how bright the screen is and how long it stays lit, and
 * whether it turns with the device.
 */
final class Ambient {
    /** The screen stays lit this long after the reader last touched it: longer than a page takes. */
    private static final long AWAKE = 10 * 60 * 1000;

    private final Stage stage;

    Ambient(Stage stage) {
        this.stage = stage;
    }

    /** The screen is seen: the clock goes, and the screen is lit. */
    void start() {
        IntentFilter ticks = new IntentFilter(Intent.ACTION_TIME_TICK);
        ticks.addAction(Intent.ACTION_BATTERY_CHANGED);
        stage.screen().registerReceiver(minute, ticks);
        if (stage.page() != null) {
            clock();
            awake();
        }
    }

    void stop() {
        stage.screen().unregisterReceiver(minute);
    }

    /** The screen is as bright as the reader chose for reading, or as the system has it. */
    void brightness() {
        Window window = stage.screen().getWindow();
        WindowManager.LayoutParams how = window.getAttributes();
        float chosen = stage.look().brightness;
        how.screenBrightness = chosen < 0 ? WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
                : Math.max(0.01f, Math.min(1f, chosen));
        window.setAttributes(how);
    }

    /** A finger moved along the edge of the page: so much brighter. */
    void brighter(float by) {
        stage.look().brighter(by);
        brightness();
        stage.shelf().keep(stage.look());
        stage.tell(T.of(T.BRIGHTNESS) + "  " + Math.round(stage.look().brightness * 100) + "%");
    }

    void rotation() {
        stage.screen().setRequestedOrientation(stage.look().locked ? ActivityInfo.SCREEN_ORIENTATION_LOCKED
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
    }

    /** Whether something is to be heard from the device now: music, or a book read aloud by another app. */
    boolean sounding() {
        AudioManager sound = (AudioManager) stage.screen().getSystemService(Context.AUDIO_SERVICE);
        return sound != null && sound.isMusicActive();
    }

    /** The screen stays lit while the book is being read, and goes dark when it is left lying. */
    void awake() {
        stage.screen().getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        stage.page().removeCallbacks(sleep);
        stage.page().postDelayed(sleep, AWAKE);
    }

    private final Runnable sleep = this::sleep;

    private void sleep() {
        stage.screen().getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    /** The time and the battery, for the line under the page: the system's own bar is hidden there. */
    private void clock() {
        Context c = stage.screen();
        String time = android.text.format.DateFormat.getTimeFormat(c).format(new Date());
        Intent battery = c.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        int level = battery == null ? -1 : battery.getIntExtra("level", -1);
        int scale = battery == null ? 0 : battery.getIntExtra("scale", 0);
        stage.page().setClock(time, StatusLine.charge(level, scale));
    }

    private final BroadcastReceiver minute = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            clock();
        }
    };
}
