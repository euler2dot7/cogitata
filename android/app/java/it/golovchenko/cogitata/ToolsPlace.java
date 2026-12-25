package it.golovchenko.cogitata;

/** Where the tools for marked words are put: clear of the words they are for. */
final class ToolsPlace {
    private ToolsPlace() {}

    /**
     * How far from the top of the screen the tools begin: under the words where there is room,
     * else over them. `y`: where the finger was. `words`: they are for a selection (two rows of
     * tools), not for a highlight (one). `height`: of the screen; `density`: pixels to a point.
     */
    static int top(float y, boolean words, State state, int height, float density) {
        int high = dp(words ? 104 : 52, density), line = dp(44, density);
        boolean chosen = words && state != null && state.selecting;
        int first = chosen && state.fromY >= 0 ? state.fromY - line : Math.round(y) - line;
        int last = chosen && state.toY >= 0 ? state.toY : Math.round(y);
        int under = last + line, above = first - high - dp(12, density);
        boolean room = under + high < height - dp(56, density);
        return room ? under : above > dp(24, density) ? above : height - high - dp(72, density);
    }

    private static int dp(float points, float density) {
        return Math.round(points * density);
    }
}
