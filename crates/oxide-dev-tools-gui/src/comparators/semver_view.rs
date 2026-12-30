//! `semver_view` — semantic version comparison (README Phase 7.10).
//!
//! Pattern C: two modes behind a segmented tab bar mirroring `SemverKind` —
//! `Compare` (two versions with an optional asserted relation) and
//! `Satisfies` (a version against a Cargo-style requirement range). The page
//! calls `compare_semver`; parsing and precedence stay in core.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _,
};
use oxide_dev_tools_core::{
    SemverCompareOptions, SemverError, SemverExpectation, SemverKind, SemverReport, SemverSatisfiesOptions, SemverSide,
    compare_semver,
};

use crate::comparators::compare_page::ComparePage;
use crate::comparators::diff_output::{CompareOutput, OutputTone};
use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run};

/// The two operations behind the page's tabs, mirroring `SemverKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SemverMode {
    Compare,
    Satisfies,
}

impl SemverMode {
    fn index(self) -> usize {
        match self {
            Self::Compare => 0,
            Self::Satisfies => 1,
        }
    }

    fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Satisfies,
            _ => Self::Compare,
        }
    }
}

/// Expectation choices in select order; index 0 asserts nothing.
const EXPECTATIONS: [Option<SemverExpectation>; 6] = [
    None,
    Some(SemverExpectation::Lt),
    Some(SemverExpectation::Le),
    Some(SemverExpectation::Eq),
    Some(SemverExpectation::Ge),
    Some(SemverExpectation::Gt),
];

fn expectation_key(index: usize) -> &'static str {
    match index {
        1 => "app.comparators.semver.expectation_lt",
        2 => "app.comparators.semver.expectation_le",
        3 => "app.comparators.semver.expectation_eq",
        4 => "app.comparators.semver.expectation_ge",
        5 => "app.comparators.semver.expectation_gt",
        _ => "app.comparators.semver.expectation_any",
    }
}

/// Which operand field an error belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SemverErrorField {
    Left,
    Right,
}

/// One completed SemVer check: verdict tag text, tone, and the copyable line.
struct SemverResult {
    verdict: SharedString,
    tone: OutputTone,
    line: SharedString,
}

