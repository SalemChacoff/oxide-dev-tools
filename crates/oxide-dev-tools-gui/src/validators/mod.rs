//! Tool pages for the validators category (README Phase 7.9): `email`,
//! `url-validator`, and `ip`. Validator pages use Pattern C (Validate): a
//! centered form followed by an inline verdict and the core report details.
//!
//! Pages call `oxide-dev-tools-core` entry points directly and never
//! reimplement validation logic. Completed validations are reported through
//! the [`RunReporter`](crate::shared::run_seam::RunReporter) seam.

use gpui_kit::App;

use crate::shared::run_seam::{RunReporter, report_run};

pub mod email_view;
pub mod ip_view;
pub mod url_view;
pub mod validation_page;

pub use email_view::EmailView;
pub use ip_view::IpView;
pub use url_view::UrlView;
pub use validation_page::{ValidationPage, ValidationReport};

/// Records a completed validation without copying its potentially sensitive
/// input into recent-run history.
pub(crate) fn report_verdict(reporter: &Option<RunReporter>, tool_id: &str, valid: bool, cx: &mut App) {
    let key = if valid { "app.state.valid" } else { "app.state.invalid" };
    let summary = rust_i18n::t!(key).into_owned();
    report_run(reporter, tool_id, &summary, cx);
}
