package it.golovchenko.cogitata;

import android.app.Activity;
import android.app.AlertDialog;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.widget.EditText;
import android.widget.FrameLayout;


/**
 * What the reader is asked in a box of its own: a password, a page, the
 * words of a note. Each asks one thing and says what was typed; what is
 * done with it is for whoever asked.
 */
final class Dialogs {
    private Dialogs() {}

    /** Say why the book cannot be opened. `gone`: the reader has read it. */
    static void refused(Activity screen, String name, String why, Runnable gone) {
        new AlertDialog.Builder(screen).setTitle(name)
                .setMessage(why)
                .setPositiveButton(android.R.string.ok, (d, w) -> gone.run())
                .setOnCancelListener(d -> gone.run()).show();
    }

    /** Told what the reader typed. (Interfaces of our own: Java's came to Android with 7.0.) */
    interface Typed {
        void words(String typed);
    }

    interface Number {
        void number(long typed);
    }

    /** Ask for the password of a book. `none`: the reader has none to give. */
    static void password(Activity screen, String why, Typed typed, Runnable none) {
        EditText field = new EditText(screen);
        // (Not `setSingleLine`: it would show the password as it is typed.)
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        show(new AlertDialog.Builder(screen).setTitle(why).setView(padded(field))
                .setPositiveButton(android.R.string.ok, (d, w) -> typed.words(field.getText().toString()))
                .setNegativeButton(android.R.string.cancel, (d, w) -> none.run())
                .setOnCancelListener(d -> none.run()).create(), field);
    }

    /** Ask which page to go to, of so many. */
    static void page(Activity screen, int pages, Number typed) {
        EditText field = new EditText(screen);
        field.setInputType(InputType.TYPE_CLASS_NUMBER);
        field.setHint("1\u2013" + pages);
        field.setSingleLine(true);
        show(new AlertDialog.Builder(screen).setTitle(T.of(T.GO_TO_PAGE)).setView(padded(field))
                .setPositiveButton(android.R.string.ok, (d, w) -> {
                    try {
                        typed.number(Long.parseLong(field.getText().toString().trim()));
                    } catch (NumberFormatException e) {
                        // Nothing typed: nowhere to go.
                    }
                }).setNegativeButton(android.R.string.cancel, null).create(), field);
    }

    /** Ask for the words of a note, from those `written` before. `gone`: the box is away, written or not. */
    static void note(Activity screen, String written, Typed typed, Runnable gone) {
        EditText field = new EditText(screen);
        field.setText(written);
        field.setSelection(written.length());
        field.setMinLines(3);
        field.setGravity(Gravity.TOP);
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        AlertDialog dialog = new AlertDialog.Builder(screen)
                .setTitle(T.of(written.isEmpty() ? T.WRITE_NOTE : T.EDIT_NOTE)).setView(padded(field))
                .setPositiveButton(android.R.string.ok, (d, w) -> typed.words(field.getText().toString()))
                .setNegativeButton(android.R.string.cancel, null).create();
        dialog.setOnDismissListener(d -> gone.run());
        show(dialog, field);
    }

    /** Show a box with the keyboard up, ready to be typed in. */
    private static void show(AlertDialog dialog, EditText field) {
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE);
        dialog.show();
        field.requestFocus();
    }

    private static FrameLayout padded(View inside) {
        FrameLayout box = new FrameLayout(inside.getContext());
        int side = Ui.dp(inside.getContext(), 20);
        box.setPadding(side, Ui.dp(inside.getContext(), 8), side, 0);
        box.addView(inside);
        return box;
    }
}
