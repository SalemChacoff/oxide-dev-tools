//! `json_view` — JSON deep compare (README Phase 7.10).
//!
//! Pattern C: left and right JSON documents with the comparison options
//! (array order, numeric tolerance, ignored keys, output format) above the
//! path-addressed difference report. The page calls `compare_json`; parsing
//! and semantic comparison stay in core.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, NumberInput, Textarea, TextareaState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use oxide_dev_tools_core::{JsonDiffError, JsonDiffOptions, JsonSide, compare_json};

use crate::comparators::compare_page::ComparePage;
use crate::comparators::diff_output::{CompareOutput, OutputTone};
use crate::comparators::{differences_summary, parse_list};
use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run};

/// The two output forms behind the format tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JsonFormat {
    Report,
    Patch,
}

impl JsonFormat {
    fn index(self) -> usize {
        match self {
            Self::Report => 0,
            Self::Patch => 1,
        }
    }
}

/// Which field an error belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JsonErrorField {
    Left,
    Right,
    Tolerance,
}

/// One completed JSON comparison: the verdict line, its tone, and the report
/// text (empty when the documents are equal).
struct JsonDiffResult {
    summary: SharedString,
    tone: OutputTone,
    text: SharedString,
}

/// The `json-diff` comparator page.
pub struct JsonDiffView {
    left: Entity<TextareaState>,
    right: Entity<TextareaState>,
    ignore_order: bool,
    tolerance: Entity<InputState>,
    ignore_keys: Entity<InputState>,
    format: JsonFormat,
    result: Option<JsonDiffResult>,
    error: Option<(JsonErrorField, SharedString)>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl JsonDiffView {
    /// Creates the page with the core JSON diff defaults.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let left = cx.new(|cx| TextareaState::new(window, cx));
        let right = cx.new(|cx| TextareaState::new(window, cx));
        let tolerance = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.comparators.json-diff.tolerance_placeholder"))
        });
        let ignore_keys = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.comparators.json-diff.ignore_keys_placeholder"))
        });
        let subscriptions = vec![
            cx.subscribe(&left, Self::on_text_input),
            cx.subscribe(&right, Self::on_text_input),
            cx.subscribe(&tolerance, Self::on_option_input),
            cx.subscribe(&ignore_keys, Self::on_option_input),
        ];
        Self {
            left,
            right,
            ignore_order: JsonDiffOptions::default().ignore_array_order,
            tolerance,
            ignore_keys,
            format: JsonFormat::Report,
            result: None,
            error: None,
            on_run: None,
            _subscriptions: subscriptions,
        }
    }

    /// Registers the run reporter the shell's recent-runs history consumes.
    pub fn on_run(mut self, reporter: RunReporter) -> Self {
        self.on_run = Some(reporter);
        self
    }

    /// Editing invalidates the previous report; a report belongs to the
    /// documents that produced it.
    fn on_text_input(&mut self, _: Entity<TextareaState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.clear_result(cx);
        }
    }

    /// The option fields: editing clears the report; Enter runs the same
    /// command as the Compare button.
    fn on_option_input(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => self.clear_result(cx),
            InputEvent::PressEnter { .. } => self.compare(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    fn clear_result(&mut self, cx: &mut Context<Self>) {
        self.result = None;
        self.error = None;
        cx.notify();
    }

    /// The relative numeric tolerance as a fraction, or `None` while the
    /// field is invalid: empty compares exactly; otherwise a percentage in
    /// `0..=100` becomes a fraction.
    fn tolerance(&self, cx: &App) -> Option<Option<f64>> {
        let text = self.tolerance.read(cx).value().trim().to_string();
        if text.is_empty() {
            return Some(None);
        }
        let percent = text.parse::<f64>().ok()?;
        if (0.0..=100.0).contains(&percent) {
            Some(Some(percent / 100.0))
        } else {
            None
        }
    }

    fn tolerance_validation(&self, cx: &App) -> Option<SharedString> {
        let text = self.tolerance.read(cx).value().trim().to_string();
        if text.is_empty() {
            return None;
        }
        match text.parse::<f64>() {
            Ok(percent) if (0.0..=100.0).contains(&percent) => None,
            _ => Some(
                rust_i18n::t!("app.comparators.json-diff.validation_tolerance")
                    .into_owned()
                    .into(),
            ),
        }
    }

    /// Runs the comparison with the current form state.
    fn compare(&mut self, cx: &mut Context<Self>) {
        let left = self.left.read(cx).value().to_string();
        let right = self.right.read(cx).value().to_string();
        if left.trim().is_empty() || right.trim().is_empty() {
            return;
        }
        let Some(relative_tolerance) = self.tolerance(cx) else {
            return;
        };
        let options = JsonDiffOptions {
            left,
            right,
            ignore_array_order: self.ignore_order,
            relative_tolerance,
            ignore_keys: parse_list(&self.ignore_keys.read(cx).value()),
            ..JsonDiffOptions::default()
        };
        match compare_json(options) {
            Ok(report) => {
                let equal = report.is_equal();
                let (summary, tone) = if equal {
                    (rust_i18n::t!("app.comparators.identical").into_owned(), OutputTone::Success)
                } else {
                    (differences_summary(report.differences.len()), OutputTone::Warning)
                };
                report_run(&self.on_run, "json-diff", &summary, cx);
                let text = if equal {
                    String::new()
                } else {
                    match self.format {
                        JsonFormat::Report => report.to_text(),
                        JsonFormat::Patch => report.to_patch(),
                    }
                };
                self.error = None;
                self.result = Some(JsonDiffResult {
                    summary: summary.into(),
                    tone,
                    text: text.into(),
                });
            }
            Err(error) => {
                self.result = None;
                self.error = Some(json_error(&error));
            }
        }
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.compare(cx);
    }

    /// The output-format selector tabs: path-addressed report or RFC 6902 patch.
    fn render_format_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex().w_full().justify_center().child(
            div().id("json-diff-format-bar").test_support().child(
                TabBar::new("json-diff-format")
                    .segmented()
                    .selected_index(self.format.index())
                    .children([
                        Tab::new().label(rust_i18n::t!("app.comparators.json-diff.format_report")),
                        Tab::new().label(rust_i18n::t!("app.comparators.json-diff.format_patch")),
                    ])
                    .on_click(cx.listener(|this, index, _, cx| {
                        let format = if *index == 1 {
                            JsonFormat::Patch
                        } else {
                            JsonFormat::Report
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

    fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Checkbox::new("json-diff-ignore-order")
            .checked(self.ignore_order)
            .label(rust_i18n::t!("app.comparators.json-diff.ignore_order").into_owned())
            .on_change(cx.listener(|this, checked, _, cx| {
                this.ignore_order = *checked;
                this.clear_result(cx);
            }))
    }
}

impl Render for JsonDiffView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("json-diff")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.comparators.json-diff.title").into_owned());
        let both_empty = self.left.read(cx).value().trim().is_empty() && self.right.read(cx).value().trim().is_empty();
        let tolerance_validation = self.tolerance_validation(cx);
        let tolerance_invalid = tolerance_validation.is_some();
        let error = self.error.clone();

        let left_field = ToolField::new(
            "json-diff-left",
            rust_i18n::t!("app.comparators.json-diff.left_label"),
            Textarea::new(&self.left).aria_label(rust_i18n::t!("app.comparators.json-diff.left_label")),
        )
        .help(rust_i18n::t!("app.comparators.json-diff.left_help"));
        let left_field = match error.as_ref() {
            Some((JsonErrorField::Left, message)) => left_field.validation(message.clone()),
            _ => left_field,
        };

        let right_field = ToolField::new(
            "json-diff-right",
            rust_i18n::t!("app.comparators.json-diff.right_label"),
            Textarea::new(&self.right).aria_label(rust_i18n::t!("app.comparators.json-diff.right_label")),
        )
        .help(rust_i18n::t!("app.comparators.json-diff.right_help"));
        let right_field = match error.as_ref() {
            Some((JsonErrorField::Right, message)) => right_field.validation(message.clone()),
            _ => right_field,
        };

        let tolerance_field = ToolField::new(
            "json-diff-tolerance",
            rust_i18n::t!("app.comparators.json-diff.tolerance_label"),
            NumberInput::new(&self.tolerance)
                .placeholder(rust_i18n::t!("app.comparators.json-diff.tolerance_placeholder")),
        )
        .help(rust_i18n::t!("app.comparators.json-diff.tolerance_help"));
        let tolerance_field = match (tolerance_validation, error.as_ref()) {
            (Some(message), _) => tolerance_field.validation(message),
            (None, Some((JsonErrorField::Tolerance, message))) => tolerance_field.validation(message.clone()),
            _ => tolerance_field,
        };

        let ignore_keys_field = ToolField::new(
            "json-diff-ignore-keys",
            rust_i18n::t!("app.comparators.json-diff.ignore_keys_label"),
            Input::new(&self.ignore_keys)
                .id("json-diff-ignore-keys-input")
                .aria_label(rust_i18n::t!("app.comparators.json-diff.ignore_keys_label")),
        )
        .help(rust_i18n::t!("app.comparators.json-diff.ignore_keys_help"));

        let form = v_flex()
            .gap_4()
            .child(self.render_format_bar(cx))
            .child(left_field)
            .child(right_field)
            .child(tolerance_field)
            .child(ignore_keys_field)
            .child(self.render_options(cx))
            .child(
                Button::new((ElementId::from("json-diff"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.compare"))
                    .disabled(both_empty || tolerance_invalid)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let output = match &self.result {
            Some(result) => CompareOutput::new("json-diff-output")
                .verdict(result.summary.clone(), result.tone)
                .content(result.text.clone()),
            None => CompareOutput::new("json-diff-output"),
        };
        ComparePage::new(title, form, output)
    }
}

/// Maps a core JSON diff error onto the failing field and the inline copy.
fn json_error(error: &JsonDiffError) -> (JsonErrorField, SharedString) {
    match error {
        JsonDiffError::InvalidJson { side, message } => (
            error_field(*side),
            rust_i18n::t!("app.comparators.json-diff.validation_invalid", message = message.as_str())
                .into_owned()
                .into(),
        ),
        JsonDiffError::InputTooLong { side, limit } => (
            error_field(*side),
            rust_i18n::t!("app.comparators.json-diff.validation_too_long", limit = limit)
                .into_owned()
                .into(),
        ),
        JsonDiffError::InvalidTolerance { .. } => (
            JsonErrorField::Tolerance,
            rust_i18n::t!("app.comparators.json-diff.validation_tolerance")
                .into_owned()
                .into(),
        ),
    }
}

fn error_field(side: JsonSide) -> JsonErrorField {
    match side {
        JsonSide::Left => JsonErrorField::Left,
        JsonSide::Right => JsonErrorField::Right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext, px};

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    fn set_docs(view: &Entity<JsonDiffView>, cx: &mut VisualTestContext, left: &str, right: &str) {
        let left = left.to_string();
        let right = right.to_string();
        cx.update(|window, cx| {
            let left_state = view.read(cx).left.clone();
            let right_state = view.read(cx).right.clone();
            left_state.update(cx, |state, cx| state.set_value(left.as_str(), window, cx));
            right_state.update(cx, |state, cx| state.set_value(right.as_str(), window, cx));
            view.update(cx, |view, cx| {
                let left_state = view.left.clone();
                let right_state = view.right.clone();
                view.on_text_input(left_state, &InputEvent::Change, cx);
                view.on_text_input(right_state, &InputEvent::Change, cx);
            });
        });
    }

    fn run_compare(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("json-diff"), "run"), cx);
        });
    }

    #[gpui_kit::test]
    fn default_page_renders_named_controls_and_empty_output(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(JsonDiffView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let left = view.read(cx).left.clone();
            let textarea = window
                .try_find(("input", left.entity_id()))
                .expect("the left textarea renders");
            assert_eq!(textarea.role(), Some(Role::MultilineTextInput));
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.comparators.json-diff.left_label").as_ref()));

            let tolerance = view.read(cx).tolerance.clone();
            let spin = window
                .try_find(("number-input", tolerance.entity_id()))
                .expect("the tolerance spinbutton renders");
            assert_eq!(spin.role(), Some(Role::SpinButton));

            let input = window
                .try_find("json-diff-ignore-keys-input")
                .expect("the ignore-keys input renders");
            assert_eq!(input.role(), Some(Role::TextInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.comparators.json-diff.ignore_keys_label").as_ref()));

            let checkbox = window
                .try_find("json-diff-ignore-order")
                .expect("the order checkbox renders");
            assert_eq!(checkbox.checked(), Some(false));

            let run = window
                .try_find((ElementId::from("json-diff"), "run"))
                .expect("the compare button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.compare").as_ref()));

            // Empty activation is inert.
            window.click((ElementId::from("json-diff"), "run"), cx);
            assert!(view.read(cx).result.is_none());
            assert!(
                window
                    .try_find((ElementId::from("json-diff-output"), "empty"))
                    .is_some()
            );

            // Out-of-range tolerance renders inline validation.
            let tolerance = view.read(cx).tolerance.clone();
            tolerance.update(cx, |state, cx| state.set_value("101", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let alert = window
                .try_find((ElementId::from("json-diff-tolerance"), "alert-icon"))
                .expect("the tolerance validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.comparators.json-diff.validation_tolerance").as_ref()));
        });
    }

    #[gpui_kit::test]
    fn identical_documents_and_invalid_json_route_to_their_states(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(JsonDiffView::new);
        let cx: &mut VisualTestContext = cx;

        set_docs(&view, cx, r#"{"a": 1}"#, r#"{"a": 1}"#);
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the result is retained");
            assert_eq!(result.summary.as_ref(), rust_i18n::t!("app.comparators.identical").as_ref());
            assert!(result.text.is_empty());
            let verdict = window
                .try_find((ElementId::from("json-diff-output"), "verdict"))
                .expect("the verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.comparators.identical").as_ref()));
            assert!(
                window
                    .try_find((ElementId::from("json-diff-output"), "report"))
                    .is_none()
            );
        });

        set_docs(&view, cx, "{", r#"{"a": 1}"#);
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).result.is_none());
            assert!(matches!(view.read(cx).error, Some((JsonErrorField::Left, _))));
            let alert = window
                .try_find((ElementId::from("json-diff-left"), "alert-icon"))
                .expect("the left validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert!(alert.label().is_some_and(|label| label.starts_with("Invalid JSON:")));
            assert!(
                window
                    .try_find((ElementId::from("json-diff-right"), "alert-icon"))
                    .is_none()
            );
        });

        set_docs(&view, cx, r#"{"a": 1}"#, "{");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(
                window
                    .try_find((ElementId::from("json-diff-left"), "alert-icon"))
                    .is_none()
            );
            let alert = window
                .try_find((ElementId::from("json-diff-right"), "alert-icon"))
                .expect("the right validation renders");
            assert!(alert.label().is_some_and(|label| label.starts_with("Invalid JSON:")));
        });

        // Editing clears the error and the previous report.
        set_docs(&view, cx, r#"{"a": 1}"#, r#"{"a": 2}"#);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).error.is_none());
            assert!(
                window
                    .try_find((ElementId::from("json-diff-right"), "alert-icon"))
                    .is_none()
            );
            assert!(
                window
                    .try_find((ElementId::from("json-diff-output"), "empty"))
                    .is_some()
            );
        });
    }

    #[gpui_kit::test]
    fn order_tolerance_and_ignore_keys_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(JsonDiffView::new);
        let cx: &mut VisualTestContext = cx;

        // Array order is positional by default; the checkbox compares as sets.
        set_docs(&view, cx, r#"{"tags": ["a", "b"]}"#, r#"{"tags": ["b", "a"]}"#);
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the result is retained");
            assert_eq!(result.summary.as_ref(), differences_summary(2));
            window.click("json-diff-ignore-order", cx);
        });
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).ignore_order);
            let result = view.read(cx).result.as_ref().expect("the result is retained");
            assert_eq!(result.summary.as_ref(), rust_i18n::t!("app.comparators.identical").as_ref());
        });

        // A relative tolerance of 5% treats 100 and 105 as equal.
        set_docs(&view, cx, r#"{"v": 100}"#, r#"{"v": 105}"#);
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the result is retained");
            assert_eq!(result.summary.as_ref(), differences_summary(1));
            let tolerance = view.read(cx).tolerance.clone();
            tolerance.update(cx, |state, cx| state.set_value("5", window, cx));
        });
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the result is retained");
            assert_eq!(result.summary.as_ref(), rust_i18n::t!("app.comparators.identical").as_ref());
        });

        // Ignored member names are skipped at any depth.
        set_docs(&view, cx, r#"{"a": 1, "ts": 1}"#, r#"{"a": 1, "ts": 2}"#);
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the result is retained");
            assert_eq!(result.summary.as_ref(), differences_summary(1));
            let ignore_keys = view.read(cx).ignore_keys.clone();
            ignore_keys.update(cx, |state, cx| state.set_value("ts", window, cx));
        });
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the result is retained");
            assert_eq!(result.summary.as_ref(), rust_i18n::t!("app.comparators.identical").as_ref());
        });
    }

    #[gpui_kit::test]
    fn patch_format_renders_the_rfc_6902_patch(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(JsonDiffView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.within("json-diff-format").click(1usize, cx);
        });
        set_docs(&view, cx, r#"{"a": 1}"#, r#"{"a": 2}"#);
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).format, JsonFormat::Patch);
            let result = view.read(cx).result.as_ref().expect("the patch is retained");
            assert_eq!(result.summary.as_ref(), differences_summary(1));
            assert!(result.text.contains("\"path\": \"/a\""));
            assert!(result.text.contains("\"op\": \"replace\""));
            let report = window
                .try_find((ElementId::from("json-diff-output"), "report"))
                .expect("the patch report renders");
            assert_eq!(report.role(), Some(Role::Region));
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
                |window, cx| cx.new(|cx| JsonDiffView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.result = Some(JsonDiffResult {
                    summary: differences_summary(1).into(),
                    tone: OutputTone::Warning,
                    text: format!("~ $.value: \"{}\" -> \"{}\"", "a".repeat(400), "b".repeat(400)).into(),
                });
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let output = window
                .try_find("json-diff-output")
                .expect("the output renders")
                .bounds();
            let report = window
                .try_find((ElementId::from("json-diff-output"), "report"))
                .expect("the report renders")
                .bounds();
            let lines = window
                .try_find((ElementId::from("json-diff-output"), "lines"))
                .expect("the report lines render")
                .bounds();
            assert!(output.size.width <= viewport, "output {output:?}, viewport {viewport:?}");
            assert!(report.size.width <= output.size.width);
            assert!(lines.size.width <= report.size.width);
        });
    }
}
