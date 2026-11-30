//! `truncate_view` — the `truncate` tool page (README Phase 7.7): cut text to
//! a maximum length with a configurable ellipsis. Pattern A: the form
//! (position, input, maximum length, ellipsis) on the left, the result pane on
//! the right.
//!
//! The page calls the core `truncate_text` entry point directly. Lengths count
//! Unicode scalar values, never bytes; the ellipsis counts toward the maximum.
//! Validation mirrors the core rules exactly: the ellipsis-too-long error only
//! applies when truncation is actually needed, because text that already fits
//! is returned unchanged. The maximum-length field starts at 80 rather than
//! the core default of 0: zero is the CLI's "missing --max-length" sentinel and
//! would make the page open in an invalid state.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, NumberInput, Textarea, TextareaState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
};
use oxide_dev_tools_core::{TruncateOptions, TruncatePosition, truncate_text};

use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run, sentence_case, summarize};
use crate::shared::{OutputPanel, ToolField, ToolPage};

/// The selectable positions, in `TruncatePosition`'s core declaration order.
/// The tab index maps through this array.
const POSITIONS: [TruncatePosition; 3] = [TruncatePosition::End, TruncatePosition::Start, TruncatePosition::Middle];

/// The locale keys for the tab labels, in `POSITIONS` order.
const POSITION_KEYS: [&str; 3] = [
    "app.text.truncate.position_end",
    "app.text.truncate.position_start",
    "app.text.truncate.position_middle",
];

/// The page's default maximum length. Core's `0` is the CLI sentinel for a
/// missing `--max-length`, not a usable page default.
const DEFAULT_MAX_LENGTH: &str = "80";

/// The tab index for a position.
fn position_index(position: TruncatePosition) -> usize {
    POSITIONS
        .iter()
        .position(|candidate| *candidate == position)
        .unwrap_or(0)
}

/// The position for a tab index, falling back to the core default.
fn position_from_index(index: usize) -> TruncatePosition {
    POSITIONS.get(index).copied().unwrap_or_default()
}

/// The `truncate` tool page.
pub struct TruncateView {
    position: TruncatePosition,
    input: Entity<TextareaState>,
    max_length: Entity<InputState>,
    ellipsis: Entity<InputState>,
    result: SharedString,
    error: Option<SharedString>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl TruncateView {
    /// Creates the page with the core defaults plus a usable maximum length.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx));
        let max_length = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("app.text.truncate.max_length_placeholder").into_owned())
        });
        max_length.update(cx, |state, cx| state.set_value(DEFAULT_MAX_LENGTH, window, cx));
        let ellipsis = cx.new(|cx| InputState::new(window, cx));
        ellipsis.update(cx, |state, cx| state.set_value("…", window, cx));

        let subscriptions = vec![
            cx.subscribe(&input, Self::on_input_change),
            cx.subscribe(&max_length, Self::on_max_length_change),
            cx.subscribe(&ellipsis, Self::on_ellipsis_change),
            // Resizes re-run the render so the panes switch between the
            // side-by-side and stacked layouts.
            cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
        ];

        Self {
            position: TruncatePosition::default(),
            input,
            max_length,
            ellipsis,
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

    /// Keeps the run button's disabled state in step with the input; an error
    /// describes the previous run's text, so editing it clears the error.
    fn on_input_change(&mut self, _: Entity<TextareaState>, _: &InputEvent, cx: &mut Context<Self>) {
        self.error = None;
        cx.notify();
    }

    /// A maximum length belongs to the operation that produced the result.
    fn on_max_length_change(&mut self, _: Entity<InputState>, _: &InputEvent, cx: &mut Context<Self>) {
        self.error = None;
        self.result = SharedString::default();
        cx.notify();
    }

    /// An ellipsis belongs to the operation that produced the result.
    fn on_ellipsis_change(&mut self, _: Entity<InputState>, _: &InputEvent, cx: &mut Context<Self>) {
        self.error = None;
        self.result = SharedString::default();
        cx.notify();
    }

    /// Inline validation mirroring the core rules.
    ///
    /// The ellipsis-too-long error only applies when truncation is needed:
    /// text that already fits is returned unchanged, so an oversized ellipsis
    /// is irrelevant in that case.
    fn validation(&self, cx: &App) -> Option<SharedString> {
        let max_length = match self.max_length.read(cx).value().trim().parse::<usize>() {
            Ok(value) => value,
            Err(_) => {
                return Some(rust_i18n::t!("app.text.truncate.validation_number").into_owned().into());
            }
        };
        let input_len = self.input.read(cx).value().chars().count();
        let ellipsis_len = self.ellipsis.read(cx).value().chars().count();
        if input_len > max_length && ellipsis_len > max_length {
            Some(
                rust_i18n::t!("app.text.truncate.validation_ellipsis_too_long")
                    .into_owned()
                    .into(),
            )
        } else {
            None
        }
    }

    /// Runs the truncator with the current form state.
    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }
        let Ok(max_length) = self.max_length.read(cx).value().trim().parse::<usize>() else {
            return;
        };
        let options = TruncateOptions {
            input,
            max_length,
            ellipsis: self.ellipsis.read(cx).value().to_string(),
            position: self.position,
        };

        match truncate_text(options) {
            Ok(value) => {
                report_run(&self.on_run, "truncate", &summarize(&value), cx);
                self.result = value.into();
                self.error = None;
            }
            Err(error) => {
                self.result = SharedString::default();
                self.error = Some(sentence_case(error.to_string()).into());
            }
        }
        cx.notify();
    }

    /// The decision area: the primary action for the page.
    fn render_actions(&self, invalid: bool, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new((ElementId::from("truncate"), "run"))
            .primary()
            .label(rust_i18n::t!("app.text.truncate.truncate"))
            .disabled(invalid)
            .w_full()
            .on_click(cx.listener(Self::run))
    }
}

