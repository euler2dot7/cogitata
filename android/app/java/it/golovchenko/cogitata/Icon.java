package it.golovchenko.cogitata;

import android.content.Context;
import android.content.res.Resources;
import android.content.res.XmlResourceParser;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ColorFilter;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.drawable.Drawable;
import java.util.ArrayList;
import java.util.List;
import org.xmlpull.v1.XmlPullParser;

/**
 * A sign of the app, drawn by us from its vector drawing. Android draws such drawings by
 * itself from 5.0 on; before that it cannot read them. So that there is one way and one
 * look, the signs are drawn this way on every system.
 */
final class Icon extends Drawable {
    private static final String ANDROID = "http://schemas.android.com/apk/res/android";

    /** One outline: filled, or drawn as a line of a width, in a colour. */
    private static final class Part {
        final Path path = new Path();
        int fill, stroke;
        float width;
        Paint.Cap cap = Paint.Cap.BUTT;
        Paint.Join join = Paint.Join.MITER;
    }

    private final List<Part> parts = new ArrayList<>();
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path placed = new Path();
    private final Matrix place = new Matrix();
    private float across = 24f, down = 24f;
    private final int size;

    private Icon(Resources from, int drawing) {
        size = Math.round(24f * from.getDisplayMetrics().density);
        try (XmlResourceParser in = from.getXml(drawing)) {
            // Where a group puts what is in it: the groups one inside the other, outermost first.
            List<Matrix> groups = new ArrayList<>();
            for (int event = in.next(); event != XmlPullParser.END_DOCUMENT; event = in.next()) {
                if (event == XmlPullParser.END_TAG && "group".equals(in.getName()) && !groups.isEmpty()) {
                    groups.remove(groups.size() - 1);
                }
                if (event != XmlPullParser.START_TAG) {
                    continue;
                }
                String name = in.getName();
                if ("vector".equals(name)) {
                    across = in.getAttributeFloatValue(ANDROID, "viewportWidth", 24f);
                    down = in.getAttributeFloatValue(ANDROID, "viewportHeight", 24f);
                } else if ("group".equals(name)) {
                    Matrix group = new Matrix(groups.isEmpty() ? null : groups.get(groups.size() - 1));
                    group.preTranslate(in.getAttributeFloatValue(ANDROID, "translateX", 0f),
                            in.getAttributeFloatValue(ANDROID, "translateY", 0f));
                    group.preScale(in.getAttributeFloatValue(ANDROID, "scaleX", 1f),
                            in.getAttributeFloatValue(ANDROID, "scaleY", 1f));
                    groups.add(group);
                } else if ("path".equals(name)) {
                    Part part = new Part();
                    outline(part.path, IconPath.of(in.getAttributeValue(ANDROID, "pathData")));
                    if (!groups.isEmpty()) {
                        part.path.transform(groups.get(groups.size() - 1));
                    }
                    part.fill = colour(in.getAttributeValue(ANDROID, "fillColor"));
                    part.stroke = colour(in.getAttributeValue(ANDROID, "strokeColor"));
                    // (A line is as much wider or narrower as its group makes everything.)
                    part.width = in.getAttributeFloatValue(ANDROID, "strokeWidth", 0f)
                            * (groups.isEmpty() ? 1f : groups.get(groups.size() - 1).mapRadius(1f));
                    String cap = in.getAttributeValue(ANDROID, "strokeLineCap");
                    String join = in.getAttributeValue(ANDROID, "strokeLineJoin");
                    // (As names, or as the numbers the packed file has for them.)
                    part.cap = one(cap, "round", "1") ? Paint.Cap.ROUND : one(cap, "square", "2") ? Paint.Cap.SQUARE
                            : Paint.Cap.BUTT;
                    part.join = one(join, "round", "1") ? Paint.Join.ROUND : one(join, "bevel", "2") ? Paint.Join.BEVEL
                            : Paint.Join.MITER;
                    parts.add(part);
                }
            }
        } catch (Exception e) {
            // A drawing that cannot be read is a sign that is not drawn.
        }
    }

    /** The sign of a vector drawing of the app (`R.drawable...`). */
    static Drawable of(Context context, int drawing) {
        return new Icon(context.getResources(), drawing);
    }

    private static boolean one(String value, String name, String number) {
        return name.equals(value) || number.equals(value);
    }

    /** "#AARRGGBB" and the like; nothing, or what is no colour, is no colour. */
    private static int colour(String words) {
        if (words == null || !words.startsWith("#")) {
            return 0;
        }
        try {
            return Color.parseColor(words);
        } catch (IllegalArgumentException e) {
            return 0;
        }
    }

    private static void outline(Path path, IconPath from) {
        float[] n = from.numbers;
        int at = 0;
        for (int step : from.steps) {
            switch (step) {
                case IconPath.MOVE:
                    path.moveTo(n[at], n[at + 1]);
                    at += 2;
                    break;
                case IconPath.LINE:
                    path.lineTo(n[at], n[at + 1]);
                    at += 2;
                    break;
                case IconPath.CURVE:
                    path.cubicTo(n[at], n[at + 1], n[at + 2], n[at + 3], n[at + 4], n[at + 5]);
                    at += 6;
                    break;
                default:
                    path.close();
                    break;
            }
        }
    }

    @Override
    public void draw(Canvas canvas) {
        float w = getBounds().width(), h = getBounds().height();
        place.setScale(w / across, h / down);
        place.postTranslate(getBounds().left, getBounds().top);
        for (Part part : parts) {
            part.path.transform(place, placed);
            if (part.fill != 0) {
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(part.fill);
                canvas.drawPath(placed, paint);
            }
            if (part.stroke != 0 && part.width > 0) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setColor(part.stroke);
                paint.setStrokeWidth(part.width * w / across);
                paint.setStrokeCap(part.cap);
                paint.setStrokeJoin(part.join);
                canvas.drawPath(placed, paint);
            }
        }
    }

    @Override
    public int getIntrinsicWidth() {
        return size;
    }

    @Override
    public int getIntrinsicHeight() {
        return size;
    }

    @Override
    public void setAlpha(int alpha) {
        paint.setAlpha(alpha);
        invalidateSelf();
    }

    @Override
    public void setColorFilter(ColorFilter filter) {
        paint.setColorFilter(filter);
        invalidateSelf();
    }

    @Override
    public int getOpacity() {
        return PixelFormat.TRANSLUCENT;
    }
}
