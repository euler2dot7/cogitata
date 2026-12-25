package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.view.GestureDetector;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.view.ViewConfiguration;

/**
 * The page, and the hand on it.
 *
 * It shows what the core painted and turns touches into what the reader
 * means: a tap, a turn of the page, a word held, two fingers apart, a
 * finger drawn along the edge. What is done about them is not decided
 * here ({@link Hand}).
 *
 * A fixed page (PDF, DjVu) can be made larger by two fingers or a double
 * tap, or shown as wide as the screen and moved up and down. It is shown
 * stretched at once, and painted anew, sharp, a moment later.
 */
final class PageView extends View {
    /** What the reader's hand means. */
    interface Hand {
        void tap(float x, float y);

        void turn(boolean forward);

        /** A finger is held on the page: at a word, in a book of text. */
        void hold(float x, float y);

        /** The selection is drawn out from a point, by one of its handles. */
        void from(float x, float y);

        /** ... and to a point, while the finger moves. */
        void drag(float x, float y);

        void lift(float x, float y);

        /** Two fingers on a book of text: so much larger or smaller. */
        void pinched(float factor);

        /** A fixed page is wanted at a larger size. */
        void larger(int page, int width, int height);

        /** A finger moved along the left edge: so much brighter (a share of the height; less than 0 is darker). */
        void brighter(float by);
    }

    private static final float MOST_ZOOM = 6f;
    /** The most points a page is painted with when it is made larger. */
    private static final long MOST_POINTS = 12_000_000L;
    /** The share of the width, at the left, where a finger moved up or down changes the brightness. */
    private static final float EDGE = 0.13f;

    private final Paint smooth = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Paint words = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final RectF where = new RectF();
    private final GestureDetector gestures;
    private final ScaleGestureDetector scales;
    private final float density;
    private final int slop;

    private Hand hand;
    private Bitmap page;
    private State state;
    /** What the screen keeps for itself below the page, and at its sides. */
    private int below, atLeft, atRight;
    /** What stands beside the page number: the time, and how full the battery is. */
    private String clock = "";

    // A fixed page made larger: how much, and where its corner is. `fit`
    // is how large it is when the reader has not made it larger: 1, or
    // more where a page is shown as wide as the screen.
    private boolean wide;
    private float fit = 1f, zoom = 1f, panX, panY;
    private Bitmap sharp;
    private int sharpPage = -1;
    /** The page that comes next is shown from its foot: the reader came back to it. */
    private boolean fromFoot;

    // The touch going on.
    private float downX, downY, pinch = 1f;
    private boolean holding, pinching, dimming;
    /** A handle hangs under its line: the finger on it is so much below the text it means. */
    private float under;

