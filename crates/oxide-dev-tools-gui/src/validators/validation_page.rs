//! `validation_page` — Pattern C (Validate) chrome and report presentation.
//!
//! Validator pages retain their concrete core reports. This module only owns
//! the centered page layout, verdict semantics, normalized-value copy action,
//! and bounded report rendering; validation rules stay in core.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::description_list::{DescriptionItem, DescriptionList};

use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Size, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

/// The Pattern C content cap from the design specification.
const CONTENT_MAX_W: gpui_kit::Pixels = px(560.);
/// Keeps control focus rings visible inside the vertically scrolling page.
const FOCUS_RING_CLEARANCE: gpui_kit::Pixels = px(4.);

/// A top-centered validator page with one scrolling content column.
#[derive(IntoElement)]
pub struct ValidationPage {
    title: SharedString,
    form: AnyElement,
    report: AnyElement,
}

impl ValidationPage {
    /// Creates the shared Pattern C chrome for one validator.
    pub fn new(title: impl Into<SharedString>, form: impl IntoElement, report: impl IntoElement) -> Self {
        Self {
            title: title.into(),
            form: form.into_any_element(),
            report: report.into_any_element(),
        }
    }
}

impl RenderOnce for ValidationPage {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let heading = self.title;

        v_flex()
            .id("tool-page")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .px_6()
            .pb_6()
            .child(
                h_flex().justify_center().child(
                    div()
                        .id((ElementId::from("tool-page"), "title"))
                        .role(Role::Heading)
                        .aria_label(heading.clone())
                        .aria_level(1)
                        .text_lg()
                        .font_semibold()
                        .child(heading)
                        .test_support(),
                ),
            )
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .max_w(CONTENT_MAX_W)
                    .mx_auto()
                    .pt_4()
                    .p(FOCUS_RING_CLEARANCE)
                    .gap_4()
                    .child(self.form)
                    .child(self.report),
            )
    }
}

/// A validator's report region: empty state or verdict, normalized value,
/// detail rows, issues, and warnings.
#[derive(IntoElement)]
pub struct ValidationReport {
    id: ElementId,
    verdict: Option<bool>,
    normalized: Option<SharedString>,
    details: Vec<(SharedString, SharedString)>,
    issues: Vec<SharedString>,
    warnings: Vec<SharedString>,
}

impl ValidationReport {
    /// Creates the report shown after a completed validation run.
    pub fn new(id: impl Into<ElementId>, valid: bool) -> Self {
        Self {
            id: id.into(),
            verdict: Some(valid),
            normalized: None,
            details: Vec::new(),
            issues: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Creates the empty report shown before the first run.
    pub fn empty(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            verdict: None,
            normalized: None,
            details: Vec::new(),
            issues: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Adds a normalized value and its Copy action.
    pub fn normalized(mut self, value: impl Into<SharedString>) -> Self {
        self.normalized = Some(value.into());
        self
    }

    /// Appends one label/value report row.
    pub fn detail(mut self, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.details.push((label.into(), value.into()));
        self
    }

    /// Sets the core issue strings displayed as report data.
    pub fn issues(mut self, issues: &[String]) -> Self {
        self.issues = issues.iter().cloned().map(SharedString::from).collect();
        self
    }

    /// Sets the core warning strings displayed as report data.
    pub fn warnings(mut self, warnings: &[String]) -> Self {
        self.warnings = warnings.iter().cloned().map(SharedString::from).collect();
        self
    }
}

impl RenderOnce for ValidationReport {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            verdict,
            normalized,
            details,
            issues,
            warnings,
        } = self;

        let mut report = v_flex()
            .id(id.clone())
            .role(Role::Region)
            .aria_label(rust_i18n::t!("app.validators.report_title"))
            .test_support()
            .w_full()
            .min_w_0()
            .gap_3();

        if let Some(valid) = verdict {
            let verdict_label = if valid {
                rust_i18n::t!("app.state.valid")
            } else {
                rust_i18n::t!("app.state.invalid")
            };
            let verdict_tag = if valid {
                Tag::success().child(verdict_label.clone())
            } else {
                Tag::danger().child(verdict_label.clone())
            };
            report = report.child(
                h_flex()
                    .id((id.clone(), "verdict"))
                    .role(if valid { Role::Status } else { Role::Alert })
                    .aria_label(verdict_label.clone())
                    .test_support()
                    .child(verdict_tag),
            );

            report = report.when_some(normalized, |this, value| this.child(normalized_row(id.clone(), value, cx)));
            report = report.when(!details.is_empty(), |this| {
                let items = details
                    .into_iter()
                    .map(|(label, value)| {
                        DescriptionItem::new(label).value(
                            div()
                                .w_full()
                                .min_w_0()
                                .whitespace_normal()
                                .child(value)
                                .into_any_element(),
                        )
                    })
                    .collect::<Vec<_>>();
                this.child(
                    div()
                        .id((id.clone(), "details"))
                        .test_support()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .child(DescriptionList::vertical().small().bordered(false).children(items)),
                )
            });
            report = report.when(!issues.is_empty(), |this| {
                this.child(message_group(
                    (id.clone(), "issues"),
                    rust_i18n::t!("app.validators.issues").into_owned().into(),
                    issues,
                    Role::Alert,
                    cx.theme().danger,
                ))
            });
            report = report.when(!warnings.is_empty(), |this| {
                this.child(message_group(
                    (id.clone(), "warnings"),
                    rust_i18n::t!("app.validators.warnings").into_owned().into(),
                    warnings,
                    Role::Status,
                    cx.theme().muted_foreground,
                ))
            });
        } else {
            report = report.child(
                div()
                    .id((id, "empty"))
                    .role(Role::Status)
                    .aria_label(rust_i18n::t!("app.state.nothing_to_show"))
                    .test_support()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("app.state.nothing_to_show")),
            );
        }

        report
    }
}

