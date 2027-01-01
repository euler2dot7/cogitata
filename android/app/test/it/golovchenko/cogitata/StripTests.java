package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

import java.util.List;

/** Which pictures of a strip of text are kept and asked for, and where each is shown. */
final class StripTests {
    private StripTests() {}

    /** What the core says of a picture taken with the strip moved so far: a window of 1000 rows from row 40. */
    static State at(double travel) {
        String[] f = StateTests.record("1 / 9", Wire.Flag.MOVES, "").split(Wire.FIELD, -1);
        f[Wire.Field.WINDOW] = "40 1000";
        f[Wire.Field.TRAVEL] = String.format(java.util.Locale.ROOT, "%.2f", travel);
        return new State(String.join(Wire.FIELD, f));
    }

    private static String kept(Strip<String> strip) {
        java.util.List<String> names = new java.util.ArrayList<>();
        for (Strip.Piece<String> piece : strip.pieces()) {
            names.add(piece.picture);
        }
        java.util.Collections.sort(names);
        return String.join(" ", names);
    }

    static void all() {
        check("N9 D35 the core's window and travel are read from its record", () -> {
            State state = at(2500.25);
            same("40 1000 2500.25", state.windowTop + " " + state.windowRows + " " + state.travel);
            State none = new State(StateTests.record("1 / 9", 0, ""));
            same("0 0 0.0", none.windowTop + " " + none.windowRows + " " + none.travel);
        });
        check("N9 D35 a strip that moves asks for the picture the reader is going towards, one at a time", () -> {
            Strip<String> strip = new Strip<>("p500", at(500));
            // Nothing moved yet: the next window is wanted all the same, and only that.
            same(1500.0, strip.wanted());
            same(true, Double.isNaN(strip.wanted()));
            same(0, strip.came("p1500", at(1500), true).size());
            // Then the one after it, a window further.
            same(2500.0, strip.wanted());
            same(0, strip.came("p2500", at(2500), true).size());
            same(true, Double.isNaN(strip.wanted()));
            // The view moves on within the first window: all that it shows is there.
            same(700.0, strip.move(700));
            same(1200.0, strip.place());
            same(true, Double.isNaN(strip.wanted()));
            same("p500", strip.top().picture);
            // Into the second: the fourth is wanted, and the first is let go when it comes.
            strip.move(400);
            same("p1500", strip.top().picture);
            same(3500.0, strip.wanted());
            List<String> gone = strip.came("p3500", at(3500), true);
            same("[p500]", gone.toString());
            same("p1500 p2500 p3500", kept(strip));
        });
        check("N9 D35 a reader who turns round is given the picture before", () -> {
            // Sixty rows back: the window before is in view at once, and wanted first.
            Strip<String> strip = new Strip<>("p5000", at(5000));
            strip.move(-60);
            same(4000.0, strip.wanted());
            // With the one after in hand, turned round: the same, and then the one before that.
            Strip<String> again = new Strip<>("p5000", at(5000));
            again.came("p6000", at(6000), true);
            again.move(-60);
            same(4000.0, again.wanted());
            again.came("p4000", at(4000), true);
            same("p4000", again.top().picture);
            same(3000.0, again.wanted());
        });
        check("N9 D35 where the book ends the strip goes no further", () -> {
            Strip<String> strip = new Strip<>("p0", at(0));
            same(1000.0, strip.wanted());
            // The core could move it 300 only: that is the end.
            strip.came("p300", at(300), true);
            same(300.0, strip.move(5000));
            same(300.0, strip.place());
            same(true, Double.isNaN(strip.wanted()));
            // And it begins where it began.
            strip.move(-250);
            same(-1000.0, strip.wanted());
            strip.came("p0again", at(0), true);
            same(-50.0, strip.move(-900));
            same(0.0, strip.place());
        });
        check("N9 D35 a strip that stops has the picture of where it stopped taken, a whole pixel from the others", () -> {
            Strip<String> strip = new Strip<>("p500.25", at(500.25));
            strip.wanted();
            strip.came("p1500.25", at(1500.25), true);
            strip.move(333.6);
            same(false, strip.settling());
            same(834.25, strip.settle());
            same(true, strip.settling());
            same(false, strip.settled());
            same(true, Double.isNaN(strip.wanted()));
            strip.came("rest", at(834.25), true);
            same(true, strip.settled());
            same("rest", strip.resting().picture);
        });
        check("N9 D35 a strip that stops with all its pictures kept keeps the one of where it stopped (it once let it go, and never ended)", () -> {
            // As on the phone: the pictures of this window and of the two after it are kept,
            // all three wanted where they are, and the strip is stopped within the first.
            Strip<String> strip = new Strip<>("p0", at(0));
            strip.came("p1000", at(strip.wanted()), true);
            strip.came("p2000", at(strip.wanted()), true);
            strip.move(233);
            same(233.0, strip.settle());
            List<String> gone = strip.came("rest", at(233), true);
            same(true, strip.settled());
            same("rest", strip.resting().picture);
            same(false, gone.contains("rest"));
            // No more are kept for it than before.
            same(true, strip.pieces().size() <= Strip.KEPT);
        });
        check("N9 D35 a picture that comes by itself where the strip stopped is the one awaited there (another look, say)", () -> {
            Strip<String> strip = new Strip<>("p0", at(0));
            strip.came("p1000", at(strip.wanted()), true);
            strip.came("p2000", at(strip.wanted()), true);
            strip.move(233);
            strip.settle();
            // The reader chose larger letters as the strip stopped: the page as it was comes,
            // and then the page as it is now, unasked.
            strip.came("rest", at(233), true);
            List<String> gone = strip.came("relaid", at(233), false);
            same(true, strip.settled());
            same("relaid", strip.resting().picture);
            same(true, gone.contains("rest"));
        });
        check("N9 D35 stopped again and again before the first picture came, the strip keeps what is in view", () -> {
            Strip<String> strip = new Strip<>("p0", at(0));
            strip.came("p1000", at(strip.wanted()), true);
            strip.came("p2000", at(strip.wanted()), true);
            for (double by : new double[] {100, 100, 200}) {
                strip.move(by);
                strip.settle();
            }
            // The pictures of the first two stops come: the view, at 400, still shows the
            // windows it lies in, and the place it stopped at last is awaited.
            strip.came("p100", at(100), true);
            strip.came("p200", at(200), true);
            same(false, strip.settled());
            same(true, kept(strip).contains("p0 ") && kept(strip).contains("p1000"));
            strip.came("rest", at(400), true);
            same(true, strip.settled());
            same("rest", strip.resting().picture);
        });
        check("N9 D35 stopped while a picture is on its way: that one comes first, and is not taken for the end", () -> {
            Strip<String> strip = new Strip<>("p0", at(0));
            same(1000.0, strip.wanted());
            strip.move(120);
            same(120.0, strip.settle());
            strip.came("p1000", at(1000), true);
            same(false, strip.settled());
            strip.came("rest", at(120), true);
            same(true, strip.settled());
            // Nothing was taken for an end of the book.
            same(5000.0, strip.move(5000));
        });
        check("N9 D35 moved again before it has settled, it goes on as a strip", () -> {
            Strip<String> strip = new Strip<>("p0", at(0));
            strip.settle();
            strip.move(40);
            same(false, strip.settling());
            strip.came("p0again", at(0), true);
            same(false, strip.settled());
            same(1000.0, strip.wanted());
        });
        check("N9 D35 touched again as it stops, it asks for what it lacks and no more (it once asked for ever)", () -> {
            // As on the tablet: windows of 1901 rows; thrown to 1363 and stopped there, and
            // a new stroke begins before the picture of that place has come.
            String[] f = StateTests.record("1 / 9", Wire.Flag.MOVES, "").split(Wire.FIELD, -1);
            f[Wire.Field.WINDOW] = "0 1901";
            java.util.function.DoubleFunction<State> on = travel -> {
                f[Wire.Field.TRAVEL] = Double.toString(travel);
                return new State(String.join(Wire.FIELD, f));
            };
            Strip<String> strip = new Strip<>("p0", on.apply(0));
            strip.came("p1901", on.apply(strip.wanted()), true);
            strip.came("p3802", on.apply(strip.wanted()), true);
            strip.move(1363);
            same(1363.0, strip.settle());
            strip.move(12);
            strip.came("stopped", on.apply(1363), true);
            int asked = 0;
            for (double at = strip.wanted(); !Double.isNaN(at); at = strip.wanted()) {
                strip.came("p" + at, on.apply(at), true);
                same(true, ++asked <= 3);
            }
            same(0, asked);
            same("p0 p1901 p3802", kept(strip));
        });
        check("N9 D35 a picture that comes by itself is no answer, and no end of the book (it once was taken for one)", () -> {
            Strip<String> strip = new Strip<>("p0", at(0));
            same(1000.0, strip.wanted());
            // The pages have been counted meanwhile: the core paints where it stands, unasked.
            strip.came("unasked", at(0), false);
            same(true, Double.isNaN(strip.wanted()));
            strip.came("p1000", at(1000), true);
            same(2000.0, strip.wanted());
            // Nothing was taken for the end: the strip goes on as far as it is moved.
            same(5000.0, strip.move(5000));
        });
        check("N9 D35 a finger that trembles is not a reader who turns round", () -> {
            Strip<String> strip = new Strip<>("p0", at(0));
            strip.came("p1000", at(strip.wanted()), true);
            strip.came("p2000", at(strip.wanted()), true);
            strip.move(300);
            int asked = 0;
            for (int i = 0; i < 40; i++) {
                strip.move(i % 2 == 0 ? -3 : 4);
                double at = strip.wanted();
                if (!Double.isNaN(at)) {
                    strip.came("p" + at, at(at), true);
                    asked++;
                }
            }
            same(0, asked);
            // Fifty rows back is turned round: the window before is wanted.
            strip.move(-60);
            same(-1000.0, strip.wanted());
        });
        check("N9 D35 no more than three pictures are kept, however far the strip goes", () -> {
            Strip<String> strip = new Strip<>("p0", at(0));
            int given = 0;
            for (int step = 0; step < 200; step++) {
                strip.move(step % 50 < 40 ? 173 : -91);
                double wanted = strip.wanted();
                if (!Double.isNaN(wanted)) {
                    given += strip.came("p" + wanted, at(wanted), true).size();
                }
                same(true, strip.pieces().size() <= Strip.KEPT);
            }
            same(true, given > 10);
        });
    }
}
