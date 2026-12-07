//! `unit_view` — the `unit` tool page (README Phase 7.8): convert data
//! storage, data rate, length, time, and mass values. Pattern A: the form
//! (category bar, value, source and target units, precision, anchor) on the
//! left, the result pane on the right.
//!
//! The page calls the core `convert_unit` entry point directly. The form
//! mirrors `UnitOptions` one-to-one: the "Auto" source entry maps to the
//! core's `None` (the unit is read from the value, e.g. `5km`), the category
//! bar selects the `UnitKind` variant, and the unit picks are built from the
//! core catalog (`unit_list`) so the page never duplicates unit data. The
//! anchor field exists for the time category only, where month and year
//! conversions depend on the calendar. Validation lands on the field that
//! owns it: parse and glued-unit errors on the value, missing/ambiguous
//! source units on the source pick, target errors on the target pick,
//! precision on precision, and anchor errors on the anchor.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _,
};
use oxide_dev_tools_core::{UnitCategory, UnitError, UnitKind, UnitOptions, convert_unit, unit_list};

use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run, sentence_case, summarize};
use crate::shared::{OutputPanel, ToolField, ToolPage};

/// Calendar anchors default to the Unix epoch, matching the core.
const DEFAULT_ANCHOR: &str = "1970-01-01";

/// Fractional-digit ceiling, matching the core's precision range.
const MAX_PRECISION: u8 = 18;

/// The five converter categories in `UnitCategory` declaration order; the
/// category bar's index maps through this array.
const CATEGORIES: [UnitCategory; 5] = [
    UnitCategory::Storage,
    UnitCategory::DataRate,
    UnitCategory::Length,
    UnitCategory::Time,
    UnitCategory::Mass,
];

/// Category-bar copy keys, parallel to `CATEGORIES`.
const CATEGORY_KEYS: [&str; 5] = [
    "app.converters.unit.category_storage",
    "app.converters.unit.category_data_rate",
    "app.converters.unit.category_length",
    "app.converters.unit.category_time",
    "app.converters.unit.category_mass",
];

/// The field that owns a validation message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorField {
    Value,
    From,
    To,
    Precision,
    Anchor,
}

/// The source/target pickers share one concrete select type.
type UnitSelect = Entity<SelectState<SearchableVec<SharedString>>>;

/// The `unit` tool page.
pub struct UnitView {
    category: UnitCategory,
    from_symbols: Vec<SharedString>,
    to_symbols: Vec<SharedString>,
    from_select: UnitSelect,
    to_select: UnitSelect,
    value: Entity<InputState>,
    precision: Entity<InputState>,
    anchor: Entity<InputState>,
    result: SharedString,
    error: Option<(ErrorField, SharedString)>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
    _select_subscriptions: Vec<Subscription>,
}

impl UnitView {
    /// Creates the page with the core defaults (data storage, auto source,
    /// the first catalog unit as target, no precision, epoch anchor).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let category = UnitCategory::Storage;
        let (from_select, to_select, from_symbols, to_symbols) = build_unit_selects(category, window, cx);

