//! `syntax_view` — JSON, YAML, and XML syntax validation (README Phase 7.9).
//!
//! Pattern C: document input (with the XML-only options when relevant) above
//! an inline verdict and the detailed core report. Parsing and
//! well-formedness checks stay in core (`validate_syntax`); the page only maps
//! controls to `SyntaxOptions` and renders `SyntaxReport`.
//!
//! The three seeded tools (`json-validator`, `yaml`, `xml`) share this page
//! type but stay separate destinations, mirroring the CLI's
//! `validate json|yaml|xml` subcommands and the registry ids.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window, prelude::FluentBuilder as _,
};
use oxide_dev_tools_core::{SyntaxFormat, SyntaxKind, SyntaxOptions, SyntaxReport, validate_syntax};

use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::RunReporter;
use crate::validators::{ValidationPage, ValidationReport, report_verdict};

/// The `json-validator`, `yaml`, and `xml` syntax validator pages.
pub struct SyntaxView {
    tool_id: &'static str,
    format: SyntaxFormat,
    input: Entity<TextareaState>,
    allow_dtd: bool,
    max_depth: Entity<InputState>,
    report: Option<SyntaxReport>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl SyntaxView {
    /// Creates the `json-validator` page.
    pub fn json(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(window, cx, SyntaxFormat::Json)
    }

    /// Creates the `yaml` page.
    pub fn yaml(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(window, cx, SyntaxFormat::Yaml)
    }

    /// Creates the `xml` page.
    pub fn xml(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(window, cx, SyntaxFormat::Xml)
    }

    fn new(window: &mut Window, cx: &mut Context<Self>, format: SyntaxFormat) -> Self {
        let defaults = SyntaxOptions::default();
        let input =
            cx.new(|cx| TextareaState::new(window, cx).placeholder(rust_i18n::t!(input_placeholder_key(format))));
        let max_depth = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.validators.syntax.max_depth_placeholder"))
        });
        let subscriptions = vec![
            cx.subscribe(&input, Self::on_input),
            cx.subscribe(&max_depth, Self::on_depth_input),
        ];

        Self {
            tool_id: tool_id_for(format),
            format,
            input,
            allow_dtd: defaults.allow_dtd,
            max_depth,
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

    /// Stable element id for a page region, derived from the registry id.
    fn element_id(&self, suffix: &str) -> ElementId {
        ElementId::from(format!("{}-{suffix}", self.tool_id))
    }

    /// Editing invalidates the previous report. The document editor keeps
    /// Enter as a newline, so the Validate button is its single commit path.
    fn on_input(&mut self, _: Entity<TextareaState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.clear_report(cx);
        }
    }

    /// The depth field belongs to the XML options; Enter runs the same command
    /// as the Validate button.
    fn on_depth_input(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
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

    /// Live max-depth validation for XML: empty uses the core default, any
    /// other text must be a whole number. The core still enforces the cap.
    fn depth_validation(&self, cx: &App) -> Option<SharedString> {
        if self.format != SyntaxFormat::Xml {
            return None;
        }
        let text = self.max_depth.read(cx).value().trim().to_string();
        if text.is_empty() || text.parse::<usize>().is_ok() {
            return None;
        }
        Some(
            rust_i18n::t!("app.validators.syntax.validation_depth")
                .into_owned()
                .into(),
        )
    }

    /// The XML nesting cap from the depth field; `None` inside means the core
    /// default, and an outer `None` aborts the run (the button is disabled).
    fn max_depth_option(&self, cx: &App) -> Option<Option<usize>> {
        if self.format != SyntaxFormat::Xml {
            return Some(None);
        }
        let text = self.max_depth.read(cx).value().trim().to_string();
        if text.is_empty() {
            return Some(None);
        }
        text.parse::<usize>().ok().map(Some)
    }

    fn validate(&mut self, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }
        let Some(max_depth) = self.max_depth_option(cx) else {
            // The run button is disabled while the field is invalid; guard
            // programmatic activation too.
            return;
        };
        let options = SyntaxOptions {
            input,
            allow_dtd: self.format == SyntaxFormat::Xml && self.allow_dtd,
            max_depth,
        };
        let report = validate_syntax(syntax_kind(self.format, options));
        report_verdict(&self.on_run, self.tool_id, report.valid, cx);
        self.report = Some(report);
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.validate(cx);
    }