/// The `semver` comparator page.
pub struct SemverView {
    mode: SemverMode,
    left: Entity<InputState>,
    right: Entity<InputState>,
    expectation_items: Vec<SharedString>,
    expectation_select: Entity<SelectState<SearchableVec<SharedString>>>,
    result: Option<SemverResult>,
    error: Option<(SemverErrorField, SharedString)>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl SemverView {
    /// Creates the page with the core SemVer defaults (Compare, any relation).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let left = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.comparators.semver.left_placeholder"))
        });
        let right = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.comparators.semver.right_placeholder"))
        });
        let expectation_items = (0..EXPECTATIONS.len())
            .map(|index| rust_i18n::t!(expectation_key(index)).into_owned().into())
            .collect::<Vec<SharedString>>();
        let expectation_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(expectation_items.clone()),
                Some(gpui_kit::component::IndexPath::new(0)),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&left, Self::on_input),
            cx.subscribe(&right, Self::on_input),
            cx.subscribe(&expectation_select, Self::on_expectation_confirm),
        ];
        Self {
            mode: SemverMode::Compare,
            left,
            right,
            expectation_items,
            expectation_select,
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

    /// Editing invalidates the previous result; Enter runs the same command
    /// as the Compare button.
    fn on_input(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => self.clear_result(cx),
            InputEvent::PressEnter { .. } => self.compare(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    fn on_expectation_confirm(
        &mut self,
        _: Entity<SelectState<SearchableVec<SharedString>>>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            self.clear_result(cx);
        }
    }

    fn clear_result(&mut self, cx: &mut Context<Self>) {
        self.result = None;
        self.error = None;
        cx.notify();
    }

    /// The selected asserted relation; index 0 is "Any relation".
    fn expectation(&self, cx: &App) -> Option<SemverExpectation> {
        let value = self.expectation_select.read(cx).selected_value()?;
        let index = self.expectation_items.iter().position(|item| item == value)?;
        EXPECTATIONS.get(index).copied().flatten()
    }

    /// Runs the check with the current form state.
    fn compare(&mut self, cx: &mut Context<Self>) {
        let left = self.left.read(cx).value().trim().to_string();
        let right = self.right.read(cx).value().trim().to_string();
        if left.is_empty() || right.is_empty() {
            return;
        }
        let kind = match self.mode {
            SemverMode::Compare => SemverKind::Compare(SemverCompareOptions {
                left,
                right,
                ..SemverCompareOptions::default()
            }),
            SemverMode::Satisfies => SemverKind::Satisfies(SemverSatisfiesOptions {
                version: left,
                requirement: right,
            }),
        };
        match compare_semver(kind) {
            Ok(report) => {
                let result = self.semver_result(&report, cx);
                report_run(&self.on_run, "semver", result.verdict.as_ref(), cx);
                self.error = None;
                self.result = Some(result);
            }
            Err(error) => {
                self.result = None;
                self.error = Some(semver_error(&error));
            }
        }
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.compare(cx);
    }

    /// Maps a core SemVer report onto the verdict tag, tone, and report line.
    fn semver_result(&self, report: &SemverReport, cx: &App) -> SemverResult {
        match report {
            SemverReport::Comparison(comparison) => {
                let line: SharedString = comparison.to_text().into();
                match self.expectation(cx) {
                    Some(expected) => {
                        let met = comparison.meets(Some(expected));
                        SemverResult {
                            verdict: if met {
                                rust_i18n::t!("app.comparators.semver.met").into_owned().into()
                            } else {
                                rust_i18n::t!("app.comparators.semver.not_met").into_owned().into()
                            },
                            tone: if met { OutputTone::Success } else { OutputTone::Danger },
                            line,
                        }
                    }
                    None => SemverResult {
                        verdict: line,
                        tone: OutputTone::Info,
                        line: SharedString::default(),
                    },
                }
            }
            SemverReport::Satisfaction(satisfaction) => {
                let satisfied = satisfaction.is_satisfied();
                let line: SharedString = if satisfied {
                    satisfaction.to_text().into()
                } else {
                    rust_i18n::t!(
                        "app.comparators.semver.not_satisfied_line",
                        version = satisfaction.version.to_string(),
                        requirement = satisfaction.requirement.to_string()
                    )
                    .into_owned()
                    .into()
                };
                SemverResult {
                    verdict: if satisfied {
                        rust_i18n::t!("app.comparators.semver.satisfied").into_owned().into()
                    } else {
                        rust_i18n::t!("app.comparators.semver.not_satisfied")
                            .into_owned()
                            .into()
                    },
                    tone: if satisfied {
                        OutputTone::Success
                    } else {
                        OutputTone::Danger
                    },
                    line,
                }
            }
        }
    }

    /// The mode tabs: precedence compare or requirement satisfaction.
    fn render_mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex().w_full().justify_center().child(
            div().id("semver-mode-bar").test_support().child(
                TabBar::new("semver-mode")
                    .segmented()
                    .selected_index(self.mode.index())
                    .children([
                        Tab::new().label(rust_i18n::t!("app.comparators.semver.mode_compare")),
                        Tab::new().label(rust_i18n::t!("app.comparators.semver.mode_satisfies")),
                    ])
                    .on_click(cx.listener(|this, index, _, cx| {
                        let mode = SemverMode::from_index(*index);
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

impl Render for SemverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("semver")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.comparators.semver.title").into_owned());
        let both_empty = self.left.read(cx).value().trim().is_empty() && self.right.read(cx).value().trim().is_empty();
        let (left_label, right_label, right_help) = match self.mode {
            SemverMode::Compare => (
                SharedString::from(rust_i18n::t!("app.comparators.semver.left_label").into_owned()),
                SharedString::from(rust_i18n::t!("app.comparators.semver.right_label").into_owned()),
                rust_i18n::t!("app.comparators.semver.right_help"),
            ),
            SemverMode::Satisfies => (
                SharedString::from(rust_i18n::t!("app.comparators.semver.version_label").into_owned()),
                SharedString::from(rust_i18n::t!("app.comparators.semver.requirement_label").into_owned()),
                rust_i18n::t!("app.comparators.semver.requirement_help"),
            ),
        };
        let error = self.error.clone();

        let left_field = ToolField::new(
            "semver-left",
            left_label.clone(),
            Input::new(&self.left)
                .id("semver-left-input")
                .aria_label(left_label.clone()),
        )
        .help(rust_i18n::t!("app.comparators.semver.left_help"));
        let left_field = match error.as_ref() {
            Some((SemverErrorField::Left, message)) => left_field.validation(message.clone()),
            _ => left_field,
        };

        let right_field = ToolField::new(
            "semver-right",
            right_label.clone(),
            Input::new(&self.right)
                .id("semver-right-input")
                .aria_label(right_label.clone()),
        )
        .help(right_help);
        let right_field = match error.as_ref() {
            Some((SemverErrorField::Right, message)) => right_field.validation(message.clone()),
            _ => right_field,
        };

        let expectation_field = ToolField::new(
            "semver-expectation",
            rust_i18n::t!("app.comparators.semver.expectation_label"),
            Select::new(&self.expectation_select)
                .id("semver-expectation-select")
                .accessibility_label(rust_i18n::t!("app.comparators.semver.expectation_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.comparators.semver.expectation_help"));

        let form = v_flex()
            .gap_4()
            .child(self.render_mode(cx))
            .child(left_field)
            .child(right_field)
            .when(self.mode == SemverMode::Compare, |this| this.child(expectation_field))
            .child(
                Button::new((ElementId::from("semver"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.compare"))
                    .disabled(both_empty)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let output = match &self.result {
            Some(result) => CompareOutput::new("semver-output")
                .verdict(result.verdict.clone(), result.tone)
                .content(result.line.clone()),
            None => CompareOutput::new("semver-output"),
        };
        ComparePage::new(title, form, output)
    }
}

/// Maps a core SemVer error onto the failing field and the inline copy.
fn semver_error(error: &SemverError) -> (SemverErrorField, SharedString) {
    match error {
        SemverError::InvalidVersion { side, .. } => (
            side_field(*side),
            rust_i18n::t!("app.comparators.semver.validation_version")
                .into_owned()
                .into(),
        ),
        SemverError::InvalidRequirement { .. } => (
            SemverErrorField::Right,
            rust_i18n::t!("app.comparators.semver.validation_requirement")
                .into_owned()
                .into(),
        ),
        SemverError::InputTooLong { side, limit } => (
            side_field(*side),
            rust_i18n::t!("app.comparators.semver.validation_too_long", limit = limit)
                .into_owned()
                .into(),
        ),
    }
}

fn side_field(side: SemverSide) -> SemverErrorField {
    match side {
        SemverSide::Left => SemverErrorField::Left,
        SemverSide::Right => SemverErrorField::Right,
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

    fn set_operands(view: &Entity<SemverView>, cx: &mut VisualTestContext, left: &str, right: &str) {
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
            window.click((ElementId::from("semver"), "run"), cx);
        });
    }

    #[gpui_kit::test]
    fn default_page_renders_named_controls_and_empty_output(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SemverView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = window.try_find("semver-left-input").expect("the left input renders");
            assert_eq!(input.role(), Some(Role::TextInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.comparators.semver.left_label").as_ref()));

            let input = window.try_find("semver-right-input").expect("the right input renders");
            assert_eq!(input.label(), Some(rust_i18n::t!("app.comparators.semver.right_label").as_ref()));

            assert!(window.try_find("semver-expectation").is_some());
            let run = window
                .try_find((ElementId::from("semver"), "run"))
                .expect("the compare button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.compare").as_ref()));

            // Empty activation is inert.
            window.click((ElementId::from("semver"), "run"), cx);
            assert!(view.read(cx).result.is_none());
            let empty = window
                .try_find((ElementId::from("semver-output"), "empty"))
                .expect("the empty output renders");
            assert_eq!(empty.role(), Some(Role::Status));
        });
    }

    #[gpui_kit::test]
    fn compare_renders_the_relation_and_expectation_verdict(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SemverView::new);
        let cx: &mut VisualTestContext = cx;

        set_operands(&view, cx, "1.2.3", "2.0.0");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the comparison is retained");
            assert_eq!(result.verdict.as_ref(), "1.2.3 < 2.0.0");
            assert_eq!(result.tone, OutputTone::Info);
            let verdict = window
                .try_find((ElementId::from("semver-output"), "verdict"))
                .expect("the verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some("1.2.3 < 2.0.0"));
            assert!(window.try_find((ElementId::from("semver-output"), "report")).is_none());

            // Assert the relation through the expectation select.
            window.within("semver-expectation-select").click("input", cx);
            window.press("down", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).result.is_none(), "changing the expectation clears the verdict");
            assert_eq!(view.read(cx).expectation(cx), Some(SemverExpectation::Lt));
            window.click((ElementId::from("semver"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the comparison is retained");
            assert_eq!(result.verdict.as_ref(), rust_i18n::t!("app.comparators.semver.met").as_ref());
            assert_eq!(result.tone, OutputTone::Success);
            assert_eq!(result.line.as_ref(), "1.2.3 < 2.0.0");
            let verdict = window
                .try_find((ElementId::from("semver-output"), "verdict"))
                .expect("the verdict renders");
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.comparators.semver.met").as_ref()));
            assert!(window.try_find((ElementId::from("semver-output"), "report")).is_some());

            let left = view.read(cx).left.clone();
            left.update(cx, |state, cx| state.set_value("3.0.0", window, cx));
        });
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the comparison is retained");
            assert_eq!(result.verdict.as_ref(), rust_i18n::t!("app.comparators.semver.not_met").as_ref());
            assert_eq!(result.tone, OutputTone::Danger);
            assert_eq!(result.line.as_ref(), "3.0.0 > 2.0.0");
        });
    }

    #[gpui_kit::test]
    fn satisfies_mode_routes_to_core_and_reports_verdicts(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SemverView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.within("semver-mode").click(1usize, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).mode, SemverMode::Satisfies);
            // The expectation select belongs to Compare mode only.
            assert!(window.try_find("semver-expectation").is_none());
        });
        set_operands(&view, cx, "1.2.3", "^1.2");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the check is retained");
            assert_eq!(result.verdict.as_ref(), rust_i18n::t!("app.comparators.semver.satisfied").as_ref());
            assert_eq!(result.tone, OutputTone::Success);
            assert_eq!(result.line.as_ref(), "1.2.3 satisfies ^1.2");
            let report = window
                .try_find((ElementId::from("semver-output"), "report"))
                .expect("the check line renders");
            assert_eq!(report.role(), Some(Role::Region));
            let copy = window
                .try_find((ElementId::from("semver-output"), "copy"))
                .expect("the copy action renders");
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));

            let left = view.read(cx).left.clone();
            left.update(cx, |state, cx| state.set_value("2.0.0", window, cx));
        });
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let result = view.read(cx).result.as_ref().expect("the check is retained");
            assert_eq!(result.verdict.as_ref(), rust_i18n::t!("app.comparators.semver.not_satisfied").as_ref());
            assert_eq!(result.tone, OutputTone::Danger);
            let expected =
                rust_i18n::t!("app.comparators.semver.not_satisfied_line", version = "2.0.0", requirement = "^1.2");
            assert_eq!(result.line.as_ref(), expected.as_ref());
        });
    }

    #[gpui_kit::test]
    fn invalid_versions_and_requirements_surface_inline_alerts(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SemverView::new);
        let cx: &mut VisualTestContext = cx;

        set_operands(&view, cx, "1.x", "2.0.0");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).result.is_none());
            let alert = window
                .try_find((ElementId::from("semver-left"), "alert-icon"))
                .expect("the left version validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.comparators.semver.validation_version").as_ref()));
            assert!(
                window
                    .try_find((ElementId::from("semver-right"), "alert-icon"))
                    .is_none()
            );
        });

        set_operands(&view, cx, "1.2.3", "1.y");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(
                window
                    .try_find((ElementId::from("semver-left"), "alert-icon"))
                    .is_none()
            );
            let alert = window
                .try_find((ElementId::from("semver-right"), "alert-icon"))
                .expect("the right version validation renders");
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.comparators.semver.validation_version").as_ref()));
            // Satisfies routes a malformed requirement to the right field.
            window.within("semver-mode").click(1usize, cx);
        });
        set_operands(&view, cx, "1.2.3", "abc");
        run_compare(cx);
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let alert = window
                .try_find((ElementId::from("semver-right"), "alert-icon"))
                .expect("the requirement validation renders");
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.comparators.semver.validation_requirement").as_ref()));
        });
    }

    #[gpui_kit::test]
    fn long_report_line_wraps_inside_the_report_and_window(cx: &mut TestAppContext) {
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
                |window, cx| cx.new(|cx| SemverView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.result = Some(SemverResult {
                    verdict: rust_i18n::t!("app.comparators.semver.not_satisfied")
                        .into_owned()
                        .into(),
                    tone: OutputTone::Danger,
                    line: format!("1.2.3 does not satisfy {}", "x".repeat(400)).into(),
                });
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let output = window.try_find("semver-output").expect("the output renders").bounds();
            let report = window
                .try_find((ElementId::from("semver-output"), "report"))
                .expect("the report renders")
                .bounds();
            let lines = window
                .try_find((ElementId::from("semver-output"), "lines"))
                .expect("the report lines render")
                .bounds();
            assert!(output.size.width <= viewport, "output {output:?}, viewport {viewport:?}");
            assert!(report.size.width <= output.size.width);
            assert!(lines.size.width <= report.size.width);
        });
    }
}
