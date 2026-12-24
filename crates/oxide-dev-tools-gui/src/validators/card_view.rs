//! `card_view` — credit card number validation (README Phase 7.9).
//!
//! Pattern C: card number and network/separator options above an inline
//! verdict and the detailed core report. Checksum, length, and network
//! detection stay in core; the page only maps controls to `CardOptions` and
//! renders `CardReport`.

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
use oxide_dev_tools_core::{CardNetwork, CardOptions, CardReport, validate_card};

use crate::shared::ToolField;
use crate::shared::registry::registry;
use crate::shared::run_seam::RunReporter;
use crate::validators::{ValidationPage, ValidationReport, report_verdict};

// `CardNetwork::Unknown` is report-only (it names an unrecognized IIN), so the
// requirement picker starts at "Any" and lists the recognized networks only.
const CARD_NETWORKS: [CardNetwork; 15] = [
    CardNetwork::Any,
    CardNetwork::Visa,
    CardNetwork::Mastercard,
    CardNetwork::AmericanExpress,
    CardNetwork::Discover,
    CardNetwork::DinersClub,
    CardNetwork::Jcb,
    CardNetwork::UnionPay,
    CardNetwork::Maestro,
    CardNetwork::Mir,
    CardNetwork::RuPay,
    CardNetwork::Elo,
    CardNetwork::Hipercard,
    CardNetwork::Verve,
    CardNetwork::Uatp,
];

/// The `card` validator page.
pub struct CardView {
    input: Entity<InputState>,
    network_select: Entity<SelectState<SearchableVec<SharedString>>>,
    require_network: bool,
    no_separators: bool,
    report: Option<CardReport>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl CardView {
    /// Creates the page with the core card defaults: separators are tolerated
    /// and any network is accepted.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = CardOptions::default();
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.validators.card.input_placeholder")));
        let network_items = select_items(&CARD_NETWORKS, card_network_key);
        let network_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(network_items),
                Some(gpui_kit::component::IndexPath::new(0)),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&network_select, Self::on_network_confirm),
            cx.subscribe(&input, Self::on_input),
        ];

        Self {
            input,
            network_select,
            require_network: defaults.require_network,
            no_separators: defaults.no_separators,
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

    fn on_network_confirm(
        &mut self,
        _: Entity<SelectState<SearchableVec<SharedString>>>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            self.clear_report(cx);
        }
    }

    fn network(&self, cx: &App) -> CardNetwork {
        let row = self
            .network_select
            .read(cx)
            .selected_index(cx)
            .map_or(0, |path| path.row);
        CARD_NETWORKS.get(row).copied().unwrap_or_default()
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

        let report = validate_card(CardOptions {
            input,
            network: self.network(cx),
            require_network: self.require_network,
            no_separators: self.no_separators,
        });
        report_verdict(&self.on_run, "card", report.valid, cx);
        self.report = Some(report);
        cx.notify();
    }

    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.validate(cx);
    }

    fn render_network(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        ToolField::new(
            "card-network",
            rust_i18n::t!("app.validators.card.network_label"),
            Select::new(&self.network_select)
                .id("card-network-select")
                .accessibility_label(rust_i18n::t!("app.validators.card.network_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.validators.card.network_help"))
    }

    fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let options = v_flex()
            .gap_2()
            .child(
                Checkbox::new("card-require-network")
                    .checked(self.require_network)
                    .label(rust_i18n::t!("app.validators.card.require_network").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.require_network = *checked;
                        this.clear_report(cx);
                    })),
            )
            .child(
                Checkbox::new("card-no-separators")
                    .checked(self.no_separators)
                    .label(rust_i18n::t!("app.validators.card.no_separators").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.no_separators = *checked;
                        this.clear_report(cx);
                    })),
            );

        ToolField::new("card-options", rust_i18n::t!("app.validators.card.options_label"), options)
            .help(rust_i18n::t!("app.validators.card.options_help"))
    }
}

