//! `file_view` — content-based file type detection (README Phase 7.9).
//!
//! Pattern C: `Choose file…` (native open dialog) and an optional expected
//! type above an inline verdict and the detailed core report. The page only
//! reads the picked bytes and maps `FileTypeReport` onto report rows; all
//! detection layers stay in core.

use std::path::Path;
use std::rc::Rc;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use oxide_dev_tools_core::{
    FILE_TYPE_KINDS, FileConfidence, FileTypeKind, FileTypeOptions, FileTypeReport, detect_file_type,
};

use crate::shared::registry::registry;
use crate::shared::run_seam::RunReporter;
use crate::shared::{NativeOpenFileDialog, OpenFileDialog, ToolField};
use crate::validators::{ValidationPage, ValidationReport, report_verdict};

/// One loaded file: the basename used for the extension cross-check plus the
/// bytes the detector reads.
struct LoadedFile {
    name: String,
    bytes: Vec<u8>,
}

impl LoadedFile {
    fn new(path: &Path, bytes: Vec<u8>) -> Self {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        Self { name, bytes }
    }
}

/// One completed detection plus the expectation it was compared against —
/// the core report carries only the match flag, not the expected kind, and
/// the mismatch issue names it.
struct FileDetection {
    report: FileTypeReport,
    expected: Option<FileTypeKind>,
}

