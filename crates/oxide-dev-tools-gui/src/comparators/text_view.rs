//! `text_view` — unified text diff (README Phase 7.10): git-style line diffs
//! and character diffs.
//!
//! Pattern C: left and right text with the mode and context options above the
//! diff report. The page maps the form onto `TextDiffOptions` and calls
//! `diff_text`; comparison and hunk rendering stay in core.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState, NumberInput, Textarea, TextareaState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _,
};
use oxide_dev_tools_core::{DiffMode, TextDiffError, TextDiffOptions, diff_text};

use crate::comparators::compare_page::ComparePage;
use crate::comparators::diff_output::{CompareOutput, OutputTone};
use crate::comparators::differences_summary;
use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run};

/// One completed text diff: the verdict line, its tone, and the unified diff
/// (empty when the inputs are identical).
struct TextDiffResult {
    summary: SharedString,
    tone: OutputTone,
    diff: SharedString,
}

/// The `text` comparator page.
pub struct TextDiffView {
    left: Entity<TextareaState>,
    right: Entity<TextareaState>,
    mode: DiffMode,
    context: Entity<InputState>,
    result: Option<TextDiffResult>,
    error: Option<SharedString>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl TextDiffView {
    /// Creates the page with the core diff defaults (line mode, 3 context lines).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let left = cx.new(|cx| TextareaState::new(window, cx));
        let right = cx.new(|cx| TextareaState::new(window, cx));
        let context = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.comparators.text.context_placeholder"))
        });
        let context_lines = TextDiffOptions::default().context_lines;
        context.update(cx, |input, cx| input.set_value(context_lines.to_string(), window, cx));
        let subscriptions = vec![
            cx.subscribe(&left, Self::on_text_input),
            cx.subscribe(&right, Self::on_text_input),
            cx.subscribe(&context, Self::on_context_input),
        ];
        Self {
            left,
            right,
            mode: DiffMode::Lines,
            context,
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

    /// Editing invalidates the previous diff; a diff belongs to the text that
    /// produced it.
    fn on_text_input(&mut self, _: Entity<TextareaState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.clear_result(cx);
        }
    }

    /// The context field: editing clears the diff; Enter runs the same command
    /// as the Compare button.
    fn on_context_input(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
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

    /// The context-line count; empty falls back to the core default, any
    /// other text must be a whole number.
    fn context_lines(&self, cx: &App) -> Option<usize> {
        let text = self.context.read(cx).value().trim().to_string();
        if text.is_empty() {
            return Some(TextDiffOptions::default().context_lines);
        }
        text.parse::<usize>().ok()
    }

    fn context_validation(&self, cx: &App) -> Option<SharedString> {
        let text = self.context.read(cx).value().trim().to_string();
        if text.is_empty() || text.parse::<usize>().is_ok() {
            return None;
        }
        Some(
            rust_i18n::t!("app.comparators.text.validation_context")
                .into_owned()
                .into(),
        )
    }

    /// Runs the diff with the current form state.
    fn compare(&mut self, cx: &mut Context<Self>) {
        let left = self.left.read(cx).value().to_string();
        let right = self.right.read(cx).value().to_string();
        if left.trim().is_empty() && right.trim().is_empty() {
            return;
        }
        let context_lines = if self.mode == DiffMode::Lines {
            match self.context_lines(cx) {
                Some(lines) => lines,
                None => return,
            }
        } else {
            TextDiffOptions::default().context_lines
        };
        let options = TextDiffOptions {
            left,
            right,
            mode: self.mode,
            context_lines,
            ..TextDiffOptions::default()
        };
        match diff_text(options) {
            Ok(diff) => {
                let (summary, tone) = if diff.is_empty() {
                    (rust_i18n::t!("app.comparators.identical").into_owned(), OutputTone::Success)
                } else {
                    (differences_summary(changed_line_count(&diff)), OutputTone::Warning)
                };
                report_run(&self.on_run, "text", &summary, cx);
                self.error = None;
                self.result = Some(TextDiffResult {
                    summary: summary.into(),
                    tone,
                    diff: diff.into(),
                });
            }
            Err(error) => {
                self.result = None;
                self.error = Some(error_copy(&error));
            }
        }
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.compare(cx);
    }

    /// The mode tabs: whole-line unified diff or character-by-character diff.
    fn render_mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex().w_full().justify_center().child(
            div().id("text-mode-bar").test_support().child(
                TabBar::new("text-mode")
                    .segmented()
                    .selected_index(mode_index(self.mode))
                    .children([
                        Tab::new().label(rust_i18n::t!("app.comparators.text.mode_lines")),
                        Tab::new().label(rust_i18n::t!("app.comparators.text.mode_chars")),
                    ])
                    .on_click(cx.listener(|this, index, _, cx| {
                        let mode = if *index == 1 { DiffMode::Chars } else { DiffMode::Lines };
                        if mode != this.mode {
                            this.mode = mode;
                            this.clear_result(cx);
                        }
                    }))
                    .border_1()
                    .border_color(cx.theme().border),
            ),
        )
    }
}

