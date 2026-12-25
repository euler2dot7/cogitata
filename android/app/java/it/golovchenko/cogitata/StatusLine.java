package it.golovchenko.cogitata;

/** What stands beside the page number, under the page: the time, and how full the battery is. */
final class StatusLine {
    private StatusLine() {}

    /** `level` of `scale` is how full the battery is; a device that does not say has the time alone. */
    static String of(String time, int level, int scale) {
        return level < 0 || scale <= 0 ? time : time + "   " + level * 100 / scale + "%";
    }
}
