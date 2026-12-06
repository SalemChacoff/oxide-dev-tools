//! `case_view` — the `case` tool page (README Phase 7.7): convert text
//! between the ten letter cases the core supports. Pattern A: the form
//! (target case, input) on the left, the result pane on the right.
//!
//! The page calls the core `convert_case` entry point directly. The target
//! selector offers every `CaseTarget` variant, each label rendered in its own
//! case. A result is cleared when the target changes because it belongs to
//! the operation that produced it. Input with no word characters surfaces
//! inline on the input field with copy that mirrors the core `CaseError`
//! message.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
};
use oxide_dev_tools_core::{CaseError, CaseKind, CaseOptions, CaseTarget, convert_case};

use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run, summarize};
use crate::shared::{OutputPanel, ToolField, ToolPage};

/// The selectable targets, in `CaseTarget`'s core declaration order. The
/// selector index maps through this array.
const TARGETS: [CaseTarget; 10] = [
    CaseTarget::Camel,
    CaseTarget::Pascal,
    CaseTarget::Snake,
    CaseTarget::ScreamingSnake,
    CaseTarget::Kebab,
    CaseTarget::ScreamingKebab,
    CaseTarget::Dot,
    CaseTarget::Title,
    CaseTarget::Lower,
    CaseTarget::Upper,
];

/// The locale keys for the selector labels, in `TARGETS` order. Each value is
/// the case name rendered in its own case.
const TARGET_KEYS: [&str; 10] = [
    "app.text.case.target_camel",
    "app.text.case.target_pascal",
    "app.text.case.target_snake",
    "app.text.case.target_screaming_snake",
    "app.text.case.target_kebab",
    "app.text.case.target_screaming_kebab",
    "app.text.case.target_dot",
    "app.text.case.target_title",
    "app.text.case.target_lower",
    "app.text.case.target_upper",
];

/// The `case` tool page.
pub struct CaseView {
    target_items: Vec<SharedString>,
    target_select: Entity<SelectState<SearchableVec<SharedString>>>,
    input: Entity<TextareaState>,
    result: SharedString,
    error: Option<SharedString>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl CaseView {
    /// Creates the page with the core default (camelCase).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let target_items: Vec<SharedString> = TARGET_KEYS
            .iter()
            .map(|key| rust_i18n::t!(*key).into_owned().into())
            .collect();
        let default_index = TARGETS
            .iter()
            .position(|target| *target == CaseTarget::default())
            .unwrap_or(0);
        let target_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(target_items.clone()),
                Some(gpui_kit::component::IndexPath::new(default_index)),
                window,
                cx,
            )
        });
        let input = cx.new(|cx| TextareaState::new(window, cx));

        let subscriptions = vec![
            cx.subscribe(&target_select, Self::on_target_confirm),
            cx.subscribe(&input, Self::on_input_change),
            // Resizes re-run the render so the panes switch between the
            // side-by-side and stacked layouts.
            cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
        ];

        Self {
            target_items,
            target_select,
            input,
            result: SharedString::default(),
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

    fn on_target_confirm(
        &mut self,
        _: Entity<SelectState<SearchableVec<SharedString>>>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            // A result belongs to the target that produced it.
            self.result = SharedString::default();
            self.error = None;
            cx.notify();
        }
    }

    /// Keeps the run button's disabled state in step with the input; an error
    /// describes the previous run's text, so editing it clears the error.
    fn on_input_change(&mut self, _: Entity<TextareaState>, _: &InputEvent, cx: &mut Context<Self>) {
        self.error = None;
        cx.notify();
    }

    /// The selected target, mirroring `CaseTarget`.
    fn target(&self, cx: &App) -> CaseTarget {
        let index = self
            .target_select
            .read(cx)
            .selected_value()
            .and_then(|value| self.target_items.iter().position(|item| item == value))
            .unwrap_or(0);
        TARGETS[index]
    }

    /// Runs the converter with the current form state.
    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }
        let options = CaseOptions {
            input,
            target: self.target(cx),
        };

        match convert_case(CaseKind::Convert(options)) {
            Ok(value) => {
                report_run(&self.on_run, "case", &summarize(&value), cx);
                self.result = value.into();
                self.error = None;
            }
            Err(error) => {
                self.result = SharedString::default();
                self.error = Some(error_copy(&error));
            }
        }
        cx.notify();
    }

    /// The decision area: the primary action for the page.
    fn render_actions(&self, empty_input: bool, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new((ElementId::from("case"), "run"))
            .primary()
            .label(rust_i18n::t!("app.text.case.convert"))
            .disabled(empty_input)
            .w_full()
            .on_click(cx.listener(Self::run))
    }
}

/// Maps a core case error onto the page's validation copy.
fn error_copy(error: &CaseError) -> SharedString {
    match error {
        CaseError::EmptyInput => rust_i18n::t!("app.text.case.validation_empty").into_owned().into(),
    }
}