/// The normalized value, wrapped inside its own bounds, plus a named Copy action.
fn normalized_row(id: ElementId, value: SharedString, cx: &mut App) -> impl IntoElement {
    v_flex()
        .id((id.clone(), "normalized"))
        .role(Role::Status)
        .aria_label(value.clone())
        .test_support()
        .w_full()
        .min_w_0()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(rust_i18n::t!("app.validators.normalized")),
        )
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .child(
                    div().flex_1().min_w_0().overflow_hidden().child(
                        div()
                            .id((id.clone(), "normalized-text"))
                            .test_support()
                            .w_full()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_sm()
                            .whitespace_normal()
                            .child(value.clone()),
                    ),
                )
                .child(
                    Clipboard::new((id, "copy"))
                        .value(value)
                        .tooltip(rust_i18n::t!("app.result.copy_hint"))
                        .accessibility_label(rust_i18n::t!("app.result.copy_hint"))
                        .with_size(Size::Small),
                ),
        )
}

/// A named issue/warning list whose accessible label matches its painted text.
pub(crate) fn message_group(
    id: impl Into<ElementId>,
    title: SharedString,
    messages: Vec<SharedString>,
    role: Role,
    color: Hsla,
) -> impl IntoElement {
    let message_text = messages
        .iter()
        .map(|message| message.as_ref())
        .collect::<Vec<_>>()
        .join("\n");
    let accessible = format!("{title}:\n{message_text}");

    v_flex()
        .id(id.into())
        .role(role)
        .aria_label(accessible)
        .test_support()
        .w_full()
        .min_w_0()
        .gap_1()
        .child(div().text_xs().font_semibold().text_color(color).child(title))
        .children(messages.into_iter().map(|message| {
            div()
                .w_full()
                .min_w_0()
                .text_sm()
                .text_color(color)
                .whitespace_normal()
                .child(message)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Render, TestAppContext, VisualTestContext};

    struct ReportTestView {
        verdict: Option<bool>,
        value: SharedString,
    }

    impl Render for ReportTestView {
        fn render(&mut self, _window: &mut Window, _cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            let report = match self.verdict {
                Some(valid) => ValidationReport::new("test-report", valid)
                    .normalized(self.value.clone())
                    .detail("Example", "detail")
                    .issues(&["example issue".to_string()])
                    .warnings(&["example warning".to_string()]),
                None => ValidationReport::empty("test-report"),
            };
            ValidationPage::new("Email", v_flex(), report)
        }
    }

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    #[gpui_kit::test]
    fn report_states_expose_their_semantics_and_copy_action(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(|_, _| ReportTestView {
            verdict: None,
            value: "normalized value".into(),
        });
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let empty = window
                .try_find((ElementId::from("test-report"), "empty"))
                .expect("the empty report renders");
            assert_eq!(empty.role(), Some(Role::Status));
            assert_eq!(empty.label(), Some(rust_i18n::t!("app.state.nothing_to_show").as_ref()));
            assert!(view.read(cx).verdict.is_none());
        });

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.verdict = Some(true);
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let verdict = window
                .try_find((ElementId::from("test-report"), "verdict"))
                .expect("the valid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.valid").as_ref()));

            let normalized = window
                .try_find((ElementId::from("test-report"), "normalized"))
                .expect("the normalized value renders");
            assert_eq!(normalized.role(), Some(Role::Status));
            assert_eq!(normalized.label(), Some("normalized value"));
            let copy = window
                .try_find((ElementId::from("test-report"), "copy"))
                .expect("the copy action renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));
            assert!(window.try_find((ElementId::from("test-report"), "details")).is_some());
            assert!(window.try_find((ElementId::from("test-report"), "warnings")).is_some());
            assert_eq!(view.read(cx).verdict, Some(true));
        });

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.verdict = Some(false);
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let verdict = window
                .try_find((ElementId::from("test-report"), "verdict"))
                .expect("the invalid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Alert));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.invalid").as_ref()));
            let issues = window
                .try_find((ElementId::from("test-report"), "issues"))
                .expect("the issue list renders");
            assert_eq!(issues.role(), Some(Role::Alert));
            assert!(issues.label().is_some_and(|label| label.contains("example issue")));
            assert_eq!(view.read(cx).verdict, Some(false));
        });
    }

    #[gpui_kit::test]
    fn long_normalized_content_stays_inside_the_report_and_window(cx: &mut TestAppContext) {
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
                    cx.new(|_| ReportTestView {
                        verdict: Some(true),
                        value: "unbroken".repeat(200).into(),
                    })
                },
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window.try_find("test-report").expect("report renders").bounds();
            let normalized = window
                .try_find((ElementId::from("test-report"), "normalized"))
                .expect("normalized content renders")
                .bounds();
            let text = window
                .try_find((ElementId::from("test-report"), "normalized-text"))
                .expect("normalized text renders")
                .bounds();
            assert!(report.size.width <= viewport, "report {report:?}, viewport {viewport:?}");
            assert!(normalized.size.width <= report.size.width);
            assert!(text.size.width <= normalized.size.width);
            assert!(report.size.width <= CONTENT_MAX_W);
        });
    }
}
