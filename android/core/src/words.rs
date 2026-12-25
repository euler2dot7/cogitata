//! What is said in words, without a book in hand.

use cogitata_engine::BookPages;
use cogitata_locale::say;

/// How long ago, in words.
pub fn ago(seconds: u64) -> String {
    let seconds = usize::try_from(seconds).unwrap_or(usize::MAX);
    let (hours, days) = (seconds / 3_600, seconds / 86_400);
    match (hours, days) {
        (0, _) => say::JUST_NOW.into(),
        (_, 0) => say::hours_ago(hours),
        (_, 1) => say::YESTERDAY.into(),
        (_, 2..=13) => say::days_ago(days),
        (_, 14..=59) => say::weeks_ago(days / 7),
        (_, 60..=729) => say::months_ago(days / 30),
        _ => say::years_ago(days / 365),
    }
}

/// How a page is named to the reader among all pages of a book, as the
/// desktop names it: "12 / 340", and "~12 / 340" while the pages are
/// still being counted. `page` counts from 1.
pub fn label(page: usize, pages: usize, exact: bool) -> String {
    let at = page.saturating_sub(1);
    BookPages { first: at, last: at, count: pages, exact }.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_pages_are_said_as_the_desktop_says_them() {
        assert_eq!((ago(30), ago(3 * 86_400)), ("just now".to_owned(), "3 days ago".to_owned()));
        assert!(!ago(u64::MAX).is_empty());
        // R6: where the reader is, in the words of the engine.
        assert_eq!(label(12, 340, true), "12 / 340");
        assert_eq!(label(12, 340, false), "~12 / 340");
        assert_eq!(label(0, 0, true), "1 / 0", "nothing counted yet: no fault");
    }
}