/// The `file` validator page.
pub struct FileView {
    dialog: Rc<dyn OpenFileDialog>,
    /// Select labels aligned with `expected_options`: index 0 is "Any type".
    expected_items: Vec<SharedString>,
    expected_select: Entity<SelectState<SearchableVec<SharedString>>>,
    selection: Option<LoadedFile>,
    report: Option<FileDetection>,
    /// Bumped whenever the inputs change, so an in-flight detection that
    /// finishes late cannot paint a stale report.
    run_revision: u64,
    loading: bool,
    load_error: Option<SharedString>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl FileView {
    /// Creates the page with no file chosen and "Any type" selected.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let expected_items = std::iter::once(rust_i18n::t!("app.validators.file.expected_any").into_owned().into())
            .chain(FILE_TYPE_KINDS.iter().map(|kind| SharedString::from(kind_label(*kind))))
            .collect::<Vec<SharedString>>();
        let expected_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(expected_items.clone()),
                Some(gpui_kit::component::IndexPath::new(0)),
                window,
                cx,
            )
        });
        let subscriptions = vec![cx.subscribe(&expected_select, Self::on_expected_confirm)];

        Self {
            dialog: Rc::new(NativeOpenFileDialog),
            expected_items,
            expected_select,
            selection: None,
            report: None,
            run_revision: 0,
            loading: false,
            load_error: None,
            on_run: None,
            _subscriptions: subscriptions,
        }
    }

    /// Registers the run reporter the shell's recent-runs history consumes.
    pub fn on_run(mut self, reporter: RunReporter) -> Self {
        self.on_run = Some(reporter);
        self
    }

    fn on_expected_confirm(
        &mut self,
        _: Entity<SelectState<SearchableVec<SharedString>>>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            self.clear_report(cx);
        }
    }

    /// The selected expectation; index 0 is "Any type".
    fn expected(&self, cx: &App) -> Option<FileTypeKind> {
        let value = self.expected_select.read(cx).selected_value()?;
        let index = self.expected_items.iter().position(|item| item == value)?;
        index.checked_sub(1).and_then(|ix| FILE_TYPE_KINDS.get(ix).copied())
    }

    fn clear_report(&mut self, cx: &mut Context<Self>) {
        self.report = None;
        self.run_revision = self.run_revision.wrapping_add(1);
        cx.notify();
    }

    /// Opens the native open dialog, then reads the picked file on the
    /// background executor. Cancelling the dialog is a silent no-op.
    fn choose(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.load_error = None;
        self.loading = true;
        cx.notify();

        // The dialog future is built on the main thread (rfd's macOS
        // requirement) and awaited on the GPUI executor; the read itself runs
        // on the background executor.
        let pick = self.dialog.pick_file();
        cx.spawn(async move |this, cx| {
            let Some(path) = pick.await else {
                if let Some(this) = this.upgrade() {
                    this.update(cx, |view, cx| {
                        view.loading = false;
                        cx.notify();
                    });
                }
                return;
            };
            let read_path = path.clone();
            let read = cx
                .background_executor()
                .spawn(async move { std::fs::read(&read_path).map_err(|error| error.to_string()) });
            let result = read.await;
            if let Some(this) = this.upgrade() {
                this.update(cx, |view, cx| {
                    view.loading = false;
                    match result {
                        Ok(bytes) => {
                            view.selection = Some(LoadedFile::new(&path, bytes));
                            view.report = None;
                            view.run_revision = view.run_revision.wrapping_add(1);
                        }
                        Err(error) => {
                            view.load_error = Some(
                                rust_i18n::t!("app.validators.file.error_read", error = error)
                                    .into_owned()
                                    .into(),
                            );
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Detects the loaded bytes on the background executor. The core options
    /// take the bytes by value, so the selection keeps its copy for re-runs.
    fn validate(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let Some(selection) = self.selection.as_ref() else {
            return;
        };
        let expected = self.expected(cx);
        let options = FileTypeOptions {
            data: selection.bytes.clone(),
            file_name: Some(selection.name.clone()),
            expected,
        };
        self.loading = true;
        cx.notify();

        let revision = self.run_revision;
        let task = cx.background_spawn(async move { detect_file_type(&options) });
        cx.spawn(async move |this, cx| {
            let report = task.await;
            if let Some(this) = this.upgrade() {
                this.update(cx, |view, cx| {
                    view.loading = false;
                    if view.run_revision == revision {
                        report_verdict(&view.on_run, "file", detection_valid(&report), cx);
                        view.report = Some(FileDetection { report, expected });
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.validate(cx);
    }

    /// The chosen file's name and size, or the empty-state hint; the node's
    /// accessible label is the same string that is painted.
    fn render_selection(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (text, color) = match &self.selection {
            Some(selection) => (
                rust_i18n::t!(
                    "app.validators.file.selected",
                    name = selection.name.as_str(),
                    size = selection.bytes.len()
                )
                .into_owned(),
                cx.theme().foreground,
            ),
            None => (rust_i18n::t!("app.validators.file.no_file").into_owned(), cx.theme().muted_foreground),
        };
        div()
            .id((ElementId::from("file"), "selection"))
            .role(Role::Status)
            .aria_label(text.clone())
            .test_support()
            .flex_1()
            .min_w_0()
            .text_sm()
            .text_color(color)
            .whitespace_normal()
            .child(text)
    }
}

impl Render for FileView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("file")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.validators.file.title").into_owned());

        let file_field = ToolField::new(
            "file-source",
            rust_i18n::t!("app.validators.file.file_label"),
            h_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .items_center()
                .child(
                    Button::new((ElementId::from("file"), "choose"))
                        .label(rust_i18n::t!("app.validators.file.choose"))
                        .disabled(self.loading)
                        .on_click(cx.listener(Self::choose)),
                )
                .child(self.render_selection(cx)),
        )
        .help(rust_i18n::t!("app.validators.file.file_help"));
        let file_field = match &self.load_error {
            Some(error) => file_field.validation(error.clone()),
            None => file_field,
        };

        let expected_field = ToolField::new(
            "file-expected",
            rust_i18n::t!("app.validators.file.expected_label"),
            Select::new(&self.expected_select)
                .id("file-expected-select")
                .accessibility_label(rust_i18n::t!("app.validators.file.expected_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.validators.file.expected_help"));

        let form = v_flex().gap_4().child(file_field).child(expected_field).child(
            Button::new((ElementId::from("file"), "run"))
                .primary()
                .label(rust_i18n::t!("app.common.validate"))
                .disabled(self.selection.is_none() || self.loading)
                .w_full()
                .on_click(cx.listener(Self::run)),
        );

        let report = match (&self.report, self.loading) {
            (Some(detection), true) => v_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .child(loading_row(cx))
                .child(file_report(detection))
                .into_any_element(),
            (Some(detection), false) => file_report(detection).into_any_element(),
            (None, true) => loading_row(cx).into_any_element(),
            (None, false) => ValidationReport::empty("file-report").into_any_element(),
        };
        ValidationPage::new(title, form, report)
    }
}

/// The in-flight progress row (file read or detection), matching the output
/// pane's loading treatment.
fn loading_row(cx: &mut App) -> impl IntoElement {
    h_flex()
        .id((ElementId::from("file-report"), "loading"))
        .role(Role::Status)
        .aria_label(rust_i18n::t!("app.state.running"))
        .test_support()
        .gap_2()
        .items_center()
        .child(Spinner::new().small())
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(rust_i18n::t!("app.state.running")),
        )
}

/// A known type always validates; an unknown type or a missed expected type
/// does not. An extension mismatch is reported as a warning, like the CLI's
/// default (non-strict) behavior.
fn detection_valid(report: &FileTypeReport) -> bool {
    report.detected != FileTypeKind::Unknown && report.expected_matches != Some(false)
}

/// Maps a core report onto localized labels without changing its data.
fn file_report(detection: &FileDetection) -> ValidationReport {
    let report = &detection.report;
    let detected_label = kind_label(report.detected);

    let mut issues = Vec::new();
    if report.detected == FileTypeKind::Unknown {
        issues.push(rust_i18n::t!("app.validators.file.issue_unknown").into_owned());
    }
    if report.expected_matches == Some(false) {
        let expected = detection.expected.map(kind_label).unwrap_or_default();
        issues.push(
            rust_i18n::t!(
                "app.validators.file.issue_expected",
                expected = expected.as_str(),
                detected = detected_label.as_str()
            )
            .into_owned(),
        );
    }
    let mut warnings = Vec::new();
    if report.extension_matches == Some(false) {
        let extension = report.extension.as_deref().unwrap_or_default();
        warnings.push(
            rust_i18n::t!(
                "app.validators.file.warning_extension",
                detected = detected_label.as_str(),
                extension = extension
            )
            .into_owned(),
        );
    }

    let mut view = ValidationReport::new("file-report", detection_valid(report))
        .issues(&issues)
        .warnings(&warnings)
        .detail(rust_i18n::t!("app.validators.file.report_type"), detected_label);
    if let Some(mime) = report.mime_type {
        view = view.detail(rust_i18n::t!("app.validators.file.report_mime"), mime);
    }
    view = view.detail(rust_i18n::t!("app.validators.file.report_confidence"), confidence_label(report.confidence));
    if let Some(extension) = &report.extension {
        view = view.detail(rust_i18n::t!("app.validators.file.report_extension"), extension.clone());
    }
    if let Some(matches) = report.extension_matches {
        view = view.detail(rust_i18n::t!("app.validators.file.report_extension_match"), match_label(matches));
    }
    if let Some(matches) = report.expected_matches {
        view = view.detail(rust_i18n::t!("app.validators.file.report_expected_match"), match_label(matches));
    }
    if !report.layers.is_empty() {
        view = view.detail(rust_i18n::t!("app.validators.file.report_layers"), report.layers.join(", "));
    }
    view
}

fn match_label(matches: bool) -> String {
    if matches {
        rust_i18n::t!("app.validators.yes").into_owned()
    } else {
        rust_i18n::t!("app.validators.no").into_owned()
    }
}

fn confidence_label(confidence: FileConfidence) -> String {
    let key = match confidence {
        FileConfidence::High => "app.validators.file.confidence_high",
        FileConfidence::Medium => "app.validators.file.confidence_medium",
        FileConfidence::Low => "app.validators.file.confidence_low",
        FileConfidence::None => "app.validators.file.confidence_none",
    };
    rust_i18n::t!(key).into_owned()
}

/// Localized display name for a kind; the `en` values mirror
/// `FileTypeKind::name()`.
fn kind_label(kind: FileTypeKind) -> String {
    rust_i18n::t!(kind_label_key(kind)).into_owned()
}

fn kind_label_key(kind: FileTypeKind) -> &'static str {
    match kind {
        FileTypeKind::Pdf => "app.validators.file.kind_pdf",
        FileTypeKind::Rtf => "app.validators.file.kind_rtf",
        FileTypeKind::Docx => "app.validators.file.kind_docx",
        FileTypeKind::Xlsx => "app.validators.file.kind_xlsx",
        FileTypeKind::Pptx => "app.validators.file.kind_pptx",
        FileTypeKind::Odt => "app.validators.file.kind_odt",
        FileTypeKind::Ods => "app.validators.file.kind_ods",
        FileTypeKind::Odp => "app.validators.file.kind_odp",
        FileTypeKind::Epub => "app.validators.file.kind_epub",
        FileTypeKind::Jar => "app.validators.file.kind_jar",
        FileTypeKind::Png => "app.validators.file.kind_png",
        FileTypeKind::Jpeg => "app.validators.file.kind_jpeg",
        FileTypeKind::Gif => "app.validators.file.kind_gif",
        FileTypeKind::Bmp => "app.validators.file.kind_bmp",
        FileTypeKind::WebP => "app.validators.file.kind_webp",
        FileTypeKind::Tiff => "app.validators.file.kind_tiff",
        FileTypeKind::Ico => "app.validators.file.kind_ico",
        FileTypeKind::Svg => "app.validators.file.kind_svg",
        FileTypeKind::Psd => "app.validators.file.kind_psd",
        FileTypeKind::Mp3 => "app.validators.file.kind_mp3",
        FileTypeKind::Wav => "app.validators.file.kind_wav",
        FileTypeKind::Flac => "app.validators.file.kind_flac",
        FileTypeKind::Ogg => "app.validators.file.kind_ogg",
        FileTypeKind::Aac => "app.validators.file.kind_aac",
        FileTypeKind::M4a => "app.validators.file.kind_m4a",
        FileTypeKind::Midi => "app.validators.file.kind_midi",
        FileTypeKind::Mp4 => "app.validators.file.kind_mp4",
        FileTypeKind::WebM => "app.validators.file.kind_webm",
        FileTypeKind::Avi => "app.validators.file.kind_avi",
        FileTypeKind::Zip => "app.validators.file.kind_zip",
        FileTypeKind::Gzip => "app.validators.file.kind_gzip",
        FileTypeKind::SevenZip => "app.validators.file.kind_seven_zip",
        FileTypeKind::Rar => "app.validators.file.kind_rar",
        FileTypeKind::Tar => "app.validators.file.kind_tar",
        FileTypeKind::Bzip2 => "app.validators.file.kind_bzip2",
        FileTypeKind::Xz => "app.validators.file.kind_xz",
        FileTypeKind::Elf => "app.validators.file.kind_elf",
        FileTypeKind::Pe => "app.validators.file.kind_pe",
        FileTypeKind::MachO => "app.validators.file.kind_mach_o",
        FileTypeKind::Wasm => "app.validators.file.kind_wasm",
        FileTypeKind::Sqlite => "app.validators.file.kind_sqlite",
        FileTypeKind::Ttf => "app.validators.file.kind_ttf",
        FileTypeKind::Otf => "app.validators.file.kind_otf",
        FileTypeKind::Woff => "app.validators.file.kind_woff",
        FileTypeKind::Woff2 => "app.validators.file.kind_woff2",
        FileTypeKind::Json => "app.validators.file.kind_json",
        FileTypeKind::Xml => "app.validators.file.kind_xml",
        FileTypeKind::Html => "app.validators.file.kind_html",
        FileTypeKind::PlainText => "app.validators.file.kind_plain_text",
        FileTypeKind::Pem => "app.validators.file.kind_pem",
        FileTypeKind::Unknown => "app.validators.file.kind_unknown",
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::future::Future;
    use std::path::PathBuf;
    use std::pin::Pin;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext, px};

    use super::*;

    const PNG_BYTES: &[u8] = b"\x89PNG\r\n\x1A\npadding";

    /// A picker stub that counts requests and resolves to a fixed path (or
    /// cancels), so tests never open a real OS dialog.
    struct StubOpenDialog {
        requested: Cell<usize>,
        result: Option<PathBuf>,
    }

    impl StubOpenDialog {
        fn new(result: Option<PathBuf>) -> Self {
            Self {
                requested: Cell::new(0),
                result,
            }
        }

        fn requested(&self) -> usize {
            self.requested.get()
        }
    }

    impl OpenFileDialog for StubOpenDialog {
        fn pick_file(&self) -> Pin<Box<dyn Future<Output = Option<PathBuf>> + Send>> {
            self.requested.set(self.requested.get() + 1);
            Box::pin(std::future::ready(self.result.clone()))
        }
    }

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    /// Writes a uniquely named fixture into the temp directory.
    fn write_fixture(name: &str, bytes: &[u8]) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock before epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("oxide-file-view-{}-{nonce}-{name}", std::process::id()));
        std::fs::write(&path, bytes).expect("write fixture");
        path
    }

    fn open_with_dialog(
        cx: &mut TestAppContext,
        dialog: Rc<StubOpenDialog>,
    ) -> (Entity<FileView>, &mut VisualTestContext) {
        cx.add_window_view(|window, cx| {
            let mut view = FileView::new(window, cx);
            view.dialog = dialog;
            view
        })
    }

    /// Clicks Choose and lets the dialog future and the background read finish.
    fn choose_file(view: &Entity<FileView>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("file"), "choose"), cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).load_error.is_none(), "fixture reload must not fail");
        });
    }

    /// Clicks Validate and lets the background detection finish.
    fn validate_file(view: &Entity<FileView>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("file"), "run"), cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_some(), "detection must produce a report");
        });
    }

    #[test]
    fn every_kind_has_a_resolvable_label() {
        for kind in FILE_TYPE_KINDS.iter().chain(std::iter::once(&FileTypeKind::Unknown)) {
            let label = kind_label(*kind);
            assert!(!label.starts_with("app."), "missing label key for {kind:?}");
            assert!(!label.is_empty());
        }
    }

    #[gpui_kit::test]
    fn controls_are_named_and_empty_run_is_inert(cx: &mut TestAppContext) {
        install(cx);
        let stub = Rc::new(StubOpenDialog::new(None));
        let (view, cx) = open_with_dialog(cx, stub.clone());
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let choose = window
                .try_find((ElementId::from("file"), "choose"))
                .expect("choose button renders");
            assert_eq!(choose.role(), Some(Role::Button));
            assert_eq!(choose.label(), Some(rust_i18n::t!("app.validators.file.choose").as_ref()));
            let selection = window
                .try_find((ElementId::from("file"), "selection"))
                .expect("selection status renders");
            assert_eq!(selection.role(), Some(Role::Status));
            assert_eq!(selection.label(), Some(rust_i18n::t!("app.validators.file.no_file").as_ref()));
            let run = window
                .try_find((ElementId::from("file"), "run"))
                .expect("validate button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.validate").as_ref()));
            assert_eq!(window.try_find("file-expected").expect("expected field renders").role(), Some(Role::Group));

            // Empty activation is inert and the default expectation is "Any type".
            window.click((ElementId::from("file"), "run"), cx);
            assert!(view.read(cx).report.is_none());
            assert!(view.read(cx).selection.is_none());
            assert_eq!(view.read(cx).expected(cx), None);

            // Cancelling the dialog is a silent no-op.
            window.click((ElementId::from("file"), "choose"), cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(stub.requested(), 1);
            assert!(view.read(cx).selection.is_none());
            assert!(view.read(cx).load_error.is_none());
            assert!(view.read(cx).report.is_none());
            assert!(
                window
                    .try_find((ElementId::from("file-source"), "alert-icon"))
                    .is_none()
            );
        });
    }

    #[gpui_kit::test]
    fn choosing_a_file_loads_it_and_detection_renders_the_report(cx: &mut TestAppContext) {
        install(cx);
        let fixture = write_fixture("photo.png", PNG_BYTES);
        let name = fixture
            .file_name()
            .expect("fixture has a file name")
            .to_string_lossy()
            .into_owned();
        let stub = Rc::new(StubOpenDialog::new(Some(fixture.clone())));
        let (view, cx) = open_with_dialog(cx, stub.clone());
        let cx: &mut VisualTestContext = cx;

        let reported = Rc::new(RefCell::new(Vec::<(String, String)>::new()));
        let sink = reported.clone();
        cx.update(|_, cx| {
            view.update(cx, |view, _| {
                view.on_run = Some(Rc::new(move |tool, summary, _| {
                    sink.borrow_mut().push((tool.to_string(), summary.to_string()));
                }));
            });
        });

        choose_file(&view, cx);
        cx.update(|window, cx| {
            assert_eq!(stub.requested(), 1);
            let selection = view.read(cx).selection.as_ref().expect("file is loaded");
            assert_eq!(selection.name, name);
            assert_eq!(selection.bytes, PNG_BYTES);
            let status = window
                .try_find((ElementId::from("file"), "selection"))
                .expect("selection status renders");
            assert_eq!(status.role(), Some(Role::Status));
            assert_eq!(
                status.label(),
                Some(
                    rust_i18n::t!("app.validators.file.selected", name = name.as_str(), size = PNG_BYTES.len())
                        .as_ref()
                )
            );
        });

        validate_file(&view, cx);
        cx.update(|window, cx| {
            let detection = view.read(cx).report.as_ref().expect("detection report is retained");
            assert_eq!(detection.report.detected, FileTypeKind::Png);
            assert_eq!(detection.report.confidence, FileConfidence::High);
            assert_eq!(detection.report.mime_type, Some("image/png"));
            assert_eq!(detection.report.extension_matches, Some(true));

            let verdict = window
                .try_find((ElementId::from("file-report"), "verdict"))
                .expect("verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.valid").as_ref()));
            assert!(window.try_find((ElementId::from("file-report"), "details")).is_some());
            assert!(window.try_find((ElementId::from("file-report"), "issues")).is_none());
            assert!(window.try_find((ElementId::from("file-report"), "warnings")).is_none());
            assert!(window.try_find((ElementId::from("file-report"), "loading")).is_none());

            let runs = reported.borrow();
            assert_eq!(runs.as_slice(), &[("file".to_string(), rust_i18n::t!("app.state.valid").into_owned())]);
        });
        let _ = std::fs::remove_file(&fixture);
    }

    #[gpui_kit::test]
    fn expected_mismatch_invalidates_and_extension_mismatch_warns(cx: &mut TestAppContext) {
        install(cx);
        // PNG bytes behind a ".jpg" extension: the extension cross-check warns.
        let fixture = write_fixture("photo.jpg", PNG_BYTES);
        let stub = Rc::new(StubOpenDialog::new(Some(fixture.clone())));
        let (view, cx) = open_with_dialog(cx, stub);
        let cx: &mut VisualTestContext = cx;

        choose_file(&view, cx);
        validate_file(&view, cx);
        cx.update(|window, cx| {
            let detection = view.read(cx).report.as_ref().expect("report is retained");
            assert_eq!(detection.report.detected, FileTypeKind::Png);
            assert_eq!(detection.report.extension_matches, Some(false));
            assert_eq!(detection.report.expected_matches, None);

            // A mismatched extension stays a warning: the verdict is valid.
            let verdict = window
                .try_find((ElementId::from("file-report"), "verdict"))
                .expect("verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            let warnings = window
                .try_find((ElementId::from("file-report"), "warnings"))
                .expect("warnings render");
            assert_eq!(warnings.role(), Some(Role::Status));
            assert!(warnings.label().is_some_and(|label| label.contains("jpg")));
            assert!(window.try_find((ElementId::from("file-report"), "issues")).is_none());
        });

        // Requiring a type the file is not turns the verdict invalid.
        let jpeg_item = 1 + FILE_TYPE_KINDS
            .iter()
            .position(|kind| *kind == FileTypeKind::Jpeg)
            .expect("jpeg is a selectable kind");
        let items = cx.update(|_, cx| view.read(cx).expected_items.clone());
        let select = cx.update(|_, cx| view.read(cx).expected_select.clone());
        cx.update(|window, cx| {
            select.update(cx, |state, cx| state.set_selected_value(&items[jpeg_item], window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).expected(cx), Some(FileTypeKind::Jpeg));
            // Changing the expectation clears the previous report.
            view.update(cx, |view, cx| {
                view.on_expected_confirm(select.clone(), &SelectEvent::Confirm(None), cx);
            });
            assert!(view.read(cx).report.is_none());
        });

        // A detection that finishes after the expectation changed is discarded.
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("file"), "run"), cx);
            view.update(cx, |view, cx| {
                view.on_expected_confirm(select.clone(), &SelectEvent::Confirm(None), cx);
            });
            _ = window.draw(cx);
            let loading = window
                .try_find((ElementId::from("file-report"), "loading"))
                .expect("the progress row renders while detection runs");
            assert_eq!(loading.role(), Some(Role::Status));
            assert_eq!(loading.label(), Some(rust_i18n::t!("app.state.running").as_ref()));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none(), "a stale detection must be discarded");
            assert!(!view.read(cx).loading);
        });

        validate_file(&view, cx);
        cx.update(|window, cx| {
            let detection = view.read(cx).report.as_ref().expect("report is retained");
            assert_eq!(detection.report.expected_matches, Some(false));
            let verdict = window
                .try_find((ElementId::from("file-report"), "verdict"))
                .expect("verdict renders");
            assert_eq!(verdict.role(), Some(Role::Alert));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.invalid").as_ref()));
            let issues = window
                .try_find((ElementId::from("file-report"), "issues"))
                .expect("issues render");
            assert_eq!(issues.role(), Some(Role::Alert));
            let issue = rust_i18n::t!(
                "app.validators.file.issue_expected",
                expected = rust_i18n::t!("app.validators.file.kind_jpeg").as_ref(),
                detected = rust_i18n::t!("app.validators.file.kind_png").as_ref()
            );
            assert!(issues.label().is_some_and(|label| label.contains(issue.as_ref())));
        });
        let _ = std::fs::remove_file(&fixture);
    }

    #[gpui_kit::test]
    fn unknown_bytes_report_invalid_and_unreadable_files_alert_inline(cx: &mut TestAppContext) {
        install(cx);
        let fixture = write_fixture("blob.bin", &[0x00, 0x01, 0x02, 0x03]);
        let stub = Rc::new(StubOpenDialog::new(Some(fixture.clone())));
        let (view, cx) = open_with_dialog(cx, stub);
        let cx: &mut VisualTestContext = cx;

        choose_file(&view, cx);
        validate_file(&view, cx);
        cx.update(|window, cx| {
            let detection = view.read(cx).report.as_ref().expect("report is retained");
            assert_eq!(detection.report.detected, FileTypeKind::Unknown);
            let verdict = window
                .try_find((ElementId::from("file-report"), "verdict"))
                .expect("verdict renders");
            assert_eq!(verdict.role(), Some(Role::Alert));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.invalid").as_ref()));
            let issues = window
                .try_find((ElementId::from("file-report"), "issues"))
                .expect("issues render");
            assert_eq!(issues.role(), Some(Role::Alert));
            assert!(
                issues
                    .label()
                    .is_some_and(|label| label.contains(rust_i18n::t!("app.validators.file.issue_unknown").as_ref()))
            );
        });

        // A picked path that cannot be read shows the error inline near the
        // field, as a named Alert, and keeps the previous selection.
        let missing = std::env::temp_dir().join(format!("oxide-file-view-{}-missing.bin", std::process::id()));
        let _ = std::fs::remove_file(&missing);
        let broken = Rc::new(StubOpenDialog::new(Some(missing)));
        cx.update(|_, cx| {
            view.update(cx, |view, _| view.dialog = broken);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("file"), "choose"), cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let error = view.read(cx).load_error.clone().expect("read error is retained");
            let prefix = rust_i18n::t!("app.validators.file.error_read", error = "");
            assert!(error.starts_with(prefix.as_ref()));
            assert!(view.read(cx).selection.is_some());
            let alert = window
                .try_find((ElementId::from("file-source"), "alert-icon"))
                .expect("the read error alert renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(error.as_ref()));
        });
        let _ = std::fs::remove_file(&fixture);
    }

    #[gpui_kit::test]
    fn long_file_names_and_mime_types_stay_inside_the_page(cx: &mut TestAppContext) {
        install(cx);
        let bounds = gpui_kit::Bounds {
            origin: gpui_kit::Point::default(),
            size: gpui_kit::Size {
                width: px(900.),
                height: px(640.),
            },
        };
        let (window, view) = cx.update(|cx| {
            gpui_kit::open_window(
                gpui_kit::WindowOptions {
                    window_bounds: Some(gpui_kit::WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| FileView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                // OOXML docx carries the longest MIME string in the catalog.
                let bytes = b"PK\x03\x04[Content_Types].xmlword/".to_vec();
                let report = detect_file_type(&FileTypeOptions {
                    data: bytes.clone(),
                    file_name: Some("document.docx".to_string()),
                    expected: None,
                });
                assert_eq!(report.detected, FileTypeKind::Docx);
                view.selection = Some(LoadedFile {
                    name: format!("{}.docx", "long".repeat(80)),
                    bytes,
                });
                view.report = Some(FileDetection { report, expected: None });
                cx.notify();
            });
        });

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window.try_find("file-report").expect("report renders").bounds();
            let details = window
                .try_find((ElementId::from("file-report"), "details"))
                .expect("details render")
                .bounds();
            let field = window.try_find("file-source").expect("file field renders").bounds();
            let selection = window
                .try_find((ElementId::from("file"), "selection"))
                .expect("selection renders")
                .bounds();
            assert!(report.size.width <= viewport);
            assert!(details.size.width <= report.size.width);
            assert!(field.size.width <= viewport);
            assert!(selection.size.width <= field.size.width);
        });
    }
}
