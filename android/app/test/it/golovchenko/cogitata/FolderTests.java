package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Fakes.book;
import static it.golovchenko.cogitata.Fakes.sorted;
import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

import java.util.Arrays;
import java.util.HashSet;

/** Which books are taken in from the reader's folders. */
final class FolderTests {
    private FolderTests() {}

    static void all() {
        check("R22 without folders nothing is found", () -> same(false, new Fakes.Room().shelf().scan()));
        check("R22 the books of a folder are listed, never opened", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", "a.epub", "b.pdf");
            Library shelf = room.shelf();
            shelf.addFolder("T");
            same(true, shelf.scan());
            same("a.epub, b.pdf", sorted(room.shelf().books()));
            same("content://T/a.epub", shelf.byUri("content://T/a.epub").uri);
            same(0L, shelf.books().get(0).opened);
        });
        check("R22 looked through again, a folder gives no book twice, and gives a new one", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", "a.epub");
            Library shelf = room.shelf();
            shelf.addFolder("T");
            shelf.addFolder("T");
            same(true, shelf.scan());
            same(false, shelf.scan());
            room.trees.files("T", "b.epub");
            same(true, shelf.scan());
            same("a.epub, b.epub", sorted(shelf.books()));
        });
        check("R22 a book already read keeps its title and place when its folder is looked through", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", "a.epub", "b.epub");
            Library shelf = room.shelf();
            Shelf.Book read = book("T/a.epub", "Title", "", 5);
            read.place = "1 2 3 4";
            shelf.keep(read);
            shelf.addFolder("T");
            shelf.scan();
            same("Title, b.epub", sorted(shelf.books()));
            same("1 2 3 4", shelf.byId(read.id).place);
        });
        check("R22 every kind of book is taken, whatever its capitals; nothing else is", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", "a.epub", "b.fb2", "c.fb2.zip", "d.fbz", "e.pdf", "f.djvu", "g.djv", "H.EPUB");
            room.trees.files("T", "x.txt", "x.zip", "epub", "x.epub.part", "x.mobi", "");
            Library shelf = room.shelf();
            shelf.addFolder("T");
            shelf.scan();
            same("H.EPUB, a.epub, b.fb2, c.fb2.zip, d.fbz, e.pdf, f.djvu, g.djv", sorted(shelf.books()));
        });
        check("R22 hidden files, hidden folders and things without a name are passed over", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", ".a.epub", null, "b.epub").folder("T", ".trash").files("T/.trash", "c.epub");
            Library shelf = room.shelf();
            shelf.addFolder("T");
            shelf.scan();
            same("b.epub", sorted(shelf.books()));
        });
        check("R22 a folder that is called like a book is a folder", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.folder("T", "all.epub").files("T/all.epub", "a.pdf");
            Library shelf = room.shelf();
            shelf.addFolder("T");
            shelf.scan();
            same("a.pdf", sorted(shelf.books()));
        });
        check("R22 folders inside folders are looked through, 6 deep and not 7", () -> {
            Fakes.Room room = new Fakes.Room();
            String folder = "T";
            room.trees.files(folder, "0.epub");
            for (int depth = 1; depth <= 8; depth++) {
                room.trees.folder(folder, "in");
                folder += "/in";
                room.trees.files(folder, depth + ".epub");
            }
            Library shelf = room.shelf();
            shelf.addFolder("T");
            shelf.scan();
            same("0.epub, 1.epub, 2.epub, 3.epub, 4.epub, 5.epub, 6.epub", sorted(shelf.books()));
        });
        check("R22 no more than 3000 books are listed, and the rest is not even read", () -> {
            Fakes.Room room = new Fakes.Room();
            for (int i = 0; i < 3500; i++) {
                room.trees.files("T", i + ".epub");
            }
            Library shelf = room.shelf();
            shelf.addFolder("T");
            same(true, shelf.scan());
            same(3000, shelf.books().size());
            same(3001, room.trees.told);
            same(false, shelf.scan());
            same(3000, shelf.books().size());
        });
        check("R22 the 3000 are counted over all folders, with the books read before", () -> {
            Fakes.Room room = new Fakes.Room();
            for (int i = 0; i < 1999; i++) {
                room.trees.files("T", i + ".epub");
                room.trees.files("U", i + ".pdf");
            }
            Library shelf = room.shelf();
            shelf.keep(book("read.epub", "", "", 1));
            shelf.addFolder("T");
            shelf.addFolder("U");
            shelf.scan();
            same(3000, shelf.books().size());
            same("read.epub", shelf.byUri("content://read.epub").name);
        });
        check("R22 a folder that may not be read is skipped, the others are looked through", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.breaks("bad", 0).files("good", "a.epub");
            Library shelf = room.shelf();
            shelf.addFolder("gone");
            shelf.addFolder("bad");
            shelf.addFolder("good");
            same(true, shelf.scan());
            same("a.epub", sorted(shelf.books()));
        });
        check("R22 when only folders that cannot be read are left, nothing is found and nothing lost", () -> {
            Fakes.Room room = new Fakes.Room();
            Library shelf = room.shelf();
            shelf.keep(book("a.epub", "A", "", 1));
            shelf.addFolder("gone");
            same(false, shelf.scan());
            same("A", sorted(shelf.books()));
        });
        check("R22 what was found before a folder failed is kept", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", "a.epub", "b.epub").breaks("T", 1);
            room.trees.files("U", "c.epub").folder("U", "in").breaks("U/in", 0);
            Library shelf = room.shelf();
            shelf.addFolder("T");
            shelf.addFolder("U");
            same(true, shelf.scan());
            same("a.epub, c.epub", sorted(shelf.books()));
        });
        check("R22 a folder that cannot be read does not hide the folders beside it", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.folder("T", "bad").breaks("T/bad", 0).folder("T", "good").files("T/good", "d.epub");
            room.trees.files("T", "e.epub");
            Library shelf = room.shelf();
            shelf.addFolder("T");
            same(true, shelf.scan());
            same("d.epub, e.epub", sorted(shelf.books()));
        });
        check("R22 a book taken out of the list is not taken in again from its folder", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", "a.epub", "b.epub", "c.epub");
            Library shelf = room.shelf();
            shelf.addFolder("T");
            shelf.scan();
            shelf.remove(shelf.byUri("content://T/a.epub"));
            shelf.remove(shelf.byUri("content://T/b.epub"));
            same(false, room.shelf().scan());
            same("c.epub", sorted(room.shelf().books()));
        });
        check("R22 it comes back when its folder is added again", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", "a.epub");
            Library shelf = room.shelf();
            shelf.addFolder("T");
            shelf.scan();
            shelf.remove(shelf.books().get(0));
            shelf.addFolder("T");
            same(true, shelf.scan());
            same("a.epub", sorted(shelf.books()));
        });
        check("R22 folders and removed books that an earlier version kept as sets are read", () -> {
            Fakes.Room room = new Fakes.Room();
            room.trees.files("T", "a.epub", "b.epub").files("U", "c.epub", "d.epub").files("V", "e.epub");
            room.kept.values.put("folders", new HashSet<>(Arrays.asList("T", "U")));
            room.kept.values.put("removed", new HashSet<>(Arrays.asList("content://T/a.epub", "content://U/c.epub")));
            Library shelf = room.shelf();
            same(true, shelf.scan());
            same("b.epub, d.epub", sorted(shelf.books()));
            shelf.remove(shelf.byUri("content://T/b.epub"));
            same(false, shelf.scan());
            shelf.addFolder("V");
            shelf.scan();
            same("a.epub, b.epub, c.epub, d.epub, e.epub", sorted(shelf.books()));
        });
        check("R22 an empty set that an earlier version kept is no folder", () -> {
            Fakes.Room room = new Fakes.Room();
            room.kept.values.put("folders", new HashSet<String>());
            same(false, room.shelf().scan());
        });
    }
}
