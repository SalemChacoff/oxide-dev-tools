//! Tool pages for the comparators category (README Phase 7.10): `text`
//! (unified line and character diffs), `json-diff` (JSON deep compare),
//! `semver` (SemVer precedence and requirement checks), and `dir` (directory
//! tree comparison). Comparator pages use Pattern C (Compare): inputs above
//! the difference surface, with the core reports rendered verbatim.
//!
//! Pages call `oxide-dev-tools-core` entry points directly and never
//! reimplement comparison logic. Finished runs report a one-line summary
//! through the [`RunReporter`](crate::shared::run_seam::RunReporter) seam;
//! inputs are never copied into recent-run history.

pub mod compare_page;
pub mod diff_output;
pub mod dir_view;
pub mod json_view;
pub mod semver_view;
pub mod text_view;

pub use compare_page::ComparePage;
pub use diff_output::{CompareOutput, OutputTone};
pub use dir_view::DirView;
pub use json_view::JsonDiffView;
pub use semver_view::SemverView;
pub use text_view::TextDiffView;

/// Formats a difference count with the grammar-correct English copy.
pub(crate) fn differences_summary(count: usize) -> String {
    if count == 1 {
        rust_i18n::t!("app.comparators.differences_one", count = count).into_owned()
    } else {
        rust_i18n::t!("app.comparators.differences_many", count = count).into_owned()
    }
}

/// Splits a comma/newline-separated option list into trimmed non-empty items.
pub(crate) fn parse_list(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_lists_split_on_commas_and_newlines() {
        assert_eq!(parse_list(" timestamp, version\n "), vec!["timestamp".to_string(), "version".to_string()]);
        assert!(parse_list("  ,  ").is_empty());
    }
}
