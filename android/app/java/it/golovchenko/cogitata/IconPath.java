package it.golovchenko.cogitata;

import java.util.ArrayList;
import java.util.List;

/**
 * The outline of a sign, read from the words it is written in ("M2,19L2,5A1,1 0 0 1 3,4...").
 *
 * The signs of the app are vector drawings, which Android draws by itself from 5.0 on. For
 * the systems before that they are drawn by us, from the same files. Here the words are
 * made into four plain steps - move, line, curve, close - with every place counted from the
 * corner of the drawing: what is relative is made absolute, a quadratic curve is written as
 * a cubic one, and an arc as up to four curves.
 */
final class IconPath {
    static final int MOVE = 0, LINE = 1, CURVE = 2, CLOSE = 3;

    /** The steps, and their numbers one after the other: two for a move or a line, six for a curve, none to close. */
    final int[] steps;
    final float[] numbers;

    private IconPath(int[] steps, float[] numbers) {
        this.steps = steps;
        this.numbers = numbers;
    }

    private static final class Reader {
        private final String words;
        private int at;

        Reader(String words) {
            this.words = words;
        }

        private void pass() {
            while (at < words.length() && (words.charAt(at) == ',' || Character.isWhitespace(words.charAt(at)))) {
                at++;
            }
        }

        /** The letter that begins the next step, or 0 if a number follows (the step before is repeated), or -1 at the end. */
        int letter() {
            pass();
            if (at >= words.length()) {
                return -1;
            }
            char next = words.charAt(at);
            if (Character.isLetter(next) && next != 'e' && next != 'E') {
                at++;
                return next;
            }
            return 0;
        }

        float number() {
            pass();
            int from = at;
            if (at < words.length() && (words.charAt(at) == '-' || words.charAt(at) == '+')) {
                at++;
            }
            boolean point = false;
            while (at < words.length()) {
                char c = words.charAt(at);
                if (c == '.' && !point) {
                    point = true;
                } else if ((c == 'e' || c == 'E') && at + 1 < words.length()) {
                    // An exponent, with its own sign.
                    if (words.charAt(at + 1) == '-' || words.charAt(at + 1) == '+') {
                        at++;
                    }
                } else if (c < '0' || c > '9') {
                    break;
                }
                at++;
            }
            try {
                return Float.parseFloat(words.substring(from, at));
            } catch (NumberFormatException e) {
                // What is no number ends the outline: the rest of the words is left unread.
                at = words.length();
                return 0f;
            }
        }

        /** One of the two yes-or-no marks of an arc, which may stand without a space after it. */
        boolean mark() {
            pass();
            if (at < words.length() && (words.charAt(at) == '0' || words.charAt(at) == '1')) {
                return words.charAt(at++) == '1';
            }
            return number() != 0f;
        }
    }

    static IconPath of(String words) {
        List<Integer> steps = new ArrayList<>();
        List<Float> numbers = new ArrayList<>();
        Reader in = new Reader(words == null ? "" : words);
        float x = 0, y = 0, startX = 0, startY = 0;
        int step = 0;
        for (int letter = in.letter(); letter >= 0; letter = in.letter()) {
            if (letter != 0) {
                step = letter;
            } else if (step == 'M') {
                // After a move, more pairs of numbers are lines.
                step = 'L';
            } else if (step == 'm') {
                step = 'l';
            } else if (step == 0 || step == 'Z' || step == 'z') {
                break;
            }
            boolean relative = Character.isLowerCase(step);
            float fromX = relative ? x : 0, fromY = relative ? y : 0;
            switch (Character.toUpperCase(step)) {
                case 'M':
                    x = startX = fromX + in.number();
                    y = startY = fromY + in.number();
                    add(steps, numbers, MOVE, x, y);
                    break;
                case 'L':
                    x = fromX + in.number();
                    y = fromY + in.number();
                    add(steps, numbers, LINE, x, y);
                    break;
                case 'H':
                    x = fromX + in.number();
                    add(steps, numbers, LINE, x, y);
                    break;
                case 'V':
                    y = fromY + in.number();
                    add(steps, numbers, LINE, x, y);
                    break;
                case 'C': {
                    float ax = fromX + in.number(), ay = fromY + in.number();
                    float bx = fromX + in.number(), by = fromY + in.number();
                    x = fromX + in.number();
                    y = fromY + in.number();
                    add(steps, numbers, CURVE, ax, ay, bx, by, x, y);
                    break;
                }
                case 'Q': {
                    float qx = fromX + in.number(), qy = fromY + in.number();
                    float toX = fromX + in.number(), toY = fromY + in.number();
                    // The same curve with two handles, each two thirds of the way to the one it had.
                    add(steps, numbers, CURVE, x + (qx - x) * 2 / 3, y + (qy - y) * 2 / 3, toX + (qx - toX) * 2 / 3,
                            toY + (qy - toY) * 2 / 3, toX, toY);
                    x = toX;
                    y = toY;
                    break;
                }
                case 'A': {
                    float rx = in.number(), ry = in.number(), turned = in.number();
                    boolean large = in.mark(), onwards = in.mark();
                    float toX = fromX + in.number(), toY = fromY + in.number();
                    arc(steps, numbers, x, y, rx, ry, turned, large, onwards, toX, toY);
                    x = toX;
                    y = toY;
                    break;
                }
                case 'Z':
                    steps.add(CLOSE);
                    x = startX;
                    y = startY;
                    break;
                default:
                    // A step that is not known: the outline ends here.
                    return made(steps, numbers);
            }
        }
        return made(steps, numbers);
    }