    PageView(Context context) {
        super(context);
        density = getResources().getDisplayMetrics().density;
        slop = ViewConfiguration.get(context).getScaledTouchSlop();
        words.setTextSize(12f * density * getResources().getConfiguration().fontScale);
        gestures = new GestureDetector(context, new GestureDetector.SimpleOnGestureListener() {
            @Override
            public boolean onDown(MotionEvent e) {
                return true;
            }

            // A book of text answers a tap at once. A fixed page waits to
            // see whether a second tap follows, which makes it larger.
            @Override
            public boolean onSingleTapUp(MotionEvent e) {
                if (!fixed() && hand != null) {
                    hand.tap(e.getX(), e.getY());
                }
                return true;
            }

            @Override
            public boolean onSingleTapConfirmed(MotionEvent e) {
                if (fixed() && hand != null) {
                    hand.tap(e.getX(), e.getY());
                }
                return true;
            }

            @Override
            public boolean onDoubleTap(MotionEvent e) {
                if (fixed()) {
                    zoomTo(enlarged() ? fit : Math.max(2.5f, fit * 2f), e.getX(), e.getY());
                    sharpen();
                }
                return true;
            }

            @Override
            public void onLongPress(MotionEvent e) {
                if (!fixed() && hand != null && !pinching && !dimming) {
                    holding = true;
                    hand.hold(e.getX(), e.getY());
                }
            }

            @Override
            public boolean onScroll(MotionEvent first, MotionEvent now, float dx, float dy) {
                if (pinching || holding) {
                    return true;
                }
                if (dimming) {
                    if (hand != null) {
                        hand.brighter(dy / Math.max(1, getHeight()));
                    }
                } else if (zoom > 1f) {
                    panX -= dx;
                    panY -= dy;
                    keepInside();
                    invalidate();
                }
                return true;
            }
        });
        scales = new ScaleGestureDetector(context, new ScaleGestureDetector.SimpleOnScaleGestureListener() {
            @Override
            public boolean onScaleBegin(ScaleGestureDetector detector) {
                pinching = true;
                dimming = false;
                pinch = 1f;
                return true;
            }

            @Override
            public boolean onScale(ScaleGestureDetector detector) {
                pinch *= detector.getScaleFactor();
                if (fixed()) {
                    zoomTo(zoom * detector.getScaleFactor(), detector.getFocusX(), detector.getFocusY());
                }
                return true;
            }

            @Override
            public void onScaleEnd(ScaleGestureDetector detector) {
                if (fixed()) {
                    sharpen();
                } else if (hand != null && Math.abs(pinch - 1f) > 0.05f) {
                    hand.pinched(pinch);
                }
            }
        });
    }

    void setHand(Hand hand) {
        this.hand = hand;
    }

    /** What the screen keeps for itself at the left, the right and below. */
    void setKept(int left, int right, int below) {
        this.atLeft = left;
        this.atRight = right;
        this.below = below;
        invalidate();
    }

    void setClock(String clock) {
        if (!clock.equals(this.clock)) {
            this.clock = clock;
            invalidate();
        }
    }

    /** A fixed page alone in view is shown as wide as the screen. */
    void setWide(boolean wide) {
        if (wide != this.wide) {
            this.wide = wide;
            settle(false);
        }
    }

    /** Show a page; the one shown before comes back, to be painted on again. */
    Bitmap show(Bitmap next, State now) {
        Bitmap before = page;
        boolean other = state == null || state.page != now.page || state.pageWidth != now.pageWidth
                || state.pageLeft != now.pageLeft || next.getWidth() != getWidth();
        page = next;
        state = now;
        gestures.setIsLongpressEnabled(!now.fixedPages);
        if (other) {
            settle(fromFoot);
            fromFoot = false;
        }
        invalidate();
        return before == next ? null : before;
    }

    State state() {
        return state;
    }

    /** Whether the reader has made the page larger than it is shown by itself. */
    boolean enlarged() {
        return zoom > fit * 1.02f;
    }

    /** Back to the size the page has by itself. */
    void unzoom() {
        settle(false);
    }

    /**
     * Move a page that is taller than the screen by nearly a screen.
     * `false` if it is at its end that way: the page is to be turned.
     */
    boolean step(boolean forward) {
        if (zoom <= 1f || state == null || state.page < 0) {
            return false;
        }
        float top = -state.pageTop * zoom, foot = getHeight() - below - (state.pageTop + state.pageHeight) * zoom;
        float least = Math.min(top, foot), most = top;
        float next = panY + (forward ? -1f : 1f) * (getHeight() - below) * 0.85f;
        if (forward ? panY <= least + 1f : panY >= most - 1f) {
            fromFoot = !forward;
            return false;
        }
        panY = Math.max(least, Math.min(most, next));
        invalidate();
        return true;
    }

    /** The larger picture that was asked for has come. */
    void sharp(Bitmap picture, int number) {
        if (state == null || number != state.page || zoom <= 1f) {
            picture.recycle();
            return;
        }
        if (sharp != null) {
            sharp.recycle();
        }
        sharp = picture;
        sharpPage = number;
        invalidate();
    }

    private boolean fixed() {
        return state != null && state.fixedPages;
    }

