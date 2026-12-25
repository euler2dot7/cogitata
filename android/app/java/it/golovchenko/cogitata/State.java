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
    /** The place in the text, to come back to. */
    final String place;
    /** Something to tell the reader once; empty if nothing. */
    final String notice;
    /** Colours of the theme: paper, ink, muted, links, selection. */
    final int paper, ink, muted, link, selection;
    final String title, author;
    final int pages, firstPage;
    /** A fixed page alone in view: its number, and where it is painted. */
    final int page, pageLeft, pageTop, pageWidth, pageHeight;
    /** Pages of the part of the book still to read, this one counted; 0 where that is not known. */
    final int left;
    /** Where the selection begins and ends on the screen; -1 for an end that is not in view. */
    final int fromX, fromY, toX, toY;

    State(String record) {
        String[] f = record.split(Core.FIELD, -1);
        label = at(f, 0);
        share = number(at(f, 1), 0f);
        section = at(f, 2);
        int flags = (int) number(at(f, 3), 0f);
        canGoBack = (flags & 1) != 0;
        bookmarked = (flags & 2) != 0;
        fixedPages = (flags & 4) != 0;
        counting = (flags & 8) != 0;
        selecting = (flags & 16) != 0;
        twoPages = (flags & 32) != 0;
        hasContents = (flags & 64) != 0;
        place = at(f, 4);
        notice = at(f, 5);
        long[] colours = numbers(at(f, 6), 5);
        paper = colours[0] == 0 ? 0xFFFBFAF7 : (int) colours[0];
        ink = colours[1] == 0 ? 0xFF1E1E1E : (int) colours[1];
        muted = colours[2] == 0 ? 0xFF888888 : (int) colours[2];
        link = colours[3] == 0 ? 0xFF1A5FB4 : (int) colours[3];
        selection = colours[4] == 0 ? 0xFFB0C8E8 : (int) colours[4];
        title = at(f, 7);
        author = at(f, 8);
        pages = (int) number(at(f, 9), 0f);
        firstPage = (int) number(at(f, 10), 0f);
        long[] shape = numbers(at(f, 11), 5);
        boolean alone = !at(f, 11).isEmpty();
        page = alone ? (int) shape[0] : -1;
        pageLeft = (int) shape[1];
        pageTop = (int) shape[2];
        pageWidth = (int) shape[3];
        pageHeight = (int) shape[4];
        left = (int) number(at(f, 12), 0f);
        long[] ends = numbers(at(f, 13), 4);
        boolean chosen = !at(f, 13).isEmpty();
        fromX = chosen ? (int) ends[0] : -1;
        fromY = chosen ? (int) ends[1] : -1;
        toX = chosen ? (int) ends[2] : -1;
        toY = chosen ? (int) ends[3] : -1;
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