impl Render for TextDiffView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("text")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.comparators.text.title").into_owned());
        let both_empty = self.left.read(cx).value().trim().is_empty() && self.right.read(cx).value().trim().is_empty();
        let context_validation = self.context_validation(cx);
        let context_invalid = self.mode == DiffMode::Lines && context_validation.is_some();
        let error = self.error.clone();

        let left_field = ToolField::new(
            "text-left",
            rust_i18n::t!("app.comparators.text.left_label"),
            Textarea::new(&self.left).aria_label(rust_i18n::t!("app.comparators.text.left_label")),
        )
        .help(rust_i18n::t!("app.comparators.text.left_help"));
        let left_field = match error.clone() {
            Some(message) => left_field.validation(message),
            None => left_field,
        };

        let right_field = ToolField::new(
            "text-right",
            rust_i18n::t!("app.comparators.text.right_label"),
            Textarea::new(&self.right).aria_label(rust_i18n::t!("app.comparators.text.right_label")),
        )
        .help(rust_i18n::t!("app.comparators.text.right_help"));
        let right_field = match error {
            Some(message) => right_field.validation(message),
            None => right_field,
        };

        let context_field = ToolField::new(
            "text-context",
            rust_i18n::t!("app.comparators.text.context_label"),
            NumberInput::new(&self.context).placeholder(rust_i18n::t!("app.comparators.text.context_placeholder")),
        )
        .help(rust_i18n::t!("app.comparators.text.context_help"));
        let context_field = match context_validation {
            Some(message) => context_field.validation(message),
            None => context_field,
        };

        let form = v_flex()
            .gap_4()
            .child(self.render_mode(cx))
            .child(left_field)
            .child(right_field)
            .when(self.mode == DiffMode::Lines, |this| this.child(context_field))
            .child(
                Button::new((ElementId::from("text"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.compare"))
                    .disabled(both_empty || context_invalid)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let output = match &self.result {
            Some(result) => CompareOutput::new("text-output")
                .verdict(result.summary.clone(), result.tone)
                .content(result.diff.clone()),
            None => CompareOutput::new("text-output"),
        };
        ComparePage::new(title, form, output)
    }
}

fn mode_index(mode: DiffMode) -> usize {
    match mode {
        DiffMode::Lines => 0,
        DiffMode::Chars => 1,
    }
}

/// Maps a core text diff error onto the page's validation copy.
fn error_copy(error: &TextDiffError) -> SharedString {
    match error {
        TextDiffError::InputTooLong { limit } => {
            rust_i18n::t!("app.comparators.text.validation_too_long", limit = limit)
                .into_owned()
                .into()
        }
    }
}

/// Counts changed `-`/`+` rows in a unified diff, ignoring the file headers.
fn changed_line_count(diff: &str) -> usize {
    diff.lines()
        .filter(|line| {
            (line.starts_with('+') || line.starts_with('-')) && !line.starts_with("+++") && !line.starts_with("---")
        })
        .count()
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

    fn set_text(view: &Entity<TextDiffView>, cx: &mut VisualTestContext, left: &str, right: &str) {
        let left = left.to_string();
        let right = right.to_string();
        cx.update(|window, cx| {
            let left_state = view.read(cx).left.clone();
            let right_state = view.read(cx).right.clone();
            left_state.update(cx, |state, cx| state.set_value(left.as_str(), window, cx));
            right_state.update(cx, |state, cx| state.set_value(right.as_str(), window, cx));
        });
    }

    fn run_compare(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("text"), "run"), cx);
        });
    }

    #[gpui_kit::test]
    fn default_page_renders_named_controls_and_empty_output(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TextDiffView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let left = view.read(cx).left.clone();
            let textarea = window
                .try_find(("input", left.entity_id()))
                .expect("the left textarea renders");
            assert_eq!(textarea.role(), Some(Role::MultilineTextInput));
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.comparators.text.left_label").as_ref()));

            let right = view.read(cx).right.clone();
            let textarea = window
                .try_find(("input", right.entity_id()))
                .expect("the right textarea renders");
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.comparators.text.right_label").as_ref()));

            let run = window
                .try_find((ElementId::from("text"), "run"))
                .expect("the compare button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.compare").as_ref()));

            // Empty activation is inert.
            window.click((ElementId::from("text"), "run"), cx);
            assert!(view.read(cx).result.is_none());
            let empty = window
                .try_find((ElementId::from("text-output"), "empty"))
                .expect("the empty output renders");
            assert_eq!(empty.role(), Some(Role::Status));
        });
    }

    #[gpui_kit::test]
    fn line_diff_exposes_the_verdict_report_and_copy(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TextDiffView::new);
        let cx: &mut VisualTestContext = cx;

        set_text(&view, cx, "a\nb\n", "a\nc\n");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the diff is retained");
            assert_eq!(result.summary.as_ref(), differences_summary(2));
            assert!(result.diff.contains("-b"));
            assert!(result.diff.contains("+c"));

            let verdict = window
                .try_find((ElementId::from("text-output"), "verdict"))
                .expect("the verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(differences_summary(2).as_str()));
            let report = window
                .try_find((ElementId::from("text-output"), "report"))
                .expect("the diff report renders");
            assert_eq!(report.role(), Some(Role::Region));
            let copy = window
                .try_find((ElementId::from("text-output"), "copy"))
                .expect("the copy action renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));
        });
    }

    #[gpui_kit::test]
    fn identical_inputs_show_identical_and_editing_clears_the_diff(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TextDiffView::new);
        let cx: &mut VisualTestContext = cx;

        set_text(&view, cx, "same\n", "same\n");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the result is retained");
            assert_eq!(result.summary.as_ref(), rust_i18n::t!("app.comparators.identical").as_ref());
            assert!(result.diff.is_empty());
            let verdict = window
                .try_find((ElementId::from("text-output"), "verdict"))
                .expect("the verdict renders");
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.comparators.identical").as_ref()));
            assert!(window.try_find((ElementId::from("text-output"), "report")).is_none());

            let left = view.read(cx).left.clone();
            left.update(cx, |state, cx| state.set_value("changed\n", window, cx));
            view.update(cx, |view, cx| view.on_text_input(left, &InputEvent::Change, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).result.is_none());
            assert!(window.try_find((ElementId::from("text-output"), "empty")).is_some());
        });
    }

    #[gpui_kit::test]
    fn mode_context_and_character_errors_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TextDiffView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let context = view.read(cx).context.clone();
            assert_eq!(context.read(cx).value().as_ref(), "3");
            let spin = window
                .try_find(("number-input", context.entity_id()))
                .expect("the context spinbutton renders");
            assert_eq!(spin.role(), Some(Role::SpinButton));
            context.update(cx, |state, cx| state.set_value("0", window, cx));
        });
        set_text(&view, cx, "a\nb\nc\n", "a\nx\nc\n");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the diff is retained");
            assert_eq!(result.summary.as_ref(), differences_summary(2));
            // Context 0 renders only the changed hunk without surrounding lines.
            assert!(result.diff.contains("@@ -2 +2 @@"));
            assert!(!result.diff.contains("\n c"));

            // Switching to Characters clears the line diff and hides the context option.
            window.within("text-mode").click(1usize, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).mode, DiffMode::Chars);
            assert!(view.read(cx).result.is_none());
            assert!(window.try_find("text-context").is_none());
            let left = view.read(cx).left.clone();
            let right = view.read(cx).right.clone();
            left.update(cx, |state, cx| state.set_value("abcdef", window, cx));
            right.update(cx, |state, cx| state.set_value("abxdef", window, cx));
            window.click((ElementId::from("text"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the character diff is retained");
            assert!(result.diff.contains("-c"));
            assert!(result.diff.contains("+x"));

            // Character mode rejects inputs above the core limit with inline alerts.
            let oversized = "x".repeat(1_048_577);
            let left = view.read(cx).left.clone();
            left.update(cx, |state, cx| state.set_value(oversized.as_str(), window, cx));
            window.click((ElementId::from("text"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).result.is_none());
            let alert = window
                .try_find((ElementId::from("text-left"), "alert-icon"))
                .expect("the oversized input validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(
                alert.label(),
                Some(rust_i18n::t!("app.comparators.text.validation_too_long", limit = 1_048_576usize).as_ref())
            );
            assert!(window.try_find((ElementId::from("text-right"), "alert-icon")).is_some());
        });
    }

    #[gpui_kit::test]
    fn long_diff_wraps_inside_the_report_and_window(cx: &mut TestAppContext) {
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
                |window, cx| cx.new(|cx| TextDiffView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.result = Some(TextDiffResult {
                    summary: differences_summary(2).into(),
                    tone: OutputTone::Warning,
                    diff: format!("-{}\n+{}", "x".repeat(400), "y".repeat(400)).into(),
                });
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let output = window.try_find("text-output").expect("the output renders").bounds();
            let report = window
                .try_find((ElementId::from("text-output"), "report"))
                .expect("the diff report renders")
                .bounds();
            let lines = window
                .try_find((ElementId::from("text-output"), "lines"))
                .expect("the diff lines render")
                .bounds();
            assert!(output.size.width <= viewport, "output {output:?}, viewport {viewport:?}");
            assert!(report.size.width <= output.size.width);
            assert!(lines.size.width <= report.size.width);
        });
    }
}
