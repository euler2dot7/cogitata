package it.golovchenko.cogitata;

import android.content.Context;

/**
 * The texts of the interface. They are the desktop's, in its ten
 * languages: the core gives them in the language of the device, in the
 * order of their numbers, which are the core's ({@link Wire.Texts}).
 */
final class T extends Wire.Texts {
    private static String[] texts;

    private T() {}

    /** Load the core and the texts, once in the life of the process. */
    static synchronized void load(Context context) {
        if (texts != null) {
            return;
        }
        String locale = context.getResources().getConfiguration().getLocales().get(0).toLanguageTag();
        String fonts = Parts.library(context).fonts().getPath();
        String[] given = Core.text(Core.init(Core.bytes(locale), Core.bytes(fonts))).split(Core.RECORD, -1);
        String[] all = new String[COUNT];
        for (int i = 0; i < COUNT; i++) {
            all[i] = i < given.length ? given[i] : "";
        }
        texts = all;
    }

    static String of(int text) {
        return texts == null || text < 0 || text >= texts.length ? "" : texts[text];
    }

    /** A text with a capital letter first: some are written to follow others. */
    static String capital(int text) {
        return capital(of(text));
    }

    static String capital(String words) {
        return words.isEmpty() ? words : words.substring(0, 1).toUpperCase() + words.substring(1);
    }
}
