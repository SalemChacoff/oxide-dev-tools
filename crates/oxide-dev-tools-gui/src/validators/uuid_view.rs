//! `uuid_view` — RFC 9562 UUID validation (README Phase 7.9).
//!
//! Pattern C: UUID input and form, version, and variant requirements above an
//! inline verdict and the detailed core report. Parsing, classification, and
//! normalization stay in core; the page only maps controls to `UuidOptions`
//! and renders `UuidReport`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
};
use oxide_dev_tools_core::{UuidKind, UuidOptions, UuidReport, UuidVariant, UuidVersion, validate_uuid};

use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::RunReporter;
use crate::validators::{ValidationPage, ValidationReport, report_verdict};

// `UuidVersion::Unknown` is report-only (it names an unrecognized version
// field), so the requirement picker starts at "Any" and lists the defined
// versions only.
const UUID_KINDS: [UuidKind; 5] = [
    UuidKind::Any,
    UuidKind::Simple,
    UuidKind::Hyphenated,
    UuidKind::Braced,
    UuidKind::Urn,
];

const UUID_VERSIONS: [UuidVersion; 11] = [
    UuidVersion::Any,
    UuidVersion::Nil,
    UuidVersion::Max,
    UuidVersion::V1,
    UuidVersion::V2,
    UuidVersion::V3,
    UuidVersion::V4,
    UuidVersion::V5,
    UuidVersion::V6,
    UuidVersion::V7,
    UuidVersion::V8,
];

const UUID_VARIANTS: [UuidVariant; 5] = [
    UuidVariant::Any,
    UuidVariant::Ncs,
    UuidVariant::Rfc4122,
    UuidVariant::Microsoft,
    UuidVariant::Future,
];

/// The `uuid` validator page.
pub struct UuidView {
    input: Entity<InputState>,
    kind_select: Entity<SelectState<SearchableVec<SharedString>>>,
    version_select: Entity<SelectState<SearchableVec<SharedString>>>,
    variant_select: Entity<SelectState<SearchableVec<SharedString>>>,
    report: Option<UuidReport>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl UuidView {
    /// Creates the page with the core UUID defaults: any form, version, and
    /// variant is accepted.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.validators.uuid.input_placeholder")));
        let kind_select = select_state(select_items(&UUID_KINDS, uuid_kind_key), window, cx);
        let version_select = select_state(select_items(&UUID_VERSIONS, uuid_version_key), window, cx);
        let variant_select = select_state(select_items(&UUID_VARIANTS, uuid_variant_key), window, cx);
        let subscriptions = vec![
            cx.subscribe(&kind_select, Self::on_select_confirm),
            cx.subscribe(&version_select, Self::on_select_confirm),
            cx.subscribe(&variant_select, Self::on_select_confirm),
            cx.subscribe(&input, Self::on_input),
        ];

        Self {
            input,
            kind_select,
            version_select,
            variant_select,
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

    fn on_select_confirm(
        &mut self,
        _: Entity<SelectState<SearchableVec<SharedString>>>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            self.clear_report(cx);
        }
    }

    fn selected_row(&self, cx: &App, select: &Entity<SelectState<SearchableVec<SharedString>>>) -> usize {
        select.read(cx).selected_index(cx).map_or(0, |path| path.row)
    }

    fn kind(&self, cx: &App) -> UuidKind {
        UUID_KINDS
            .get(self.selected_row(cx, &self.kind_select))
            .copied()
            .unwrap_or_default()
    }

    fn version(&self, cx: &App) -> UuidVersion {
        UUID_VERSIONS
            .get(self.selected_row(cx, &self.version_select))
            .copied()
            .unwrap_or_default()
    }

    fn variant(&self, cx: &App) -> UuidVariant {
        UUID_VARIANTS
            .get(self.selected_row(cx, &self.variant_select))
            .copied()
            .unwrap_or_default()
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
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }

        let report = validate_uuid(UuidOptions {
            input,
            kind: self.kind(cx),
            version: self.version(cx),
            variant: self.variant(cx),
        });
        report_verdict(&self.on_run, "uuid", report.valid, cx);
        self.report = Some(report);
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.validate(cx);
    }

