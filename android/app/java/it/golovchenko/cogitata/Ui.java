package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.PorterDuff;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.content.res.ColorStateList;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.View;
import android.widget.ImageView;
import android.widget.TextView;

/** Small things every screen is made of. */
final class Ui {
    private Ui() {}

    /** The colours of everything around the page, from the theme of the page. */
    static final class Palette {
        final int paper, ink, muted, link, selection;
        /** Bars and panels: the paper, a shade towards the ink. */
        final int surface;
        /** Lines between things. */
        final int line;
        final boolean dark;

        Palette(int paper, int ink, int muted, int link, int selection) {
            this.paper = paper;
            this.ink = ink;
            this.muted = muted;
            this.link = link;
            this.selection = selection;
            surface = mix(paper, ink, 0.055f);
            line = mix(paper, ink, 0.16f);
            dark = ((paper >> 16 & 0xFF) + (paper >> 8 & 0xFF) + (paper & 0xFF)) < 3 * 128;
        }

        /** The colours of the page before a book says its own, by day or by night. */
        static Palette of(Context context) {
            int paper = context.getColor(R.color.paper), ink = context.getColor(R.color.ink);
            return new Palette(paper, ink, mix(paper, ink, 0.55f), context.getColor(R.color.accent),
                    mix(paper, context.getColor(R.color.accent), 0.3f));
        }
    }

    /** The highlighters, as bright as the theme lets them be seen in a row of dots. */
    static final int[] MARKERS = {0xFFE8C93A, 0xFF7CC576, 0xFF6FA8E8, 0xFFE58BB4};

    static int mix(int from, int to, float share) {
        int r = Math.round((from >> 16 & 0xFF) + ((to >> 16 & 0xFF) - (from >> 16 & 0xFF)) * share);
        int g = Math.round((from >> 8 & 0xFF) + ((to >> 8 & 0xFF) - (from >> 8 & 0xFF)) * share);
        int b = Math.round((from & 0xFF) + ((to & 0xFF) - (from & 0xFF)) * share);
        return 0xFF000000 | r << 16 | g << 8 | b;
    }

    static int dp(Context context, float points) {
        return Math.round(points * context.getResources().getDisplayMetrics().density);
    }

    static TextView text(Context context, String words, float size, int colour) {
        TextView view = new TextView(context);
        view.setText(words);
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, size);
        view.setTextColor(colour);
        return view;
    }

    static TextView line(Context context, String words, float size, int colour) {
        TextView view = text(context, words, size, colour);
        view.setSingleLine(true);
        view.setEllipsize(TextUtils.TruncateAt.END);
        return view;
    }

    static void bold(TextView view) {
        view.setTypeface(Typeface.create(Typeface.DEFAULT, Typeface.BOLD));
    }

    /** A button that is a picture: 48 points to the finger, with a name for those who cannot see it. */
    static ImageView icon(Context context, int picture, int colour, String name, View.OnClickListener tapped) {
        ImageView view = new ImageView(context);
        view.setImageResource(picture);
        view.setColorFilter(colour, PorterDuff.Mode.SRC_IN);
        int pad = dp(context, 12);
        view.setPadding(pad, pad, pad, pad);
        view.setMinimumWidth(dp(context, 48));
        view.setMinimumHeight(dp(context, 48));
        view.setContentDescription(name);
        view.setBackground(ripple(colour, true));
        view.setOnClickListener(tapped);
        return view;
    }

    /** What a finger leaves on what it presses. */
    static RippleDrawable ripple(int colour, boolean round) {
        GradientDrawable mask = new GradientDrawable();
        mask.setColor(0xFFFFFFFF);
        if (round) {
            mask.setShape(GradientDrawable.OVAL);
        }
        return new RippleDrawable(ColorStateList.valueOf(colour & 0x00FFFFFF | 0x30000000), null, mask);
    }

    static GradientDrawable box(int colour, float radius) {
        GradientDrawable box = new GradientDrawable();
        box.setColor(colour);
        box.setCornerRadius(radius);
        return box;
    }

    /** A box with a ripple over it: a button with words. */
    static RippleDrawable pressable(int colour, int ink, float radius) {
        GradientDrawable mask = box(0xFFFFFFFF, radius);
        return new RippleDrawable(ColorStateList.valueOf(ink & 0x00FFFFFF | 0x30000000), box(colour, radius), mask);
    }
}