    /// The document field: format-specific help, and the inline invalid
    /// message once a run reports the document as not well-formed.
    fn render_input_field(&self, invalid: bool) -> ToolField {
        let field = ToolField::new(
            self.element_id("input"),
            rust_i18n::t!("app.validators.syntax.input_label"),
            Textarea::new(&self.input).aria_label(rust_i18n::t!("app.validators.syntax.input_label")),
        )
        .help(rust_i18n::t!(input_help_key(self.format)));
        if invalid {
            field.validation(rust_i18n::t!(invalid_key(self.format)))
        } else {
            field
        }
    }

    /// The XML-only options: DTD acceptance and the nesting-depth cap.
    fn render_xml_options(&self, depth_validation: Option<SharedString>, cx: &mut Context<Self>) -> impl IntoElement {
        let dtd = ToolField::new(
            self.element_id("options"),
            rust_i18n::t!("app.validators.syntax.options_label"),
            Checkbox::new(self.element_id("allow-dtd"))
                .checked(self.allow_dtd)
                .label(rust_i18n::t!("app.validators.syntax.allow_dtd").into_owned())
                .on_change(cx.listener(|this, checked, _, cx| {
                    this.allow_dtd = *checked;
                    this.clear_report(cx);
                })),
        )
        .help(rust_i18n::t!("app.validators.syntax.options_help"));

        let depth = ToolField::new(
            self.element_id("max-depth"),
            rust_i18n::t!("app.validators.syntax.max_depth_label"),
            Input::new(&self.max_depth)
                .id(self.element_id("max-depth-input"))
                .aria_label(rust_i18n::t!("app.validators.syntax.max_depth_label")),
        )
        .help(rust_i18n::t!("app.validators.syntax.max_depth_help"));
        let depth = match depth_validation {
            Some(message) => depth.validation(message),
            None => depth,
        };

        v_flex().gap_4().child(dtd).child(depth)
    }

    fn render_actions(&self, disabled: bool, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new((ElementId::from(self.tool_id), "run"))
            .primary()
            .label(rust_i18n::t!("app.common.validate"))
            .disabled(disabled)
            .w_full()
            .on_click(cx.listener(Self::run))
    }
}

impl Render for SyntaxView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find(self.tool_id)
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!(title_key(self.format)).into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let depth_validation = self.depth_validation(cx);
        let depth_invalid = depth_validation.is_some();
        let invalid = self.report.as_ref().is_some_and(|report| !report.valid);

        let form = v_flex()
            .gap_4()
            .child(self.render_input_field(invalid))
            .when(self.format == SyntaxFormat::Xml, |this| this.child(self.render_xml_options(depth_validation, cx)))
            .child(self.render_actions(empty_input || depth_invalid, cx));

        let report = self.report.as_ref().map_or_else(
            || ValidationReport::empty(self.element_id("report")).into_any_element(),
            |report| syntax_report(self.tool_id, report).into_any_element(),
        );
        ValidationPage::new(title, form, report)
    }
}

/// Maps a core report onto localized labels without changing its data.
fn syntax_report(tool_id: &'static str, report: &SyntaxReport) -> ValidationReport {
    let mut view = ValidationReport::new(format!("{tool_id}-report"), report.valid)
        .issues(&report.issues)
        .warnings(&report.warnings)
        .detail(rust_i18n::t!("app.validators.syntax.format"), syntax_format_label(report.format));
    if !report.input.is_empty() {
        view = view.normalized(report.input.clone());
    }
    if let Some(root) = &report.root {
        view = view.detail(rust_i18n::t!("app.validators.syntax.root"), root.clone());
    }
    if report.depth > 0 {
        view = view.detail(rust_i18n::t!("app.validators.syntax.depth"), report.depth.to_string());
    }
    view
}

fn syntax_format_label(format: SyntaxFormat) -> String {
    let key = match format {
        SyntaxFormat::Json => "app.validators.syntax.format_json",
        SyntaxFormat::Yaml => "app.validators.syntax.format_yaml",
        SyntaxFormat::Xml => "app.validators.syntax.format_xml",
    };
    rust_i18n::t!(key).into_owned()
}

