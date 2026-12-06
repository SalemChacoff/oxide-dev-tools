//! `count_view` — the `count` tool page (README Phase 7.7): text statistics
//! for a block of text. Pattern A: the input on the left, the labelled report
//! (characters, bytes, words, lines, paragraphs) on the right.
//!
//! The page calls the core `count_text_stats` entry point directly. Counting
//! is total — core reports on every input — so there is no validation path;
//! the run action is gated only on empty input, mirroring the case page.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window,
};
use oxide_dev_tools_core::{TextStatsOptions, TextStatsReport, count_text_stats};

use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run, summarize};
use crate::shared::{OutputPanel, ToolField, ToolPage};

/// The locale keys for the report lines, in report order.
const METRIC_KEYS: [&str; 5] = [
    "app.text.count.metric_characters",
    "app.text.count.metric_bytes",
    "app.text.count.metric_words",
    "app.text.count.metric_lines",
    "app.text.count.metric_paragraphs",
];

/// The `count` tool page.
pub struct CountView {
    input: Entity<TextareaState>,
    report: Option<TextStatsReport>,
    result: SharedString,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl CountView {
    /// Creates the page with the core default (empty input).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx));

        let subscriptions = vec![
            cx.subscribe(&input, Self::on_input_change),
            // Resizes re-run the render so the panes switch between the
            // side-by-side and stacked layouts.
            cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
        ];

        Self {
            input,
            report: None,
            result: SharedString::default(),
            on_run: None,
            _subscriptions: subscriptions,
        }
    }

    /// Registers the run reporter the shell's recent-runs history consumes.
    pub fn on_run(mut self, reporter: RunReporter) -> Self {
        self.on_run = Some(reporter);
        self
    }

    /// Keeps the run button's disabled state in step with the input.
    fn on_input_change(&mut self, _: Entity<TextareaState>, _: &InputEvent, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Runs the counter with the current form state.
    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }

        let report = count_text_stats(TextStatsOptions { input });
        let result = report_text(&report);
        report_run(&self.on_run, "count", &summarize(&result), cx);
        self.result = result.into();
        self.report = Some(report);
        cx.notify();
    }

    /// The decision area: the primary action for the page.
    fn render_actions(&self, empty_input: bool, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new((ElementId::from("count"), "run"))
            .primary()
            .label(rust_i18n::t!("app.text.count.count"))
            .disabled(empty_input)
            .w_full()
            .on_click(cx.listener(Self::run))
    }
}

/// Formats the report as the labelled monospace lines the output panel paints.
fn report_text(report: &TextStatsReport) -> String {
    let values = [
        report.characters,
        report.bytes,
        report.words,
        report.lines,
        report.paragraphs,
    ];
    METRIC_KEYS
        .iter()
        .zip(values)
        .map(|(key, value)| format!("{}: {value}", rust_i18n::t!(*key)))
        .collect::<Vec<_>>()
        .join("\n")
}

impl Render for CountView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("count")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.text.count.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();

        let input_field = ToolField::new(
            "count-input",
            rust_i18n::t!("app.text.count.input_label"),
            Textarea::new(&self.input).aria_label(rust_i18n::t!("app.text.count.input_label")),
        )
        .help(rust_i18n::t!("app.text.count.input_help"));

        let form = v_flex()
            .gap_4()
            .child(input_field)
            .child(self.render_actions(empty_input, cx));

        ToolPage::new(title, form, OutputPanel::new("count-output").content(self.result.clone())).form_id("count-form")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext};

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    fn report(characters: usize, bytes: usize, words: usize, lines: usize, paragraphs: usize) -> TextStatsReport {
        TextStatsReport {
            characters,
            bytes,
            words,
            lines,
            paragraphs,
        }
    }

    #[gpui_kit::test]
    fn counts_the_full_report_through_the_page(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(CountView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("count-input").is_some());

            // The run button is named by its visible label.
            let run = window
                .try_find((ElementId::from("count"), "run"))
                .expect("run button is rendered");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.text.count.count").as_ref()));

            // The textarea is named by the visible field label.
            let input = view.read(cx).input.clone();
            let textarea = window
                .try_find(("input", input.entity_id()))
                .expect("the input textarea is rendered");
            assert_eq!(textarea.role(), Some(Role::MultilineTextInput));
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.text.count.input_label").as_ref()));
        });

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("hello world", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("count"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).report, Some(report(11, 11, 2, 1, 1)));
            let result = view.read(cx).result.clone();
            let content = window
                .try_find((ElementId::from("count-output"), "content"))
                .expect("output content is rendered");
            assert_eq!(content.role(), Some(Role::Status));
            assert_eq!(content.label(), Some(result.as_ref()));
        });
    }

    #[gpui_kit::test]
    fn run_waits_for_input_before_enabling(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(CountView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            // Empty input: activation is inert and no report appears.
            window.click((ElementId::from("count"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none());
            assert_eq!(view.read(cx).result.as_ref(), "");
            assert!(window.try_find((ElementId::from("count-output"), "content")).is_none());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("hi", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("count"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).report, Some(report(2, 2, 1, 1, 1)));
        });
    }

    #[gpui_kit::test]
    fn multiline_unicode_input_counts_bytes_and_paragraphs(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(CountView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("héllo\n\nworld", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("count"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            // é is two UTF-8 bytes; the blank line separates two paragraphs.
            assert_eq!(view.read(cx).report, Some(report(12, 13, 2, 3, 2)));
        });
    }

    #[gpui_kit::test]
    fn long_result_wraps_inside_the_output_pane(cx: &mut TestAppContext) {
        install(cx);
        // Wide window: the side-by-side layout is the one where an oversized
        // result can widen the pane past the window edge.
        let bounds = gpui_kit::Bounds {
            origin: gpui_kit::Point::default(),
            size: gpui_kit::Size {
                width: gpui_kit::px(1200.),
                height: gpui_kit::px(800.),
            },
        };
        let (window, view) = cx.update(|cx| {
            gpui_kit::open_window(
                gpui_kit::WindowOptions {
                    window_bounds: Some(gpui_kit::WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| CountView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        // One unbreakable token far wider than any pane: the shared panel
        // clips it and keeps its own bounds inside the window.
        let long = "word".repeat(500);
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.result = long.into();
                cx.notify();
            });
        });

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let panel = window.try_find("count-output").expect("output panel renders").bounds();
            let content = window
                .try_find((ElementId::from("count-output"), "content"))
                .expect("result content renders")
                .bounds();
            assert!(
                panel.size.width <= viewport,
                "the output pane must stay inside the window: pane {:?}, viewport {:?}",
                panel.size.width,
                viewport,
            );
            assert!(
                content.size.width <= panel.size.width,
                "clipped content must stay inside the pane: content {:?}, pane {:?}",
                content.size.width,
                panel.size.width,
            );
        });
    }
}
