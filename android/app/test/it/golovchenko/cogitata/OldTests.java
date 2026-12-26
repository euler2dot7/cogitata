package it.golovchenko.cogitata;

import static it.golovchenko.cogitata.Tests.check;
import static it.golovchenko.cogitata.Tests.same;

import java.util.List;

/** What the app does by itself on systems that lack it: the signs drawn from their outlines, and the chooser's rows. */
final class OldTests {
    private OldTests() {}

    private static String steps(IconPath path) {
        StringBuilder out = new StringBuilder();
        for (int step : path.steps) {
            out.append("MLCZ".charAt(step));
        }
        return out.toString();
    }

    private static String numbers(IconPath path) {
        StringBuilder out = new StringBuilder();
        for (float number : path.numbers) {
            out.append(out.length() > 0 ? " " : "").append(Math.round(number * 100) / 100f);
        }
        return out.toString();
    }

    static void all() {
        check("R30 D36 the outline of a sign: moves and lines, with or without commas, and what is relative", () -> {
            IconPath path = IconPath.of("M2,19L2,5 h3 v-2 l1 1 -1.5.5 Z m1,1 2,0z");
            same("MLLLLLZMLZ", steps(path));
            same("2.0 19.0 2.0 5.0 5.0 5.0 5.0 3.0 6.0 4.0 4.5 4.5 3.0 20.0 5.0 20.0", numbers(path));
        });
        check("R30 D36 curves: a cubic one as it is, a quadratic one as a cubic one that is the same", () -> {
            IconPath path = IconPath.of("M0 0C1 2 3 4 5 6Q8 6 8 9");
            same("MCC", steps(path));
            same("0.0 0.0 1.0 2.0 3.0 4.0 5.0 6.0 7.0 6.0 8.0 7.0 8.0 9.0", numbers(path));
        });
        check("R30 D36 an arc is curves that end where it ends: a quarter of a circle, a half, a whole in two", () -> {
            IconPath quarter = IconPath.of("M2,5A1,1 0 0 1 3,4");
            same("MC", steps(quarter));
            // The handles of a quarter circle are 0.55 of the radius from its ends.
            same("2.0 5.0 2.0 4.45 2.45 4.0 3.0 4.0", numbers(quarter));
            IconPath half = IconPath.of("M0,0a5,5 0 0 0 10,0");
            same("MCC", steps(half));
            same("10.0 0.0", numbers(half).substring(numbers(half).length() - 8));
            // The marks of an arc may stand together, without a space: "01".
            same("MCCZ", steps(IconPath.of("M0,0A5,5 0 0110,0Z")));
            // Radii too small to reach are made large enough; none at all is a line.
            same("MCC", steps(IconPath.of("M0,0A1,1 0 0 1 10,0")));
            same("ML", steps(IconPath.of("M0,0A0,1 0 0 1 10,0")));
        });
        check("R30 D36 every sign of the app is read to its end, and ends up as steps", () -> {
            java.io.File folder = new java.io.File(System.getProperty("cogitata.res", "android/app/res"), "drawable");
            java.io.File[] drawings = folder.listFiles();
            same(true, drawings != null && drawings.length >= 20);
            int outlines = 0;
            for (java.io.File drawing : drawings) {
                String words = new String(java.nio.file.Files.readAllBytes(drawing.toPath()), "UTF-8");
                java.util.regex.Matcher data = java.util.regex.Pattern.compile("pathData=\"([^\"]*)\"").matcher(words);
                while (data.find()) {
                    IconPath path = IconPath.of(data.group(1));
                    int numbers = 0, letters = 0;
                    for (int step : path.steps) {
                        numbers += step == IconPath.CURVE ? 6 : step == IconPath.CLOSE ? 0 : 2;
                    }
                    for (char c : data.group(1).toCharArray()) {
                        letters += Character.isLetter(c) ? 1 : 0;
                    }
                    same(numbers, path.numbers.length);
                    // No step is lost: an arc may be several curves, nothing else is more or fewer.
                    same(true, path.steps.length >= letters);
                    for (float number : path.numbers) {
                        same(false, Float.isNaN(number) || Float.isInfinite(number));
                    }
                    outlines++;
                }
            }
            same(true, outlines >= 25);
        });
        check("R30 what is no outline is no steps, and no fault", () -> {
            same("", steps(IconPath.of(null)));
            same("", steps(IconPath.of("")));
            same("M", steps(IconPath.of("M1,2 X 3 4")));
            same("ML", steps(IconPath.of("M1,2 L 3 nonsense")).substring(0, 2));
        });
        check("R30 D36 the chooser of our own: folders first, then what can be chosen, by name; nothing hidden", () -> {
            String[] names = {"b.epub", ".hidden", "Zeta", "a.PDF", "notes.txt", "alpha", "font.ttf", null, ""};
            boolean[] folders = {false, true, true, false, false, true, false, false, false};
            List<PathList.Row> books = PathList.of(names, folders, PathList.BOOK);
            StringBuilder shown = new StringBuilder();
            for (PathList.Row row : books) {
                shown.append(row.name).append(row.folder ? "/ " : " ");
            }
            same("alpha/ Zeta/ a.PDF b.epub ", shown.toString());
            same(3, PathList.of(names, folders, PathList.FONT).size());
            // Where a folder is chosen its books are shown too: by them the reader knows the folder.
            same(4, PathList.of(names, folders, PathList.FOLDER).size());
            same("true false true true false", PathList.wanted("x.fb2.zip", PathList.BOOK) + " "
                    + PathList.wanted("x.zip", PathList.BOOK) + " " + PathList.wanted("A.OTF", PathList.FONT) + " "
                    + PathList.wanted("b.ttc", PathList.FONT) + " " + PathList.wanted("b.ttf", PathList.BOOK));
        });
        check("D36 a link in a folder is not the folder's own, and is not followed", () -> {
            same(true, PathList.own("/storage/sdcard0/Books", "a.epub", "/storage/sdcard0/Books/a.epub"));
            same(true, PathList.own("/", "storage", "/storage"));
            // A link to the folder above, to the same card by another name, to the system's own.
            same(false, PathList.own("/storage/sdcard0/Books", "up", "/storage/sdcard0"));
            same(false, PathList.own("/storage/emulated", "legacy", "/storage/sdcard0"));
            same(false, PathList.own("/sdcard", "x", "/proc/1/root"));
        });
        check("D36 the chooser goes up to where cards are, and not to the top of all files", () -> {
            same(true, PathList.reachable("/storage"));
            same(true, PathList.reachable("/mnt/sdcard"));
            same(false, PathList.reachable("/"));
            same(false, PathList.reachable(""));
            same(false, PathList.reachable(null));
        });
    }
}
