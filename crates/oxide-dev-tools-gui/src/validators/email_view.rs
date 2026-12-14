//! `email_view` — RFC 5321/5322 email validation (README Phase 7.9).
//!
//! Pattern C: address and grammar options above an inline verdict and the
//! detailed core report. The page only maps controls to `EmailOptions` and
//! renders `EmailReport`; all parsing and normalization stay in core.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
};
use oxide_dev_tools_core::{EmailDomainKind, EmailMode, EmailOptions, EmailReport, validate_email};

const EMAIL_MODES: [EmailMode; 2] = [EmailMode::Standard, EmailMode::Header];

use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::RunReporter;
use crate::validators::{ValidationPage, ValidationReport, report_verdict};

/// The `email` validator page.
pub struct EmailView {
    input: Entity<InputState>,
    mode_items: Vec<SharedString>,
    mode_select: Entity<SelectState<SearchableVec<SharedString>>>,
    allow_quoted_local: bool,
    allow_address_literal: bool,
    allow_utf8: bool,
    require_tld: bool,
    report: Option<EmailReport>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl EmailView {
    /// Creates the page with the core email defaults.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = EmailOptions::default();
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.validators.email.input_placeholder")));
        let mode_items = EMAIL_MODES
            .iter()
            .map(|mode| rust_i18n::t!(email_mode_key(*mode)).into_owned().into())
            .collect::<Vec<SharedString>>();
        let mode_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(mode_items.clone()),
                Some(gpui_kit::component::IndexPath::new(0)),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&mode_select, Self::on_mode_confirm),
            cx.subscribe(&input, Self::on_input),
        ];

        Self {
            input,
            mode_items,
            mode_select,
            allow_quoted_local: defaults.allow_quoted_local,
            allow_address_literal: defaults.allow_address_literal,
            allow_utf8: defaults.allow_utf8,
            require_tld: defaults.require_tld,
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

    fn on_mode_confirm(
        &mut self,
        _: Entity<SelectState<SearchableVec<SharedString>>>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            self.clear_report(cx);
        }
    }

    fn mode(&self, cx: &App) -> EmailMode {
        match self.mode_select.read(cx).selected_value() {
            Some(value) if value == &self.mode_items[1] => EmailMode::Header,
            _ => EmailMode::Standard,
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

    fn validate(&mut self, cx: &mut Context<Self>) {
        let address = self.input.read(cx).value().to_string();
        if address.trim().is_empty() {
            return;
        }

        let report = validate_email(EmailOptions {
            address,
            mode: self.mode(cx),
            allow_quoted_local: self.allow_quoted_local,
            allow_address_literal: self.allow_address_literal,
            allow_utf8: self.allow_utf8,
            require_tld: self.require_tld,
        });
        report_verdict(&self.on_run, "email", report.valid, cx);
        self.report = Some(report);
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.validate(cx);
    }

    fn render_mode(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        ToolField::new(
            "email-mode",
            rust_i18n::t!("app.validators.email.mode_label"),
            Select::new(&self.mode_select)
                .id("email-mode-select")
                .accessibility_label(rust_i18n::t!("app.validators.email.mode_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.validators.email.mode_help"))
    }

    fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let options = v_flex()
            .gap_2()
            .child(
                Checkbox::new("email-allow-quoted")
                    .checked(self.allow_quoted_local)
                    .label(rust_i18n::t!("app.validators.email.allow_quoted").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.allow_quoted_local = *checked;
                        this.clear_report(cx);
                    })),
            )
            .child(
                Checkbox::new("email-allow-literal")
                    .checked(self.allow_address_literal)
                    .label(rust_i18n::t!("app.validators.email.allow_literal").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.allow_address_literal = *checked;
                        this.clear_report(cx);
                    })),
            )
            .child(
                Checkbox::new("email-allow-utf8")
                    .checked(self.allow_utf8)
                    .label(rust_i18n::t!("app.validators.email.allow_utf8").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.allow_utf8 = *checked;
                        this.clear_report(cx);
                    })),
            )
            .child(
                Checkbox::new("email-require-tld")
                    .checked(self.require_tld)
                    .label(rust_i18n::t!("app.validators.email.require_tld").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.require_tld = *checked;
                        this.clear_report(cx);
                    })),
            );

        ToolField::new("email-options", rust_i18n::t!("app.validators.email.options_label"), options)
            .help(rust_i18n::t!("app.validators.email.options_help"))
    }
}