/// The registry id for a format: the CLI subcommand name, category-suffixed
/// where a bare name would collide (`json-validator`).
fn tool_id_for(format: SyntaxFormat) -> &'static str {
    match format {
        SyntaxFormat::Json => "json-validator",
        SyntaxFormat::Yaml => "yaml",
        SyntaxFormat::Xml => "xml",
    }
}

fn syntax_kind(format: SyntaxFormat, options: SyntaxOptions) -> SyntaxKind {
    match format {
        SyntaxFormat::Json => SyntaxKind::Json(options),
        SyntaxFormat::Yaml => SyntaxKind::Yaml(options),
        SyntaxFormat::Xml => SyntaxKind::Xml(options),
    }
}

fn title_key(format: SyntaxFormat) -> &'static str {
    match format {
        SyntaxFormat::Json => "app.tools.validators.json-validator.title",
        SyntaxFormat::Yaml => "app.tools.validators.yaml.title",
        SyntaxFormat::Xml => "app.tools.validators.xml.title",
    }
}

fn input_help_key(format: SyntaxFormat) -> &'static str {
    match format {
        SyntaxFormat::Json => "app.validators.syntax.input_help_json",
        SyntaxFormat::Yaml => "app.validators.syntax.input_help_yaml",
        SyntaxFormat::Xml => "app.validators.syntax.input_help_xml",
    }
}

fn input_placeholder_key(format: SyntaxFormat) -> &'static str {
    match format {
        SyntaxFormat::Json => "app.validators.syntax.input_placeholder_json",
        SyntaxFormat::Yaml => "app.validators.syntax.input_placeholder_yaml",
        SyntaxFormat::Xml => "app.validators.syntax.input_placeholder_xml",
    }
}

