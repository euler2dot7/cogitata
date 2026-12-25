package it.golovchenko.cogitata;

import android.content.Context;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;

/**
 * What the bars call up over the page: the panel at the side, with the
 * contents and the marks, and the sheet that changes the look. Here is
 * what follows from what the reader chooses on them.
 */
final class Sheets {
    /** What a choice asks of the screen that opened the book. */
    interface Asked {
        /** The page is to be laid out or painted anew, with the look as it is now. */
        void relay();

        /** The book is to be opened again, shown the other way. */
        void again();
    }

    private final Stage stage;
    private final Bars bars;
    private final Ambient ambient;
    private final OwnFonts fonts;
    private final NotesFile notes;
    private final Asked asked;
    /** The layer the sheet of the look was put on last. */
    private View sheet;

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
        int width = Math.min(Ui.dp(c, 360), Math.round(stage.root().getWidth() * 0.88f));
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

    /** Show the sheet that changes the look. */
    void look() {
        bars.show(false);
        Context c = stage.screen();
        State state = stage.state();
        boolean fixed = state != null && state.fixedPages;
        int most = Math.round(stage.root().getHeight() * 0.6f);
        LookSheet look = new LookSheet(c, stage.palette(), stage.look(), stage.book(), stage.shelf().fonts(), fixed,
                stage.space().below, most, this::chosen);
        int width = Math.min(stage.root().getWidth(), Ui.dp(c, 520));
        sheet = stage.over(look, new FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL), false);
    }

    /** Whether the sheet of the look is over the page: it is on the screen until something is done beside it. */
    boolean lookShown() {
        return sheet != null && sheet.getParent() != null;
    }

    /** The reader has changed the look: keep it, and do what the change asks for. */
    private void chosen(int what) {
        stage.shelf().keep(stage.look());
        switch (what) {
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
            default:
                break;
        }
    }
}