    private static IconPath made(List<Integer> steps, List<Float> numbers) {
        int[] s = new int[steps.size()];
        for (int i = 0; i < s.length; i++) {
            s[i] = steps.get(i);
        }
        float[] n = new float[numbers.size()];
        for (int i = 0; i < n.length; i++) {
            n[i] = numbers.get(i);
        }
        return new IconPath(s, n);
    }

    private static void add(List<Integer> steps, List<Float> numbers, int step, float... of) {
        steps.add(step);
        for (float number : of) {
            numbers.add(number);
        }
    }

    /** An arc of an ellipse from one point to another, as curves: none is more than a quarter turn. */
    private static void arc(List<Integer> steps, List<Float> numbers, float x0, float y0, float rx, float ry,
            float turned, boolean large, boolean onwards, float x, float y) {
        if (x0 == x && y0 == y) {
            return;
        }
        rx = Math.abs(rx);
        ry = Math.abs(ry);
        if (rx == 0 || ry == 0) {
            add(steps, numbers, LINE, x, y);
            return;
        }
        double phi = Math.toRadians(turned), cos = Math.cos(phi), sin = Math.sin(phi);
        double dx = (x0 - x) / 2.0, dy = (y0 - y) / 2.0;
        double px = cos * dx + sin * dy, py = -sin * dx + cos * dy;
        // Radii too small to reach are made just large enough.
        double reach = px * px / (rx * (double) rx) + py * py / (ry * (double) ry);
        double a = rx, b = ry;
        if (reach > 1) {
            a *= Math.sqrt(reach);
            b *= Math.sqrt(reach);
        }
        double under = a * a * py * py + b * b * px * px;
        double root = under == 0 ? 0 : Math.sqrt(Math.max(0, (a * a * b * b - under) / under));
        if (large == onwards) {
            root = -root;
        }
        double cxp = root * a * py / b, cyp = -root * b * px / a;
        double cx = cos * cxp - sin * cyp + (x0 + x) / 2.0, cy = sin * cxp + cos * cyp + (y0 + y) / 2.0;
        double from = Math.atan2((py - cyp) / b, (px - cxp) / a);
        double sweep = Math.atan2((-py - cyp) / b, (-px - cxp) / a) - from;
        if (onwards && sweep < 0) {
            sweep += 2 * Math.PI;
        } else if (!onwards && sweep > 0) {
            sweep -= 2 * Math.PI;
        }
        int pieces = Math.max(1, (int) Math.ceil(Math.abs(sweep) / (Math.PI / 2) - 1e-9));
        double each = sweep / pieces, handle = 4.0 / 3.0 * Math.tan(each / 4);
        for (int i = 0; i < pieces; i++) {
            double t0 = from + i * each, t1 = t0 + each;
            double c0 = Math.cos(t0), s0 = Math.sin(t0), c1 = Math.cos(t1), s1 = Math.sin(t1);
            double ax = c0 - handle * s0, ay = s0 + handle * c0, bx = c1 + handle * s1, by = s1 - handle * c1;
            // The last one ends where the words say, to the last digit.
            float endX = i == pieces - 1 ? x : (float) (cx + a * cos * c1 - b * sin * s1);
            float endY = i == pieces - 1 ? y : (float) (cy + a * sin * c1 + b * cos * s1);
            add(steps, numbers, CURVE, (float) (cx + a * cos * ax - b * sin * ay), (float) (cy + a * sin * ax + b * cos * ay),
                    (float) (cx + a * cos * bx - b * sin * by), (float) (cy + a * sin * bx + b * cos * by), endX, endY);
        }
    }
}
