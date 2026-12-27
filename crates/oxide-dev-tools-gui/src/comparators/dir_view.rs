//! `dir_view` — directory tree comparison (README Phase 7.10).
//!
//! Pattern C: two directory paths with the walk options (content hashing,
//! symlink following, ignore patterns, output format) above the difference
//! report. The walk runs on the background executor; the page calls
//! `compare_dirs` and keeps the last report visible while a new compare is in
//! flight.

use std::path::PathBuf;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use oxide_dev_tools_core::{DirDiffError, DirDiffOptions, DirDiffReport, DirSide, compare_dirs};

use crate::comparators::compare_page::ComparePage;
use crate::comparators::diff_output::{CompareOutput, OutputTone};
use crate::comparators::{differences_summary, parse_list};
use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run};

/// The two output forms behind the format tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirFormat {
    Report,
    Json,
}

impl DirFormat {
    fn index(self) -> usize {
        match self {
            Self::Report => 0,
            Self::Json => 1,
        }
    }
}

/// One completed directory comparison: the verdict line, its tone, and the
/// report text.
struct DirDiffResult {
    summary: SharedString,
    tone: OutputTone,
    text: SharedString,
}

/// The `dir` comparator page.
pub struct DirView {
    left: Entity<InputState>,
    right: Entity<InputState>,
    deep: bool,
    follow_symlinks: bool,
    ignore: Entity<InputState>,
    format: DirFormat,
    result: Option<DirDiffResult>,
    error: Option<(DirSide, SharedString)>,
    loading: bool,
    /// Bumped whenever the inputs change, so an in-flight comparison that
    /// finishes late cannot paint a stale report.
    run_revision: u64,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl DirView {
    /// Creates the page with the core directory diff defaults.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = DirDiffOptions::default();
        let left =
            cx.new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.comparators.dir.left_placeholder")));
        let right = cx
            .new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.comparators.dir.right_placeholder")));
        let ignore = cx
            .new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.comparators.dir.ignore_placeholder")));
        let subscriptions = vec![
            cx.subscribe(&left, Self::on_path_input),
            cx.subscribe(&right, Self::on_path_input),
            cx.subscribe(&ignore, Self::on_path_input),
        ];
        Self {
            left,
            right,
            deep: defaults.compare_contents,
            follow_symlinks: defaults.follow_symlinks,
            ignore,
            format: DirFormat::Report,
            result: None,
            error: None,
            loading: false,
            run_revision: 0,
            on_run: None,
            _subscriptions: subscriptions,
        }
    }

    /// Registers the run reporter the shell's recent-runs history consumes.
    pub fn on_run(mut self, reporter: RunReporter) -> Self {
        self.on_run = Some(reporter);
        self
    }

