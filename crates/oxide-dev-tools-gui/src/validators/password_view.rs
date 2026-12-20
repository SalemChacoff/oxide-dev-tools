//! `password_view` — password strength analysis (README Phase 7.9).
//!
//! Pattern C: the password and its analysis options above the inline strength
//! verdict and the detailed core report. Scoring, pattern detection, and
//! crack-time estimates stay in core; the page only maps controls to
//! `PasswordStrengthOptions` and renders `PasswordReport`.
//!
//! The input is masked and its value is withheld from the accessibility tree
//! (`InputContentType::Password`); the report paints the core's derived
//! metrics and matched patterns, never a copy of the password field.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::description_list::{DescriptionItem, DescriptionList};
use gpui_kit::component::input::{Input, InputContentType, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, Size, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _,
};
use oxide_dev_tools_core::{PasswordReport, PasswordStrength, PasswordStrengthOptions, validate_password};

use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::RunReporter;
use crate::validators::validation_page::message_group;
use crate::validators::{ValidationPage, ValidationReport, report_verdict};

/// Minimum-score picker choices; row 0 is analysis only (`min_score` 0), rows
/// 1–4 require the matching zxcvbn score.
const MIN_SCORES: [u8; 5] = [0, 1, 2, 3, 4];

/// The `password` validator page.
pub struct PasswordView {
    input: Entity<InputState>,
    min_score_select: Entity<SelectState<SearchableVec<SharedString>>>,
    user_inputs: Entity<TextareaState>,
    report: Option<PasswordReport>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl PasswordView {
    /// Creates the page with the core defaults: analysis only (no minimum
    /// score) and no personal words.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = PasswordStrengthOptions::default();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(rust_i18n::t!("app.validators.password.input_placeholder"))
        });
        let min_score_items = select_items(&MIN_SCORES, min_score_key);
        let min_score_row = MIN_SCORES
            .iter()
            .position(|score| *score == defaults.min_score)
            .unwrap_or(0);
        let min_score_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(min_score_items),
                Some(gpui_kit::component::IndexPath::new(min_score_row)),
                window,
                cx,
            )
        });
        let user_inputs = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(rust_i18n::t!("app.validators.password.user_inputs_placeholder"))
        });
        let subscriptions = vec![
            cx.subscribe(&min_score_select, Self::on_min_score_confirm),
            cx.subscribe(&user_inputs, Self::on_user_inputs),
            cx.subscribe(&input, Self::on_input),
        ];

        Self {
            input,
            min_score_select,
            user_inputs,
            report: None,
            on_run: None,
            _subscriptions: subscriptions,
        }
    }

    /// Registers the run reporter the shell's recent-runs history consumes.
    pub fn on_run(mut self, reporter: RunReporter) -> Self {
        self.on_run = Some(reporter);
        self
    }

    fn on_min_score_confirm(
        &mut self,
        _: Entity<SelectState<SearchableVec<SharedString>>>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            self.clear_report(cx);
        }
    }

    fn on_user_inputs(&mut self, _: Entity<TextareaState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.clear_report(cx);
        }
    }

    /// Editing invalidates the previous report; Enter runs the same command as
    /// the Validate button. Focus and blur do not alter the report.
    fn on_input(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => self.clear_report(cx),
            InputEvent::PressEnter { .. } => self.validate(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    fn clear_report(&mut self, cx: &mut Context<Self>) {
        self.report = None;
        cx.notify();
    }

    fn min_score(&self, cx: &App) -> u8 {
        let row = self
            .min_score_select
            .read(cx)
            .selected_index(cx)
            .map_or(0, |path| path.row);
        MIN_SCORES.get(row).copied().unwrap_or_default()
    }

    fn validate(&mut self, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }

        let report = validate_password(PasswordStrengthOptions {
            input,
            min_score: self.min_score(cx),
            user_inputs: parse_user_inputs(self.user_inputs.read(cx).value().as_ref()),
        });
        report_verdict(&self.on_run, "password", report.valid, cx);
        self.report = Some(report);
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.validate(cx);
    }
}