impl Render for TruncateView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("truncate")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.text.truncate.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let validation = self.validation(cx).or_else(|| self.error.clone());
        let invalid = empty_input || validation.is_some();

        let position_field = ToolField::new(
            "truncate-position",
            rust_i18n::t!("app.text.truncate.position_label"),
            h_flex().w_full().justify_center().child(
                TabBar::new("truncate-position-tabs")
                    .segmented()
                    .selected_index(position_index(self.position))
                    .children(POSITION_KEYS.iter().map(|key| Tab::new().label(rust_i18n::t!(*key))))
                    .on_click(cx.listener(|this, index, _, cx| {
                        let position = position_from_index(*index);
                        if position != this.position {
                            this.position = position;
                            this.result = SharedString::default();
                            this.error = None;
                            cx.notify();
                        }
                    })),
            ),
        )
        .help(rust_i18n::t!("app.text.truncate.position_help"));

        let input_field = ToolField::new(
            "truncate-input",
            rust_i18n::t!("app.text.truncate.input_label"),
            Textarea::new(&self.input).aria_label(rust_i18n::t!("app.text.truncate.input_label")),
        )
        .help(rust_i18n::t!("app.text.truncate.input_help"));

        let max_length_field = ToolField::new(
            "truncate-max-length",
            rust_i18n::t!("app.text.truncate.max_length_label"),
            NumberInput::new(&self.max_length).placeholder(rust_i18n::t!("app.text.truncate.max_length_placeholder")),
        )
        .help(rust_i18n::t!("app.text.truncate.max_length_help"));
        let max_length_field = match validation {
            Some(message) => max_length_field.validation(message),
            None => max_length_field,
        };

        let ellipsis_field = ToolField::new(
            "truncate-ellipsis",
            rust_i18n::t!("app.text.truncate.ellipsis_label"),
            Input::new(&self.ellipsis)
                .id("truncate-ellipsis-input")
                .aria_label(rust_i18n::t!("app.text.truncate.ellipsis_label")),
        )
        .help(rust_i18n::t!("app.text.truncate.ellipsis_help"));

        let form = v_flex()
            .gap_4()
            .child(position_field)
            .child(input_field)
            .child(max_length_field)
            .child(ellipsis_field)
            .child(self.render_actions(invalid, cx));

        ToolPage::new(title, form, OutputPanel::new("truncate-output").content(self.result.clone()))
            .form_id("truncate-form")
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
    fn position_order_covers_every_core_variant_once_in_declaration_order() {
        assert_eq!(POSITIONS.len(), POSITION_KEYS.len());
        assert_eq!(POSITIONS[0], TruncatePosition::default());
        for position in POSITIONS {
            assert_eq!(
                POSITIONS.iter().filter(|candidate| **candidate == position).count(),
                1,
                "{position:?} appears exactly once"
            );
            assert_eq!(position_from_index(position_index(position)), position);
        }
    }

    #[gpui_kit::test]
    fn truncates_every_position_through_the_page(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TruncateView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("truncate-position").is_some());
            assert!(window.try_find("truncate-input").is_some());
            assert!(window.try_find("truncate-max-length").is_some());
            assert!(window.try_find("truncate-ellipsis").is_some());

            // The option groups are named from their visible labels.
            let position = window
                .try_find("truncate-position")
                .expect("the position group renders");
            assert_eq!(position.role(), Some(Role::Group));
            assert_eq!(position.label(), Some(rust_i18n::t!("app.text.truncate.position_label").as_ref()));
            let max_length = window
                .try_find("truncate-max-length")
                .expect("the maximum-length group renders");
            assert_eq!(max_length.role(), Some(Role::Group));
            assert_eq!(max_length.label(), Some(rust_i18n::t!("app.text.truncate.max_length_label").as_ref()));

            // The run button is named by its visible label.
            let run = window
                .try_find((ElementId::from("truncate"), "run"))
                .expect("run button is rendered");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.text.truncate.truncate").as_ref()));

            // The textarea is named by the visible field label.
            let input = view.read(cx).input.clone();
            let textarea = window
                .try_find(("input", input.entity_id()))
                .expect("the input textarea is rendered");
            assert_eq!(textarea.role(), Some(Role::MultilineTextInput));
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.text.truncate.input_label").as_ref()));

            // The ellipsis input is named the same way.
            let ellipsis = window
                .try_find("truncate-ellipsis-input")
                .expect("the ellipsis input is rendered");
            assert_eq!(ellipsis.role(), Some(Role::TextInput));
            assert_eq!(ellipsis.label(), Some(rust_i18n::t!("app.text.truncate.ellipsis_label").as_ref()));
        });

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("hello world", window, cx));
            let max_length = view.read(cx).max_length.clone();
            max_length.update(cx, |state, cx| state.set_value("8", window, cx));
        });

        let vectors = [("hello w…", 0usize), ("…o world", 1), ("hel…orld", 2)];
        for (expected, index) in vectors {
            cx.update(|window, cx| {
                _ = window.draw(cx);
                window.within("truncate-position-tabs").click(index, cx);
            });
            cx.update(|window, cx| {
                _ = window.draw(cx);
                window.click((ElementId::from("truncate"), "run"), cx);
            });
            cx.update(|window, cx| {
                _ = window.draw(cx);
                assert_eq!(view.read(cx).result.as_ref(), expected, "truncating at tab index {index}");
                let content = window
                    .try_find((ElementId::from("truncate-output"), "content"))
                    .expect("output content is rendered");
                assert_eq!(content.role(), Some(Role::Status));
                assert_eq!(content.label(), Some(view.read(cx).result.as_ref()));
            });
        }
    }

    #[gpui_kit::test]
    fn invalid_max_length_shows_inline_validation_and_blocks_run(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TruncateView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("hello world", window, cx));
            let max_length = view.read(cx).max_length.clone();
            max_length.update(cx, |state, cx| state.set_value("", window, cx));
        });
        cx.update(|_, cx| {
            let view = view.read(cx);
            assert_eq!(view.max_length.read(cx).value().as_ref(), "", "max length model");
            assert!(view.validation(cx).is_some(), "validation model");
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let alert = window
                .try_find((ElementId::from("truncate-max-length"), "alert-icon"))
                .expect("the validation row is rendered");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.text.truncate.validation_number").as_ref()));
            // The invalid form's run is inert: the output stays empty.
            window.click((ElementId::from("truncate"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "");
            assert!(
                window
                    .try_find((ElementId::from("truncate-output"), "content"))
                    .is_none()
            );
        });
    }

    #[gpui_kit::test]
    fn ellipsis_too_long_only_blocks_when_truncation_is_needed(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TruncateView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("hello world", window, cx));
            let max_length = view.read(cx).max_length.clone();
            max_length.update(cx, |state, cx| state.set_value("2", window, cx));
            let ellipsis = view.read(cx).ellipsis.clone();
            ellipsis.update(cx, |state, cx| state.set_value("...", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let alert = window
                .try_find((ElementId::from("truncate-max-length"), "alert-icon"))
                .expect("the ellipsis validation row is rendered");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.text.truncate.validation_ellipsis_too_long").as_ref()));
            window.click((ElementId::from("truncate"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(
                window
                    .try_find((ElementId::from("truncate-output"), "content"))
                    .is_none()
            );
        });

        // Text that already fits is returned unchanged, so core ignores the
        // oversized ellipsis and the page must not block the run.
        cx.update(|window, cx| {
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("hi", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(
                window
                    .try_find((ElementId::from("truncate-max-length"), "alert-icon"))
                    .is_none()
            );
            window.click((ElementId::from("truncate"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "hi");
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
                |window, cx| cx.new(|cx| TruncateView::new(window, cx)),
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
            let panel = window
                .try_find("truncate-output")
                .expect("output panel renders")
                .bounds();
            let content = window
                .try_find((ElementId::from("truncate-output"), "content"))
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
