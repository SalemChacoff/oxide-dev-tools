//! Tool pages for the text category (README Phase 7.7): case conversion,
//! text statistics, truncation, string codecs, and character scanning. Text
//! pages are Pattern A (Transform): inputs and mode selectors on the left,
//! the result pane on the right.
//!
//! Pages call `oxide-dev-tools-core` entry points directly and never
//! reimplement text logic. A successful run is reported through the
//! [`RunReporter`](crate::shared::run_seam::RunReporter) seam so the shell's
//! recent-runs history stays in sync.

pub mod case_view;
pub mod codec_view;
pub mod count_view;
pub mod scan_view;
pub mod truncate_view;

pub use case_view::CaseView;
pub use codec_view::CodecView;
pub use count_view::CountView;
pub use scan_view::ScanView;
pub use truncate_view::TruncateView;
