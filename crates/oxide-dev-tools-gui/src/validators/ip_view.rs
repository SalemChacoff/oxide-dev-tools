//! `ip_view` — IPv4/IPv6 validation and classification (README Phase 7.9).
//!
//! Pattern C: address and family/range options above an inline verdict and
//! the detailed core report. Parsing, classification, and normalization stay
//! in core; the page performs no network lookups.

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
use oxide_dev_tools_core::{IpClass, IpMode, IpOptions, IpReport, IpVersion, validate_ip};

const IP_MODES: [IpMode; 3] = [IpMode::Auto, IpMode::Ipv4, IpMode::Ipv6];

use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::RunReporter;
use crate::validators::{ValidationPage, ValidationReport, report_verdict};

/// The `ip` validator page.
pub struct IpView {
    input: Entity<InputState>,
    mode_items: Vec<SharedString>,
    mode_select: Entity<SelectState<SearchableVec<SharedString>>>,
    require_global: bool,
    allow_leading_zeros: bool,
    allow_zone_id: bool,
    report: Option<IpReport>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl IpView {
    /// Creates the page with the core IP defaults.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = IpOptions::default();
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.validators.ip.input_placeholder")));
        let mode_items = IP_MODES
            .iter()
            .map(|mode| rust_i18n::t!(ip_mode_key(*mode)).into_owned().into())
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
            require_global: defaults.require_global,
            allow_leading_zeros: defaults.allow_leading_zeros,
            allow_zone_id: defaults.allow_zone_id,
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

    fn mode(&self, cx: &App) -> IpMode {
        match self.mode_select.read(cx).selected_value() {
            Some(value) if value == &self.mode_items[1] => IpMode::Ipv4,
            Some(value) if value == &self.mode_items[2] => IpMode::Ipv6,
            _ => IpMode::Auto,
        }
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

        let report = validate_ip(IpOptions {
            input,
            mode: self.mode(cx),
            require_global: self.require_global,
            allow_leading_zeros: self.allow_leading_zeros,
            allow_zone_id: self.allow_zone_id,
        });
        report_verdict(&self.on_run, "ip", report.valid, cx);
        self.report = Some(report);
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.validate(cx);
    }

    fn render_mode(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        ToolField::new(
            "ip-mode",
            rust_i18n::t!("app.validators.ip.mode_label"),
            Select::new(&self.mode_select)
                .id("ip-mode-select")
                .accessibility_label(rust_i18n::t!("app.validators.ip.mode_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.validators.ip.mode_help"))
    }

    fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let options = v_flex()
            .gap_2()
            .child(
                Checkbox::new("ip-require-global")
                    .checked(self.require_global)
                    .label(rust_i18n::t!("app.validators.ip.require_global").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.require_global = *checked;
                        this.clear_report(cx);
                    })),
            )
            .child(
                Checkbox::new("ip-allow-leading-zeros")
                    .checked(self.allow_leading_zeros)
                    .label(rust_i18n::t!("app.validators.ip.allow_leading_zeros").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.allow_leading_zeros = *checked;
                        this.clear_report(cx);
                    })),
            )
            .child(
                Checkbox::new("ip-allow-zone")
                    .checked(self.allow_zone_id)
                    .label(rust_i18n::t!("app.validators.ip.allow_zone").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.allow_zone_id = *checked;
                        this.clear_report(cx);
                    })),
            );

        ToolField::new("ip-options", rust_i18n::t!("app.validators.ip.options_label"), options)
            .help(rust_i18n::t!("app.validators.ip.options_help"))
    }
}

