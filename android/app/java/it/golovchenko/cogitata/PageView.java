package it.golovchenko.cogitata;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.RectF;
import android.view.GestureDetector;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.view.ViewConfiguration;
import android.widget.OverScroller;

/**
 * The page, and the hand on it.
 *
 * It shows what the core painted and turns touches into what the reader
 * means: a tap, a turn of the page, a word held, two fingers apart, a
 * finger drawn along the edge. What is done about them is not decided
 * here ({@link Hand}).
 *
 * Where fixed pages (PDF, DjVu) are and how large is known to the core
 * alone. The hand only says what it did: moved them by so much, made
 * them larger by so much around a point. While two fingers are on the
 * page, the picture in hand is shown stretched; the core paints it anew,
 * sharp, when they are lifted.
 */
final class PageView extends View {
    /** What the reader's hand means. */
    interface Hand {
        void tap(float x, float y);

        void turn(boolean forward);

        /** A finger is held on the page: at a word. */
        void hold(float x, float y);

        /**
         * The selection is drawn out by one of its handles, from the point where its other end
         * is. `stays`: which end that is, 1 its start, 2 its end.
         */
        void from(float x, float y, int stays);

        /** ... and to a point, while the finger moves. */
        void drag(float x, float y);

        void lift(float x, float y);

        /** Two fingers on a book of text: so much larger or smaller. */
        void pinched(float factor);

        /** Fixed pages were moved under the finger, by pixels. */
        void moved(float dx, float dy);

        /** A picture of the strip of scrolled text is wanted, taken at a place on it. */
        void strip(double to);

        /**
         * Fixed pages are wanted larger (or smaller) by a factor, around a point. `then`, if
         * there is one, is told when the core has answered: the pages are shown at that
         * size by then, or are as they were.
         */
        void larger(float factor, float x, float y, Runnable then);

        /** Fixed pages are wanted as the reader has them fitted. */
        void fit();

        /** A finger moved along the left edge: so much brighter (a share of the height; less than 0 is darker). */
        void brighter(float by);

        /** The share of the finger's speed at which what it has thrown goes on. */
        float thrown();
    }

    /** Takes pictures that are no longer shown. */
    interface Spare {
        void give(Bitmap page);
    }

    /** How long a glide takes, in milliseconds: long enough for the eye to follow the line it was on. */
    private static final int GLIDE = 280;
    /** A second tap on fixed pages makes them so much larger. */
    private static final float DOUBLE_TAP = 2.2f;
    /** The share of the width, at the left, where a finger moved up or down changes the brightness. */
    private static final float EDGE = 0.13f;

    private final Paint smooth = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Paint words = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final RectF where = new RectF();
    private final GestureDetector gestures;
    private final ScaleGestureDetector scales;
    /** Carries pages on for a while after a finger has thrown them. */
    private final OverScroller thrown;
    private int thrownX, thrownY;
    private final float density;
    private final int slop;

    private Hand hand;
    private Bitmap page;
    private State state;
    /**
     * Scrolled text while it moves: pictures of it a window apart, which are moved here. The
     * text is painted once for every screen it goes, not once for every frame. `page` is
     * not shown, and not ours, while this is.
     */
    private Strip<Bitmap> strip;
    /** Pages that were thrown, or glide after a tap, are still going. */
    private boolean gliding;
    /** Where a picture that is no longer shown goes, to be painted on again. */
    private Spare spare;
    private final Rect from = new Rect(), to = new Rect();
    /** What the screen keeps for itself below the page, and at its sides. */
    private int below, atLeft, atRight;
    /** What stands beside the page number: the time, and how full the battery is, in hundredths (less than 0: not known). */
    private String clock = "";
    private int charge = -1;
    private final RectF cell = new RectF();

    /**
     * Two fingers on fixed pages: how much they stretched the picture in hand, and around
     * which point. It is shown so until the core has painted the pages at that size.
     */
    private final Stretch stretch = new Stretch();

    // The touch going on.
    private float downX, downY, pinch = 1f;
    private boolean holding, pinching, dimming;
    /** The stroke going on began where strokes are the system's: it moves nothing here. */
    private boolean systems;
    private int strokesTop, strokesBottom;
    /**
     * A handle hangs under its line and beside its letter: the finger on it is so much below
     * the text it means, and so much to its side.
     */
    private float under, aside;

    PageView(Context context) {
        super(context);
        density = getResources().getDisplayMetrics().density;
        slop = ViewConfiguration.get(context).getScaledTouchSlop();
        thrown = new OverScroller(context);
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
                if (fixed() && hand != null) {
                    if (state.enlarged) {
                        hand.fit();
                    } else {
                        hand.larger(DOUBLE_TAP, e.getX(), e.getY(), null);
                    }
                }
                return true;
            }

