//! `timestamp_view` — the `timestamp` tool page (README Phase 7.8): convert
//! between Unix timestamps, ISO 8601 / RFC 2822 dates, and human-readable
//! formats. Pattern A: the form (input format, input, output options,
//! timezone) on the left, the result pane on the right.
//!
//! The page calls the core `convert_timestamp` entry point directly. The form
//! mirrors `TimestampOptions` one-to-one: an "Auto" entry maps to the core's
//! `None` (smart output format, automatic input-unit detection), and the
//! timezone text goes through `parse_timestamp_zone` so `utc`, `local`,
//! offsets, and IANA names all work. Validation lands on the field that owns
//! it: parse and range errors on the input, precision errors on precision,
//! offset and timezone errors on the zone.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
};
use oxide_dev_tools_core::{
    TimestampError, TimestampInputFormat, TimestampKind, TimestampOptions, TimestampOutputFormat, TimestampUnit,
    convert_timestamp, parse_timestamp_zone,
};

use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run, sentence_case, summarize};
use crate::shared::{OutputPanel, ToolField, ToolPage};

/// Input-format choices, in `TimestampInputFormat`'s core declaration order.
/// The select index maps through this array.
const INPUT_FORMATS: [TimestampInputFormat; 5] = [
    TimestampInputFormat::Auto,
    TimestampInputFormat::Unix,
    TimestampInputFormat::Iso8601,
    TimestampInputFormat::Rfc2822,
    TimestampInputFormat::Human,
];

/// The locale keys for the input-format choices, in `INPUT_FORMATS` order.
const INPUT_FORMAT_KEYS: [&str; 5] = [
    "app.converters.timestamp.input_format_auto",
    "app.converters.timestamp.input_format_unix",
    "app.converters.timestamp.input_format_iso",
    "app.converters.timestamp.input_format_rfc2822",
    "app.converters.timestamp.input_format_human",
];

/// Output-format choices; the first entry is the core's smart default
/// (ISO 8601 for unix input, unix for date input).
const OUTPUT_FORMATS: [Option<TimestampOutputFormat>; 5] = [
    None,
    Some(TimestampOutputFormat::Unix),
    Some(TimestampOutputFormat::Iso8601),
    Some(TimestampOutputFormat::Rfc2822),
    Some(TimestampOutputFormat::Human),
];

/// The locale keys for the output-format choices, in `OUTPUT_FORMATS` order.
const OUTPUT_FORMAT_KEYS: [&str; 5] = [
    "app.converters.timestamp.output_format_auto",
    "app.converters.timestamp.output_format_unix",
    "app.converters.timestamp.output_format_iso",
    "app.converters.timestamp.output_format_rfc2822",
    "app.converters.timestamp.output_format_human",
];

/// Unit choices; `None` auto-detects the input unit by digit count and renders
/// unix output in seconds, mirroring `TimestampOptions::unit`.
const UNITS: [Option<TimestampUnit>; 5] = [
    None,
    Some(TimestampUnit::Seconds),
    Some(TimestampUnit::Milliseconds),
    Some(TimestampUnit::Microseconds),
    Some(TimestampUnit::Nanoseconds),
];

/// The locale keys for the unit choices, in `UNITS` order.
const UNIT_KEYS: [&str; 5] = [
    "app.converters.timestamp.unit_auto",
    "app.converters.timestamp.unit_seconds",
    "app.converters.timestamp.unit_milliseconds",
    "app.converters.timestamp.unit_microseconds",
    "app.converters.timestamp.unit_nanoseconds",
];

/// The core default timezone, as accepted by `parse_timestamp_zone`.
const DEFAULT_ZONE: &str = "utc";

/// The field a validation message belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ErrorField {
    Input,
    Precision,
    Zone,
}

