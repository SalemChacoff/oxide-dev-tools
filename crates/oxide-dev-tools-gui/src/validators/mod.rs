//! Tool pages for the validators category (README Phase 7.9): `email`,
//! `url-validator`, `ip`, `uuid`, `card`, `password`, the JSON/YAML/XML
//! syntax pages (`json-validator`, `yaml`, `xml`), and `file` (content-based
//! file type detection). Validator pages use Pattern C (Validate): a centered
//! form followed by an inline verdict and the core report details.
//!
//! Pages call `oxide-dev-tools-core` entry points directly and never
//! reimplement validation logic. Completed validations are reported through
//! the [`RunReporter`](crate::shared::run_seam::RunReporter) seam.

use gpui_kit::App;

use crate::shared::run_seam::{RunReporter, report_run};

pub mod card_view;
pub mod email_view;
pub mod file_view;
pub mod ip_view;
pub mod password_view;
pub mod syntax_view;
pub mod url_view;
pub mod uuid_view;
pub mod validation_page;

pub use card_view::CardView;
pub use email_view::EmailView;
pub use file_view::FileView;
pub use ip_view::IpView;
pub use password_view::PasswordView;
pub use syntax_view::SyntaxView;
pub use url_view::UrlView;
pub use uuid_view::UuidView;
pub use validation_page::{ValidationPage, ValidationReport};

/// Records a completed validation without copying its potentially sensitive
/// input into recent-run history.
pub(crate) fn report_verdict(reporter: &Option<RunReporter>, tool_id: &str, valid: bool, cx: &mut App) {
    let key = if valid { "app.state.valid" } else { "app.state.invalid" };
    let summary = rust_i18n::t!(key).into_owned();
    report_run(reporter, tool_id, &summary, cx);
}
