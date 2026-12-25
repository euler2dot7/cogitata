package it.golovchenko.cogitata;

/** The folders the reader let the app look into. What is taken from them is not decided here. */
interface Folders {
    /** Told what is in a folder, one thing after the other. */
    interface Each {
        /**
         * `id`: what a folder is listed by. `name`: null if it has none. `link`: what a file is
         * opened by. Returns whether more is wanted: a folder can hold more than there is use for.
         */
        boolean is(String id, String name, boolean folder, String link);
    }

    /**
     * Say what is in a folder of a tree the reader chose. `folder`: its id, or null for the top of
     * the tree. It fails if the folder is gone or may not be read any more.
     */
    void list(String tree, String folder, Each each) throws Exception;
}
