package it.golovchenko.cogitata;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

/**
 * Pictures of a strip of text, kept so that the screen can move them itself.
 *
 * Painting the text anew for every frame while it moves, and handing each picture to the
 * graphics chip, kept a processor busy all the time the strip moved. A picture of the strip
 * shows it through a window of so many rows; one taken with the strip moved on by as many
 * rows goes on exactly where the first ends. So a few pictures a window apart cover what the
 * reader can see and is about to see, and moving them takes no painting: only when the view
 * comes near the end of what is kept is one more asked for.
 *
 * This class decides which picture is wanted and where each is shown. It holds no screen: a
 * picture is whatever the view keeps ({@code P}), and places are counted along the strip in
 * pixels, as the core counts how far the strip has been moved ({@code State.travel}).
 */
final class Strip<P> {
    /** A picture, and where on the strip the top of its window is. */
    static final class Piece<P> {
        final double at;
        final P picture;
        final State state;

        Piece(double at, P picture, State state) {
            this.at = at;
            this.picture = picture;
            this.state = state;
        }
    }

    /** Pictures kept: the two the view can show parts of, and the one the reader is going towards. */
    static final int KEPT = 3;
    /** Places nearer than this are the same place. */
    private static final double NEAR = 0.5;
    /** The reader has turned round after going so far the other way: less is a finger that trembles. */
    private static final double TURN = 48;

    private final List<Piece<P>> pieces = new ArrayList<>();
    /** The height of the window: pictures are taken so far apart. */
    private final int rows;
    /** Where the strip was when it began to move: pictures are taken whole windows from here. */
    private final double base;
    /** Where the top of the view is now. */
    private double place;
    /** The ends of the strip, once they were met: the book begins and ends there. */
    private double least = Double.NEGATIVE_INFINITY, most = Double.POSITIVE_INFINITY;
    /** The places pictures were asked for and have not come from yet, in order. */
    private final ArrayDeque<Double> asked = new ArrayDeque<>();
    /** The reader last moved towards the beginning. */
    private boolean back;
    /** How far the view has gone against that since. */
    private double against;
    /** The strip has stopped: the picture of where it stopped is awaited, and ends all this. */
    private boolean settling;

    /** From the picture the reader has in view at rest. */
    Strip(P first, State state) {
        rows = Math.max(1, state.windowRows);
        base = place = state.travel;
        pieces.add(new Piece<>(base, first, state));
    }

    /** Move the view along the strip by so many pixels (less than 0: back). Returns how far it went. */
    double move(double by) {
        settling = false;
        double to = Math.max(least, Math.min(most, place + by));
        double went = to - place;
        if (went != 0 && went < 0 == back) {
            against = 0;
        } else if (went != 0) {
            against += Math.abs(went);
            if (against >= TURN) {
                back = !back;
                against = 0;
            }
        }
        place = to;
        return went;
    }

    double place() {
        return place;
    }

    /**
     * The strip has stopped. Returns the place a picture is to be taken at, which ends the
     * moving when it comes: a whole pixel from the others, so that the text stands in it as
     * it does in them and nothing jumps when it takes their place.
     */
    double settle() {
        place = Math.max(least, Math.min(most, base + Math.rint(place - base)));
        settling = true;
        asked.add(place);
        return place;
    }

    boolean settling() {
        return settling;
    }

    /**
     * The place a picture is wanted at next, or NaN: none while one is on its way. First
     * what the view shows - of that, the one the reader is going towards - then the one after.
     */
    double wanted() {
        if (!asked.isEmpty() || settling) {
            return Double.NaN;
        }
        for (double at : places()) {
            if (piece(at) == null) {
                asked.add(at);
                return at;
            }
        }
        return Double.NaN;
    }

    /**
     * The places pictures are wanted at, the most wanted first: whole windows from where the
     * strip began to move, and no further than the book goes.
     */
    private double[] places() {
        long first = (long) Math.floor((place - base) / rows);
        long[] order = back ? new long[] {first, first + 1, first - 1} : new long[] {first + 1, first, first + 2};
        double[] places = new double[order.length];
        for (int i = 0; i < order.length; i++) {
            places[i] = Math.max(least, Math.min(most, base + order[i] * (double) rows));
        }
        return places;
    }

    /**
     * The places a picture is kept for. A strip that has stopped wants the picture of where
     * it stopped before any other: that one ends the moving, so it is not let go for the
     * ones a window apart, though all of those may be kept. (It once was, and the strip
     * never ended: whatever the reader then changed of the look was painted and not shown.)
     * With it the two the view shows parts of until it comes; the one ahead is not gone to.
     */
    private double[] needs() {
        if (!settling) {
            return places();
        }
        double first = base + Math.floor((place - base) / rows) * rows;
        return new double[] {place, Math.max(least, Math.min(most, first)), Math.max(least, Math.min(most, first + rows))};
    }

    /**
     * A picture came. Returns the pictures that are no longer kept. `answer`: it is the one
     * that was asked for longest ago; one asked for elsewhere than it came from says where
     * the strip ends: the book goes no further. A picture that comes by itself is kept where
     * it belongs, and says nothing of that.
     */
    List<P> came(P picture, State state, boolean answer) {
        List<P> gone = new ArrayList<>();
        double at = state.travel;
        Double wanted = answer ? asked.poll() : null;
        if (wanted != null && at < wanted - NEAR) {
            most = Math.min(most, at);
        } else if (wanted != null && at > wanted + NEAR) {
            least = Math.max(least, at);
        }
        place = Math.max(least, Math.min(most, place));
        Piece<P> old = piece(at);
        if (old != null) {
            pieces.remove(old);
            if (old.picture != picture) {
                gone.add(old.picture);
            }
        }
        pieces.add(new Piece<>(at, picture, state));
        // Of those that are not wanted where they are, the furthest are let go. One that is
        // wanted is never let go for one that is not, or it would be asked for again at once,
        // and so on for ever: there are no more wanted places than pictures kept.
        double[] needs = needs();
        while (pieces.size() > KEPT) {
            Piece<P> furthest = null;
            for (Piece<P> piece : pieces) {
                boolean needed = false;
                for (double need : needs) {
                    needed |= Math.abs(piece.at - need) < NEAR;
                }
                if (!needed && (furthest == null || Math.abs(piece.at - place) > Math.abs(furthest.at - place))) {
                    furthest = piece;
                }
            }
            if (furthest == null) {
                break;
            }
            pieces.remove(furthest);
            gone.add(furthest.picture);
        }
        return gone;
    }

    /** Whether the picture of where the strip stopped has come: the moving is over. */
    boolean settled() {
        return settling && asked.isEmpty() && piece(place) != null;
    }

    /** The picture of the place the view is at, to the pixel, if there is one. */
    Piece<P> resting() {
        return piece(place);
    }

    /** The pictures kept, to be shown: each `at - place()` rows below the top of the window. */
    List<Piece<P>> pieces() {
        return pieces;
    }

    /** The picture the top of the view is in: what it says of the place is what the reader is told. */
    Piece<P> top() {
        Piece<P> best = pieces.get(0);
        for (Piece<P> piece : pieces) {
            boolean over = piece.at <= place + NEAR;
            boolean bestOver = best.at <= place + NEAR;
            if (over && (!bestOver || piece.at > best.at) || !over && !bestOver && piece.at < best.at) {
                best = piece;
            }
        }
        return best;
    }

    private Piece<P> piece(double at) {
        for (Piece<P> piece : pieces) {
            if (Math.abs(piece.at - at) < NEAR) {
                return piece;
            }
        }
        return null;
    }
}