fn invalid_key(format: SyntaxFormat) -> &'static str {
    match format {
        SyntaxFormat::Json => "app.validators.syntax.validation_invalid_json",
        SyntaxFormat::Yaml => "app.validators.syntax.validation_invalid_yaml",
        SyntaxFormat::Xml => "app.validators.syntax.validation_invalid_xml",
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

    #[gpui_kit::test]
    fn default_validation_renders_the_report_and_named_controls(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SyntaxView::json);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let field = window.try_find("json-validator-input").expect("document field renders");
            assert_eq!(field.role(), Some(Role::Group));
            assert_eq!(field.label(), Some(rust_i18n::t!("app.validators.syntax.input_label").as_ref()));
            // The XML-only options are not mounted on the JSON page.
            assert!(window.try_find("xml-options").is_none());
            assert!(window.try_find("xml-max-depth-input").is_none());

            let run = window
                .try_find((ElementId::from("json-validator"), "run"))
                .expect("validate button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.validate").as_ref()));

            // Empty activation is inert.
            window.click((ElementId::from("json-validator"), "run"), cx);
            assert!(view.read(cx).report.is_none());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(r#"{"a": 1}"#, window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("json-validator"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(report.valid);
            assert_eq!(report.format, SyntaxFormat::Json);
            assert_eq!(report.root.as_deref(), Some("object"));
            assert_eq!(report.depth, 2);
            assert_eq!(report.input, r#"{"a": 1}"#);

            let verdict = window
                .try_find((ElementId::from("json-validator-report"), "verdict"))
                .expect("valid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.valid").as_ref()));
            let normalized = window
                .try_find((ElementId::from("json-validator-report"), "normalized"))
                .expect("normalized document renders");
            assert_eq!(normalized.label(), Some(r#"{"a": 1}"#));
            let copy = window
                .try_find((ElementId::from("json-validator-report"), "copy"))
                .expect("copy action renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));
            assert!(
                window
                    .try_find((ElementId::from("json-validator-report"), "details"))
                    .is_some()
            );
        });
    }

    #[gpui_kit::test]
    fn yaml_page_routes_to_the_yaml_kind(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SyntaxView::yaml);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("yaml-input").is_some());
            assert!(window.try_find("yaml-allow-dtd").is_none());
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("key: [1, 2]\n", window, cx));
            window.click((ElementId::from("yaml"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(report.valid);
            assert_eq!(report.format, SyntaxFormat::Yaml);
            assert_eq!(report.root.as_deref(), Some("object"));
            assert_eq!(report.depth, 3);
            let verdict = window
                .try_find((ElementId::from("yaml-report"), "verdict"))
                .expect("valid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
        });
    }

    #[gpui_kit::test]
    fn xml_options_and_depth_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SyntaxView::xml);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let allow_dtd = window.try_find("xml-allow-dtd").expect("the DTD checkbox renders");
            assert_eq!(allow_dtd.checked(), Some(false));
            assert!(window.try_find("xml-max-depth-input").is_some());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("<!DOCTYPE root><root/>", window, cx));
            window.click((ElementId::from("xml"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(!report.valid);
            window.click("xml-allow-dtd", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).allow_dtd);
            assert!(view.read(cx).report.is_none());
            window.click((ElementId::from("xml"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(report.valid);
            assert_eq!(report.warnings.len(), 1);
            let warnings = window
                .try_find((ElementId::from("xml-report"), "warnings"))
                .expect("the accepted DTD renders as a warning");
            assert_eq!(warnings.role(), Some(Role::Status));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("<root><a/></root>", window, cx));
            let depth = view.read(cx).max_depth.clone();
            depth.update(cx, |state, cx| state.set_value("1", window, cx));
            window.click((ElementId::from("xml"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(!report.valid);
            assert!(report.issues.iter().any(|issue| issue.contains("maximum depth")));
            let depth = view.read(cx).max_depth.clone();
            depth.update(cx, |state, cx| state.set_value("2", window, cx));
            window.click((ElementId::from("xml"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.as_ref().expect("report is retained").valid);
        });
    }

    #[gpui_kit::test]
    fn invalid_depth_blocks_the_run_and_shows_the_field_alert(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SyntaxView::xml);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("<root/>", window, cx));
            let depth = view.read(cx).max_depth.clone();
            depth.update(cx, |state, cx| state.set_value("many", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let alert = window
                .try_find((ElementId::from("xml-max-depth"), "alert-icon"))
                .expect("depth validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.validators.syntax.validation_depth").as_ref()));

            // The run button is disabled: activation leaves the model untouched.
            window.click((ElementId::from("xml"), "run"), cx);
            assert!(view.read(cx).report.is_none());
        });
        cx.update(|window, cx| {
            let depth = view.read(cx).max_depth.clone();
            depth.update(cx, |state, cx| state.set_value("", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(
                window
                    .try_find((ElementId::from("xml-max-depth"), "alert-icon"))
                    .is_none()
            );
            window.click((ElementId::from("xml"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.as_ref().expect("report is retained").valid);
        });
    }

    #[gpui_kit::test]
    fn invalid_input_exposes_alerts_and_editing_clears_the_report(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(SyntaxView::json);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("{broken", window, cx));
            window.click((ElementId::from("json-validator"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            let field_alert = window
                .try_find((ElementId::from("json-validator-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(field_alert.role(), Some(Role::Alert));
            assert_eq!(
                field_alert.label(),
                Some(rust_i18n::t!("app.validators.syntax.validation_invalid_json").as_ref())
            );
            let issues = window
                .try_find((ElementId::from("json-validator-report"), "issues"))
                .expect("core issues render");
            assert_eq!(issues.role(), Some(Role::Alert));
            let verdict = window
                .try_find((ElementId::from("json-validator-report"), "verdict"))
                .expect("invalid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Alert));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.invalid").as_ref()));
        });

        cx.update(|_, cx| {
            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input(input, &InputEvent::Change, cx));
            assert!(view.read(cx).report.is_none());
        });
    }

    #[gpui_kit::test]
    fn long_document_stays_inside_the_report_and_window(cx: &mut TestAppContext) {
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
                |window, cx| cx.new(|cx| SyntaxView::json(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                let input = format!("\"{}\"", "long".repeat(1000));
                view.report = Some(validate_syntax(SyntaxKind::Json(SyntaxOptions {
                    input,
                    ..SyntaxOptions::default()
                })));
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window
                .try_find("json-validator-report")
                .expect("report renders")
                .bounds();
            let normalized = window
                .try_find((ElementId::from("json-validator-report"), "normalized"))
                .expect("normalized document renders")
                .bounds();
            let text = window
                .try_find((ElementId::from("json-validator-report"), "normalized-text"))
                .expect("normalized text renders")
                .bounds();
            assert!(report.size.width <= viewport);
            assert!(normalized.size.width <= report.size.width);
            assert!(text.size.width <= normalized.size.width);
        });
    }
}
