package it.golovchenko.cogitata;

import java.util.Objects;

/**
 * The checks of the rules that need no device (android/test-java.sh runs
 * them). Each is named after the requirement it is for, as
 * architecture/android.md numbers them.
 */
public final class Tests {
    interface Body {
        void run() throws Exception;
    }

    private static int passed, failed;

    private Tests() {}

    public static void main(String[] args) {
        CatalogueTests.all();
        ShelfTests.all();
        FolderTests.all();
        LookTests.all();
        StateTests.all();
        TouchTests.all();
        TopTests.all();
        StripTests.all();
        OldTests.all();
        System.out.println("== " + passed + " passed, " + failed + " failed");
        if (failed > 0) {
            System.exit(1);
        }
    }

    /** Run one check. One that fails does not keep the others from running. */
    static void check(String name, Body body) {
        try {
            body.run();
            passed++;
            System.out.println("  ok    " + name);
        } catch (Throwable e) {
            failed++;
            System.out.println("  FAIL  " + name + ": " + e);
            for (StackTraceElement at : e.getStackTrace()) {
                if (at.getFileName() != null && at.getFileName().endsWith("Tests.java") && !at.getMethodName().equals("same")) {
                    System.out.println("        at " + at.getFileName() + ":" + at.getLineNumber());
                    break;
                }
            }
        }
    }

    static void same(Object expected, Object actual) {
        if (!Objects.equals(expected, actual)) {
            throw new AssertionError("expected <" + expected + ">, got <" + actual + ">");
        }
    }
}