/// The `timestamp` tool page.
pub struct TimestampView {
    input_format_select: Entity<SelectState<SearchableVec<SharedString>>>,
    input: Entity<InputState>,
    output_format_select: Entity<SelectState<SearchableVec<SharedString>>>,
    unit_select: Entity<SelectState<SearchableVec<SharedString>>>,
    precision: Entity<InputState>,
    zone: Entity<InputState>,
    result: SharedString,
    error: Option<(ErrorField, SharedString)>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl TimestampView {
    /// Creates the page with the core defaults (auto formats, UTC, no
    /// precision).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input_format_items = localized_items(&INPUT_FORMAT_KEYS);
        let output_format_items = localized_items(&OUTPUT_FORMAT_KEYS);
        let unit_items = localized_items(&UNIT_KEYS);

        let input_format_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(input_format_items.clone()),
                Some(gpui_kit::component::IndexPath::new(0)),
                window,
                cx,
            )
        });
        let output_format_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(output_format_items.clone()),
                Some(gpui_kit::component::IndexPath::new(0)),
                window,
                cx,
            )
        });
        let unit_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(unit_items.clone()),
                Some(gpui_kit::component::IndexPath::new(0)),
                window,
                cx,
            )
        });

        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.converters.timestamp.input_placeholder"))
        });
        let precision = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.converters.timestamp.precision_placeholder"))
        });
        let zone = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.converters.timestamp.zone_placeholder"))
        });
        zone.update(cx, |state, cx| state.set_value(DEFAULT_ZONE, window, cx));

        let subscriptions = vec![
            cx.subscribe(&input_format_select, Self::on_option_select),
            cx.subscribe(&output_format_select, Self::on_option_select),
            cx.subscribe(&unit_select, Self::on_option_select),
            cx.subscribe(&input, Self::on_input_change),
            cx.subscribe(&precision, Self::on_option_input_change),
            cx.subscribe(&zone, Self::on_option_input_change),
            // Resizes re-run the render so the panes switch between the
            // side-by-side and stacked layouts.
            cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
        ];

        Self {
            input_format_select,
            input,
            output_format_select,
            unit_select,
            precision,
            zone,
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

    fn on_option_select(
        &mut self,
        _: Entity<SelectState<SearchableVec<SharedString>>>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            // A result belongs to the options that produced it.
            self.result = SharedString::default();
            self.error = None;
            cx.notify();
        }
    }

    /// Keeps the run button's disabled state in step with the input; an error
    /// describes the previous run's text, so editing it clears the error.
    fn on_input_change(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.error = None;
            cx.notify();
        }
    }

    /// An output option belongs to the operation that produced the result.
    fn on_option_input_change(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.result = SharedString::default();
            self.error = None;
            cx.notify();
        }
    }

    /// The selected row of a two-select form, falling back to the first entry.
    fn selected_row(&self, cx: &App, select: &Entity<SelectState<SearchableVec<SharedString>>>) -> usize {
        select.read(cx).selected_index(cx).map_or(0, |path| path.row)
    }

    /// The selected input format, mirroring `TimestampInputFormat`.
    fn input_format(&self, cx: &App) -> TimestampInputFormat {
        INPUT_FORMATS
            .get(self.selected_row(cx, &self.input_format_select))
            .copied()
            .unwrap_or_default()
    }

    /// The selected output format; `None` is the core's smart default.
    fn output_format(&self, cx: &App) -> Option<TimestampOutputFormat> {
        OUTPUT_FORMATS
            .get(self.selected_row(cx, &self.output_format_select))
            .copied()
            .flatten()
    }

    /// The selected unit; `None` auto-detects the input unit.
    fn unit(&self, cx: &App) -> Option<TimestampUnit> {
        UNITS.get(self.selected_row(cx, &self.unit_select)).copied().flatten()
    }

    /// Live precision validation: empty means "trim trailing zeros", a whole
    /// number must be 0..=9. The core still validates unit resolution.
    fn precision_validation(&self, cx: &App) -> Option<SharedString> {
        let text = self.precision.read(cx).value().trim().to_string();
        if text.is_empty() {
            return None;
        }
        match text.parse::<u8>() {
            Ok(digits) if digits <= 9 => None,
            _ => Some(
                rust_i18n::t!("app.converters.timestamp.validation_precision")
                    .into_owned()
                    .into(),
            ),
        }
    }

    /// Runs the converter with the current form state.
    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }
        let precision_text = self.precision.read(cx).value().trim().to_string();
        let precision = if precision_text.is_empty() {
            None
        } else {
            match precision_text.parse::<u8>() {
                Ok(digits) if digits <= 9 => Some(digits),
                // The run button is disabled while the field is invalid;
                // guard programmatic activation too.
                _ => return,
            }
        };
        let zone_text = self.zone.read(cx).value().to_string();
        let zone = match parse_timestamp_zone(&zone_text) {
            Ok(zone) => zone,
            Err(error) => {
                self.result = SharedString::default();
                self.error = Some((ErrorField::Zone, error_message(&error)));
                cx.notify();
                return;
            }
        };
        let options = TimestampOptions {
            input,
            input_format: self.input_format(cx),
            output_format: self.output_format(cx),
            unit: self.unit(cx),
            precision,
            zone,
        };

        match convert_timestamp(TimestampKind::Convert(options)) {
            Ok(value) => {
                report_run(&self.on_run, "timestamp", &summarize(&value), cx);
                self.result = value.into();
                self.error = None;
            }
            Err(error) => {
                self.result = SharedString::default();
                self.error = Some((error_field(&error), error_message(&error)));
            }
        }
        cx.notify();
    }

    /// The decision area: the primary action for the page.
    fn render_actions(&self, disabled: bool, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new((ElementId::from("timestamp"), "run"))
            .primary()
            .label(rust_i18n::t!("app.common.convert"))
            .disabled(disabled)
            .w_full()
            .on_click(cx.listener(Self::run))
    }
}

