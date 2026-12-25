package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Fakes.book;
import static it.golovchenko.cogitata.Fakes.sorted;
import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

import java.io.File;
import java.nio.file.Files;

/** The books kept between runs, and the place in each. */
final class ShelfTests {
    private ShelfTests() {}

    static void all() {
        check("R4 a new shelf is empty", () -> {
            Library shelf = new Fakes.Room().shelf();
            same(0, shelf.books().size());
            same(null, shelf.byId("x"));
            same(null, shelf.byUri("x"));
        });
        check("R4 a book and the place in it are there after the app is started again", () -> {
            Fakes.Room room = new Fakes.Room();
            Shelf.Book book = book("hume.pdf", "Treatise", "Hume", 1_800_000_000_000L);
            book.asText = true;
            book.place = "3 14 0 159";
            book.share = 0.265f;
            room.shelf().keep(book);
            Shelf.Book read = room.shelf().byId(book.id);
            same("content://hume.pdf", read.uri);
            same("hume.pdf", read.name);
            same("Treatise", read.title);
            same("Hume", read.author);
            same(true, read.asText);
            same("3 14 0 159", read.place);
            same(0.265f, read.share);
            same(1_800_000_000_000L, read.opened);
            same(book.id, room.shelf().byUri("content://hume.pdf").id);
        });
        check("R4 a book kept twice is listed once, as it was last", () -> {
            Library shelf = new Fakes.Room().shelf();
            shelf.keep(book("a.epub", "", "", 1));
            shelf.keep(book("a.epub", "Title", "", 2));
            same("Title", sorted(shelf.books()));
            same(2L, shelf.books().get(0).opened);
        });
        check("R4 turning pages writes the place and not the list", () -> {
            Fakes.Room room = new Fakes.Room();
            Shelf.Book book = book("a.epub", "Title", "", 1);
            room.shelf().keep(book);
            room.kept.written.clear();
            book.place = "5 0 0 0";
            room.shelf().keep(book);
            same(0, room.kept.written.size());
            same("5 0 0 0", room.shelf().byId(book.id).place);
        });
        check("R4 separators and line breaks in a title do not break the list", () -> {
            Fakes.Room room = new Fakes.Room();
            Library shelf = room.shelf();
            shelf.keep(book("a.epub", "one" + Wire.FIELD + "two" + Wire.RECORD + "three\nfour", "an\r\tauthor", 1));
            shelf.keep(book("b.epub", "next", "", 1));
            same(2, shelf.books().size());
            Shelf.Book read = shelf.byUri("content://a.epub");
            same("one two three four", read.title);
            same("an  author", read.author);
            same("next", shelf.byUri("content://b.epub").title);
        });
        check("R4 a record that is too short is passed over, the others are read", () -> {
            Fakes.Room room = new Fakes.Room();
            room.kept.values.put("books", "junk" + Wire.RECORD + String.join(Wire.FIELD, "id", "uri", "n.epub", "T", "A")
                    + Wire.RECORD);
            same("T", sorted(room.shelf().books()));
            same(false, room.shelf().byId("id").asText);
        });
        check("R4 a place that cannot be read leaves the book in the list", () -> {
            Fakes.Room room = new Fakes.Room();
            Shelf.Book book = book("a.epub", "T", "", 9);
            room.shelf().keep(book);
            room.places.values.put(book.id, "here" + Wire.FIELD + "half" + Wire.FIELD + "9");
            same("here", room.shelf().byId(book.id).place);
            same(0f, room.shelf().byId(book.id).share);
            same(0L, room.shelf().byId(book.id).opened);
            room.places.values.put(book.id, 42);
            same("", room.shelf().byId(book.id).place);
        });
        check("R4 a removed book is gone, with its place, its picture and its copy", () -> {
            Fakes.Room room = new Fakes.Room();
            Library shelf = room.shelf();
            Shelf.Book book = book("a.epub", "A", "", 1), other = book("b.epub", "B", "", 1);
            shelf.keep(book);
            shelf.keep(other);
            File copy = new File(new File(room.home, "books"), book.id);
            copy.getParentFile().mkdirs();
            Files.write(copy.toPath(), new byte[1]);
            Files.write(shelf.cover(book).toPath(), new byte[1]);
            Files.write(shelf.cover(other).toPath(), new byte[1]);
            shelf.remove(shelf.byId(book.id));
            same("B", sorted(room.shelf().books()));
            same(false, room.places.values.containsKey(book.id));
            same(false, copy.exists());
            same(false, shelf.cover(book).exists());
            same(true, shelf.cover(other).exists());
        });
        check("R4 the files of a book are in the app's own folder, which is made when it is missing", () -> {
            Fakes.Room room = new Fakes.Room();
            Shelf.Book book = book("a.epub", "", "", 0);
            same(new File(room.home, "notes/" + book.id + ".tsv"), room.shelf().notes(book));
            same(new File(room.home, "covers/" + book.id + ".webp"), room.shelf().cover(book));
            same(new File(room.home, "fonts"), room.shelf().fonts());
            same(true, new File(room.home, "notes").isDirectory());
            same(true, new File(room.home, "covers").isDirectory());
            same(true, new File(room.home, "fonts").isDirectory());
        });
        check("R22 the book being read is remembered, and that it was put away", () -> {
            Fakes.Room room = new Fakes.Room();
            same("", room.shelf().reading());
            room.shelf().reading("abc");
            same("abc", room.shelf().reading());
            room.shelf().reading("");
            same("", room.shelf().reading());
        });
        check("R22 the order by name is remembered", () -> {
            Fakes.Room room = new Fakes.Room();
            same(false, room.shelf().byName());
            room.shelf().byName(true);
            same(true, room.shelf().byName());
            room.shelf().byName(false);
            same(false, room.shelf().byName());
        });
        check("R22 the order by name that an earlier version kept as yes or no is read", () -> {
            Fakes.Room room = new Fakes.Room();
            room.kept.values.put("byName", true);
            same(true, room.shelf().byName());
        });
    }
}