        let value = cx
            .new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.converters.unit.value_placeholder")));
        let precision = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.converters.unit.precision_placeholder"))
        });
        let anchor = cx
            .new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.converters.unit.anchor_placeholder")));
        anchor.update(cx, |state, cx| state.set_value(DEFAULT_ANCHOR, window, cx));

        let select_subscriptions = vec![
            cx.subscribe(&from_select, Self::on_select_confirm),
            cx.subscribe(&to_select, Self::on_select_confirm),
        ];
        let subscriptions = vec![
            cx.subscribe(&value, Self::on_input_change),
            cx.subscribe(&precision, Self::on_option_input_change),
            cx.subscribe(&anchor, Self::on_option_input_change),
            // Resizes re-run the render so the panes switch between the
            // side-by-side and stacked layouts.
            cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
        ];

        Self {
            category,
            from_symbols,
            to_symbols,
            from_select,
            to_select,
            value,
            precision,
            anchor,
            result: SharedString::default(),
            error: None,
            on_run: None,
            _subscriptions: subscriptions,
            _select_subscriptions: select_subscriptions,
        }
    }

    /// Registers the run reporter the shell's recent-runs history consumes.
    pub fn on_run(mut self, reporter: RunReporter) -> Self {
        self.on_run = Some(reporter);
        self
    }

    /// Rebuilds the source and target pickers from the selected category's
    /// core catalog.
    fn rebuild_unit_selects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (from_select, to_select, from_symbols, to_symbols) = build_unit_selects(self.category, window, cx);
        self._select_subscriptions = vec![
            cx.subscribe(&from_select, Self::on_select_confirm),
            cx.subscribe(&to_select, Self::on_select_confirm),
        ];
        self.from_select = from_select;
        self.to_select = to_select;
        self.from_symbols = from_symbols;
        self.to_symbols = to_symbols;
    }

    /// Switches the converter category; a result belongs to the category that
    /// produced it, so switching clears it.
    fn on_category_click(&mut self, index: &usize, window: &mut Window, cx: &mut Context<Self>) {
        let category = CATEGORIES.get(*index).copied().unwrap_or(UnitCategory::Storage);
        if category == self.category {
            return;
        }
        self.category = category;
        self.rebuild_unit_selects(window, cx);
        self.result = SharedString::default();
        self.error = None;
        cx.notify();
    }

    fn on_select_confirm(
        &mut self,
        _: UnitSelect,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            // A result belongs to the units that produced it.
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

    /// The selected row of a picker, falling back to the first entry.
    fn selected_row(&self, cx: &App, select: &UnitSelect) -> usize {
        select.read(cx).selected_index(cx).map_or(0, |path| path.row)
    }

    /// The selected source unit; `None` is the core's auto mode, where the
    /// unit is read from the value.
    fn source_unit(&self, cx: &App) -> Option<String> {
        let row = self.selected_row(cx, &self.from_select);
        row.checked_sub(1)
            .and_then(|index| self.from_symbols.get(index))
            .map(|symbol| symbol.to_string())
    }

    /// The selected target unit. The category catalogs are never empty (core
    /// tests pin that); an empty pick falls through to the core's
    /// missing-target error instead of silently converting to another unit.
    fn target_unit(&self, cx: &App) -> String {
        let row = self.selected_row(cx, &self.to_select);
        self.to_symbols
            .get(row)
            .map_or_else(String::new, |symbol| symbol.to_string())
    }

    /// Live precision validation: empty means the core default, a whole
    /// number must be within the core range. The core still validates it.
    fn precision_validation(&self, cx: &App) -> Option<SharedString> {
        let text = self.precision.read(cx).value().trim().to_string();
        if text.is_empty() {
            return None;
        }
        match text.parse::<u8>() {
            Ok(digits) if digits <= MAX_PRECISION => None,
            _ => Some(
                rust_i18n::t!("app.converters.unit.validation_precision")
                    .into_owned()
                    .into(),
            ),
        }
    }

    /// The field that owns a core error. Unknown units are attributed by
    /// comparing the reported symbol with the two picks; a glued unit in the
    /// value matches neither.
    fn field_for(&self, error: &UnitError, cx: &App) -> ErrorField {
        match error {
            UnitError::InvalidNumber(_) | UnitError::ConversionOverflow(_) => ErrorField::Value,
            UnitError::MissingSourceUnit(_) | UnitError::AmbiguousValue(_) => ErrorField::From,
            UnitError::MissingTargetUnit(_) => ErrorField::To,
            UnitError::InvalidPrecision(_) => ErrorField::Precision,
            UnitError::InvalidAnchor(_) => ErrorField::Anchor,
            UnitError::UnknownUnit { unit, .. } => {
                if self.target_unit(cx) == *unit {
                    ErrorField::To
                } else if self.source_unit(cx).as_deref() == Some(unit.as_str()) {
                    ErrorField::From
                } else {
                    ErrorField::Value
                }
            }
        }
    }

    /// Runs the converter with the current form state.
    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let value = self.value.read(cx).value().trim().to_string();
        if value.is_empty() {
            return;
        }
        let precision_text = self.precision.read(cx).value().trim().to_string();
        let precision = if precision_text.is_empty() {
            None
        } else {
            match precision_text.parse::<u8>() {
                Ok(digits) if digits <= MAX_PRECISION => Some(digits),
                // The run button is disabled while the field is invalid;
                // guard programmatic activation too.
                _ => return,
            }
        };
        let anchor = if self.category == UnitCategory::Time {
            let text = self.anchor.read(cx).value().trim().to_string();
            (!text.is_empty()).then_some(text)
        } else {
            None
        };
        let options = UnitOptions {
            value,
            from: self.source_unit(cx),
            to: self.target_unit(cx),
            precision,
            anchor,
        };
        let kind = match self.category {
            UnitCategory::Storage => UnitKind::Storage(options),
            UnitCategory::DataRate => UnitKind::DataRate(options),
            UnitCategory::Length => UnitKind::Length(options),
            UnitCategory::Time => UnitKind::Time(options),
            UnitCategory::Mass => UnitKind::Mass(options),
        };

        match convert_unit(kind) {
            Ok(value) => {
                report_run(&self.on_run, "unit", &summarize(&value), cx);
                self.result = value.into();
                self.error = None;
            }
            Err(error) => {
                let field = self.field_for(&error, cx);
                self.result = SharedString::default();
                self.error = Some((field, error_message(&error)));
            }
        }
        cx.notify();
    }

    /// The decision area: the primary action for the page.
    fn render_actions(&self, disabled: bool, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new((ElementId::from("unit"), "run"))
            .primary()
            .label(rust_i18n::t!("app.common.convert"))
            .disabled(disabled)
            .w_full()
            .on_click(cx.listener(Self::run))
    }

    /// The category bar: one tab per `UnitKind` variant.
    fn render_category_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs: Vec<Tab> = CATEGORY_KEYS
            .iter()
            .map(|key| Tab::new().label(rust_i18n::t!(*key)))
            .collect();
        h_flex().w_full().justify_center().child(
            div().id("unit-category-bar").test_support().child(
                TabBar::new("unit-category")
                    .segmented()
                    .selected_index(category_index(self.category))
                    .children(tabs)
                    .on_click(cx.listener(Self::on_category_click))
                    .border_1()
                    .border_color(cx.theme().border),
            ),
        )
    }

    fn render_value_field(&self, validation: Option<SharedString>) -> ToolField {
        let field = ToolField::new(
            "unit-value",
            rust_i18n::t!("app.converters.unit.value_label"),
            Input::new(&self.value)
                .id("unit-value-input")
                .aria_label(rust_i18n::t!("app.converters.unit.value_label")),
        )
        .help(rust_i18n::t!("app.converters.unit.value_help"));
        match validation {
            Some(message) => field.validation(message),
            None => field,
        }
    }

    fn render_from_field(&self, validation: Option<SharedString>) -> ToolField {
        let field = ToolField::new(
            "unit-from",
            rust_i18n::t!("app.converters.unit.from_label"),
            Select::new(&self.from_select)
                .id("unit-from-select")
                .accessibility_label(rust_i18n::t!("app.converters.unit.from_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.converters.unit.from_help"));
        match validation {
            Some(message) => field.validation(message),
            None => field,
        }
    }

    fn render_to_field(&self, validation: Option<SharedString>) -> ToolField {
        let field = ToolField::new(
            "unit-to",
            rust_i18n::t!("app.converters.unit.to_label"),
            Select::new(&self.to_select)
                .id("unit-to-select")
                .accessibility_label(rust_i18n::t!("app.converters.unit.to_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.converters.unit.to_help"));
        match validation {
            Some(message) => field.validation(message),
            None => field,
        }
    }

    fn render_precision_field(&self, validation: Option<SharedString>) -> ToolField {
        let field = ToolField::new(
            "unit-precision",
            rust_i18n::t!("app.converters.unit.precision_label"),
            Input::new(&self.precision)
                .id("unit-precision-input")
                .aria_label(rust_i18n::t!("app.converters.unit.precision_label")),
        )
        .help(rust_i18n::t!("app.converters.unit.precision_help"));
        match validation {
            Some(message) => field.validation(message),
            None => field,
        }
    }

    fn render_anchor_field(&self, validation: Option<SharedString>) -> ToolField {
        let field = ToolField::new(
            "unit-anchor",
            rust_i18n::t!("app.converters.unit.anchor_label"),
            Input::new(&self.anchor)
                .id("unit-anchor-input")
                .aria_label(rust_i18n::t!("app.converters.unit.anchor_label")),
        )
        .help(rust_i18n::t!("app.converters.unit.anchor_help"));
        match validation {
            Some(message) => field.validation(message),
            None => field,
        }
    }
}

/// Builds the source and target pickers from the core catalog. The source
/// list starts with the auto entry, which maps to `from: None`.
fn build_unit_selects(
    category: UnitCategory,
    window: &mut Window,
    cx: &mut Context<UnitView>,
) -> (UnitSelect, UnitSelect, Vec<SharedString>, Vec<SharedString>) {
    let auto: SharedString = rust_i18n::t!("app.converters.unit.from_auto").into_owned().into();
    let mut from_items = vec![auto];
    let mut to_items = Vec::new();
    let mut from_symbols = Vec::new();
    let mut to_symbols = Vec::new();
    for unit in unit_list(category) {
        let label: SharedString = format!("{} — {}", unit.symbol, unit.description).into();
        from_items.push(label.clone());
        to_items.push(label);
        from_symbols.push(SharedString::from(unit.symbol));
        to_symbols.push(SharedString::from(unit.symbol));
    }
    let from_select = cx.new(|cx| {
        SelectState::new(SearchableVec::new(from_items), Some(gpui_kit::component::IndexPath::new(0)), window, cx)
    });
    let to_select = cx.new(|cx| {
        SelectState::new(SearchableVec::new(to_items), Some(gpui_kit::component::IndexPath::new(0)), window, cx)
    });
    (from_select, to_select, from_symbols, to_symbols)
}

/// The category-bar index for a core category.
fn category_index(category: UnitCategory) -> usize {
    CATEGORIES
        .iter()
        .position(|candidate| *candidate == category)
        .unwrap_or(0)
}

/// Maps a core unit error onto the page's validation copy.
///
/// Details (including unknown-unit suggestions) come from the core display
/// string, sentence-cased like the generators and timestamp pages.
fn error_message(error: &UnitError) -> SharedString {
    sentence_case(error.to_string()).into()
}

impl Render for UnitView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("unit")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.converters.unit.title").into_owned());
        let empty_value = self.value.read(cx).value().trim().is_empty();
        let precision_validation = self.precision_validation(cx);
        let error_for = |field: ErrorField| {
            self.error
                .as_ref()
                .filter(|(owner, _)| *owner == field)
                .map(|(_, message)| message.clone())
        };
        let precision_invalid = precision_validation.is_some() || error_for(ErrorField::Precision).is_some();

        let form = v_flex()
            .gap_4()
            .child(self.render_category_bar(cx))
            .child(self.render_value_field(error_for(ErrorField::Value)))
            .child(self.render_from_field(error_for(ErrorField::From)))
            .child(self.render_to_field(error_for(ErrorField::To)))
            .child(self.render_precision_field(precision_validation.or_else(|| error_for(ErrorField::Precision))))
            .when(self.category == UnitCategory::Time, |this| {
                this.child(self.render_anchor_field(error_for(ErrorField::Anchor)))
            })
            .child(self.render_actions(empty_value || precision_invalid, cx));

        ToolPage::new(title, form, OutputPanel::new("unit-output").content(self.result.clone())).form_id("unit-form")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::IndexPath;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Role, TestAppContext, VisualTestContext};

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| crate::shell::bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    fn select_row(
        view: &Entity<UnitView>,
        select_for: fn(&UnitView) -> UnitSelect,
        row: usize,
        window: &mut Window,
        cx: &mut App,
    ) {
        let select = select_for(view.read(cx));
        select.update(cx, |state, cx| {
            state.set_selected_index(Some(IndexPath::new(row)), window, cx);
        });
    }

    #[gpui_kit::test]
    fn converts_storage_and_time_through_the_page(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UnitView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("unit-value").is_some());
            assert!(window.try_find("unit-from").is_some());
            assert!(window.try_find("unit-to").is_some());
            assert!(window.try_find("unit-precision").is_some());
            // The anchor is a time-category field only.
            assert!(window.try_find("unit-anchor").is_none());

            // The run button is named by its visible label.
            let run = window
                .try_find((ElementId::from("unit"), "run"))
                .expect("run button is rendered");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.convert").as_ref()));

            // The value input is named by the visible field label.
            let value = window
                .try_find("unit-value-input")
                .expect("the value input is rendered");
            assert_eq!(value.role(), Some(Role::TextInput));
            assert_eq!(value.label(), Some(rust_i18n::t!("app.converters.unit.value_label").as_ref()));

            // Both unit pickers are named by their visible field labels.
            let from = window.try_find("unit-from-select").expect("the source picker renders");
            assert_eq!(from.label(), Some(rust_i18n::t!("app.converters.unit.from_label").as_ref()));
            let to = window.try_find("unit-to-select").expect("the target picker renders");
            assert_eq!(to.label(), Some(rust_i18n::t!("app.converters.unit.to_label").as_ref()));

            let input = view.read(cx).value.clone();
            input.update(cx, |state, cx| state.set_value("1", window, cx));
            // Storage: gB (row 13, after the auto entry) -> miB (row 27).
            select_row(&view, |view| view.from_select.clone(), 13, window, cx);
            select_row(&view, |view| view.to_select.clone(), 27, window, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("unit"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "953.67431640625");
            let content = window
                .try_find((ElementId::from("unit-output"), "content"))
                .expect("output content is rendered");
            assert_eq!(content.role(), Some(Role::Status));
            assert_eq!(content.label(), Some(view.read(cx).result.as_ref()));
        });
    }

    #[gpui_kit::test]
    fn category_switch_rebuilds_units_and_reveals_the_anchor(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UnitView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).value.clone();
            input.update(cx, |state, cx| state.set_value("90", window, cx));
            // The time tab (index 3) swaps both unit lists and reveals the
            // calendar anchor.
            window.within("unit-category").click(3usize, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).category, UnitCategory::Time);
            assert!(window.try_find("unit-anchor").is_some());
            // Time: min (row 5) -> h (row 5).
            select_row(&view, |view| view.from_select.clone(), 5, window, cx);
            select_row(&view, |view| view.to_select.clone(), 5, window, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("unit"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "1.5");
        });
    }

    #[gpui_kit::test]
    fn invalid_precision_blocks_run_until_fixed(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UnitView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            // Mass tab (index 4): lb -> kg, where the ratio is terminating.
            window.within("unit-category").click(4usize, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).value.clone();
            input.update(cx, |state, cx| state.set_value("1", window, cx));
            let precision = view.read(cx).precision.clone();
            precision.update(cx, |state, cx| state.set_value("19", window, cx));
            select_row(&view, |view| view.from_select.clone(), 7, window, cx);
            select_row(&view, |view| view.to_select.clone(), 3, window, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let alert = window
                .try_find((ElementId::from("unit-precision"), "alert-icon"))
                .expect("the precision validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(rust_i18n::t!("app.converters.unit.validation_precision").as_ref()));

            // The invalid form's run is inert: no result appears.
            window.click((ElementId::from("unit"), "run"), cx);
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
                    .try_find((ElementId::from("unit-precision"), "alert-icon"))
                    .is_none()
            );
            window.click((ElementId::from("unit"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            // 1 lb = 0.45359237 kg, truncated to three fractional digits.
            assert_eq!(view.read(cx).result.as_ref(), "0.453");
        });
    }

    #[gpui_kit::test]
    fn value_and_source_errors_land_on_their_fields(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(UnitView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            // Length tab (index 2).
            window.within("unit-category").click(2usize, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).value.clone();
            input.update(cx, |state, cx| state.set_value("5furlong", window, cx));
            // Target: m (row 5).
            select_row(&view, |view| view.to_select.clone(), 5, window, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("unit"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let error = view.read(cx).error.clone().expect("the run records an error");
            assert_eq!(error.0, ErrorField::Value);
            assert!(error.1.to_lowercase().contains("invalid number"), "detail kept: {}", error.1);
            let alert = window
                .try_find((ElementId::from("unit-value"), "alert-icon"))
                .expect("the value validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(error.1.as_ref()));
            assert!(window.try_find((ElementId::from("unit-output"), "content")).is_none());

            // A value that already carries a unit belongs to the source pick.
            let input = view.read(cx).value.clone();
            input.update(cx, |state, cx| state.set_value("5km", window, cx));
            // Source: km (row 9, after the auto entry).
            select_row(&view, |view| view.from_select.clone(), 9, window, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("unit"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let error = view.read(cx).error.clone().expect("the run records an error");
            assert_eq!(error.0, ErrorField::From);
            assert!(error.1.contains("already includes a unit"), "detail kept: {}", error.1);
            let alert = window
                .try_find((ElementId::from("unit-from"), "alert-icon"))
                .expect("the source validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(error.1.as_ref()));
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
                |window, cx| cx.new(|cx| UnitView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        // One unbreakable token far wider than the pane: the shared panel
        // clips it and keeps its own bounds inside the window.
        let long = "953.67431640625".repeat(50);
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.result = long.into();
                cx.notify();
            });
        });

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let panel = window.try_find("unit-output").expect("output panel renders").bounds();
            let content = window
                .try_find((ElementId::from("unit-output"), "content"))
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