impl Render for IpView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("ip")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.validators.ip.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let invalid = self.report.as_ref().is_some_and(|report| !report.valid);

        let input_field = ToolField::new(
            "ip-input",
            rust_i18n::t!("app.validators.ip.input_label"),
            Input::new(&self.input)
                .id("ip-input-value")
                .aria_label(rust_i18n::t!("app.validators.ip.input_label")),
        )
        .help(rust_i18n::t!("app.validators.ip.input_help"));
        let input_field = if invalid {
            input_field.validation(rust_i18n::t!("app.validators.ip.validation_invalid"))
        } else {
            input_field
        };

        let form = v_flex()
            .gap_4()
            .child(input_field)
            .child(self.render_mode(cx))
            .child(self.render_options(cx))
            .child(
                Button::new((ElementId::from("ip"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.validate"))
                    .disabled(empty_input)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let report = self.report.as_ref().map_or_else(
            || ValidationReport::empty("ip-report").into_any_element(),
            |report| ip_report(report).into_any_element(),
        );
        ValidationPage::new(title, form, report)
    }
}

fn ip_mode_key(mode: IpMode) -> &'static str {
    match mode {
        IpMode::Auto => "app.validators.ip.mode_auto",
        IpMode::Ipv4 => "app.validators.ip.mode_ipv4",
        IpMode::Ipv6 => "app.validators.ip.mode_ipv6",
    }
}

fn ip_report(report: &IpReport) -> ValidationReport {
    let mut view = ValidationReport::new("ip-report", report.valid)
        .issues(&report.issues)
        .warnings(&report.warnings);
    if !report.normalized.is_empty() {
        view = view
            .normalized(report.normalized.clone())
            .detail(rust_i18n::t!("app.validators.ip.version"), version_label(report.version))
            .detail(rust_i18n::t!("app.validators.ip.class"), class_label(report.class));
    }
    view
}

fn version_label(version: IpVersion) -> String {
    let key = match version {
        IpVersion::Ipv4 => "app.validators.ip.version_ipv4",
        IpVersion::Ipv6 => "app.validators.ip.version_ipv6",
    };
    rust_i18n::t!(key).into_owned()
}

fn class_label(class: IpClass) -> String {
    let key = match class {
        IpClass::Unspecified => "app.validators.ip.class_unspecified",
        IpClass::Loopback => "app.validators.ip.class_loopback",
        IpClass::Private => "app.validators.ip.class_private",
        IpClass::LinkLocal => "app.validators.ip.class_link_local",
        IpClass::Multicast => "app.validators.ip.class_multicast",
        IpClass::Broadcast => "app.validators.ip.class_broadcast",
        IpClass::Documentation => "app.validators.ip.class_documentation",
        IpClass::Benchmark => "app.validators.ip.class_benchmark",
        IpClass::Shared => "app.validators.ip.class_shared",
        IpClass::UniqueLocal => "app.validators.ip.class_unique_local",
        IpClass::Ipv4Mapped => "app.validators.ip.class_ipv4_mapped",
        IpClass::Discard => "app.validators.ip.class_discard",
        IpClass::Teredo => "app.validators.ip.class_teredo",
        IpClass::SixToFour => "app.validators.ip.class_six_to_four",
        IpClass::Global => "app.validators.ip.class_global",
        IpClass::Reserved => "app.validators.ip.class_reserved",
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

    fn open_with_root(cx: &mut TestAppContext) -> (Entity<IpView>, &mut VisualTestContext) {
        let handle = std::cell::RefCell::new(None);
        let (_root, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| IpView::new(window, cx));
            *handle.borrow_mut() = Some(page.clone());
            Root::new(page, window, cx)
        });
        let view = handle.borrow().clone().expect("page handle captured");
        (view, cx)
    }

    #[gpui_kit::test]
    fn auto_mode_validates_ipv4_and_ipv6_with_report_semantics(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(IpView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = window.try_find("ip-input-value").expect("IP input renders");
            assert_eq!(input.role(), Some(Role::TextInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.validators.ip.input_label").as_ref()));
            let run = window
                .try_find((ElementId::from("ip"), "run"))
                .expect("validate button renders");
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.validate").as_ref()));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("192.168.001.1", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("ip"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("IPv4 report is retained");
            assert!(report.valid);
            assert_eq!(report.normalized, "192.168.1.1");
            assert_eq!(report.version, IpVersion::Ipv4);
            assert_eq!(report.class, IpClass::Private);

            let copy = window
                .try_find((ElementId::from("ip-report"), "copy"))
                .expect("copy renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("2001:0db8:0:0:0:0:0:1", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("ip"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("IPv6 report is retained");
            assert!(report.valid);
            assert_eq!(report.normalized, "2001:db8::1");
            assert_eq!(report.version, IpVersion::Ipv6);
            assert_eq!(report.class, IpClass::Documentation);
            assert!(!report.warnings.is_empty());
            let warnings = window
                .try_find((ElementId::from("ip-report"), "warnings"))
                .expect("documentation warning renders");
            assert_eq!(warnings.role(), Some(Role::Status));
        });
    }

    #[gpui_kit::test]
    fn family_and_range_options_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = open_with_root(cx);

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("::1", window, cx));
            window.within("ip-mode-select").click("input", cx);
            window.press("down", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).mode(cx), IpMode::Ipv4);
            window.click((ElementId::from("ip"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().unwrap();
            assert!(!report.valid);
            assert!(report.issues.iter().any(|issue| issue.contains("expected an IPv4")));
            window.click("ip-allow-leading-zeros", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("192.168.001.1", window, cx));
            window.click((ElementId::from("ip"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().unwrap();
            assert!(!report.valid);
            assert!(report.issues.iter().any(|issue| issue.contains("leading zero")));
            window.click("ip-allow-zone", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("fe80::1%eth0", window, cx));
            window.within("ip-mode-select").click("input", cx);
            window.press("up", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("ip"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().unwrap();
            assert!(!report.valid);
            assert!(report.issues.iter().any(|issue| issue.contains("zone")));
            window.click("ip-require-global", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("10.0.0.1", window, cx));
            window.click((ElementId::from("ip"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().unwrap();
            assert!(!report.valid);
            assert!(report.issues.iter().any(|issue| issue.contains("globally routable")));
            assert_eq!(report.normalized, "10.0.0.1");
            assert_eq!(report.class, IpClass::Private);
            assert!(window.try_find((ElementId::from("ip-report"), "normalized")).is_some());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("8.8.8.8", window, cx));
            window.click((ElementId::from("ip"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().unwrap();
            assert!(report.valid);
            assert_eq!(report.class, IpClass::Global);
        });
    }

    #[gpui_kit::test]
    fn invalid_input_exposes_alerts_and_editing_clears_the_report(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(IpView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("999.1.1.1", window, cx));
            window.click((ElementId::from("ip"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            let field_alert = window
                .try_find((ElementId::from("ip-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(field_alert.role(), Some(Role::Alert));
            assert_eq!(field_alert.label(), Some(rust_i18n::t!("app.validators.ip.validation_invalid").as_ref()));
            assert!(window.try_find((ElementId::from("ip-report"), "copy")).is_none());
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
                |window, cx| cx.new(|cx| IpView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                let mut report = validate_ip(IpOptions {
                    input: "fe80::1%eth0".to_string(),
                    ..IpOptions::default()
                });
                report.normalized = "fe80::1%".to_string() + &"zone".repeat(200);
                view.report = Some(report);
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window.try_find("ip-report").expect("report renders").bounds();
            let normalized = window
                .try_find((ElementId::from("ip-report"), "normalized"))
                .expect("normalized address renders")
                .bounds();
            let text = window
                .try_find((ElementId::from("ip-report"), "normalized-text"))
                .expect("normalized text renders")
                .bounds();
            assert!(report.size.width <= viewport);
            assert!(normalized.size.width <= report.size.width);
            assert!(text.size.width <= normalized.size.width);
        });
    }
}
