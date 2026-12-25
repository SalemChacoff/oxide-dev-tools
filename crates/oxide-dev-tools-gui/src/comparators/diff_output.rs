//! `diff_output` — the Pattern C comparator result surface: a status verdict
//! row above a bounded monospace report whose lines are tinted by their diff
//! marker (`+` added, `-` removed), with a Copy action.
//!
//! The report is user data, never translated. Lines wrap at word boundaries
//! inside the report bounds so the pane width never changes; the page bounds
//! tests assert the line container stays within the report and the window.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Size, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

/// The verdict tag tone: identical/met/satisfied results read as success,
/// informative relation output as info, found differences as warning, and a
/// failed relation assertion as danger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputTone {
    /// Identical inputs or a satisfied relation.
    Success,
    /// Informative relation output.
    Info,
    /// Differences found.
    Warning,
    /// A required relation was not met.
    Danger,
}

/// The comparator result region: optional verdict, optional monospace report
/// block with Copy, loading row, or the empty state.
#[derive(IntoElement)]
pub struct CompareOutput {
    id: ElementId,
    verdict: Option<SharedString>,
    tone: OutputTone,
    content: SharedString,
    loading: bool,
}

impl CompareOutput {
    /// Creates the empty output state. The `id` namespaces every child marker.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            verdict: None,
            tone: OutputTone::Success,
            content: SharedString::default(),
            loading: false,
        }
    }

    /// Sets the verdict/status line and its tone; the Status node's accessible
    /// label is this same string.
    pub fn verdict(mut self, verdict: impl Into<SharedString>, tone: OutputTone) -> Self {
        self.verdict = Some(verdict.into());
        self.tone = tone;
        self
    }

    /// Sets the monospace report body (user data, never translated).
    pub fn content(mut self, content: impl Into<SharedString>) -> Self {
        self.content = content.into();
        self
    }

    /// Shows the in-flight progress row while a comparison is running.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }
}

impl RenderOnce for CompareOutput {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            verdict,
            tone,
            content,
            loading,
        } = self;
        let has_verdict = verdict.is_some();
        let has_content = !content.is_empty();

        let mut output = v_flex()
            .id(id.clone())
            .role(Role::Region)
            .aria_label(rust_i18n::t!("app.comparators.report_title"))
            .test_support()
            .w_full()
            .min_w_0()
            .gap_3();

        if loading {
            output = output.child(loading_row(id.clone(), cx));
        }
        if let Some(verdict) = verdict {
            output = output.child(verdict_row(id.clone(), verdict, tone));
        }
        if has_content {
            output = output.child(report_block(id.clone(), content, cx));
        }
        if !loading && !has_verdict && !has_content {
            output = output.child(empty_row(id, cx));
        }
        output
    }
}

/// The verdict/status row: the tag and the accessible Status node share the
/// same string.
fn verdict_row(id: ElementId, verdict: SharedString, tone: OutputTone) -> impl IntoElement {
    let tag = match tone {
        OutputTone::Success => Tag::success(),
        OutputTone::Info => Tag::info(),
        OutputTone::Warning => Tag::warning(),
        OutputTone::Danger => Tag::danger(),
    };
    h_flex()
        .id((id, "verdict"))
        .role(Role::Status)
        .aria_label(verdict.clone())
        .test_support()
        .child(tag.child(verdict))
}

/// The in-flight progress row, matching the validators' loading treatment.
fn loading_row(id: ElementId, cx: &App) -> impl IntoElement {
    h_flex()
        .id((id, "loading"))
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

/// The muted empty state shown before the first comparison.
fn empty_row(id: ElementId, cx: &App) -> impl IntoElement {
    div()
        .id((id, "empty"))
        .role(Role::Status)
        .aria_label(rust_i18n::t!("app.state.nothing_to_show"))
        .test_support()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(rust_i18n::t!("app.state.nothing_to_show"))
}

/// The dedicated report block: a titled header with Copy and the line body.
fn report_block(id: ElementId, content: SharedString, cx: &App) -> impl IntoElement {
    v_flex()
        .id((id.clone(), "report"))
        .role(Role::Region)
        .aria_label(rust_i18n::t!("app.comparators.report_title"))
        .test_support()
        .w_full()
        .min_w_0()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .px_3()
                .py_2()
                .justify_between()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(cx.theme().muted_foreground)
                        .child(rust_i18n::t!("app.comparators.report_title")),
                )
                .child(
                    Clipboard::new((id.clone(), "copy"))
                        .value(content.clone())
                        .tooltip(rust_i18n::t!("app.result.copy_hint"))
                        .accessibility_label(rust_i18n::t!("app.result.copy_hint"))
                        .with_size(Size::Small),
                ),
        )
        .child(report_lines(id, content, cx))
}

