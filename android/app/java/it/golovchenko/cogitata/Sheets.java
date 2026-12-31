package it.golovchenko.cogitata;

import android.content.Context;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;

/**
 * What the bars call up over the page: the panel at the side, with the
 * contents and the marks, the short sheet that changes the look, and the
 * screen of all settings. Here is what follows from what the reader
 * chooses on them.
 */
final class Sheets {
    /** What a choice asks of the screen that opened the book. */
    interface Asked {
        /** The page is to be laid out or painted anew, with the look as it is now. */
        void relay();

        /** The book is to be opened again, shown the other way. */
        void again();

        /** A page outside the book is to be shown, in the browser. */
        void outside(String address);
    }

    /** What the app keeps, and that it sends nothing: the page Google Play has linked too. */
    private static final String PRIVACY = "https://github.com/euler2dot7/cogitata/blob/master/docs/privacy.md";

    private final Stage stage;
    private final Bars bars;
    private final Ambient ambient;
    private final OwnFonts fonts;
    private final NotesFile notes;
    private final Asked asked;
    /** The layer the sheet of the look, or the screen of all settings, was put on last; and which it was. */
    private View sheet;
    private int which;

    Sheets(Stage stage, Bars bars, Ambient ambient, OwnFonts fonts, NotesFile notes, Asked asked) {
        this.stage = stage;
        this.bars = bars;
        this.ambient = ambient;
        this.fonts = fonts;
        this.notes = notes;
        this.asked = asked;
    }

    /** Show the contents of the book, its bookmarks or its highlights. */
    void panel(int tab) {
        bars.show(false);
        Context c = stage.screen();
        int width = Ui.side(c, stage.root().getWidth());
        Space space = stage.space();
        Lists lists = new Lists(c, stage.palette(), stage.desk(), tab, space.above, space.below, new Lists.Chosen() {
            @Override
            public void entry(int number) {
                stage.close();
                stage.desk().act(Core.CONTENTS, 0, 0, number, null);
            }

            @Override
            public void mark(long id) {
                stage.close();
                stage.desk().act(Core.TO_MARK, 0, 0, id, null);
            }

            @Override
            public void export() {
                stage.close();
                notes.export();
            }
        });
        stage.over(lists, new FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.MATCH_PARENT, Gravity.START),
                true);
    }

    /** What of the look is over the page: nothing, the short sheet, or the screen of all settings. */
    static final int NONE = 0, SHEET = 1, ALL = 2;

    /** Show the short sheet that changes the look. */
    void look() {
        bars.show(false);
        Context c = stage.screen();
        int most = Math.round(stage.root().getHeight() * 0.9f);
        LookSheet look = new LookSheet(c, stage.palette(), stage.look(), stage.shelf().fonts(), fixed(),
                stage.space().below, most, this::chosen);
        int width = Math.min(stage.root().getWidth(), Ui.dp(c, 520));
        sheet = stage.over(look, new FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL), false);
        which = SHEET;
    }

    /** Show the screen of all settings, in place of the page. */
    void settings() {
        bars.show(false);
        Context c = stage.screen();
        Space space = stage.space();
        Settings all = new Settings(c, stage.palette(), stage.look(), stage.book(), stage.shelf().fonts(), fixed(),
                Math.min(stage.root().getWidth(), Ui.dp(c, 640)), space.above, space.below, this::chosen, stage::close);
        sheet = stage.over(all, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT), false);
        which = ALL;
    }

    private boolean fixed() {
        State state = stage.state();
        return state != null && state.fixedPages;
    }

    /** What of the look is over the page: it is on the screen until something is done beside it. */
    int shown() {
        return sheet != null && sheet.getParent() != null ? which : NONE;
    }

    /** Show again what was over the page, made anew: the colours around it are others now. */
    void show(int which) {
        if (which == SHEET) {
            look();
        } else if (which == ALL) {
            settings();
        }
    }

    /** The reader has changed the look: keep it, and do what the change asks for. */
    private void chosen(int what) {
        if (what == LookSheet.Chosen.RESET) {
            stage.look().set(stage.shelf().freshLook());
        }
        stage.shelf().keep(stage.look());
        switch (what) {
            case LookSheet.Chosen.ALL:
                settings();
                break;
            case LookSheet.Chosen.RESET:
                // Everything the look says is told anew, and the rows show what is chosen now.
                ambient.brightness();
                ambient.rotation();
                bars.again();
                asked.relay();
                settings();
                break;
            case LookSheet.Chosen.PAGE:
                asked.relay();
                break;
            case LookSheet.Chosen.BRIGHTNESS:
                ambient.brightness();
                break;
            case LookSheet.Chosen.ROTATION:
                ambient.rotation();
                break;
            case LookSheet.Chosen.FIT:
                // How pages are fitted is the core's to know: it is told with the rest of the look.
                asked.relay();
                break;
            case LookSheet.Chosen.OWN_FONT:
                fonts.choose();
                break;
            case LookSheet.Chosen.SHOW_AS:
                asked.again();
                break;
            case LookSheet.Chosen.TOP:
                bars.again();
                asked.relay();
                break;
            case LookSheet.Chosen.PRIVACY:
                asked.outside(PRIVACY);
                break;
            default:
                break;
        }
    }
}