    /// Editing invalidates the previous report and discards any run in
    /// flight; Enter runs the same command as the Compare button.
    fn on_path_input(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => self.clear_result(cx),
            InputEvent::PressEnter { .. } => self.compare(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    fn clear_result(&mut self, cx: &mut Context<Self>) {
        self.result = None;
        self.error = None;
        self.run_revision = self.run_revision.wrapping_add(1);
        cx.notify();
    }

    /// Walks both trees on the background executor with the current form state.
    fn compare(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let left = self.left.read(cx).value().trim().to_string();
        let right = self.right.read(cx).value().trim().to_string();
        if left.is_empty() || right.is_empty() {
            return;
        }
        let options = DirDiffOptions {
            left_root: PathBuf::from(left),
            right_root: PathBuf::from(right),
            compare_contents: self.deep,
            follow_symlinks: self.follow_symlinks,
            ignore_globs: parse_list(&self.ignore.read(cx).value()),
        };
        let format = self.format;
        self.loading = true;
        self.error = None;
        cx.notify();

        let revision = self.run_revision;
        let task = cx.background_spawn(async move { compare_dirs(options) });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            if let Some(this) = this.upgrade() {
                this.update(cx, |view, cx| {
                    view.loading = false;
                    if view.run_revision == revision {
                        match outcome {
                            Ok(report) => {
                                let result = dir_result(&report, format);
                                report_run(&view.on_run, "dir", result.summary.as_ref(), cx);
                                view.error = None;
                                view.result = Some(result);
                            }
                            Err(error) => {
                                view.result = None;
                                view.error = Some(dir_error(&error));
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.compare(cx);
    }

    /// The output-format selector tabs: line report or JSON array.
    fn render_format_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex().w_full().justify_center().child(
            div().id("dir-format-bar").test_support().child(
                TabBar::new("dir-format")
                    .segmented()
                    .selected_index(self.format.index())
                    .children([
                        Tab::new().label(rust_i18n::t!("app.comparators.dir.format_report")),
                        Tab::new().label(rust_i18n::t!("app.comparators.dir.format_json")),
                    ])
                    .on_click(cx.listener(|this, index, _, cx| {
                        let format = if *index == 1 {
                            DirFormat::Json
                        } else {
                            DirFormat::Report
                        };
                        if format != this.format {
                            this.format = format;
                            this.clear_result(cx);
                        }
                    }))
                    .border_1()
                    .border_color(cx.theme().border),
            ),
        )
    }

    /// The walk options: content hashing and symlink following.
    fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_2()
            .child(
                Checkbox::new("dir-deep")
                    .checked(self.deep)
                    .label(rust_i18n::t!("app.comparators.dir.deep").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.deep = *checked;
                        this.clear_result(cx);
                    })),
            )
            .child(
                Checkbox::new("dir-follow-symlinks")
                    .checked(self.follow_symlinks)
                    .label(rust_i18n::t!("app.comparators.dir.follow_symlinks").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.follow_symlinks = *checked;
                        this.clear_result(cx);
                    })),
            )
    }
}

impl Render for DirView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("dir")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.comparators.dir.title").into_owned());
        let empty_paths = self.left.read(cx).value().trim().is_empty() || self.right.read(cx).value().trim().is_empty();
        let error = self.error.clone();

        let left_field = ToolField::new(
            "dir-left",
            rust_i18n::t!("app.comparators.dir.left_label"),
            Input::new(&self.left)
                .id("dir-left-input")
                .aria_label(rust_i18n::t!("app.comparators.dir.left_label")),
        )
        .help(rust_i18n::t!("app.comparators.dir.left_help"));
        let left_field = match error.as_ref() {
            Some((DirSide::Left, message)) => left_field.validation(message.clone()),
            _ => left_field,
        };

        let right_field = ToolField::new(
            "dir-right",
            rust_i18n::t!("app.comparators.dir.right_label"),
            Input::new(&self.right)
                .id("dir-right-input")
                .aria_label(rust_i18n::t!("app.comparators.dir.right_label")),
        )
        .help(rust_i18n::t!("app.comparators.dir.right_help"));
        let right_field = match error.as_ref() {
            Some((DirSide::Right, message)) => right_field.validation(message.clone()),
            _ => right_field,
        };

        let ignore_field = ToolField::new(
            "dir-ignore",
            rust_i18n::t!("app.comparators.dir.ignore_label"),
            Input::new(&self.ignore)
                .id("dir-ignore-input")
                .aria_label(rust_i18n::t!("app.comparators.dir.ignore_label")),
        )
        .help(rust_i18n::t!("app.comparators.dir.ignore_help"));

        let form = v_flex()
            .gap_4()
            .child(self.render_format_bar(cx))
            .child(left_field)
            .child(right_field)
            .child(ignore_field)
            .child(self.render_options(cx))
            .child(
                Button::new((ElementId::from("dir"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.compare"))
                    .disabled(empty_paths || self.loading)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let output = match &self.result {
            Some(result) => CompareOutput::new("dir-output")
                .loading(self.loading)
                .verdict(result.summary.clone(), result.tone)
                .content(result.text.clone()),
            None => CompareOutput::new("dir-output").loading(self.loading),
        };
        ComparePage::new(title, form, output)
    }
}

/// Maps a core directory report onto the verdict line, tone, and report text.
fn dir_result(report: &DirDiffReport, format: DirFormat) -> DirDiffResult {
    let equal = report.is_equal();
    let (summary, tone) = if equal {
        (rust_i18n::t!("app.comparators.identical").into_owned(), OutputTone::Success)
    } else {
        (differences_summary(report.differences.len()), OutputTone::Warning)
    };
    let text = match format {
        DirFormat::Report => report.to_text(),
        DirFormat::Json => report.to_json(),
    };
    DirDiffResult {
        summary: summary.into(),
        tone,
        text: text.into(),
    }
}

/// Maps a core directory error onto the failing field and the inline copy.
fn dir_error(error: &DirDiffError) -> (DirSide, SharedString) {
    match error {
        DirDiffError::RootMissing { side, path } => (
            *side,
            rust_i18n::t!("app.comparators.dir.validation_missing", path = path.as_str())
                .into_owned()
                .into(),
        ),
        DirDiffError::NotADirectory { side, path } => (
            *side,
            rust_i18n::t!("app.comparators.dir.validation_not_dir", path = path.as_str())
                .into_owned()
                .into(),
        ),
        DirDiffError::Io { side, path, message } => (
            *side,
            rust_i18n::t!("app.comparators.dir.validation_io", path = path.as_str(), message = message.as_str())
                .into_owned()
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext, px};
    use std::path::Path;

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    /// Creates a unique scratch directory under the system temp dir.
    fn temp_root(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock before epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("oxide-dir-view-{}-{nonce}-{tag}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create fixture dir");
        path
    }

    fn write_file(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().expect("file has parent")).expect("create fixture parent");
        std::fs::write(path, content).expect("write fixture file");
    }

    fn set_paths(view: &Entity<DirView>, cx: &mut VisualTestContext, left: &str, right: &str) {
        let left = left.to_string();
        let right = right.to_string();
        cx.update(|window, cx| {
            let left_state = view.read(cx).left.clone();
            let right_state = view.read(cx).right.clone();
            left_state.update(cx, |state, cx| state.set_value(left.as_str(), window, cx));
            right_state.update(cx, |state, cx| state.set_value(right.as_str(), window, cx));
        });
    }

    /// Clicks Compare and lets the background walk finish.
    fn compare(view: &Entity<DirView>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("dir"), "run"), cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).loading, "the walk must finish");
        });
    }

    #[gpui_kit::test]
    fn default_page_renders_named_controls_and_empty_output(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(DirView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = window.try_find("dir-left-input").expect("the left path input renders");
            assert_eq!(input.role(), Some(Role::TextInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.comparators.dir.left_label").as_ref()));

            let input = window
                .try_find("dir-right-input")
                .expect("the right path input renders");
            assert_eq!(input.label(), Some(rust_i18n::t!("app.comparators.dir.right_label").as_ref()));

            let input = window.try_find("dir-ignore-input").expect("the ignore input renders");
            assert_eq!(input.label(), Some(rust_i18n::t!("app.comparators.dir.ignore_label").as_ref()));

            let checkbox = window.try_find("dir-deep").expect("the deep checkbox renders");
            assert_eq!(checkbox.checked(), Some(false));
            let checkbox = window
                .try_find("dir-follow-symlinks")
                .expect("the symlink checkbox renders");
            assert_eq!(checkbox.checked(), Some(false));

            let run = window
                .try_find((ElementId::from("dir"), "run"))
                .expect("the compare button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.compare").as_ref()));

            // Missing path: activation is inert and the empty output stays.
            window.click((ElementId::from("dir"), "run"), cx);
            assert!(view.read(cx).result.is_none());
            assert!(window.try_find((ElementId::from("dir-output"), "empty")).is_some());
        });
    }

    #[gpui_kit::test]
    fn equal_directories_show_identical(cx: &mut TestAppContext) {
        install(cx);
        let left_root = temp_root("equal-left");
        let right_root = temp_root("equal-right");
        write_file(&left_root, "a.txt", "same");
        write_file(&right_root, "a.txt", "same");
        let (view, cx) = cx.add_window_view(DirView::new);
        let cx: &mut VisualTestContext = cx;

        set_paths(&view, cx, &left_root.to_string_lossy(), &right_root.to_string_lossy());
        compare(&view, cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the diff is retained");
            assert_eq!(result.summary.as_ref(), rust_i18n::t!("app.comparators.identical").as_ref());
            assert_eq!(result.tone, OutputTone::Success);
            assert!(result.text.is_empty());
            let verdict = window
                .try_find((ElementId::from("dir-output"), "verdict"))
                .expect("the verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.comparators.identical").as_ref()));
            assert!(window.try_find((ElementId::from("dir-output"), "report")).is_none());
        });
    }

    #[gpui_kit::test]
    fn options_and_json_format_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let left_root = temp_root("opts-left");
        let right_root = temp_root("opts-right");
        write_file(&left_root, "same.txt", "aaaa");
        write_file(&right_root, "same.txt", "bbbb");
        let (view, cx) = cx.add_window_view(DirView::new);
        let cx: &mut VisualTestContext = cx;

        set_paths(&view, cx, &left_root.to_string_lossy(), &right_root.to_string_lossy());
        compare(&view, cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            // Size-only comparison treats same-size files as equal.
            let result = view.read(cx).result.as_ref().expect("the diff is retained");
            assert_eq!(result.summary.as_ref(), rust_i18n::t!("app.comparators.identical").as_ref());
            window.click("dir-deep", cx);
        });
        compare(&view, cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).deep);
            let result = view.read(cx).result.as_ref().expect("the diff is retained");
            assert_eq!(result.summary.as_ref(), differences_summary(1));
            assert!(result.text.contains("~ same.txt"));
            window.within("dir-format").click(1usize, cx);
        });
        compare(&view, cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).format, DirFormat::Json);
            let result = view.read(cx).result.as_ref().expect("the diff is retained");
            assert!(result.text.contains("\"path\": \"same.txt\""));
            assert!(result.text.contains("\"kind\": \"modified\""));
            let report = window
                .try_find((ElementId::from("dir-output"), "report"))
                .expect("the JSON report renders");
            assert_eq!(report.role(), Some(Role::Region));
        });
    }

    #[gpui_kit::test]
    fn missing_roots_and_non_directories_surface_inline_alerts(cx: &mut TestAppContext) {
        install(cx);
        let right_root = temp_root("errors-right");
        let missing = right_root.join("does-not-exist");
        let file = right_root.join("a.txt");
        std::fs::write(&file, "content").expect("write fixture file");
        let (view, cx) = cx.add_window_view(DirView::new);
        let cx: &mut VisualTestContext = cx;

        set_paths(&view, cx, &missing.to_string_lossy(), &right_root.to_string_lossy());
        compare(&view, cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).result.is_none());
            assert!(matches!(view.read(cx).error, Some((DirSide::Left, _))));
            let alert = window
                .try_find((ElementId::from("dir-left"), "alert-icon"))
                .expect("the left validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert!(alert.label().is_some_and(|label| label.contains("does not exist")));
            assert!(window.try_find((ElementId::from("dir-right"), "alert-icon")).is_none());
        });

        set_paths(&view, cx, &right_root.to_string_lossy(), &file.to_string_lossy());
        compare(&view, cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).result.is_none());
            assert!(matches!(view.read(cx).error, Some((DirSide::Right, _))));
            let alert = window
                .try_find((ElementId::from("dir-right"), "alert-icon"))
                .expect("the right validation renders");
            assert!(alert.label().is_some_and(|label| label.contains("is not a directory")));
            assert!(window.try_find((ElementId::from("dir-left"), "alert-icon")).is_none());
        });
    }

    #[gpui_kit::test]
    fn long_report_wraps_inside_the_report_and_window(cx: &mut TestAppContext) {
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
                |window, cx| cx.new(|cx| DirView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.result = Some(DirDiffResult {
                    summary: differences_summary(1).into(),
                    tone: OutputTone::Warning,
                    text: format!("+ {}", "deep/nested/".repeat(80)).into(),
                });
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let output = window.try_find("dir-output").expect("the output renders").bounds();
            let report = window
                .try_find((ElementId::from("dir-output"), "report"))
                .expect("the report renders")
                .bounds();
            let lines = window
                .try_find((ElementId::from("dir-output"), "lines"))
                .expect("the report lines render")
                .bounds();
            assert!(output.size.width <= viewport, "output {output:?}, viewport {viewport:?}");
            assert!(report.size.width <= output.size.width);
            assert!(lines.size.width <= report.size.width);
        });
    }
}
