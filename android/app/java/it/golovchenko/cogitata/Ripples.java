package it.golovchenko.cogitata;

import android.content.res.ColorStateList;
import android.graphics.drawable.Drawable;

import android.graphics.drawable.RippleDrawable;

/** The ripple a finger leaves, where the system has it (from 5.0). A system before that never loads this. */
final class Ripples {
    private Ripples() {}

    static Drawable of(int colour, Drawable under, Drawable mask) {
        return new RippleDrawable(ColorStateList.valueOf(colour), under, mask);
    }
}