            @Override
            public void onLongPress(MotionEvent e) {
                if (hand != null && !pinching && !dimming) {
                    holding = true;
                    hand.hold(e.getX(), e.getY());
                }
            }

            @Override
            public boolean onScroll(MotionEvent first, MotionEvent now, float dx, float dy) {
                if (pinching || holding || systems) {
                    return true;
                }
                if (dimming) {
                    if (hand != null) {
                        hand.brighter(dy / Math.max(1, getHeight()));
                    }
                } else if (moves() && hand != null) {
                    // Like paper under the hand: it goes where the finger goes.
                    carry(-dx, -dy);
                }
                return true;
            }

            @Override
            public boolean onFling(MotionEvent first, MotionEvent last, float vx, float vy) {
                if (moves() && !pinching && !holding && !dimming && !systems) {
                    thrownX = thrownY = 0;
                    // (As fast as the reader has it: a share of the speed the finger had.)
                    float share = hand == null ? 1f : hand.thrown();
                    thrown.fling(0, 0, Math.round(vx * share), Math.round(vy * share), Integer.MIN_VALUE,
                            Integer.MAX_VALUE, Integer.MIN_VALUE, Integer.MAX_VALUE);
                    gliding = true;
                    postInvalidateOnAnimation();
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
                if (fixed()) {
                    stretch.hold();
                }
                return true;
            }

            @Override
            public boolean onScale(ScaleGestureDetector detector) {
                pinch *= detector.getScaleFactor();
                if (fixed()) {
                    // The picture in hand, stretched: the pages follow the fingers at once.
                    stretch.to(pinch, detector.getFocusX(), detector.getFocusY());
                    invalidate();
                }
                return true;
            }

            @Override
            public void onScaleEnd(ScaleGestureDetector detector) {
                // The picture stays stretched until the core has painted the pages at the size
                // the fingers left, or has left them as they were: not until the next touch.
                if (stretch.let() && hand != null) {
                    hand.larger(stretch.by(), stretch.x(), stretch.y(), PageView.this::answered);
                } else {
                    answered();
                    if (hand != null && !fixed() && Math.abs(pinch - 1f) > Stretch.SLIGHT) {
                        hand.pinched(pinch);
                    }
                }
            }
        });
    }

    /** The core has answered two fingers: what it painted is shown as it is. */
    private void answered() {
        stretch.answered();
        invalidate();
    }

    void setHand(Hand hand) {
        this.hand = hand;
    }

    void setSpare(Spare spare) {
        this.spare = spare;
    }

    private void give(Bitmap picture) {
        if (spare != null && picture != null) {
            spare.give(picture);
        }
    }

    /** What is at the top of the screen, and between which points of it the camera is. */
    private Top top = Top.of(Top.EMPTY, 0, 0, false, 0);
    private int cameraLeft, cameraRight;

    /** How high the line of the time and the page is at the top of the screen. */
    int lineHeight() {
        return Math.round(words.getTextSize() + 10f * density);
    }

    /** Whether that line has room at the top beside the camera: a page number of four digits, and the rest. */
    boolean lineFits(int width, int left, int right, int cameraLeft, int cameraRight) {
        return place(statusWidth("00:00 AM", "100%"), "8888 / 8888", width, left, right, cameraLeft, cameraRight) != null;
    }

    private float[] place(float first, String second, int width, int left, int right, int cameraLeft,
            int cameraRight) {
        float side = 18f * density;
        return Top.place(first, words.measureText(second), left + side, width - right - side,
                cameraLeft, cameraRight, 10f * density);
    }

    void setTop(Top top, int cameraLeft, int cameraRight) {
        this.top = top;
        this.cameraLeft = cameraLeft;
        this.cameraRight = cameraRight;
        invalidate();
    }

    /** How much of the foot of the page the line there takes. */
    private float footHeight() {
        return (top.line ? 14f : 34f) * density;
    }

    /** What the screen keeps for itself at the left, the right and below. */
    void setKept(int left, int right, int below) {
        this.atLeft = left;
        this.atRight = right;
        this.below = below;
        invalidate();
    }

    /** How far from the top and the bottom of the screen a stroke that begins there is the system's. */
    void setStrokes(int top, int bottom) {
        strokesTop = top;
        strokesBottom = bottom;
    }

    void setClock(String clock, int charge) {
        if (!clock.equals(this.clock) || charge != this.charge) {
            this.clock = clock;
            this.charge = charge;
            invalidate();
        }
    }

    /** How wide the time is, with the battery beside it if the device says how full that is. */
    private float statusWidth(String time, String full) {
        float width = words.measureText(time);
        return full == null ? width : width + (10f + 16.5f + 4f) * density + words.measureText(full);
    }

    /**
     * Draw the time from a point on, and after it a small battery, filled as far as it is
     * charged, with the number: the picture says what the number is of.
     */
    private void status(Canvas canvas, float x, float line) {
        words.setColor(state.muted);
        words.setTextAlign(Paint.Align.LEFT);
        canvas.drawText(clock, x, line, words);
        if (charge < 0) {
            return;
        }
        float left = x + words.measureText(clock) + 10f * density, high = 8f * density, wide = 15f * density;
        float top = line - high - 0.5f * density, edge = density;
        fill.setColor(state.muted);
        fill.setStyle(Paint.Style.STROKE);
        fill.setStrokeWidth(edge);
        cell.set(left + edge / 2f, top + edge / 2f, left + wide - edge / 2f, top + high - edge / 2f);
        canvas.drawRoundRect(cell, 1.5f * density, 1.5f * density, fill);
        fill.setStyle(Paint.Style.FILL);
        // Its pole, and what is in it.
        canvas.drawRect(left + wide, top + high / 4f, left + wide + 1.5f * density, top + high * 3f / 4f, fill);
        float room = wide - 4f * edge;
        canvas.drawRect(left + 2f * edge, top + 2f * edge, left + 2f * edge + room * charge / 100f, top + high - 2f * edge,
                fill);
        canvas.drawText(charge + "%", left + 16.5f * density + 4f * density, line, words);
    }

    /**
     * Show a page; the one shown before goes back, to be painted on again. `answer`: it is
     * a picture of the strip that was asked for.
     */
    void show(Bitmap next, State now, boolean answer) {
        boolean fits = next.getWidth() == getWidth() && next.getHeight() == getHeight();
        if (strip != null && fits && now.windowRows > 0) {
            // A picture of the strip: it is kept where it belongs. The one of the place the
            // strip stopped at ends the moving, and is the page again.
            for (Bitmap gone : strip.came(next, now, answer)) {
                give(gone);
            }
            if (strip.settled()) {
                Strip.Piece<Bitmap> last = strip.resting();
                for (Strip.Piece<Bitmap> piece : strip.pieces()) {
                    if (piece != last) {
                        give(piece.picture);
                    }
                }
                strip = null;
                page = last.picture;
                state = last.state;
            } else {
                state = strip.top().state;
                pump();
            }
            invalidate();
            return;
        }
        // (Text that is not scrolled any more, or a view of another size: no strip.)
        dropStrip(next);
        Bitmap before = page;
        page = next;
        state = now;
        // (A picture that comes while two fingers hold the pages, or before the core has
        // answered them, is shown stretched as the one before it.)
        stretch.shown();
        invalidate();
        if (before != next) {
            give(before);
        }
    }

    /** Let go of the pictures of the strip, but for one. */
    private void dropStrip(Bitmap but) {
        if (strip == null) {
            return;
        }
        for (Strip.Piece<Bitmap> piece : strip.pieces()) {
            if (piece.picture != but) {
                give(piece.picture);
            }
        }
        strip = null;
        gliding = false;
    }

    /** Whether scrolled text is moved here, by pictures of it, and not painted anew as it moves. */
    private boolean slides() {
        if (hand == null || state == null || !state.moves || state.fixedPages || state.windowRows <= 0) {
            return false;
        }
        return strip != null || page != null && page.getWidth() == getWidth() && page.getHeight() == getHeight();
    }

    /**
     * What is read is moved, by the hand or by having been thrown: `dy` as the finger goes,
     * down being more than nothing. Scrolled text is moved here; fixed pages by the core.
     */
    private void carry(float dx, float dy) {
        if (!slides()) {
            if (hand != null) {
                hand.moved(dx, dy);
            }
            return;
        }
        if (strip == null) {
            strip = new Strip<>(page, state);
            page = null;
        }
        double went = strip.move(-dy);
        if (Math.abs(went + dy) > 0.5 && !thrown.isFinished()) {
            // The book ends here: what was thrown stops.
            thrown.forceFinished(true);
        }
        state = strip.top().state;
        pump();
        invalidate();
    }

    /** Have the picture taken that the strip wants next, if it wants one. */
    private void pump() {
        double at = strip.wanted();
        if (!Double.isNaN(at) && hand != null) {
            hand.strip(at);
        }
    }

    /** The strip has stopped moving: the picture of where it stopped is the page from then on. */
    private void rest() {
        if (strip != null && !strip.settling() && hand != null) {
            hand.strip(strip.settle());
        }
    }

    /**
     * Something is about to be asked of the book: the strip is put where the reader sees it
     * first, so that a tap, a search or a bookmark means that place.
     */
    void settleNow() {
        if (strip != null) {
            thrown.forceFinished(true);
            gliding = false;
            rest();
        }
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        super.onSizeChanged(w, h, oldw, oldh);
        // Pictures of another size are no strip: the one in view stays until the new page comes.
        endStrip();
    }

    /**
     * The text was laid out anew - for another look, say: the pictures of the strip show it
     * as it was, and are let go. (Kept, they stayed in view beside the new ones for as long
     * as the reader went on moving the text.) The next page that comes is the page.
     */
    void relaid() {
        thrown.forceFinished(true);
        endStrip();
    }

    /** Let go of the strip, if there is one: the picture at the top of the view is the page until another comes. */
    private void endStrip() {
        if (strip != null) {
            Strip.Piece<Bitmap> top = strip.top();
            dropStrip(top.picture);
            page = top.picture;
            state = top.state;
        }
    }

    State state() {
        return state;
    }

    private boolean fixed() {
        return state != null && state.fixedPages;
    }

    /** Whether what is read lies on a strip that moves under the finger: fixed pages, or scrolled text. */
    private boolean moves() {
        return state != null && state.moves;
    }

    /**
     * Move the strip by so many pixels, gliding: what a tap at a side does
     * to scrolled text. A glide still going is finished at once first, so
     * that two taps are two steps.
     */
    void glide(float dy) {
        if (!thrown.isFinished()) {
            int rest = thrown.getFinalY() - thrown.getCurrY();
            thrown.forceFinished(true);
            if (rest != 0) {
                carry(0f, rest);
            }
        }
        thrownX = thrownY = 0;
        thrown.startScroll(0, 0, 0, Math.round(dy), GLIDE);
        gliding = true;
        postInvalidateOnAnimation();
    }

    /** Pages that were thrown go on, slower and slower, a frame at a time. */
    @Override
    public void computeScroll() {
        if (thrown.isFinished() || !thrown.computeScrollOffset()) {
            if (gliding) {
                gliding = false;
                rest();
            }
            return;
        }
        int x = thrown.getCurrX(), y = thrown.getCurrY();
        if (hand != null && moves() && (x != thrownX || y != thrownY)) {
            carry(x - thrownX, y - thrownY);
        }
        thrownX = x;
        thrownY = y;
        postInvalidateOnAnimation();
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
            // A finger on pages that were thrown stops them.
            thrown.forceFinished(true);
            boolean large = fixed() && state.enlarged;
            // (Text that is scrolled is moved by the same stroke up and down: the edge that
            // is for the brightness is half as wide there, and the rest is for the text.)
            float edge = moves() && !fixed() ? EDGE / 2f : EDGE;
            // (Counted on the whole screen, which the page may not fill.)
            systems = Zones.systems(event.getRawY(), getRootView().getHeight(), strokesTop, strokesBottom);
            dimming = !systems && !large && downX < getWidth() * edge && handleAt(downX, downY) == 0;
            // A handle of the selection taken hold of: the selection is
            // drawn out anew from its other end.
            int handle = handleAt(downX, downY);
            under = aside = 0f;
            if (handle != 0 && hand != null) {
                holding = true;
                under = 16f * density;
                float lift = 6f * density;
                if (fixed()) {
                    // The lines of a page may be a few pixels high, and its letters as narrow:
                    // the finger means the very end it took, a little above the foot of its line.
                    under = downY - (handle == 1 ? state.fromY : state.toY) + 2f * density;
                    aside = downX - (handle == 1 ? state.fromX : state.toX);
                    hand.from(downX - aside, downY - under, handle == 1 ? 2 : 1);
                } else if (handle == 1 && state.toX >= 0) {
                    hand.from(state.toX - 2f, state.toY - lift, 2);
                } else if (handle == 2 && state.fromX >= 0) {
                    hand.from(state.fromX + 2f, state.fromY - lift, 1);
                }
                return true;
            }
        }
        if (holding) {
            // Only the selection is drawn out: no tap, no turn of the page.
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_MOVE:
                    if (hand != null) {
                        hand.drag(event.getX() - aside, event.getY() - under);
                    }
                    break;
                case MotionEvent.ACTION_UP:
                    if (hand != null) {
                        hand.lift(event.getX() - aside, event.getY() - under);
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
        if (event.getActionMasked() == MotionEvent.ACTION_UP && !pinching && !systems && hand != null) {
            // A stroke to the side turns the page, as paper is turned.
            float dx = event.getX() - downX, dy = event.getY() - downY;
            boolean across = Math.abs(dx) > 40f * density && Math.abs(dx) > 1.5f * Math.abs(dy);
            if (across && !moves()) {
                hand.turn(dx < 0);
            }
        }
        int ended = event.getActionMasked();
        if ((ended == MotionEvent.ACTION_UP || ended == MotionEvent.ACTION_CANCEL) && thrown.isFinished()) {
            // The finger let go of the strip without throwing it: it has stopped.
            rest();
        }
        return true;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (strip != null) {
            strip(canvas);
            return;
        }
        if (page == null || state == null) {
            return;
        }
        canvas.drawColor(state.paper);
        boolean whole = page.getWidth() == getWidth() && page.getHeight() == getHeight();
        if (stretch.on() && whole) {
            canvas.save();
            canvas.scale(stretch.by(), stretch.by(), stretch.x(), stretch.y());
            canvas.drawBitmap(page, 0f, 0f, smooth);
            canvas.restore();
            // The line of the page number stays where it is, on paper of its own.
            fill.setColor(state.paper);
            canvas.drawRect(0f, getHeight() - below - footHeight(), getWidth(), getHeight(), fill);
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
            // (Under what stands at the top, if anything does.)
            float y = top.line || !top.clock ? top.kept : 0f;
            shape.moveTo(x, y);
            shape.lineTo(x + w, y);
            shape.lineTo(x + w, y + h);
            shape.lineTo(x + w / 2f, y + h - 5f * density);
            shape.lineTo(x, y + h);
            shape.close();
            fill.setColor(state.link);
            canvas.drawPath(shape, fill);
        }
        if (state.selecting) {
            handle(canvas, state.fromX, state.fromY, true);
            handle(canvas, state.toX, state.toY, false);
        }
    }

    /**
     * Scrolled text that moves: the pictures of the strip, each where it belongs, seen
     * through the window the text has. Around it, the margins of the picture the top of the
     * view is in, with the line that says how far the reader is.
     */
    private void strip(Canvas canvas) {
        Strip.Piece<Bitmap> top = strip.top();
        state = top.state;
        int first = state.windowTop, rows = state.windowRows, w = getWidth(), h = getHeight();
        canvas.drawColor(state.paper);
        from.set(0, 0, w, first);
        canvas.drawBitmap(top.picture, from, from, null);
        from.set(0, first + rows, w, h);
        canvas.drawBitmap(top.picture, from, from, null);
        canvas.save();
        canvas.clipRect(0, first, w, first + rows);
        from.set(0, first, w, first + rows);
        for (Strip.Piece<Bitmap> piece : strip.pieces()) {
            int y = first + (int) Math.rint(piece.at - strip.place());
            if (y > first - rows && y < first + rows && !piece.picture.isRecycled()) {
                to.set(0, y, w, y + rows);
                canvas.drawBitmap(piece.picture, from, to, null);
            }
        }
        canvas.restore();
        foot(canvas);
    }

    /** The line under the page: the time and the battery, the page number, the pages left in this part. */
    private void foot(Canvas canvas) {
        if (top.line) {
            head(canvas);
            return;
        }
        float line = getHeight() - below - 13f * density, side = 18f * density;
        words.setColor(state.muted);
        words.setTextAlign(Paint.Align.CENTER);
        canvas.drawText(state.label, getWidth() / 2f, line, words);
        if (top.clock) {
            status(canvas, atLeft + side, line);
        }
        if (state.left > 0) {
            words.setTextAlign(Paint.Align.RIGHT);
            canvas.drawText("\u2192 " + state.left, getWidth() - atRight - side, line, words);
        }
    }

    /** The same line at the top of the screen, beside the camera: as much of it as there is room for. */
    private void head(Canvas canvas) {
        float line = top.kept / 2f - (words.ascent() + words.descent()) / 2f;
        String[] ends = {state.label + (state.left > 0 ? "   \u2192 " + state.left : ""), state.label};
        for (String end : ends) {
            for (boolean time : new boolean[] {true, false}) {
                float begin = time ? statusWidth(clock, charge < 0 ? null : charge + "%") : 0f;
                float[] at = place(begin, end, getWidth(), atLeft, atRight, cameraLeft, cameraRight);
                if (at != null) {
                    if (time) {
                        status(canvas, at[0], line);
                    }
                    words.setColor(state.muted);
                    words.setTextAlign(Paint.Align.RIGHT);
                    canvas.drawText(end, at[1], line, words);
                    return;
                }
            }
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