impl Render for EmailView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("email")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.validators.email.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let invalid = self.report.as_ref().is_some_and(|report| !report.valid);

        let input_field = ToolField::new(
            "email-input",
            rust_i18n::t!("app.validators.email.input_label"),
            Input::new(&self.input)
                .id("email-input-value")
                .aria_label(rust_i18n::t!("app.validators.email.input_label")),
        )
        .help(rust_i18n::t!("app.validators.email.input_help"));
        let input_field = if invalid {
            input_field.validation(rust_i18n::t!("app.validators.email.validation_invalid"))
        } else {
            input_field
        };

        let form = v_flex()
            .gap_4()
            .child(input_field)
            .child(self.render_mode(cx))
            .child(self.render_options(cx))
            .child(
                Button::new((ElementId::from("email"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.validate"))
                    .disabled(empty_input)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let report = self.report.as_ref().map_or_else(
            || ValidationReport::empty("email-report").into_any_element(),
            |report| email_report(report).into_any_element(),
        );
        ValidationPage::new(title, form, report)
    }
}

fn email_mode_key(mode: EmailMode) -> &'static str {
    match mode {
        EmailMode::Standard => "app.validators.email.mode_standard",
        EmailMode::Header => "app.validators.email.mode_header",
    }
}

/// Maps a core report onto localized labels without changing its data.
fn email_report(report: &EmailReport) -> ValidationReport {
    let mut view = ValidationReport::new("email-report", report.valid)
        .issues(&report.issues)
        .warnings(&report.warnings);
    if !report.normalized.is_empty() {
        view = view.normalized(report.normalized.clone());
    }
    if !report.local_part.is_empty() {
        view = view.detail(rust_i18n::t!("app.validators.email.local_part"), report.local_part.clone());
    }
    if !report.domain.is_empty() {
        view = view
            .detail(rust_i18n::t!("app.validators.email.domain"), report.domain.clone())
            .detail(rust_i18n::t!("app.validators.email.domain_kind"), domain_kind_label(report.domain_kind));
    }
    if report.smtputf8 {
        view = view.detail(rust_i18n::t!("app.validators.email.smtputf8"), rust_i18n::t!("app.validators.yes"));
    }
    if report.idn {
        view = view.detail(rust_i18n::t!("app.validators.email.idn"), rust_i18n::t!("app.validators.yes"));
    }
    view
}

fn domain_kind_label(kind: EmailDomainKind) -> String {
    let key = match kind {
        EmailDomainKind::Dns => "app.validators.email.domain_dns",
        EmailDomainKind::Ipv4Literal => "app.validators.email.domain_ipv4",
        EmailDomainKind::Ipv6Literal => "app.validators.email.domain_ipv6",
        EmailDomainKind::GeneralLiteral => "app.validators.email.domain_general",
    };
    rust_i18n::t!(key).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext, px};

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    fn open_with_root(cx: &mut TestAppContext) -> (Entity<EmailView>, &mut VisualTestContext) {
        let handle = std::cell::RefCell::new(None);
        let (_root, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| EmailView::new(window, cx));
            *handle.borrow_mut() = Some(page.clone());
            Root::new(page, window, cx)
        });
        let view = handle.borrow().clone().expect("page handle captured");
        (view, cx)
    }

    #[gpui_kit::test]
    fn default_validation_renders_the_report_and_named_controls(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(EmailView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = window.try_find("email-input-value").expect("email input renders");
            assert_eq!(input.role(), Some(Role::TextInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.validators.email.input_label").as_ref()));
            let run = window
                .try_find((ElementId::from("email"), "run"))
                .expect("validate button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.validate").as_ref()));

            // Empty activation is inert.
            window.click((ElementId::from("email"), "run"), cx);
            assert!(view.read(cx).report.is_none());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("user@example.com", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("email"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(report.valid);
            assert_eq!(report.normalized, "user@example.com");

            let verdict = window
                .try_find((ElementId::from("email-report"), "verdict"))
                .expect("valid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.valid").as_ref()));
            let normalized = window
                .try_find((ElementId::from("email-report"), "normalized"))
                .expect("normalized address renders");
            assert_eq!(normalized.label(), Some("user@example.com"));
            let copy = window
                .try_find((ElementId::from("email-report"), "copy"))
                .expect("copy action renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));
        });
    }

    #[gpui_kit::test]
    fn mode_and_every_option_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = open_with_root(cx);

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(window.try_find("email-allow-quoted").unwrap().checked(), Some(true));
            assert_eq!(window.try_find("email-allow-literal").unwrap().checked(), Some(true));
            assert_eq!(window.try_find("email-allow-utf8").unwrap().checked(), Some(true));
            assert_eq!(window.try_find("email-require-tld").unwrap().checked(), Some(false));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("user (comment) @example.com", window, cx));
            window.click((ElementId::from("email"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            window.within("email-mode-select").click("input", cx);
            window.press("down", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none());
            assert_eq!(view.read(cx).mode(cx), EmailMode::Header);
            window.click((ElementId::from("email"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.as_ref().unwrap().valid);
            window.within("email-mode-select").click("input", cx);
            window.press("up", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).mode(cx), EmailMode::Standard);
            assert!(view.read(cx).report.is_none());
            window.click("email-allow-quoted", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).allow_quoted_local);
            assert!(view.read(cx).report.is_none());
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("\"john doe\"@example.com", window, cx));
            window.click((ElementId::from("email"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            window.click("email-allow-literal", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("user@[192.0.2.1]", window, cx));
            window.click((ElementId::from("email"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            window.click("email-allow-utf8", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("用户@例子.广告", window, cx));
            window.click((ElementId::from("email"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            window.click("email-require-tld", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("user@localhost", window, cx));
            window.click((ElementId::from("email"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
        });
    }

    #[gpui_kit::test]
    fn invalid_input_exposes_alerts_and_editing_clears_the_report(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(EmailView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("not-an-address", window, cx));
            window.click("email-input-value", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            let field_alert = window
                .try_find((ElementId::from("email-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(field_alert.role(), Some(Role::Alert));
            assert_eq!(field_alert.label(), Some(rust_i18n::t!("app.validators.email.validation_invalid").as_ref()));
            let issues = window
                .try_find((ElementId::from("email-report"), "issues"))
                .expect("core issues render");
            assert_eq!(issues.role(), Some(Role::Alert));
            assert!(window.try_find((ElementId::from("email-report"), "copy")).is_none());
        });

        cx.update(|_, cx| {
            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input(input, &InputEvent::Change, cx));
            assert!(view.read(cx).report.is_none());
        });
    }

    #[gpui_kit::test]
    fn long_normalized_address_stays_inside_the_report(cx: &mut TestAppContext) {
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
                |window, cx| cx.new(|cx| EmailView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                let mut report = validate_email(EmailOptions {
                    address: "user@example.com".to_string(),
                    ..EmailOptions::default()
                });
                report.normalized = "long".repeat(300);
                view.report = Some(report);
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window.try_find("email-report").expect("report renders").bounds();
            let normalized = window
                .try_find((ElementId::from("email-report"), "normalized"))
                .expect("normalized address renders")
                .bounds();
            let text = window
                .try_find((ElementId::from("email-report"), "normalized-text"))
                .expect("normalized text renders")
                .bounds();
            assert!(report.size.width <= viewport);
            assert!(normalized.size.width <= report.size.width);
            assert!(text.size.width <= normalized.size.width);
        });
    }
}