impl Render for PasswordView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("password")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.validators.password.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let invalid = self.report.as_ref().is_some_and(|report| !report.valid);

        let input_field = ToolField::new(
            "password-input",
            rust_i18n::t!("app.validators.password.input_label"),
            Input::new(&self.input)
                .id("password-input-value")
                .content_type(InputContentType::Password)
                .aria_label(rust_i18n::t!("app.validators.password.input_label")),
        )
        .help(rust_i18n::t!("app.validators.password.input_help"));
        // A gated failure belongs to the password field: it replaces the help
        // line with a discoverable Alert node.
        let input_field = if invalid {
            input_field.validation(rust_i18n::t!("app.validators.password.validation_invalid"))
        } else {
            input_field
        };

        let min_score_field = ToolField::new(
            "password-min-score",
            rust_i18n::t!("app.validators.password.min_score_label"),
            Select::new(&self.min_score_select)
                .id("password-min-score-select")
                .accessibility_label(rust_i18n::t!("app.validators.password.min_score_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.validators.password.min_score_help"));

        let user_inputs_field = ToolField::new(
            "password-user-inputs",
            rust_i18n::t!("app.validators.password.user_inputs_label"),
            Textarea::new(&self.user_inputs).aria_label(rust_i18n::t!("app.validators.password.user_inputs_label")),
        )
        .help(rust_i18n::t!("app.validators.password.user_inputs_help"));

        let form = v_flex()
            .gap_4()
            .child(input_field)
            .child(min_score_field)
            .child(user_inputs_field)
            .child(
                Button::new((ElementId::from("password"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.validate"))
                    .disabled(empty_input)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let report = self.report.as_ref().map_or_else(
            || ValidationReport::empty("password-report").into_any_element(),
            |report| password_report(report, cx).into_any_element(),
        );
        ValidationPage::new(title, form, report)
    }
}

/// Splits the personal-details textarea into words: one per line (or comma),
/// blanks dropped.
fn parse_user_inputs(text: &str) -> Vec<String> {
    text.split(['\n', ','])
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn select_items<T: Copy>(options: &[T], key: fn(T) -> &'static str) -> Vec<SharedString> {
    options
        .iter()
        .map(|option| rust_i18n::t!(key(*option)).into_owned().into())
        .collect()
}

fn min_score_key(score: u8) -> &'static str {
    match score {
        1 => "app.validators.password.min_score_1",
        2 => "app.validators.password.min_score_2",
        3 => "app.validators.password.min_score_3",
        4 => "app.validators.password.min_score_4",
        _ => "app.validators.password.min_score_none",
    }
}

/// Maps a core password report onto the shared report presentation: strength
/// verdict and score meter, derived metrics, and the core's issues, warnings,
/// and suggestions.
fn password_report(report: &PasswordReport, cx: &App) -> impl IntoElement {
    let id = ElementId::from("password-report");
    let band = band_label(report.strength);

    v_flex()
        .id(id.clone())
        .role(Role::Region)
        .aria_label(rust_i18n::t!("app.validators.report_title"))
        .test_support()
        .w_full()
        .min_w_0()
        .gap_3()
        .child(
            h_flex()
                .id((id.clone(), "verdict"))
                .role(if report.valid { Role::Status } else { Role::Alert })
                .aria_label(band.clone())
                .test_support()
                .child(strength_tag(report.strength).child(band)),
        )
        .child(
            div().id((id.clone(), "meter")).test_support().w_full().min_w_0().child(
                Progress::new((id.clone(), "meter-bar"))
                    .value(f32::from(report.score) / 4.0 * 100.0)
                    .color(strength_color(report.strength, cx))
                    .accessibility_label(rust_i18n::t!("app.validators.password.meter_label"))
                    .with_size(Size::Small)
                    .w_full(),
            ),
        )
        .child(report_details(report))
        .when(!report.issues.is_empty(), |this| {
            this.child(message_group(
                (id.clone(), "issues"),
                rust_i18n::t!("app.validators.issues").into_owned().into(),
                shared_messages(&report.issues),
                Role::Alert,
                cx.theme().danger,
            ))
        })
        .when(!report.warnings.is_empty(), |this| {
            this.child(message_group(
                (id.clone(), "warnings"),
                rust_i18n::t!("app.validators.warnings").into_owned().into(),
                shared_messages(&report.warnings),
                Role::Status,
                cx.theme().muted_foreground,
            ))
        })
        .when(!report.suggestions.is_empty(), |this| {
            this.child(message_group(
                (id.clone(), "suggestions"),
                rust_i18n::t!("app.validators.password.suggestions_title")
                    .into_owned()
                    .into(),
                shared_messages(&report.suggestions),
                Role::Status,
                cx.theme().foreground,
            ))
        })
}

/// The derived metrics and crack-time estimates as bounded label/value rows.
fn report_details(report: &PasswordReport) -> impl IntoElement {
    let mut rows: Vec<(SharedString, SharedString)> = vec![
        (
            rust_i18n::t!("app.validators.password.score_label").into_owned().into(),
            rust_i18n::t!("app.validators.password.score_value", score = report.score)
                .into_owned()
                .into(),
        ),
        (
            rust_i18n::t!("app.validators.password.length_label")
                .into_owned()
                .into(),
            rust_i18n::t!("app.validators.password.length_value", count = report.input_len)
                .into_owned()
                .into(),
        ),
        (
            rust_i18n::t!("app.validators.password.entropy_label")
                .into_owned()
                .into(),
            rust_i18n::t!("app.validators.password.entropy_value", bits = report.entropy_bits)
                .into_owned()
                .into(),
        ),
        (
            rust_i18n::t!("app.validators.password.guesses_label")
                .into_owned()
                .into(),
            rust_i18n::t!("app.validators.password.guesses_value", power = report.guesses_log10)
                .into_owned()
                .into(),
        ),
        (
            rust_i18n::t!("app.validators.password.classes_label")
                .into_owned()
                .into(),
            rust_i18n::t!(
                "app.validators.password.classes_value",
                lowercase = report.lowercase,
                uppercase = report.uppercase,
                digits = report.digits,
                symbols = report.symbols,
                other = report.other
            )
            .into_owned()
            .into(),
        ),
    ];
    if !report.patterns.is_empty() {
        rows.push((
            rust_i18n::t!("app.validators.password.patterns_label")
                .into_owned()
                .into(),
            report.patterns.join("; ").into(),
        ));
    }
    rows.extend([
        (
            rust_i18n::t!("app.validators.password.crack_online_throttled_label")
                .into_owned()
                .into(),
            report.crack_times.online_throttled.clone().into(),
        ),
        (
            rust_i18n::t!("app.validators.password.crack_online_unthrottled_label")
                .into_owned()
                .into(),
            report.crack_times.online_unthrottled.clone().into(),
        ),
        (
            rust_i18n::t!("app.validators.password.crack_offline_slow_label")
                .into_owned()
                .into(),
            report.crack_times.offline_slow.clone().into(),
        ),
        (
            rust_i18n::t!("app.validators.password.crack_offline_fast_label")
                .into_owned()
                .into(),
            report.crack_times.offline_fast.clone().into(),
        ),
    ]);

    let items = rows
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

    div()
        .id((ElementId::from("password-report"), "details"))
        .test_support()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .child(DescriptionList::vertical().small().bordered(false).children(items))
}

fn shared_messages(messages: &[String]) -> Vec<SharedString> {
    messages.iter().cloned().map(SharedString::from).collect()
}

fn strength_tag(strength: PasswordStrength) -> Tag {
    match strength {
        PasswordStrength::VeryWeak | PasswordStrength::Weak => Tag::danger(),
        PasswordStrength::Fair => Tag::warning(),
        PasswordStrength::Strong | PasswordStrength::VeryStrong => Tag::success(),
    }
}

fn strength_color(strength: PasswordStrength, cx: &App) -> Hsla {
    match strength {
        PasswordStrength::VeryWeak | PasswordStrength::Weak => cx.theme().danger,
        PasswordStrength::Fair => cx.theme().warning,
        PasswordStrength::Strong | PasswordStrength::VeryStrong => cx.theme().success,
    }
}

fn band_label(strength: PasswordStrength) -> SharedString {
    rust_i18n::t!(band_key(strength)).into_owned().into()
}

fn band_key(strength: PasswordStrength) -> &'static str {
    match strength {
        PasswordStrength::VeryWeak => "app.validators.password.band_very_weak",
        PasswordStrength::Weak => "app.validators.password.band_weak",
        PasswordStrength::Fair => "app.validators.password.band_fair",
        PasswordStrength::Strong => "app.validators.password.band_strong",
        PasswordStrength::VeryStrong => "app.validators.password.band_very_strong",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext, px};

    /// zxcvbn scores this common password 0 (very weak).
    const WEAK: &str = "password";
    /// zxcvbn scores this random string 4 (very strong).
    const STRONG: &str = "v8#Kq2$mL9@pR4!zT7^wN5&sF1*cD3%";

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    fn open_with_root(cx: &mut TestAppContext) -> (Entity<PasswordView>, &mut VisualTestContext) {
        let handle = std::cell::RefCell::new(None);
        let (_root, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| PasswordView::new(window, cx));
            *handle.borrow_mut() = Some(page.clone());
            Root::new(page, window, cx)
        });
        let view = handle.borrow().clone().expect("page handle captured");
        (view, cx)
    }

    #[gpui_kit::test]
    fn default_analysis_renders_the_report_and_named_controls(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(PasswordView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = window.try_find("password-input-value").expect("password input renders");
            assert_eq!(input.role(), Some(Role::PasswordInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.validators.password.input_label").as_ref()));
            let run = window
                .try_find((ElementId::from("password"), "run"))
                .expect("validate button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.validate").as_ref()));

            let min_score = window
                .try_find("password-min-score-select")
                .expect("minimum score select renders");
            assert_eq!(min_score.role(), Some(Role::ComboBox));
            assert_eq!(min_score.label(), Some(rust_i18n::t!("app.validators.password.min_score_label").as_ref()));
            let user_inputs = view.read(cx).user_inputs.clone();
            let textarea = window
                .try_find(("input", user_inputs.entity_id()))
                .expect("personal details textarea renders");
            assert_eq!(textarea.role(), Some(Role::MultilineTextInput));
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.validators.password.user_inputs_label").as_ref()));

            // Empty activation is inert.
            window.click((ElementId::from("password"), "run"), cx);
            assert!(view.read(cx).report.is_none());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(WEAK, window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("password"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert_eq!(report.score, 0);
            assert_eq!(report.strength, PasswordStrength::VeryWeak);
            assert!(report.valid);

            let verdict = window
                .try_find((ElementId::from("password-report"), "verdict"))
                .expect("strength verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.validators.password.band_very_weak").as_ref()));
            let meter = window
                .try_find((ElementId::from("password-report"), "meter"))
                .expect("strength meter renders");
            assert!(meter.bounds().size.width > px(0.));
            assert!(
                window
                    .try_find((ElementId::from("password-report"), "details"))
                    .is_some()
            );
            let warnings = window
                .try_find((ElementId::from("password-report"), "warnings"))
                .expect("core warnings render");
            assert_eq!(warnings.role(), Some(Role::Status));
            let suggestions = window
                .try_find((ElementId::from("password-report"), "suggestions"))
                .expect("core suggestions render");
            assert_eq!(suggestions.role(), Some(Role::Status));
        });
    }

    #[gpui_kit::test]
    fn min_score_and_user_inputs_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = open_with_root(cx);

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(STRONG, window, cx));
            window.click((ElementId::from("password"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("strong password report");
            assert_eq!(report.score, 4);
            assert_eq!(report.strength, PasswordStrength::VeryStrong);
            assert!(report.valid);

            // Require "1 – Weak" through the real control: down once from
            // "No minimum", then confirm.
            window.within("password-min-score-select").click("input", cx);
            window.press("down", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none(), "changing the minimum score clears the report");
            assert_eq!(view.read(cx).min_score(cx), 1);

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(WEAK, window, cx));
            window.click((ElementId::from("password"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("gated report");
            assert!(!report.valid);
            assert_eq!(report.score, 0);

            let field_alert = window
                .try_find((ElementId::from("password-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(field_alert.role(), Some(Role::Alert));
            let verdict = window
                .try_find((ElementId::from("password-report"), "verdict"))
                .expect("verdict renders");
            assert_eq!(verdict.role(), Some(Role::Alert));
            let issues = window
                .try_find((ElementId::from("password-report"), "issues"))
                .expect("core issues render");
            assert_eq!(issues.role(), Some(Role::Alert));

            // Clear the minimum and supply personal words: the same password
            // collapses once "alice" is a user input.
            let select = view.read(cx).min_score_select.clone();
            select.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(0)), window, cx);
            });
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("alice1990", window, cx));
            let user_inputs = view.read(cx).user_inputs.clone();
            user_inputs.update(cx, |state, cx| state.set_value("alice, alice@example.com", window, cx));
            window.click((ElementId::from("password"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("personal-details report");
            assert!(report.score <= 1);
            assert!(report.valid);
            assert!(report.patterns.iter().any(|pattern| pattern.contains("user input")));
        });
    }

    #[gpui_kit::test]
    fn editing_clears_the_report(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(PasswordView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(WEAK, window, cx));
            window.click("password-input-value", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).report.as_ref().expect("report after Enter").score, 0);

            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input(input, &InputEvent::Change, cx));
            assert!(view.read(cx).report.is_none());

            let user_inputs = view.read(cx).user_inputs.clone();
            view.update(cx, |view, cx| {
                view.report = Some(validate_password(PasswordStrengthOptions {
                    input: WEAK.to_string(),
                    ..PasswordStrengthOptions::default()
                }));
                view.on_user_inputs(user_inputs, &InputEvent::Change, cx);
            });
            assert!(view.read(cx).report.is_none());
        });
    }

    #[gpui_kit::test]
    fn long_password_stays_inside_the_report(cx: &mut TestAppContext) {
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
                |window, cx| cx.new(|cx| PasswordView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                // A 200-character repeat carries a long matched pattern token
                // and the core's 100-character cap warning.
                view.report = Some(validate_password(PasswordStrengthOptions {
                    input: "x".repeat(200),
                    min_score: 4,
                    user_inputs: Vec::new(),
                }));
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window.try_find("password-report").expect("report renders").bounds();
            let details = window
                .try_find((ElementId::from("password-report"), "details"))
                .expect("details render")
                .bounds();
            assert!(report.size.width <= viewport);
            assert!(details.size.width <= report.size.width);
        });
    }

    #[test]
    fn parse_user_inputs_splits_lines_and_commas() {
        assert_eq!(
            parse_user_inputs("alice\nalice@example.com, bob\n\n  carol  "),
            vec![
                "alice".to_string(),
                "alice@example.com".to_string(),
                "bob".to_string(),
                "carol".to_string(),
            ]
        );
        assert!(parse_user_inputs("  \n , ").is_empty());
    }
}
