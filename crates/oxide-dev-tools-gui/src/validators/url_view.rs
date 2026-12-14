//! `url_view` — WHATWG absolute URL/URI validation (README Phase 7.9).
//!
//! Pattern C: URL and policy options above an inline verdict and the detailed
//! core report. Validation and normalization are performed only by core; the
//! page never opens the URL or performs network lookups.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    Window,
};
use oxide_dev_tools_core::{UrlHostKind, UrlReport, UrlValidationOptions, validate_url};

use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::RunReporter;
use crate::validators::{ValidationPage, ValidationReport, report_verdict};

/// The `url-validator` page.
pub struct UrlView {
    input: Entity<InputState>,
    allowed_schemes: Entity<InputState>,
    require_host: bool,
    report: Option<UrlReport>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl UrlView {
    /// Creates the page with the core URL defaults: every scheme is accepted
    /// and host-less absolute URIs are allowed.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.validators.url.input_placeholder")));
        let allowed_schemes = cx
            .new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.validators.url.schemes_placeholder")));
        let subscriptions = vec![
            cx.subscribe(&input, Self::on_input),
            cx.subscribe(&allowed_schemes, Self::on_input),
        ];

        Self {
            input,
            allowed_schemes,
            require_host: false,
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
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }
        let scheme_text = self.allowed_schemes.read(cx).value();

        let report = validate_url(UrlValidationOptions {
            input,
            allowed_schemes: parse_schemes(&scheme_text),
            require_host: self.require_host,
        });
        report_verdict(&self.on_run, "url-validator", report.valid, cx);
        self.report = Some(report);
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.validate(cx);
    }
}