    fn render_requirements(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_4()
            .child(
                ToolField::new(
                    "uuid-form",
                    rust_i18n::t!("app.validators.uuid.form_label"),
                    Select::new(&self.kind_select)
                        .id("uuid-form-select")
                        .accessibility_label(rust_i18n::t!("app.validators.uuid.form_label"))
                        .w_full(),
                )
                .help(rust_i18n::t!("app.validators.uuid.form_help")),
            )
            .child(
                ToolField::new(
                    "uuid-version",
                    rust_i18n::t!("app.validators.uuid.version_label"),
                    Select::new(&self.version_select)
                        .id("uuid-version-select")
                        .accessibility_label(rust_i18n::t!("app.validators.uuid.version_label"))
                        .w_full(),
                )
                .help(rust_i18n::t!("app.validators.uuid.version_help")),
            )
            .child(
                ToolField::new(
                    "uuid-variant",
                    rust_i18n::t!("app.validators.uuid.variant_label"),
                    Select::new(&self.variant_select)
                        .id("uuid-variant-select")
                        .accessibility_label(rust_i18n::t!("app.validators.uuid.variant_label"))
                        .w_full(),
                )
                .help(rust_i18n::t!("app.validators.uuid.variant_help")),
            )
    }
}

impl Render for UuidView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("uuid")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.validators.uuid.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let invalid = self.report.as_ref().is_some_and(|report| !report.valid);

        let input_field = ToolField::new(
            "uuid-input",
            rust_i18n::t!("app.validators.uuid.input_label"),
            Input::new(&self.input)
                .id("uuid-input-value")
                .aria_label(rust_i18n::t!("app.validators.uuid.input_label")),
        )
        .help(rust_i18n::t!("app.validators.uuid.input_help"));
        let input_field = if invalid {
            input_field.validation(rust_i18n::t!("app.validators.uuid.validation_invalid"))
        } else {
            input_field
        };

        let form = v_flex()
            .gap_4()
            .child(input_field)
            .child(self.render_requirements(cx))
            .child(
                Button::new((ElementId::from("uuid"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.validate"))
                    .disabled(empty_input)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let report = self.report.as_ref().map_or_else(
            || ValidationReport::empty("uuid-report").into_any_element(),
            |report| uuid_report(report).into_any_element(),
        );
        ValidationPage::new(title, form, report)
    }
}

fn select_items<T: Copy>(options: &[T], key: fn(T) -> &'static str) -> Vec<SharedString> {
    options
        .iter()
        .map(|option| rust_i18n::t!(key(*option)).into_owned().into())
        .collect()
}

fn select_state(
    items: Vec<SharedString>,
    window: &mut Window,
    cx: &mut Context<UuidView>,
) -> Entity<SelectState<SearchableVec<SharedString>>> {
    cx.new(|cx| SelectState::new(SearchableVec::new(items), Some(gpui_kit::component::IndexPath::new(0)), window, cx))
}

/// Maps a core report onto localized labels without changing its data.
fn uuid_report(report: &UuidReport) -> ValidationReport {
    let mut view = ValidationReport::new("uuid-report", report.valid)
        .issues(&report.issues)
        .warnings(&report.warnings);
    if !report.normalized.is_empty() {
        view = view
            .normalized(report.normalized.clone())
            .detail(rust_i18n::t!("app.validators.uuid.detected_form"), uuid_kind_label(report.kind))
            .detail(rust_i18n::t!("app.validators.uuid.detected_version"), uuid_version_label(report.version))
            .detail(rust_i18n::t!("app.validators.uuid.detected_variant"), uuid_variant_label(report.variant));
    }
    view
}

fn uuid_kind_key(kind: UuidKind) -> &'static str {
    match kind {
        UuidKind::Any => "app.validators.uuid.form_any",
        UuidKind::Simple => "app.validators.uuid.form_simple",
        UuidKind::Hyphenated => "app.validators.uuid.form_hyphenated",
        UuidKind::Braced => "app.validators.uuid.form_braced",
        UuidKind::Urn => "app.validators.uuid.form_urn",
    }
}

fn uuid_version_key(version: UuidVersion) -> &'static str {
    match version {
        UuidVersion::Any => "app.validators.uuid.version_any",
        UuidVersion::Nil => "app.validators.uuid.version_nil",
        UuidVersion::Max => "app.validators.uuid.version_max",
        UuidVersion::V1 => "app.validators.uuid.version_v1",
        UuidVersion::V2 => "app.validators.uuid.version_v2",
        UuidVersion::V3 => "app.validators.uuid.version_v3",
        UuidVersion::V4 => "app.validators.uuid.version_v4",
        UuidVersion::V5 => "app.validators.uuid.version_v5",
        UuidVersion::V6 => "app.validators.uuid.version_v6",
        UuidVersion::V7 => "app.validators.uuid.version_v7",
        UuidVersion::V8 => "app.validators.uuid.version_v8",
        UuidVersion::Unknown => "app.validators.uuid.version_unknown",
    }
}

