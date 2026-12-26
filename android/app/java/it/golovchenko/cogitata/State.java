package it.golovchenko.cogitata;

/** Where the reader is in the open book, and what is shown around the page. */
final class State {
    /** "12 / 340"; with "~" before it while the pages are being counted. */
    final String label;
    /** How far into the book, 0 to 1. */
    final float share;
    /** The part of the book the page is in. */
    final String section;
    final boolean canGoBack, bookmarked, fixedPages, counting, selecting, twoPages, hasContents;
    /** Fixed pages are larger than the reader has them fitted. */
    final boolean enlarged;
    /** Fixed pages lie on a strip that moves under the finger; else a page is turned. */
    final boolean moves;
    /** The core has something to do in a quiet moment. */
    final boolean work;
    /** The place in the text, to come back to. */
    final String place;
    /** Something to tell the reader once; empty if nothing. */
    final String notice;
    /** Colours of the theme: paper, ink, muted, links, selection. */
    final int paper, ink, muted, link, selection;
    final String title, author;
    final int pages, firstPage;
    /** Pages of the part of the book still to read, this one counted; 0 where that is not known. */
    final int left;
    /** Where the selection begins and ends on the screen; -1 for an end that is not in view. */
    final int fromX, fromY, toX, toY;
    /** How far a tap at a side moves scrolled text, in pixels; 0 where pages are turned. */
    final int step;
    /**
     * The rows of the picture through which a strip of scrolled text shows: the first, and
     * how many. No rows where there is no such strip.
     */
    final int windowTop, windowRows;
    /** How far the strip has been moved in all, in pixels: where this picture belongs on it. */
    final double travel;

    /** From the record the core gives: its fields stand where {@link Wire.Field} says. */
    State(String record) {
        String[] f = record.split(Wire.FIELD, -1);
        label = at(f, Wire.Field.LABEL);
        share = number(at(f, Wire.Field.SHARE), 0f);
        section = at(f, Wire.Field.SECTION);
        int flags = (int) number(at(f, Wire.Field.FLAGS), 0f);
        canGoBack = (flags & Wire.Flag.CAN_GO_BACK) != 0;
        bookmarked = (flags & Wire.Flag.BOOKMARKED) != 0;
        fixedPages = (flags & Wire.Flag.FIXED) != 0;
        counting = (flags & Wire.Flag.COUNTING) != 0;
        selecting = (flags & Wire.Flag.SELECTING) != 0;
        twoPages = (flags & Wire.Flag.TWO_PAGES) != 0;
        hasContents = (flags & Wire.Flag.HAS_CONTENTS) != 0;
        enlarged = (flags & Wire.Flag.ENLARGED) != 0;
        moves = (flags & Wire.Flag.MOVES) != 0;
        work = (flags & Wire.Flag.WORK) != 0;
        place = at(f, Wire.Field.PLACE);
        notice = at(f, Wire.Field.NOTICE);
        long[] colours = numbers(at(f, Wire.Field.COLOURS), 5);
        paper = colours[0] == 0 ? 0xFFFBFAF7 : (int) colours[0];
        ink = colours[1] == 0 ? 0xFF1E1E1E : (int) colours[1];
        muted = colours[2] == 0 ? 0xFF888888 : (int) colours[2];
        link = colours[3] == 0 ? 0xFF1A5FB4 : (int) colours[3];
        selection = colours[4] == 0 ? 0xFFB0C8E8 : (int) colours[4];
        title = at(f, Wire.Field.TITLE);
        author = at(f, Wire.Field.AUTHOR);
        pages = (int) number(at(f, Wire.Field.PAGES), 0f);
        firstPage = (int) number(at(f, Wire.Field.FIRST_PAGE), 0f);
        left = (int) number(at(f, Wire.Field.LEFT), 0f);
        step = Math.max(0, (int) number(at(f, Wire.Field.STEP), 0f));
        String window = at(f, Wire.Field.WINDOW);
        long[] rows = numbers(window, 2);
        windowTop = window.isEmpty() ? 0 : (int) Math.max(0, rows[0]);
        windowRows = window.isEmpty() ? 0 : (int) Math.max(0, rows[1]);
        double moved;
        try {
            moved = Double.parseDouble(at(f, Wire.Field.TRAVEL));
        } catch (NumberFormatException e) {
            moved = 0;
        }
        travel = Double.isNaN(moved) || Double.isInfinite(moved) ? 0 : moved;
        String ends = at(f, Wire.Field.SELECTION);
        long[] end = numbers(ends, 4);
        boolean chosen = !ends.isEmpty();
        fromX = chosen ? (int) end[0] : -1;
        fromY = chosen ? (int) end[1] : -1;
        toX = chosen ? (int) end[2] : -1;
        toY = chosen ? (int) end[3] : -1;
    }

    /** The page that is so much of the way (0 to 1) through the book, counted from 1. */
    int pageAt(float share) {
        return Math.round(share * (pages - 1)) + 1;
    }

    private static String at(String[] fields, int index) {
        return index < fields.length ? fields[index] : "";
    }

    private static float number(String text, float otherwise) {
        try {
            return Float.parseFloat(text);
        } catch (NumberFormatException e) {
            return otherwise;
        }
    }

    private static long[] numbers(String text, int count) {
        long[] out = new long[count];
        String[] parts = text.trim().split(" ");
        for (int i = 0; i < count && i < parts.length; i++) {
            try {
                out[i] = Long.parseLong(parts[i]);
            } catch (NumberFormatException e) {
                out[i] = 0;
            }
        }
        return out;
    }
}