impl Render for UrlView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("url-validator")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.validators.url-validator.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let invalid = self.report.as_ref().is_some_and(|report| !report.valid);

        let input_field = ToolField::new(
            "url-input",
            rust_i18n::t!("app.validators.url.input_label"),
            Input::new(&self.input)
                .id("url-input-value")
                .aria_label(rust_i18n::t!("app.validators.url.input_label")),
        )
        .help(rust_i18n::t!("app.validators.url.input_help"));
        let input_field = if invalid {
            input_field.validation(rust_i18n::t!("app.validators.url.validation_invalid"))
        } else {
            input_field
        };

        let schemes_field = ToolField::new(
            "url-schemes",
            rust_i18n::t!("app.validators.url.schemes_label"),
            Input::new(&self.allowed_schemes)
                .id("url-schemes-value")
                .aria_label(rust_i18n::t!("app.validators.url.schemes_label")),
        )
        .help(rust_i18n::t!("app.validators.url.schemes_help"));

        let options_field = ToolField::new(
            "url-options",
            rust_i18n::t!("app.validators.url.options_label"),
            Checkbox::new("url-require-host")
                .checked(self.require_host)
                .label(rust_i18n::t!("app.validators.url.require_host").into_owned())
                .on_change(cx.listener(|this, checked, _, cx| {
                    this.require_host = *checked;
                    this.clear_report(cx);
                })),
        )
        .help(rust_i18n::t!("app.validators.url.options_help"));

        let form = v_flex()
            .gap_4()
            .child(input_field)
            .child(schemes_field)
            .child(options_field)
            .child(
                Button::new((ElementId::from("url-validator"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.validate"))
                    .disabled(empty_input)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let report = self.report.as_ref().map_or_else(
            || ValidationReport::empty("url-report").into_any_element(),
            |report| url_report(report).into_any_element(),
        );
        ValidationPage::new(title, form, report)
    }
}

/// Converts the optional comma-separated field to core's scheme restriction.
fn parse_schemes(input: &str) -> Option<Vec<String>> {
    let schemes = input
        .split(',')
        .map(str::trim)
        .filter(|scheme| !scheme.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    (!schemes.is_empty()).then_some(schemes)
}

fn url_report(report: &UrlReport) -> ValidationReport {
    let mut view = ValidationReport::new("url-report", report.valid)
        .issues(&report.issues)
        .warnings(&report.warnings);
    if !report.normalized.is_empty() {
        view = view.normalized(report.normalized.clone());
    }
    if !report.scheme.is_empty() {
        view = view
            .detail(rust_i18n::t!("app.validators.url.scheme"), report.scheme.clone())
            .detail(rust_i18n::t!("app.validators.url.host_kind"), host_kind_label(report.host_kind));
    }
    if !report.host.is_empty() {
        view = view.detail(rust_i18n::t!("app.validators.url.host"), report.host.clone());
    }
    if let Some(port) = report.port {
        view = view.detail(rust_i18n::t!("app.validators.url.port"), port.to_string());
    }
    if !report.path.is_empty() {
        view = view.detail(rust_i18n::t!("app.validators.url.path"), report.path.clone());
    }
    if let Some(query) = &report.query {
        view = view.detail(rust_i18n::t!("app.validators.url.query"), query.clone());
    }
    if let Some(fragment) = &report.fragment {
        view = view.detail(rust_i18n::t!("app.validators.url.fragment"), fragment.clone());
    }
    view
}

fn host_kind_label(kind: UrlHostKind) -> String {
    let key = match kind {
        UrlHostKind::None => "app.validators.url.host_none",
        UrlHostKind::Domain => "app.validators.url.host_domain",
        UrlHostKind::Ipv4 => "app.validators.url.host_ipv4",
        UrlHostKind::Ipv6 => "app.validators.url.host_ipv6",
    };
    rust_i18n::t!(key).into_owned()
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
    fn scheme_field_parsing_trims_and_ignores_empty_entries() {
        assert_eq!(parse_schemes("  https, http, ,ftp "), Some(vec!["https".into(), "http".into(), "ftp".into()]));
        assert_eq!(parse_schemes(" , , "), None);
        assert_eq!(parse_schemes(""), None);
    }

    #[gpui_kit::test]
    fn full_idn_url_renders_normalized_report_details(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UrlView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = window.try_find("url-input-value").expect("URL input renders");
            assert_eq!(input.role(), Some(Role::TextInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.validators.url.input_label").as_ref()));
            let run = window
                .try_find((ElementId::from("url-validator"), "run"))
                .expect("validate button renders");
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.validate").as_ref()));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("HTTPS://例子.测试:8443/路径?q=1#frag", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("url-validator"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(report.valid);
            assert_eq!(report.scheme, "https");
            assert_eq!(report.host, "xn--fsqu00a.xn--0zwm56d");
            assert_eq!(report.host_kind, UrlHostKind::Domain);
            assert_eq!(report.port, Some(8443));
            assert_eq!(report.query.as_deref(), Some("q=1"));
            assert_eq!(report.fragment.as_deref(), Some("frag"));

            let verdict = window
                .try_find((ElementId::from("url-report"), "verdict"))
                .expect("valid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            let copy = window
                .try_find((ElementId::from("url-report"), "copy"))
                .expect("normalized URL copy renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));
            assert!(window.try_find((ElementId::from("url-report"), "details")).is_some());
        });
    }

    #[gpui_kit::test]
    fn scheme_host_and_warning_paths_clear_stale_reports(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UrlView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("mailto:user@example.com", window, cx));
            window.click("url-require-host", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).require_host);
            window.click((ElementId::from("url-validator"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            let alert = window
                .try_find((ElementId::from("url-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("ftp://example.com/", window, cx));
            let schemes = view.read(cx).allowed_schemes.clone();
            schemes.update(cx, |state, cx| state.set_value("https, http", window, cx));
            window.click((ElementId::from("url-validator"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().unwrap();
            assert!(!report.valid);
            assert!(report.issues.iter().any(|issue| issue.contains("not allowed")));

            let schemes = view.read(cx).allowed_schemes.clone();
            schemes.update(cx, |state, cx| state.set_value("https, ftp", window, cx));
            window.click((ElementId::from("url-validator"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.as_ref().unwrap().valid);

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("https://user:secret@example.com/", window, cx));
            window.click((ElementId::from("url-validator"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().unwrap();
            assert!(report.valid);
            assert!(report.warnings.iter().any(|warning| warning.contains("credentials")));
            let warnings = window
                .try_find((ElementId::from("url-report"), "warnings"))
                .expect("credential warning renders");
            assert_eq!(warnings.role(), Some(Role::Status));
        });

        cx.update(|_, cx| {
            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input(input, &InputEvent::Change, cx));
            assert!(view.read(cx).report.is_none());
        });
    }

    #[gpui_kit::test]
    fn relative_url_is_invalid_and_long_output_stays_bounded(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UrlView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("example.com", window, cx));
            window.click((ElementId::from("url-validator"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            let issues = window
                .try_find((ElementId::from("url-report"), "issues"))
                .expect("relative URL issue renders");
            assert_eq!(issues.role(), Some(Role::Alert));
            assert!(window.try_find((ElementId::from("url-report"), "copy")).is_none());
        });

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                let mut report = validate_url(UrlValidationOptions {
                    input: "https://example.com".to_string(),
                    ..UrlValidationOptions::default()
                });
                report.normalized = "https://example.com/".to_string() + &"segment".repeat(200);
                view.report = Some(report);
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window.try_find("url-report").expect("report renders").bounds();
            let normalized = window
                .try_find((ElementId::from("url-report"), "normalized"))
                .expect("normalized URL renders")
                .bounds();
            let text = window
                .try_find((ElementId::from("url-report"), "normalized-text"))
                .expect("normalized text renders")
                .bounds();
            assert!(report.size.width <= viewport);
            assert!(normalized.size.width <= report.size.width);
            assert!(text.size.width <= normalized.size.width);
        });
    }
}