impl Render for CardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("card")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.validators.card.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let invalid = self.report.as_ref().is_some_and(|report| !report.valid);

        let input_field = ToolField::new(
            "card-input",
            rust_i18n::t!("app.validators.card.input_label"),
            Input::new(&self.input)
                .id("card-input-value")
                .aria_label(rust_i18n::t!("app.validators.card.input_label")),
        )
        .help(rust_i18n::t!("app.validators.card.input_help"));
        let input_field = if invalid {
            input_field.validation(rust_i18n::t!("app.validators.card.validation_invalid"))
        } else {
            input_field
        };

        let form = v_flex()
            .gap_4()
            .child(input_field)
            .child(self.render_network(cx))
            .child(self.render_options(cx))
            .child(
                Button::new((ElementId::from("card"), "run"))
                    .primary()
                    .label(rust_i18n::t!("app.common.validate"))
                    .disabled(empty_input)
                    .w_full()
                    .on_click(cx.listener(Self::run)),
            );

        let report = self.report.as_ref().map_or_else(
            || ValidationReport::empty("card-report").into_any_element(),
            |report| card_report(report).into_any_element(),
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

/// Maps a core report onto localized labels without changing its data.
fn card_report(report: &CardReport) -> ValidationReport {
    let mut view = ValidationReport::new("card-report", report.valid)
        .issues(&report.issues)
        .warnings(&report.warnings);
    if !report.normalized.is_empty() {
        let luhn = if report.luhn {
            rust_i18n::t!("app.validators.yes")
        } else {
            rust_i18n::t!("app.validators.no")
        };
        view = view
            .normalized(report.normalized.clone())
            .detail(rust_i18n::t!("app.validators.card.network"), card_network_label(report.network))
            .detail(rust_i18n::t!("app.validators.card.luhn"), luhn)
            .detail(rust_i18n::t!("app.validators.card.digits"), report.length.to_string());
    }
    view
}

fn card_network_key(network: CardNetwork) -> &'static str {
    match network {
        CardNetwork::Any => "app.validators.card.network_any",
        CardNetwork::Visa => "app.validators.card.network_visa",
        CardNetwork::Mastercard => "app.validators.card.network_mastercard",
        CardNetwork::AmericanExpress => "app.validators.card.network_amex",
        CardNetwork::Discover => "app.validators.card.network_discover",
        CardNetwork::DinersClub => "app.validators.card.network_diners",
        CardNetwork::Jcb => "app.validators.card.network_jcb",
        CardNetwork::UnionPay => "app.validators.card.network_unionpay",
        CardNetwork::Maestro => "app.validators.card.network_maestro",
        CardNetwork::Mir => "app.validators.card.network_mir",
        CardNetwork::RuPay => "app.validators.card.network_rupay",
        CardNetwork::Elo => "app.validators.card.network_elo",
        CardNetwork::Hipercard => "app.validators.card.network_hipercard",
        CardNetwork::Verve => "app.validators.card.network_verve",
        CardNetwork::Uatp => "app.validators.card.network_uatp",
        CardNetwork::Unknown => "app.validators.card.network_unknown",
    }
}

