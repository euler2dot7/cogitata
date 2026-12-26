package it.golovchenko.cogitata;

import android.content.Context;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;

/** The bar that is searched with. It stands where the bar at the top does, in its place. */
final class SearchBar {
    private final Stage stage;
    private final Bars bars;
    private View search;
    private EditText searchWords;

    SearchBar(Stage stage, Bars bars) {
        this.stage = stage;
        this.bars = bars;
    }

    /** Make the bar in the colours of the page; it is made anew when the theme changes. */
    void build() {
        if (search != null) {
            stage.root().removeView(search);
        }
        Context c = stage.screen();
        Ui.Palette p = stage.palette();
        LinearLayout bar = new LinearLayout(c);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(p.surface);
        bar.setPadding(0, stage.space().above, 0, 0);
        bar.setClickable(true);
        bar.addView(Ui.icon(c, R.drawable.ic_close, p.ink, T.of(T.BACK), v -> end()));
        searchWords = new EditText(c);
        searchWords.setHint(T.of(T.SEARCH));
        searchWords.setHintTextColor(p.muted);
        searchWords.setTextColor(p.ink);
        searchWords.setSingleLine(true);
        searchWords.setBackground(null);
        searchWords.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        searchWords.setOnEditorActionListener((view, action, event) -> {
            look(true);
            return true;
        });
        bar.addView(searchWords, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        bar.addView(Ui.icon(c, R.drawable.ic_up, p.ink, T.of(T.SEARCH), v -> look(false)));
        bar.addView(Ui.icon(c, R.drawable.ic_down, p.ink, T.of(T.SEARCH), v -> look(true)));
        search = bar;
        stage.root().addView(search, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));
        search.setVisibility(View.GONE);
    }

    /** The system keeps more or less of the screen now. */
    void spaced() {
        if (search != null) {
            search.setPadding(0, stage.space().above, 0, 0);
        }
    }

    boolean shown() {
        return search != null && search.getVisibility() == View.VISIBLE;
    }

    /** Show the bar: to be typed in, or to look for `words` at once. */
    void open(String words) {
        stage.close();
        bars.aside();
        search.setVisibility(View.VISIBLE);
        searchWords.setText(words);
        searchWords.setSelection(words.length());
        if (words.isEmpty()) {
            searchWords.requestFocus();
            keys().showSoftInput(searchWords, 0);
        } else {
            look(true);
        }
    }

    private void look(boolean forward) {
        String words = searchWords.getText().toString();
        if (words.trim().isEmpty()) {
            return;
        }
        keys().hideSoftInputFromWindow(searchWords.getWindowToken(), 0);
        stage.desk().find(words, forward, null);
    }

    /** Enough searched: the page is alone again, and what was found is no longer marked. */
    void end() {
        keys().hideSoftInputFromWindow(searchWords.getWindowToken(), 0);
        search.setVisibility(View.GONE);
        stage.desk().act(Core.DESELECT, 0, 0, 0, null);
        // What was found on fixed pages is no longer marked.
        stage.desk().act(Core.END_SEARCH, 0, 0, 0, null);
        bars.show(false);
    }

    private InputMethodManager keys() {
        return (InputMethodManager) stage.screen().getSystemService(Context.INPUT_METHOD_SERVICE);
    }
}