/// The report body: one monospace line per diff line, tinted by its marker.
/// The container is the measured text block: it takes the report width and
/// each line wraps at word boundaries, so long content grows vertically
/// instead of widening the pane.
fn report_lines(id: ElementId, content: SharedString, cx: &App) -> impl IntoElement {
    let mono = cx.theme().mono_font_family.clone();
    let lines = content
        .lines()
        .map(|line| {
            div()
                .w_full()
                .whitespace_normal()
                .font_family(mono.clone())
                .text_sm()
                .text_color(line_color(line, cx))
                .child(line.to_string())
        })
        .collect::<Vec<_>>();

    v_flex()
        .id((id, "lines"))
        .test_support()
        .w_full()
        .px_3()
        .py_2()
        .children(lines)
}

/// The line tint for a report line: diff headers and hunk markers read as
/// secondary copy, added lines as success, removed lines as danger, and
/// everything else (changed `~` lines, context, JSON patch bodies) as
/// primary text.
fn line_color(line: &str, cx: &App) -> Hsla {
    if line.starts_with("+++") || line.starts_with("---") || line.starts_with("@@") {
        cx.theme().muted_foreground
    } else if line.starts_with('+') {
        cx.theme().success
    } else if line.starts_with('-') {
        cx.theme().danger
    } else {
        cx.theme().foreground
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comparators::ComparePage;
    use crate::comparators::compare_page::CONTENT_MAX_W;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Context, Render, TestAppContext, VisualTestContext, px};

    struct OutputTestView {
        verdict: Option<SharedString>,
        tone: OutputTone,
        content: SharedString,
        loading: bool,
    }

    impl OutputTestView {
        fn empty() -> Self {
            Self {
                verdict: None,
                tone: OutputTone::Success,
                content: SharedString::default(),
                loading: false,
            }
        }
    }

    impl Render for OutputTestView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let mut output = CompareOutput::new("test-output").loading(self.loading);
            if let Some(verdict) = self.verdict.clone() {
                output = output.verdict(verdict, self.tone);
            }
            ComparePage::new("Text diff", v_flex(), output.content(self.content.clone()))
        }
    }

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    #[gpui_kit::test]
    fn output_states_expose_their_semantics_and_copy_action(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(|_, _| OutputTestView::empty());
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let empty = window
                .try_find((ElementId::from("test-output"), "empty"))
                .expect("the empty output renders");
            assert_eq!(empty.role(), Some(Role::Status));
            assert_eq!(empty.label(), Some(rust_i18n::t!("app.state.nothing_to_show").as_ref()));
            assert!(window.try_find((ElementId::from("test-output"), "report")).is_none());
        });

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.verdict = Some(rust_i18n::t!("app.comparators.identical").into_owned().into());
                view.tone = OutputTone::Success;
                view.content = "-old\n+new".into();
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let verdict = window
                .try_find((ElementId::from("test-output"), "verdict"))
                .expect("the verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.comparators.identical").as_ref()));
            let report = window
                .try_find((ElementId::from("test-output"), "report"))
                .expect("the report block renders");
            assert_eq!(report.role(), Some(Role::Region));
            let copy = window
                .try_find((ElementId::from("test-output"), "copy"))
                .expect("the copy action renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));
            assert!(window.try_find((ElementId::from("test-output"), "lines")).is_some());
            assert!(window.try_find((ElementId::from("test-output"), "empty")).is_none());
        });

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.loading = true;
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let loading = window
                .try_find((ElementId::from("test-output"), "loading"))
                .expect("the loading row renders");
            assert_eq!(loading.role(), Some(Role::Status));
            assert_eq!(loading.label(), Some(rust_i18n::t!("app.state.running").as_ref()));
            // Previous content stays painted while the next run is in flight.
            assert!(window.try_find((ElementId::from("test-output"), "verdict")).is_some());
            assert!(window.try_find((ElementId::from("test-output"), "report")).is_some());
        });
    }

    #[gpui_kit::test]
    fn long_report_lines_wrap_inside_the_report_and_window(cx: &mut TestAppContext) {
        install(cx);
        let bounds = gpui_kit::Bounds {
            origin: gpui_kit::Point::default(),
            size: gpui_kit::Size {
                width: px(900.),
                height: px(640.),
            },
        };
        let (window, _view) = cx.update(|cx| {
            gpui_kit::open_window(
                gpui_kit::WindowOptions {
                    window_bounds: Some(gpui_kit::WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                |_, cx| {
                    cx.new(|_| OutputTestView {
                        verdict: Some(rust_i18n::t!("app.comparators.identical").into_owned().into()),
                        tone: OutputTone::Success,
                        content: format!("-{}\n+{}", "x".repeat(400), "y".repeat(400)).into(),
                        loading: false,
                    })
                },
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let output = window.try_find("test-output").expect("output renders").bounds();
            let report = window
                .try_find((ElementId::from("test-output"), "report"))
                .expect("report renders")
                .bounds();
            let lines = window
                .try_find((ElementId::from("test-output"), "lines"))
                .expect("lines render")
                .bounds();
            assert!(output.size.width <= viewport, "output {output:?}, viewport {viewport:?}");
            assert!(report.size.width <= output.size.width);
            assert!(lines.size.width <= report.size.width);
            assert!(report.size.width <= CONTENT_MAX_W);
        });
    }
}