    /** Put the page as it is shown by itself: whole, or as wide as the screen, from its top or its foot. */
    private void settle(boolean atFoot) {
        if (sharp != null) {
            sharp.recycle();
            sharp = null;
        }
        sharpPage = -1;
        fit = zoom = 1f;
        panX = panY = 0f;
        boolean alone = state != null && state.page >= 0 && state.pageWidth > 0 && getWidth() > 0;
        float room = getWidth() - atLeft - atRight;
        if (wide && alone && room > state.pageWidth * 1.03f) {
            fit = zoom = room / state.pageWidth;
            panX = atLeft - state.pageLeft * zoom;
            float top = -state.pageTop * zoom;
            float foot = getHeight() - below - (state.pageTop + state.pageHeight) * zoom;
            panY = atFoot ? Math.min(top, foot) : top;
            sharpen();
        }
        invalidate();
    }

    /** Make the page so large, keeping the point under the fingers where it is. */
    private void zoomTo(float wanted, float x, float y) {
        float next = Math.max(fit, Math.min(MOST_ZOOM * fit, wanted));
        panX = x - (x - panX) * next / zoom;
        panY = y - (y - panY) * next / zoom;
        zoom = next;
        if (zoom <= fit) {
            settle(false);
            return;
        }
        keepInside();
        invalidate();
    }

    /** The page never leaves an edge of the view bare. */
    private void keepInside() {
        panX = Math.max(getWidth() * (1f - zoom), Math.min(0f, panX));
        panY = Math.max(getHeight() * (1f - zoom), Math.min(0f, panY));
    }

    /** Ask for the page alone in view at the size it is shown at now. */
    private void sharpen() {
        if (hand == null || state == null || state.page < 0 || zoom <= 1f) {
            return;
        }
        float scale = zoom;
        long points = (long) (state.pageWidth * scale) * (long) (state.pageHeight * scale);
        if (points > MOST_POINTS) {
            scale *= (float) Math.sqrt((double) MOST_POINTS / points);
        }
        hand.larger(state.page, Math.round(state.pageWidth * scale), Math.round(state.pageHeight * scale));
    }

