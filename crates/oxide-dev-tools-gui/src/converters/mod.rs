//! Tool pages for the converters category (README Phase 7.8): `timestamp`,
//! `unit`, and `doc`. Converter pages are Pattern A (Transform): inputs and
//! mode selectors on the left, the result pane on the right.
//!
//! Pages call `oxide-dev-tools-core` entry points directly and never
//! reimplement conversion logic. A successful run is reported through the
//! [`RunReporter`](crate::shared::run_seam::RunReporter) seam so the shell's
//! recent-runs history stays in sync.

pub mod doc_view;
pub mod timestamp_view;
pub mod unit_view;

pub use doc_view::DocView;
pub use timestamp_view::TimestampView;
pub use unit_view::UnitView;
