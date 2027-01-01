package it.golovchenko.cogitata;

/** What stands beside the page number, under the page: the time, and how full the battery is. */
final class StatusLine {
    private StatusLine() {}

    /**
     * How full the battery is, in hundredths: `level` of `scale`, whatever it is counted in.
     * Less than nothing for a device that does not say: it shows the time alone. (The number
     * stands beside a small picture of a battery: alone, nothing said what it was a share of.)
     */
    static int charge(int level, int scale) {
        return level < 0 || scale <= 0 ? -1 : Math.min(100, level * 100 / scale);
    }
}
