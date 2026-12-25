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
 * means: a tap, a turn of the page, a word held, two fingers apart. What
 * is done about them is not decided here ({@link Hand}).
 *
 * A fixed page (PDF, DjVu) can be made larger by two fingers or a double
 * tap. It is shown stretched at once, and painted anew, sharp, a moment
 * later.
 */
final class PageView extends View {
    /** What the reader's hand means. */
    interface Hand {
        void tap(float x, float y);

        void turn(boolean forward);

        /** A finger is held on the page: at a word, in a book of text. */
        void hold(float x, float y);

        /** ... and moved while held. */
        void drag(float x, float y);

        void lift(float x, float y);

        /** Two fingers on a book of text: so much larger or smaller. */
        void pinched(float factor);

        /** A fixed page is wanted at a larger size. */
        void larger(int page, int width, int height);
    }

    private static final float MOST_ZOOM = 6f;
    /** The most points a page is painted with when it is made larger. */
    private static final long MOST_POINTS = 12_000_000L;

    private final Paint smooth = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Paint words = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint ribbon = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final RectF where = new RectF();
    private final GestureDetector gestures;
    private final ScaleGestureDetector scales;
    private final float density;
    private final int slop;

    private Hand hand;
    private Bitmap page;
    private State state;
    /** What the screen keeps for itself below the page. */
    private int below;

    // A fixed page made larger: how much, and where its corner is.
    private float zoom = 1f, panX, panY;
    private Bitmap sharp;
    private int sharpPage = -1;

    // The touch going on.
    private float downX, downY, pinch = 1f;
    private boolean holding, pinching, moved;

    PageView(Context context) {
        super(context);
        density = getResources().getDisplayMetrics().density;
        slop = ViewConfiguration.get(context).getScaledTouchSlop();
        words.setTextAlign(Paint.Align.CENTER);
        words.setTextSize(12f * getResources().getDisplayMetrics().scaledDensity);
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
                    zoomTo(zoom > 1f ? 1f : 2.5f, e.getX(), e.getY());
                    sharpen();
                }
                return true;
            }

            @Override
            public void onLongPress(MotionEvent e) {
                if (!fixed() && hand != null && !pinching) {
                    holding = true;
                    hand.hold(e.getX(), e.getY());
                }
            }

            @Override
            public boolean onScroll(MotionEvent first, MotionEvent now, float dx, float dy) {
                if (zoom > 1f && !pinching) {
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

    void setBelow(int below) {
        this.below = below;
    }

    /** Show a page; the one shown before comes back, to be painted on again. */
    Bitmap show(Bitmap next, State now) {
        Bitmap before = page;
        boolean other = state == null || state.page != now.page || state.pageWidth != now.pageWidth
                || next.getWidth() != getWidth();
        page = next;
        state = now;
        gestures.setIsLongpressEnabled(!now.fixedPages);
        if (other) {
            unzoom();
        }
        invalidate();
        return before == next ? null : before;
    }

    State state() {
        return state;
    }

    boolean zoomed() {
        return zoom > 1f;
    }

    void unzoom() {
        zoom = 1f;
        panX = panY = 0f;
        if (sharp != null) {
            sharp.recycle();
            sharp = null;
        }
        sharpPage = -1;
        invalidate();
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

    /** Make the page so large, keeping the point under the fingers where it is. */
    private void zoomTo(float wanted, float x, float y) {
        float next = Math.max(1f, Math.min(MOST_ZOOM, wanted));
        panX = x - (x - panX) * next / zoom;
        panY = y - (y - panY) * next / zoom;
        zoom = next;
        if (zoom == 1f) {
            unzoom();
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

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        scales.onTouchEvent(event);
        gestures.onTouchEvent(event);
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                downX = event.getX();
                downY = event.getY();
                holding = pinching = moved = false;
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                moved = true;
                break;
            case MotionEvent.ACTION_MOVE:
                if (holding && hand != null) {
                    hand.drag(event.getX(), event.getY());
                }
                if (Math.abs(event.getX() - downX) > slop || Math.abs(event.getY() - downY) > slop) {
                    moved = true;
                }
                break;
            case MotionEvent.ACTION_UP:
                if (holding && hand != null) {
                    hand.lift(event.getX(), event.getY());
                } else if (!pinching && zoom == 1f && hand != null) {
                    // A stroke to the side turns the page, as paper is turned.
                    float dx = event.getX() - downX, dy = event.getY() - downY;
                    if (Math.abs(dx) > 40f * density && Math.abs(dx) > 1.5f * Math.abs(dy)) {
                        hand.turn(dx < 0);
                    }
                }
                holding = false;
                break;
            case MotionEvent.ACTION_CANCEL:
                holding = false;
                break;
            default:
                break;
        }
        return true;
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldW, int oldH) {
        unzoom();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (page == null || state == null) {
            return;
        }
        canvas.drawColor(state.paper);
        if (zoom > 1f) {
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
            return;
        }
        if (page.getWidth() == getWidth() && page.getHeight() == getHeight()) {
            canvas.drawBitmap(page, 0f, 0f, null);
        } else {
            // The screen was turned: the page of the old size, until the new one comes.
            where.set(0f, 0f, getWidth(), getHeight());
            canvas.drawBitmap(page, null, where, smooth);
        }
        words.setColor(state.muted);
        canvas.drawText(state.label, getWidth() / 2f, getHeight() - below - 13f * density, words);
        if (state.bookmarked) {
            // A ribbon at the top of a page that has a bookmark.
            float w = 11f * density, h = 22f * density, x = getWidth() - 30f * density;
            shape.rewind();
            shape.moveTo(x, 0f);
            shape.lineTo(x + w, 0f);
            shape.lineTo(x + w, h);
            shape.lineTo(x + w / 2f, h - 5f * density);
            shape.lineTo(x, h);
            shape.close();
            ribbon.setColor(state.link);
            canvas.drawPath(shape, ribbon);
        }
    }
}