    /** Which handle of the selection a point is on: 1 its start, 2 its end, 0 neither. */
    private int handleAt(float x, float y) {
        if (state == null || !state.selecting) {
            return 0;
        }
        float reach = 26f * density;
        boolean end = state.toX >= 0 && Math.abs(x - state.toX) < reach && y > state.toY - reach
                && y < state.toY + 2f * reach;
        boolean start = state.fromX >= 0 && Math.abs(x - state.fromX) < reach && y > state.fromY - reach
                && y < state.fromY + 2f * reach;
        return end ? 2 : start ? 1 : 0;
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        if (event.getActionMasked() == MotionEvent.ACTION_DOWN) {
            downX = event.getX();
            downY = event.getY();
            holding = pinching = false;
            dimming = !enlarged() && downX < getWidth() * EDGE && handleAt(downX, downY) == 0;
            // A handle of the selection taken hold of: the selection is
            // drawn out anew from its other end.
            int handle = handleAt(downX, downY);
            under = 0f;
            if (handle != 0 && hand != null) {
                holding = true;
                under = 16f * density;
                float lift = 6f * density;
                if (handle == 1 && state.toX >= 0) {
                    hand.from(state.toX - 2f, state.toY - lift);
                } else if (handle == 2 && state.fromX >= 0) {
                    hand.from(state.fromX + 2f, state.fromY - lift);
                }
                return true;
            }
        }
        if (holding) {
            // Only the selection is drawn out: no tap, no turn of the page.
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_MOVE:
                    if (hand != null) {
                        hand.drag(event.getX(), event.getY() - under);
                    }
                    break;
                case MotionEvent.ACTION_UP:
                    if (hand != null) {
                        hand.lift(event.getX(), event.getY() - under);
                    }
                    holding = false;
                    break;
                case MotionEvent.ACTION_CANCEL:
                    holding = false;
                    break;
                default:
                    break;
            }
            // (The detector still sees the touch end, so that it starts anew.)
            gestures.onTouchEvent(event);
            return true;
        }
        scales.onTouchEvent(event);
        gestures.onTouchEvent(event);
        if (event.getActionMasked() == MotionEvent.ACTION_MOVE && dimming) {
            // Along the edge, not across the page: only then is it the brightness.
            float dx = Math.abs(event.getX() - downX), dy = Math.abs(event.getY() - downY);
            if (dx > slop && dx > dy) {
                dimming = false;
            }
        }
        if (event.getActionMasked() == MotionEvent.ACTION_UP && !pinching && hand != null) {
            // A stroke to the side turns the page, as paper is turned.
            float dx = event.getX() - downX, dy = event.getY() - downY;
            boolean across = Math.abs(dx) > 40f * density && Math.abs(dx) > 1.5f * Math.abs(dy);
            if (across && !enlarged()) {
                hand.turn(dx < 0);
            }
        }
        return true;
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldW, int oldH) {
        settle(false);
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (page == null || state == null) {
            return;
        }
        canvas.drawColor(state.paper);
        boolean whole = page.getWidth() == getWidth() && page.getHeight() == getHeight();
        if (zoom > 1f && whole) {
            canvas.save();
            canvas.translate(panX, panY);
            canvas.scale(zoom, zoom);
            canvas.drawBitmap(page, 0f, 0f, smooth);
            canvas.restore();
            if (sharp != null && sharpPage == state.page) {
                where.set(panX + state.pageLeft * zoom, panY + state.pageTop * zoom,
                        panX + (state.pageLeft + state.pageWidth) * zoom,
                        panY + (state.pageTop + state.pageHeight) * zoom);
                canvas.drawBitmap(sharp, null, where, smooth);
            }
            // The line of the page number stays where it is, on paper of its own.
            fill.setColor(state.paper);
            canvas.drawRect(0f, getHeight() - below - 34f * density, getWidth(), getHeight(), fill);
        } else if (whole) {
            canvas.drawBitmap(page, 0f, 0f, null);
        } else {
            // The screen was turned: the page of the old size, until the new one comes.
            where.set(0f, 0f, getWidth(), getHeight());
            canvas.drawBitmap(page, null, where, smooth);
        }
        foot(canvas);
        if (state.bookmarked) {
            // A ribbon at the top of a page that has a bookmark.
            float w = 11f * density, h = 22f * density, x = getWidth() - atRight - 30f * density;
            shape.rewind();
            shape.moveTo(x, 0f);
            shape.lineTo(x + w, 0f);
            shape.lineTo(x + w, h);
            shape.lineTo(x + w / 2f, h - 5f * density);
            shape.lineTo(x, h);
            shape.close();
            fill.setColor(state.link);
            canvas.drawPath(shape, fill);
        }
        if (state.selecting) {
            handle(canvas, state.fromX, state.fromY, true);
            handle(canvas, state.toX, state.toY, false);
        }
    }

    /** The line under the page: the time and the battery, the page number, the pages left in this part. */
    private void foot(Canvas canvas) {
        float line = getHeight() - below - 13f * density, side = 18f * density;
        words.setColor(state.muted);
        words.setTextAlign(Paint.Align.CENTER);
        canvas.drawText(state.label, getWidth() / 2f, line, words);
        words.setTextAlign(Paint.Align.LEFT);
        canvas.drawText(clock, atLeft + side, line, words);
        if (state.left > 0) {
            words.setTextAlign(Paint.Align.RIGHT);
            canvas.drawText("\u2192 " + state.left, getWidth() - atRight - side, line, words);
        }
    }

    /** A handle to draw the selection out by: a drop hanging under its end. */
    private void handle(Canvas canvas, float x, float y, boolean start) {
        if (x < 0) {
            return;
        }
        float r = 9f * density;
        float cx = start ? x - r : x + r, cy = y + r;
        fill.setColor(state.link);
        canvas.drawCircle(cx, cy, r, fill);
        // The corner of the drop that points at the text.
        canvas.drawRect(start ? x - r : x, y, start ? x : x + r, y + r, fill);
    }
}