fn uuid_variant_key(variant: UuidVariant) -> &'static str {
    match variant {
        UuidVariant::Any => "app.validators.uuid.variant_any",
        UuidVariant::Ncs => "app.validators.uuid.variant_ncs",
        UuidVariant::Rfc4122 => "app.validators.uuid.variant_rfc4122",
        UuidVariant::Microsoft => "app.validators.uuid.variant_microsoft",
        UuidVariant::Future => "app.validators.uuid.variant_future",
    }
}

fn uuid_kind_label(kind: UuidKind) -> String {
    rust_i18n::t!(uuid_kind_key(kind)).into_owned()
}

fn uuid_version_label(version: UuidVersion) -> String {
    rust_i18n::t!(uuid_version_key(version)).into_owned()
}

fn uuid_variant_label(variant: UuidVariant) -> String {
    rust_i18n::t!(uuid_variant_key(variant)).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext, px};

    const V4_HYPHENATED: &str = "550e8400-e29b-41d4-a716-446655440000";
    const V4_BRACED: &str = "{550e8400-e29b-41d4-a716-446655440000}";

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    fn open_with_root(cx: &mut TestAppContext) -> (Entity<UuidView>, &mut VisualTestContext) {
        let handle = std::cell::RefCell::new(None);
        let (_root, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| UuidView::new(window, cx));
            *handle.borrow_mut() = Some(page.clone());
            Root::new(page, window, cx)
        });
        let view = handle.borrow().clone().expect("page handle captured");
        (view, cx)
    }

    #[gpui_kit::test]
    fn default_validation_renders_the_report_and_named_controls(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UuidView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = window.try_find("uuid-input-value").expect("UUID input renders");
            assert_eq!(input.role(), Some(Role::TextInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.validators.uuid.input_label").as_ref()));
            let run = window
                .try_find((ElementId::from("uuid"), "run"))
                .expect("validate button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.validate").as_ref()));

            // Empty activation is inert.
            window.click((ElementId::from("uuid"), "run"), cx);
            assert!(view.read(cx).report.is_none());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(V4_HYPHENATED, window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("uuid"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(report.valid);
            assert_eq!(report.kind, UuidKind::Hyphenated);
            assert_eq!(report.version, UuidVersion::V4);
            assert_eq!(report.variant, UuidVariant::Rfc4122);
            assert_eq!(report.normalized, V4_HYPHENATED);

            let verdict = window
                .try_find((ElementId::from("uuid-report"), "verdict"))
                .expect("valid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.valid").as_ref()));
            let normalized = window
                .try_find((ElementId::from("uuid-report"), "normalized"))
                .expect("normalized UUID renders");
            assert_eq!(normalized.label(), Some(V4_HYPHENATED));
            let copy = window
                .try_find((ElementId::from("uuid-report"), "copy"))
                .expect("copy action renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));
            assert!(window.try_find((ElementId::from("uuid-report"), "details")).is_some());
        });
    }

    #[gpui_kit::test]
    fn form_version_and_variant_requirements_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = open_with_root(cx);

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(V4_BRACED, window, cx));
            window.click((ElementId::from("uuid"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("braced UUID report");
            assert!(report.valid);
            assert_eq!(report.kind, UuidKind::Braced);

            // Select "Hyphenated" through the real control: down twice from
            // "Any form", then confirm.
            window.within("uuid-form-select").click("input", cx);
            window.press("down", cx);
            window.press("down", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none(), "changing the required form clears the report");
            assert_eq!(view.read(cx).kind(cx), UuidKind::Hyphenated);
            window.click((ElementId::from("uuid"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            let alert = window
                .try_find((ElementId::from("uuid-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(V4_HYPHENATED, window, cx));
            let form = view.read(cx).kind_select.clone();
            form.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(0)), window, cx);
            });
            let version = view.read(cx).version_select.clone();
            version.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(6)), window, cx);
            });
            window.click((ElementId::from("uuid"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).kind(cx), UuidKind::Any);
            assert_eq!(view.read(cx).version(cx), UuidVersion::V4);
            assert!(view.read(cx).report.as_ref().unwrap().valid);

            let version = view.read(cx).version_select.clone();
            version.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(7)), window, cx);
            });
            window.click((ElementId::from("uuid"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).version(cx), UuidVersion::V5);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);

            let version = view.read(cx).version_select.clone();
            version.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(0)), window, cx);
            });
            let variant = view.read(cx).variant_select.clone();
            variant.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(1)), window, cx);
            });
            window.click((ElementId::from("uuid"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).variant(cx), UuidVariant::Ncs);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);

            let variant = view.read(cx).variant_select.clone();
            variant.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(2)), window, cx);
            });
            window.click((ElementId::from("uuid"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).variant(cx), UuidVariant::Rfc4122);
            assert!(view.read(cx).report.as_ref().unwrap().valid);
        });
    }

    #[gpui_kit::test]
    fn invalid_input_exposes_alerts_and_editing_clears_the_report(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UuidView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("not-a-uuid", window, cx));
            window.click("uuid-input-value", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            let field_alert = window
                .try_find((ElementId::from("uuid-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(field_alert.role(), Some(Role::Alert));
            assert_eq!(field_alert.label(), Some(rust_i18n::t!("app.validators.uuid.validation_invalid").as_ref()));
            let issues = window
                .try_find((ElementId::from("uuid-report"), "issues"))
                .expect("core issues render");
            assert_eq!(issues.role(), Some(Role::Alert));
            assert!(window.try_find((ElementId::from("uuid-report"), "copy")).is_none());
        });

        cx.update(|_, cx| {
            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input(input, &InputEvent::Change, cx));
            assert!(view.read(cx).report.is_none());
        });
    }

    #[gpui_kit::test]
    fn long_normalized_uuid_stays_inside_the_report(cx: &mut TestAppContext) {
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
                |window, cx| cx.new(|cx| UuidView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                let mut report = validate_uuid(UuidOptions {
                    input: V4_HYPHENATED.to_string(),
                    ..UuidOptions::default()
                });
                report.normalized = "long".repeat(300);
                view.report = Some(report);
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window.try_find("uuid-report").expect("report renders").bounds();
            let normalized = window
                .try_find((ElementId::from("uuid-report"), "normalized"))
                .expect("normalized UUID renders")
                .bounds();
            let text = window
                .try_find((ElementId::from("uuid-report"), "normalized-text"))
                .expect("normalized text renders")
                .bounds();
            assert!(report.size.width <= viewport);
            assert!(normalized.size.width <= report.size.width);
            assert!(text.size.width <= normalized.size.width);
        });
    }
}
