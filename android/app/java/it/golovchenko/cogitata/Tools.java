package it.golovchenko.cogitata;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.PopupMenu;

import java.util.List;

/**
 * The tools for marked text, near the finger: for a selection, what is
 * done with its words and how they are marked; for a highlight that is
 * there already, its colour, its note, and taking it away.
 */
final class Tools {
    private final Stage stage;
    /** Looks for words in the book. */
    private final OpenBook.Words search;

    Tools(Stage stage, OpenBook.Words search) {
        this.stage = stage;
        this.search = search;
    }

    /** Show them for a selection (`mark` is 0) or for a highlight; `y` is where the finger was. */
    void show(long mark, float y) {
        Activity c = stage.screen();
        LinearLayout card = new LinearLayout(c);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(Ui.box(stage.palette().surface, Ui.dp(c, 22)));
        card.setElevation(Ui.dp(c, 6));
        card.setPadding(Ui.dp(c, 6), Ui.dp(c, 2), Ui.dp(c, 6), Ui.dp(c, 2));
        if (mark == 0) {
            card.addView(uses());
        }
        card.addView(marking(mark));
        FrameLayout.LayoutParams where = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        where.topMargin = ToolsPlace.top(y, mark == 0, stage.state(), stage.root().getHeight(),
                c.getResources().getDisplayMetrics().density);
        View over = stage.over(card, where, false);
        if (mark == 0) {
            // The tools do not take the touch: the selection behind them can still be drawn out
            // by its handles, and a tap beside both puts tools and selection away.
            over.setOnTouchListener((layer, event) -> stage.page().dispatchTouchEvent(event));
        }
    }

    /** What is done with the words: here, and in other apps. */
    private View uses() {
        Activity c = stage.screen();
        Ui.Palette p = stage.palette();
        LinearLayout uses = new LinearLayout(c);
        uses.setGravity(Gravity.CENTER);
        uses.addView(Ui.icon(c, R.drawable.ic_copy, p.ink, T.of(T.COPY), v -> selected(words -> {
            ClipboardManager clipboard = c.getSystemService(ClipboardManager.class);
            clipboard.setPrimaryClip(ClipData.newPlainText(stage.book().title, words));
        })));
        uses.addView(Ui.icon(c, R.drawable.ic_search, p.ink, T.of(T.SEARCH_FOR_THIS), v -> selected(search)));
        uses.addView(Ui.icon(c, R.drawable.ic_share, p.ink, T.of(T.SHARE), v -> selected(words -> {
            Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, words);
            c.startActivity(Intent.createChooser(send, null));
        })));
        // Apps that take words: a dictionary, a translator.
        Intent take = new Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain");
        List<ResolveInfo> others = c.getPackageManager().queryIntentActivities(take, 0);
        if (!others.isEmpty()) {
            uses.addView(Ui.icon(c, R.drawable.ic_more, p.ink, T.of(T.OTHER_APPS), v -> others(v, others)));
        }
        return uses;
    }

    /** List the other apps that take words, and hand the selected ones to the app chosen. */
    private void others(View at, List<ResolveInfo> others) {
        Activity c = stage.screen();
        PackageManager apps = c.getPackageManager();
        PopupMenu menu = new PopupMenu(c, at);
        for (ResolveInfo other : others) {
            menu.getMenu().add(other.loadLabel(apps)).setOnMenuItemClickListener(item -> {
                selected(words -> {
                    Intent hand = new Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain")
                            .putExtra(Intent.EXTRA_PROCESS_TEXT, words)
                            .putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, true)
                            .setClassName(other.activityInfo.packageName, other.activityInfo.name);
                    try {
                        c.startActivity(hand);
                    } catch (Exception e) {
                        stage.tell(other.loadLabel(apps).toString());
                    }
                });
                return true;
            });
        }
        menu.show();
    }

    /** The four colours, the note, and for a highlight that is there the way to be rid of it. */
    private View marking(long mark) {
        Activity c = stage.screen();
        Ui.Palette p = stage.palette();
        LinearLayout row = new LinearLayout(c);
        row.setGravity(Gravity.CENTER);
        for (int colour = 0; colour < Ui.MARKERS.length; colour++) {
            int chosen = colour;
            ImageView dot = new ImageView(c);
            dot.setImageDrawable(Ui.box(Ui.MARKERS[colour], Ui.dp(c, 12)));
            int pad = Ui.dp(c, 12);
            dot.setPadding(pad, pad, pad, pad);
            dot.setContentDescription(T.of(T.HIGHLIGHT));
            dot.setBackground(Ui.ripple(p.ink, true));
            dot.setOnClickListener(v -> {
                stage.close();
                if (mark == 0) {
                    stage.desk().act(Core.HIGHLIGHT, 0, 0, chosen, null);
                } else {
                    stage.desk().act(Core.RECOLOUR, chosen, 0, mark, null);
                }
            });
            row.addView(dot, new LinearLayout.LayoutParams(Ui.dp(c, 48), Ui.dp(c, 48)));
        }
        row.addView(Ui.icon(c, R.drawable.ic_note, p.ink, T.of(mark == 0 ? T.WRITE_NOTE : T.EDIT_NOTE), v -> {
            stage.close();
            if (mark == 0) {
                // A note is on a highlight: make one, then write on it.
                stage.desk().act(Core.HIGHLIGHT, 0, 0, 0, (outcome, made) -> {
                    if (outcome == Core.MARK) {
                        note(made);
                    }
                });
            } else {
                note(mark);
            }
        }));
        if (mark != 0) {
            row.addView(Ui.icon(c, R.drawable.ic_delete, p.ink, T.of(T.REMOVE_HIGHLIGHT), v -> {
                stage.close();
                stage.desk().act(Core.REMOVE_MARK, 0, 0, mark, null);
            }));
        }
        return row;
    }

    /** Do something with the selected words, and put the selection away. */
    private void selected(OpenBook.Words then) {
        stage.close();
        stage.desk().text(Core.TEXT_SELECTED, 0, words -> {
            if (!words.isEmpty()) {
                then.are(words);
            }
            stage.desk().act(Core.DESELECT, 0, 0, 0, null);
        });
    }

    /** Let the reader write on a highlight. */
    private void note(long mark) {
        stage.desk().text(Core.TEXT_NOTE, mark, written -> Dialogs.note(stage.screen(), written,
                words -> stage.desk().note(mark, words, stage::alone), stage::alone));
    }
}
