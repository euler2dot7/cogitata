package it.golovchenko.cogitata;

import android.content.SharedPreferences;

/** Texts kept in Android's preferences. */
final class PrefStore implements Store {
    private final SharedPreferences kept;

    PrefStore(SharedPreferences kept) {
        this.kept = kept;
    }

    @Override
    public String get(String name, String fallback) {
        try {
            return kept.getString(name, fallback);
        } catch (ClassCastException e) {
            // Written by an earlier version as something else than text. Only then is all of it
            // asked for: that makes a copy, and the places of a large library are many.
            return Store.text(kept.getAll().get(name), fallback);
        }
    }

    @Override
    public void put(String name, String text) {
        kept.edit().putString(name, text).apply();
    }

    @Override
    public void remove(String name) {
        kept.edit().remove(name).apply();
    }
}