/// The locale copy for a set of message keys.
fn localized_items(keys: &[&str]) -> Vec<SharedString> {
    keys.iter().map(|key| rust_i18n::t!(*key).into_owned().into()).collect()
}

/// The field that owns a core conversion error.
fn error_field(error: &TimestampError) -> ErrorField {
    match error {
        TimestampError::InvalidPrecision(_) => ErrorField::Precision,
        TimestampError::InvalidOffset(_) | TimestampError::UnknownTimeZone(_) => ErrorField::Zone,
        _ => ErrorField::Input,
    }
}

/// Maps a core timestamp error onto the page's validation copy.
///
/// Parse details come from the core display string (sentence-cased, matching
/// the generators' convention); the unrecognized-format case is rewritten
/// because the core copy names the CLI's `--from` flag.
fn error_message(error: &TimestampError) -> SharedString {
    match error {
        TimestampError::UnrecognizedFormat(_) => rust_i18n::t!("app.converters.timestamp.validation_unrecognized")
            .into_owned()
            .into(),
        other => sentence_case(other.to_string()).into(),
    }
}

impl Render for TimestampView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("timestamp")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.converters.timestamp.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let precision_validation = self.precision_validation(cx);
        let error_for = |field: ErrorField| {
            self.error
                .as_ref()
                .filter(|(owner, _)| *owner == field)
                .map(|(_, message)| message.clone())
        };
        let precision_invalid = precision_validation.is_some() || error_for(ErrorField::Precision).is_some();

        let input_format_field = ToolField::new(
            "timestamp-input-format",
            rust_i18n::t!("app.converters.timestamp.input_format_label"),
            Select::new(&self.input_format_select)
                .id("timestamp-input-format-select")
                .accessibility_label(rust_i18n::t!("app.converters.timestamp.input_format_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.converters.timestamp.input_format_help"));

        let input_field = ToolField::new(
            "timestamp-input",
            rust_i18n::t!("app.converters.timestamp.input_label"),
            Input::new(&self.input)
                .id("timestamp-input-value")
                .aria_label(rust_i18n::t!("app.converters.timestamp.input_label")),
        )
        .help(rust_i18n::t!("app.converters.timestamp.input_help"));
        let input_field = match error_for(ErrorField::Input) {
            Some(message) => input_field.validation(message),
            None => input_field,
        };

        let output_format_field = ToolField::new(
            "timestamp-output-format",
            rust_i18n::t!("app.converters.timestamp.output_format_label"),
            Select::new(&self.output_format_select)
                .id("timestamp-output-format-select")
                .accessibility_label(rust_i18n::t!("app.converters.timestamp.output_format_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.converters.timestamp.output_format_help"));

        let unit_field = ToolField::new(
            "timestamp-unit",
            rust_i18n::t!("app.converters.timestamp.unit_label"),
            Select::new(&self.unit_select)
                .id("timestamp-unit-select")
                .accessibility_label(rust_i18n::t!("app.converters.timestamp.unit_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.converters.timestamp.unit_help"));

        let precision_field = ToolField::new(
            "timestamp-precision",
            rust_i18n::t!("app.converters.timestamp.precision_label"),
            Input::new(&self.precision)
                .id("timestamp-precision-input")
                .aria_label(rust_i18n::t!("app.converters.timestamp.precision_label")),
        )
        .help(rust_i18n::t!("app.converters.timestamp.precision_help"));
        let precision_field = match precision_validation.or_else(|| error_for(ErrorField::Precision)) {
            Some(message) => precision_field.validation(message),
            None => precision_field,
        };

        let zone_field = ToolField::new(
            "timestamp-zone",
            rust_i18n::t!("app.converters.timestamp.zone_label"),
            Input::new(&self.zone)
                .id("timestamp-zone-input")
                .aria_label(rust_i18n::t!("app.converters.timestamp.zone_label")),
        )
        .help(rust_i18n::t!("app.converters.timestamp.zone_help"));
        let zone_field = match error_for(ErrorField::Zone) {
            Some(message) => zone_field.validation(message),
            None => zone_field,
        };

        let form = v_flex()
            .gap_4()
            .child(input_format_field)
            .child(input_field)
            .child(output_format_field)
            .child(unit_field)
            .child(precision_field)
            .child(zone_field)
            .child(self.render_actions(empty_input || precision_invalid, cx));

        ToolPage::new(title, form, OutputPanel::new("timestamp-output").content(self.result.clone()))
            .form_id("timestamp-form")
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

    #[gpui_kit::test]
    fn converts_unix_and_iso_inputs_through_the_page(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TimestampView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("timestamp-input-format").is_some());
            assert!(window.try_find("timestamp-input").is_some());
            assert!(window.try_find("timestamp-output-format").is_some());
            assert!(window.try_find("timestamp-unit").is_some());
            assert!(window.try_find("timestamp-precision").is_some());
            assert!(window.try_find("timestamp-zone").is_some());

            // The run button is named by its visible label.
            let run = window
                .try_find((ElementId::from("timestamp"), "run"))
                .expect("run button is rendered");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.convert").as_ref()));

            // The value input is named by the visible field label.
            let value = window
                .try_find("timestamp-input-value")
                .expect("the value input is rendered");
            assert_eq!(value.role(), Some(Role::TextInput));
            assert_eq!(value.label(), Some(rust_i18n::t!("app.converters.timestamp.input_label").as_ref()));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("1750000000", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("timestamp"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            // Unix input defaults to ISO 8601 output.
            assert_eq!(view.read(cx).result.as_ref(), "2025-06-15T15:06:40Z");
            let content = window
                .try_find((ElementId::from("timestamp-output"), "content"))
                .expect("output content is rendered");
            assert_eq!(content.role(), Some(Role::Status));
            assert_eq!(content.label(), Some(view.read(cx).result.as_ref()));

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("2026-06-07T12:34:56Z", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("timestamp"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            // A date input defaults to unix seconds.
            assert_eq!(view.read(cx).result.as_ref(), "1780835696");
        });
    }

    #[gpui_kit::test]
    fn options_and_zone_render_the_chosen_formats(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TimestampView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("2026-06-07T12:34:56Z", window, cx));

            // ISO 8601 output (index 2), rendered in an IANA zone.
            let output_format = view.read(cx).output_format_select.clone();
            output_format.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(2)), window, cx);
            });
            let zone = view.read(cx).zone.clone();
            zone.update(cx, |state, cx| state.set_value("Europe/Berlin", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("timestamp"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "2026-06-07T14:34:56+02:00");

            // Human-readable output (index 4) keeps the same zone offset.
            let output_format = view.read(cx).output_format_select.clone();
            output_format.update(cx, |state, cx| {
                state.set_selected_index(Some(gpui_kit::component::IndexPath::new(4)), window, cx);
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("timestamp"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "June 07, 2026 02:34:56 PM +0200");
        });
    }

    #[gpui_kit::test]
    fn invalid_input_and_zone_errors_land_on_their_fields(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TimestampView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("2026-02-30", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("timestamp"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let error = view.read(cx).error.clone().expect("the run records an error");
            assert_eq!(error.0, ErrorField::Input);
            assert!(view.read(cx).result.is_empty());
            assert!(error.1.contains("day 30 out of range"), "detail kept: {}", error.1);
            let alert = window
                .try_find((ElementId::from("timestamp-input"), "alert-icon"))
                .expect("the input validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(error.1.as_ref()));
            assert!(
                window
                    .try_find((ElementId::from("timestamp-output"), "content"))
                    .is_none()
            );

            // An invalid offset belongs to the timezone field.
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("2026-06-07T12:34:56Z", window, cx));
            let zone = view.read(cx).zone.clone();
            zone.update(cx, |state, cx| state.set_value("+25:00", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("timestamp"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let error = view.read(cx).error.clone().expect("the run records an error");
            assert_eq!(error.0, ErrorField::Zone);
            assert!(error.1.contains("outside the ±23:59 range"), "detail kept: {}", error.1);
            let alert = window
                .try_find((ElementId::from("timestamp-zone"), "alert-icon"))
                .expect("the zone validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(error.1.as_ref()));
        });
    }

    #[gpui_kit::test]
    fn invalid_precision_blocks_run_until_fixed(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(TimestampView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("1750000000", window, cx));
            let precision = view.read(cx).precision.clone();
            precision.update(cx, |state, cx| state.set_value("12", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let alert = window
                .try_find((ElementId::from("timestamp-precision"), "alert-icon"))
                .expect("the precision validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.converters.timestamp.validation_precision").as_ref()));

            // The invalid form's run is inert: no result appears.
            window.click((ElementId::from("timestamp"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "");

            let precision = view.read(cx).precision.clone();
            precision.update(cx, |state, cx| state.set_value("3", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(
                window
                    .try_find((ElementId::from("timestamp-precision"), "alert-icon"))
                    .is_none()
            );
            window.click((ElementId::from("timestamp"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "2025-06-15T15:06:40.000Z");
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
                |window, cx| cx.new(|cx| TimestampView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        // One unbreakable token far wider than the pane: the shared panel
        // clips it and keeps its own bounds inside the window.
        let long = "2026-06-07T12:34:56.123456789+02:00".repeat(50);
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
                .try_find("timestamp-output")
                .expect("output panel renders")
                .bounds();
            let content = window
                .try_find((ElementId::from("timestamp-output"), "content"))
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
