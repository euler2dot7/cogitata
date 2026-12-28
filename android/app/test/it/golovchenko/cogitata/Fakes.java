package it.golovchenko.cogitata;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

/** What stands in for Android in the tests. */
final class Fakes {
    private Fakes() {}

    /** A store in memory. As in Android's preferences, a value can be of another kind than text. */
    static final class Memory implements Store {
        final Map<String, Object> values = new HashMap<>();
        /** The names written to, in order. */
        final List<String> written = new ArrayList<>();

        @Override
        public String get(String name, String fallback) {
            return Store.text(values.get(name), fallback);
        }

        @Override
        public void put(String name, String text) {
            values.put(name, text);
            written.add(name);
        }

        @Override
        public void remove(String name) {
            values.remove(name);
        }
    }

    /** Folders in memory. A folder's id is its path; the top of a tree has the tree's name. */
    static final class Trees implements Folders {
        private static final class Entry {
            String id, name, link;
            boolean folder;
        }

        private final Map<String, List<Entry>> inside = new HashMap<>();
        private final Map<String, Integer> breaks = new HashMap<>();
        /** How many entries were told of. */
        int told;

        /** Put files into a folder. */
        Trees files(String folder, String... names) {
            for (String name : names) {
                add(folder, name, false);
            }
            return this;
        }

        /** Put a folder into a folder. */
        Trees folder(String folder, String name) {
            add(folder, name, true);
            inside.putIfAbsent(folder + "/" + name, new ArrayList<>());
            return this;
        }

        /** Listing this folder fails once so many of its entries are told. */
        Trees breaks(String folder, int after) {
            inside.putIfAbsent(folder, new ArrayList<>());
            breaks.put(folder, after);
            return this;
        }

        private void add(String folder, String name, boolean isFolder) {
            Entry entry = new Entry();
            entry.id = folder + "/" + name;
            entry.name = name;
            entry.link = "content://" + entry.id;
            entry.folder = isFolder;
            inside.computeIfAbsent(folder, f -> new ArrayList<>()).add(entry);
        }

        @Override
        public void list(String tree, String folder, Each each) throws Exception {
            String which = folder == null ? tree : folder;
            if (!inside.containsKey(which)) {
                throw new IOException("no such folder: " + which);
            }
            int left = breaks.getOrDefault(which, Integer.MAX_VALUE);
            for (Entry entry : inside.get(which)) {
                if (left-- == 0) {
                    throw new SecurityException("may not be read: " + which);
                }
                told++;
                if (!each.is(entry.id, entry.name, entry.folder, entry.link)) {
                    return;
                }
            }
            if (left == 0) {
                throw new SecurityException("may not be read: " + which);
            }
        }
    }

    /** A shelf, and what is around it. */
    static final class Room {
        final Memory kept = new Memory(), places = new Memory();
        final Trees trees = new Trees();
        final File home;
        /** The screen is a phone's. */
        boolean small;

        Room() throws IOException {
            home = Files.createTempDirectory("home").toFile();
        }

        /** A shelf on what is kept now: a second one is the app started again. */
        Library shelf() {
            return new Shelf(kept, places, trees, home, small);
        }
    }

    static Shelf.Book book(String name, String title, String author, long opened) {
        Shelf.Book book = Shelf.fresh("content://" + name, name);
        book.title = title;
        book.author = author;
        book.opened = opened;
        return book;
    }

    static List<Shelf.Book> books(Shelf.Book... books) {
        return new ArrayList<>(Arrays.asList(books));
    }

    /** What the books are called, in their order. */
    static String names(List<Shelf.Book> books) {
        return books.stream().map(Shelf.Book::shown).collect(Collectors.joining(", "));
    }

    /** The same, where the order means nothing. */
    static String sorted(List<Shelf.Book> books) {
        return books.stream().map(Shelf.Book::shown).sorted().collect(Collectors.joining(", "));
    }
}