impl Render for CaseView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("case")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.text.case.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();

        let target_field = ToolField::new(
            "case-target",
            rust_i18n::t!("app.text.case.target_label"),
            Select::new(&self.target_select)
                .id("case-target-select")
                .accessibility_label(rust_i18n::t!("app.text.case.target_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.text.case.target_help"));

        // An empty-word error belongs to the input that carried the text: it
        // replaces the help line with a discoverable Alert node.
        let input_field = ToolField::new(
            "case-input",
            rust_i18n::t!("app.text.case.input_label"),
            Textarea::new(&self.input).aria_label(rust_i18n::t!("app.text.case.input_label")),
        )
        .help(rust_i18n::t!("app.text.case.input_help"));
        let input_field = match self.error.clone() {
            Some(message) => input_field.validation(message),
            None => input_field,
        };

        let form = v_flex()
            .gap_4()
            .child(target_field)
            .child(input_field)
            .child(self.render_actions(empty_input, cx));

        ToolPage::new(title, form, OutputPanel::new("case-output").content(self.result.clone())).form_id("case-form")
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

    #[test]
    fn target_order_covers_every_core_variant_once_in_declaration_order() {
        assert_eq!(TARGETS.len(), TARGET_KEYS.len());
        assert_eq!(TARGETS[0], CaseTarget::default());
        for target in TARGETS {
            assert_eq!(
                TARGETS.iter().filter(|candidate| **candidate == target).count(),
                1,
                "{target:?} appears exactly once"
            );
        }
    }

    #[gpui_kit::test]
    fn converts_every_target_through_the_page(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(CaseView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("case-target").is_some());
            assert!(window.try_find("case-input").is_some());

            // The run button is named by its visible label.
            let run = window
                .try_find((ElementId::from("case"), "run"))
                .expect("run button is rendered");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.text.case.convert").as_ref()));

            // The textarea is named by the visible field label.
            let input = view.read(cx).input.clone();
            let textarea = window
                .try_find(("input", input.entity_id()))
                .expect("the input textarea is rendered");
            assert_eq!(textarea.role(), Some(Role::MultilineTextInput));
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.text.case.input_label").as_ref()));
        });

        let vectors = [
            (0, "helloWorld"),
            (1, "HelloWorld"),
            (2, "hello_world"),
            (3, "HELLO_WORLD"),
            (4, "hello-world"),
            (5, "HELLO-WORLD"),
            (6, "hello.world"),
            (7, "Hello World"),
            (8, "hello world"),
            (9, "HELLO WORLD"),
        ];
        for (index, expected) in vectors {
            cx.update(|window, cx| {
                _ = window.draw(cx);
                let target = view.read(cx).target_select.clone();
                target.update(cx, |state, cx| {
                    state.set_selected_index(Some(gpui_kit::component::IndexPath::new(index)), window, cx);
                });
            });
            cx.update(|window, cx| {
                _ = window.draw(cx);
                let input = view.read(cx).input.clone();
                input.update(cx, |state, cx| state.set_value("hello world", window, cx));
            });
            cx.update(|window, cx| {
                _ = window.draw(cx);
                window.click((ElementId::from("case"), "run"), cx);
            });
            cx.update(|window, cx| {
                _ = window.draw(cx);
                assert_eq!(view.read(cx).result.as_ref(), expected, "converting to target index {index}");
                let content = window
                    .try_find((ElementId::from("case-output"), "content"))
                    .expect("output content is rendered");
                assert_eq!(content.role(), Some(Role::Status));
                assert_eq!(content.label(), Some(view.read(cx).result.as_ref()));
            });
        }
    }

    #[gpui_kit::test]
    fn run_waits_for_input_before_enabling(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(CaseView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            // Empty input: activation is inert and no result appears.
            window.click((ElementId::from("case"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "");
            assert!(view.read(cx).error.is_none());
            assert!(window.try_find((ElementId::from("case-output"), "content")).is_none());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("hi", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("case"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "hi");
        });
    }

    #[gpui_kit::test]
    fn empty_word_input_surfaces_the_page_copy(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(CaseView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("___", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("case"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).error.as_deref(), Some(rust_i18n::t!("app.text.case.validation_empty").as_ref()));
            assert_eq!(view.read(cx).result.as_ref(), "");
            let alert = window
                .try_find((ElementId::from("case-input"), "alert-icon"))
                .expect("the input validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.text.case.validation_empty").as_ref()));
            assert!(window.try_find((ElementId::from("case-output"), "content")).is_none());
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
                |window, cx| cx.new(|cx| CaseView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        // One unbreakable camelCase token far wider than the pane: the shared
        // panel clips it and keeps its own bounds inside the window.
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
            let panel = window.try_find("case-output").expect("output panel renders").bounds();
            let content = window
                .try_find((ElementId::from("case-output"), "content"))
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
