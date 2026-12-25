package it.golovchenko.cogitata;

import java.util.Set;

/** Short texts kept between runs, each under a name. */
interface Store {
    /** The text kept under a name, or `fallback` if there is none. */
    String get(String name, String fallback);

    void put(String name, String text);

    void remove(String name);

    /**
     * A kept value as text. Earlier versions kept numbers, yes or no, and
     * sets of texts as what they are: they are still read, a set as records.
     */
    static String text(Object value, String fallback) {
        if (value == null) {
            return fallback;
        }
        if (!(value instanceof Set)) {
            return value.toString();
        }
        StringBuilder all = new StringBuilder();
        for (Object one : (Set<?>) value) {
            all.append(all.length() > 0 ? Wire.RECORD : "").append(one);
        }
        return all.toString();
    }
}