fn card_network_label(network: CardNetwork) -> String {
    rust_i18n::t!(card_network_key(network)).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext, px};

    const VISA: &str = "4111111111111111";
    const MASTERCARD: &str = "5555555555554444";
    const UNKNOWN_NETWORK: &str = "79927398713";

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    fn open_with_root(cx: &mut TestAppContext) -> (Entity<CardView>, &mut VisualTestContext) {
        let handle = std::cell::RefCell::new(None);
        let (_root, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| CardView::new(window, cx));
            *handle.borrow_mut() = Some(page.clone());
            Root::new(page, window, cx)
        });
        let view = handle.borrow().clone().expect("page handle captured");
        (view, cx)
    }

    #[gpui_kit::test]
    fn default_validation_renders_the_report_and_named_controls(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(CardView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = window.try_find("card-input-value").expect("card input renders");
            assert_eq!(input.role(), Some(Role::TextInput));
            assert_eq!(input.label(), Some(rust_i18n::t!("app.validators.card.input_label").as_ref()));
            let run = window
                .try_find((ElementId::from("card"), "run"))
                .expect("validate button renders");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.validate").as_ref()));

            // Empty activation is inert.
            window.click((ElementId::from("card"), "run"), cx);
            assert!(view.read(cx).report.is_none());

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("4111 1111 1111 1111", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("card"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(report.valid);
            assert_eq!(report.network, CardNetwork::Visa);
            assert!(report.luhn);
            assert_eq!(report.length, 16);
            assert_eq!(report.normalized, VISA);

            let verdict = window
                .try_find((ElementId::from("card-report"), "verdict"))
                .expect("valid verdict renders");
            assert_eq!(verdict.role(), Some(Role::Status));
            assert_eq!(verdict.label(), Some(rust_i18n::t!("app.state.valid").as_ref()));
            let normalized = window
                .try_find((ElementId::from("card-report"), "normalized"))
                .expect("normalized card number renders");
            assert_eq!(normalized.label(), Some(VISA));
            let copy = window
                .try_find((ElementId::from("card-report"), "copy"))
                .expect("copy action renders");
            assert_eq!(copy.role(), Some(Role::Button));
            assert_eq!(copy.label(), Some(rust_i18n::t!("app.result.copy_hint").as_ref()));
            assert!(window.try_find((ElementId::from("card-report"), "details")).is_some());
        });
    }

    #[gpui_kit::test]
    fn network_and_option_controls_route_to_core(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = open_with_root(cx);

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(window.try_find("card-require-network").unwrap().checked(), Some(false));
            assert_eq!(window.try_find("card-no-separators").unwrap().checked(), Some(false));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("4111 1111 1111 1111", window, cx));
            window.click((ElementId::from("card"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.as_ref().unwrap().valid);

            // Select "Mastercard" through the real control: down twice from
            // "Any network", then confirm.
            window.within("card-network-select").click("input", cx);
            window.press("down", cx);
            window.press("down", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none(), "changing the required network clears the report");
            assert_eq!(view.read(cx).network(cx), CardNetwork::Mastercard);
            window.click((ElementId::from("card"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
            let alert = window
                .try_find((ElementId::from("card-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("5555 5555 5555 4444", window, cx));
            window.click((ElementId::from("card"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.as_ref().unwrap().valid);

            window.click("card-no-separators", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).no_separators);
            assert!(view.read(cx).report.is_none(), "changing an option clears the report");
            window.click((ElementId::from("card"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(MASTERCARD, window, cx));
            window.click((ElementId::from("card"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.as_ref().unwrap().valid);

            let network = view.read(cx).network_select.clone();
            network.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(0)), window, cx);
            });
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(UNKNOWN_NETWORK, window, cx));
            window.click((ElementId::from("card"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).network(cx), CardNetwork::Any);
            let report = view.read(cx).report.clone().expect("unknown-network report");
            assert!(report.valid);
            assert_eq!(report.network, CardNetwork::Unknown);

            window.click("card-require-network", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).require_network);
            assert!(view.read(cx).report.is_none());
            window.click((ElementId::from("card"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).report.as_ref().unwrap().valid);
        });
    }

    #[gpui_kit::test]
    fn invalid_input_exposes_alerts_and_editing_clears_the_report(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(CardView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("4111111111111112", window, cx));
            window.click("card-input-value", cx);
            window.press("enter", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("report is retained");
            assert!(!report.valid);
            assert!(!report.luhn);
            let field_alert = window
                .try_find((ElementId::from("card-input"), "alert-icon"))
                .expect("field validation renders");
            assert_eq!(field_alert.role(), Some(Role::Alert));
            assert_eq!(field_alert.label(), Some(rust_i18n::t!("app.validators.card.validation_invalid").as_ref()));
            let issues = window
                .try_find((ElementId::from("card-report"), "issues"))
                .expect("core issues render");
            assert_eq!(issues.role(), Some(Role::Alert));
        });

        cx.update(|_, cx| {
            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input(input, &InputEvent::Change, cx));
            assert!(view.read(cx).report.is_none());
        });
    }

    #[gpui_kit::test]
    fn long_normalized_number_stays_inside_the_report(cx: &mut TestAppContext) {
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
                |window, cx| cx.new(|cx| CardView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                let mut report = validate_card(CardOptions {
                    input: VISA.to_string(),
                    ..CardOptions::default()
                });
                report.normalized = "4".repeat(500);
                view.report = Some(report);
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let report = window.try_find("card-report").expect("report renders").bounds();
            let normalized = window
                .try_find((ElementId::from("card-report"), "normalized"))
                .expect("normalized number renders")
                .bounds();
            let text = window
                .try_find((ElementId::from("card-report"), "normalized-text"))
                .expect("normalized text renders")
                .bounds();
            assert!(report.size.width <= viewport);
            assert!(normalized.size.width <= report.size.width);
            assert!(text.size.width <= normalized.size.width);
        });
    }
}
