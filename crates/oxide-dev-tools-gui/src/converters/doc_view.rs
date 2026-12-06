//! `doc_view` — the `doc` tool page (README Phase 7.8): convert JSON, YAML,
//! and XML documents. Pattern A: the form (source and target formats, input,
//! root element, pretty-print) on the left, the result pane on the right.
//!
//! The page calls the core `convert_doc` entry point directly. The target
//! picker offers only the two formats other than the source, so every pick
//! maps to one of the six `DocKind` variants and an impossible pair cannot be
//! selected. Parse errors land on the input; an invalid XML element name lands
//! on the root-element field when it names the root being produced, otherwise
//! on the input that carries the key. `pretty` defaults to on: the GUI is the
//! reading surface, while the core default stays compact for scripts.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, IndexPath, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
};
use oxide_dev_tools_core::{DEFAULT_ROOT_NAME, DocError, DocKind, DocOptions, convert_doc};

use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run, sentence_case};
use crate::shared::{OutputPanel, ToolField, ToolPage};

/// The source and target pickers share one concrete select type.
type DocSelect = Entity<SelectState<SearchableVec<SharedString>>>;

/// The three document formats, in the core's conversion order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DocFormat {
    Json,
    Yaml,
    Xml,
}

impl DocFormat {
    const ALL: [Self; 3] = [Self::Json, Self::Yaml, Self::Xml];

    fn label_key(self) -> &'static str {
        match self {
            Self::Json => "app.converters.doc.format_json",
            Self::Yaml => "app.converters.doc.format_yaml",
            Self::Xml => "app.converters.doc.format_xml",
        }
    }

    fn label(self) -> SharedString {
        rust_i18n::t!(self.label_key()).into_owned().into()
    }

    /// The two formats a document can be converted into from this one.
    fn others(self) -> [Self; 2] {
        match self {
            Self::Json => [Self::Yaml, Self::Xml],
            Self::Yaml => [Self::Json, Self::Xml],
            Self::Xml => [Self::Json, Self::Yaml],
        }
    }
}

/// The field that owns a validation message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ErrorField {
    Input,
    RootName,
}

/// The `doc` tool page.
pub struct DocView {
    source_select: DocSelect,
    target_select: DocSelect,
    target_formats: Vec<DocFormat>,
    /// The source format the target picker was last built for.
    source: DocFormat,
    input: Entity<TextareaState>,
    root_name: Entity<InputState>,
    pretty: bool,
    result: SharedString,
    error: Option<(ErrorField, SharedString)>,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl DocView {
    /// Creates the page with the core defaults (JSON source, YAML target, no
    /// root name) and pretty-printing on for the reading surface.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let source_items: Vec<SharedString> = DocFormat::ALL.iter().map(|format| format.label()).collect();
        let source_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(source_items), Some(IndexPath::new(0)), window, cx));

        let source = DocFormat::Json;
        let target_formats = source.others().to_vec();
        let target_items: Vec<SharedString> = target_formats.iter().map(|format| format.label()).collect();
        let target_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(target_items), Some(IndexPath::new(0)), window, cx));

        let input = cx.new(|cx| TextareaState::new(window, cx));
        let root_name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(rust_i18n::t!("app.converters.doc.root_name_placeholder"))
        });

        let subscriptions = vec![
            cx.subscribe_in(&source_select, window, Self::on_source_confirm),
            cx.subscribe(&target_select, Self::on_target_confirm),
            cx.subscribe(&input, Self::on_input_change),
            cx.subscribe(&root_name, Self::on_option_input_change),
            // Resizes re-run the render so the panes switch between the
            // side-by-side and stacked layouts.
            cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
        ];

        Self {
            source_select,
            target_select,
            target_formats,
            source,
            input,
            root_name,
            pretty: true,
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

    /// Rebuilds the target picker when the source changes; a result belongs to
    /// the formats that produced it, so the change clears it.
    fn on_source_confirm(
        &mut self,
        _: &DocSelect,
        event: &SelectEvent<SearchableVec<SharedString>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, SelectEvent::Confirm(_)) {
            return;
        }
        let source = self.selected_source(cx);
        if source == self.source {
            return;
        }
        self.source = source;
        self.sync_target_formats(window, cx);
        self.result = SharedString::default();
        self.error = None;
        cx.notify();
    }

    fn on_target_confirm(
        &mut self,
        _: DocSelect,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SelectEvent::Confirm(_)) {
            // A result belongs to the formats that produced it.
            self.result = SharedString::default();
            self.error = None;
            cx.notify();
        }
    }

    /// Keeps the run button's disabled state in step with the input; an error
    /// describes the previous run's text, so editing it clears the error.
    fn on_input_change(&mut self, _: Entity<TextareaState>, event: &InputEvent, cx: &mut Context<Self>) {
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

    /// The selected source format, falling back to the first entry.
    fn selected_source(&self, cx: &App) -> DocFormat {
        let row = self
            .source_select
            .read(cx)
            .selected_index(cx)
            .map_or(0, |path| path.row);
        DocFormat::ALL.get(row).copied().unwrap_or(DocFormat::Json)
    }

    /// The selected target format, read through the current target list.
    fn selected_target(&self, cx: &App) -> Option<DocFormat> {
        let row = self
            .target_select
            .read(cx)
            .selected_index(cx)
            .map_or(0, |path| path.row);
        self.target_formats.get(row).copied()
    }

    /// Replaces the target list with the other two formats, keeping the
    /// previous target when it is still valid.
    fn sync_target_formats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.selected_target(cx);
        let formats = self.source.others();
        let row = previous
            .and_then(|target| formats.iter().position(|candidate| *candidate == target))
            .unwrap_or(0);
        let items: Vec<SharedString> = formats.iter().map(|format| format.label()).collect();
        self.target_select.update(cx, |state, cx| {
            state.set_items(SearchableVec::new(items), window, cx);
            state.set_selected_index(Some(IndexPath::new(row)), window, cx);
        });
        self.target_formats = formats.to_vec();
    }

    /// The field that owns a core conversion error. An invalid XML name is the
    /// root element when it matches the name being produced, otherwise a
    /// document key.
    fn error_field(&self, error: &DocError, cx: &App) -> ErrorField {
        match error {
            DocError::InvalidXmlName(name) => {
                let root_name = self.root_name.read(cx).value().trim().to_string();
                let root_name = if root_name.is_empty() {
                    DEFAULT_ROOT_NAME
                } else {
                    root_name.as_str()
                };
                if name == root_name {
                    ErrorField::RootName
                } else {
                    ErrorField::Input
                }
            }
            _ => ErrorField::Input,
        }
    }

    /// Runs the converter with the current form state.
    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        if input.trim().is_empty() {
            return;
        }
        let root_name = self.root_name.read(cx).value().trim().to_string();
        let options = DocOptions {
            input,
            root_name: (!root_name.is_empty()).then_some(root_name),
            pretty: self.pretty,
        };
        let source = self.selected_source(cx);
        let Some(target) = self.selected_target(cx) else {
            return;
        };
        let Some(kind) = doc_kind(source, target, options) else {
            return;
        };

        match convert_doc(kind) {
            Ok(value) => {
                report_run(&self.on_run, "doc", &format!("{} → {}", source.label(), target.label()), cx);
                self.result = value.into();
                self.error = None;
            }
            Err(error) => {
                let field = self.error_field(&error, cx);
                self.result = SharedString::default();
                self.error = Some((field, error_message(&error)));
            }
        }
        cx.notify();
    }

    /// The decision area: the primary action for the page.
    fn render_actions(&self, disabled: bool, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new((ElementId::from("doc"), "run"))
            .primary()
            .label(rust_i18n::t!("app.common.convert"))
            .disabled(disabled)
            .w_full()
            .on_click(cx.listener(Self::run))
    }
}

/// Maps a source/target pair onto the core conversion kind. The target picker
/// never offers the source, so same-format pairs are unreachable.
fn doc_kind(source: DocFormat, target: DocFormat, options: DocOptions) -> Option<DocKind> {
    use DocFormat::{Json, Xml, Yaml};
    Some(match (source, target) {
        (Json, Yaml) => DocKind::Json2Yaml(options),
        (Yaml, Json) => DocKind::Yaml2Json(options),
        (Json, Xml) => DocKind::Json2Xml(options),
        (Xml, Json) => DocKind::Xml2Json(options),
        (Yaml, Xml) => DocKind::Yaml2Xml(options),
        (Xml, Yaml) => DocKind::Xml2Yaml(options),
        _ => return None,
    })
}

/// Maps a core document error onto the page's validation copy.
///
/// Details come from the core display string (sentence-cased, matching the
/// generators and timestamp pages).
fn error_message(error: &DocError) -> SharedString {
    sentence_case(error.to_string()).into()
}

impl Render for DocView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("doc")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.converters.doc.title").into_owned());
        let empty_input = self.input.read(cx).value().trim().is_empty();
        let source = self.selected_source(cx);
        let error_for = |field: ErrorField| {
            self.error
                .as_ref()
                .filter(|(owner, _)| *owner == field)
                .map(|(_, message)| message.clone())
        };

        let source_field = ToolField::new(
            "doc-source",
            rust_i18n::t!("app.converters.doc.source_label"),
            Select::new(&self.source_select)
                .id("doc-source-select")
                .accessibility_label(rust_i18n::t!("app.converters.doc.source_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.converters.doc.source_help"));

        let target_field = ToolField::new(
            "doc-target",
            rust_i18n::t!("app.converters.doc.target_label"),
            Select::new(&self.target_select)
                .id("doc-target-select")
                .accessibility_label(rust_i18n::t!("app.converters.doc.target_label"))
                .w_full(),
        )
        .help(rust_i18n::t!("app.converters.doc.target_help"));

        let input_help = match source {
            DocFormat::Json => rust_i18n::t!("app.converters.doc.input_help_json"),
            DocFormat::Yaml => rust_i18n::t!("app.converters.doc.input_help_yaml"),
            DocFormat::Xml => rust_i18n::t!("app.converters.doc.input_help_xml"),
        };
        let input_field = ToolField::new(
            "doc-input",
            rust_i18n::t!("app.converters.doc.input_label"),
            Textarea::new(&self.input).aria_label(rust_i18n::t!("app.converters.doc.input_label")),
        )
        .help(input_help);
        let input_field = match error_for(ErrorField::Input) {
            Some(message) => input_field.validation(message),
            None => input_field,
        };

        let root_name_field = ToolField::new(
            "doc-root-name",
            rust_i18n::t!("app.converters.doc.root_name_label"),
            Input::new(&self.root_name)
                .id("doc-root-name-input")
                .aria_label(rust_i18n::t!("app.converters.doc.root_name_label")),
        )
        .help(rust_i18n::t!("app.converters.doc.root_name_help"));
        let root_name_field = match error_for(ErrorField::RootName) {
            Some(message) => root_name_field.validation(message),
            None => root_name_field,
        };

        let pretty_field = ToolField::new(
            "doc-pretty",
            rust_i18n::t!("app.converters.doc.output_label"),
            Checkbox::new("doc-pretty-checkbox")
                .checked(self.pretty)
                .label(rust_i18n::t!("app.converters.doc.pretty_label").into_owned())
                .on_change(cx.listener(|this, checked, _, cx| {
                    this.pretty = *checked;
                    // The output belongs to the options that produced it.
                    this.result = SharedString::default();
                    this.error = None;
                    cx.notify();
                })),
        )
        .help(rust_i18n::t!("app.converters.doc.pretty_help"));

        let form = v_flex()
            .gap_4()
            .child(source_field)
            .child(target_field)
            .child(input_field)
            .child(root_name_field)
            .child(pretty_field)
            .child(self.render_actions(empty_input, cx));

        ToolPage::new(title, form, OutputPanel::new("doc-output").content(self.result.clone())).form_id("doc-form")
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

    fn select_row(
        view: &Entity<DocView>,
        select_for: fn(&DocView) -> DocSelect,
        row: usize,
        window: &mut Window,
        cx: &mut App,
    ) {
        let select = select_for(view.read(cx));
        select.update(cx, |state, cx| {
            state.set_selected_index(Some(IndexPath::new(row)), window, cx);
        });
    }

    /// Selects a source row and fires the confirmation the dropdown emits.
    /// `set_selected_index` alone does not emit `SelectEvent::Confirm`.
    fn confirm_source(view: &Entity<DocView>, row: usize, window: &mut Window, cx: &mut App) {
        select_row(view, |view| view.source_select.clone(), row, window, cx);
        let source_select = view.read(cx).source_select.clone();
        view.update(cx, |view, cx| {
            view.on_source_confirm(&source_select, &SelectEvent::Confirm(None), window, cx);
        });
    }

    #[gpui_kit::test]
    fn converts_documents_and_keeps_the_target_filtered(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(DocView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("doc-source").is_some());
            assert!(window.try_find("doc-target").is_some());
            assert!(window.try_find("doc-input").is_some());
            assert!(window.try_find("doc-root-name").is_some());
            assert!(window.try_find("doc-pretty").is_some());

            let run = window
                .try_find((ElementId::from("doc"), "run"))
                .expect("run button is rendered");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.common.convert").as_ref()));

            let source = window.try_find("doc-source-select").expect("the source picker renders");
            assert_eq!(source.label(), Some(rust_i18n::t!("app.converters.doc.source_label").as_ref()));
            let target = window.try_find("doc-target-select").expect("the target picker renders");
            assert_eq!(target.label(), Some(rust_i18n::t!("app.converters.doc.target_label").as_ref()));

            let input = view.read(cx).input.clone();
            let textarea = window
                .try_find(("input", input.entity_id()))
                .expect("the input textarea is rendered");
            assert_eq!(textarea.role(), Some(Role::MultilineTextInput));
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.converters.doc.input_label").as_ref()));

            // JSON is the default source; the target offers only the other two.
            assert_eq!(view.read(cx).target_formats, vec![DocFormat::Yaml, DocFormat::Xml]);

            // Empty input disables Convert: activation is inert and records nothing.
            window.click((ElementId::from("doc"), "run"), cx);

            input.update(cx, |state, cx| state.set_value(r#"{"a":1}"#, window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "");
            assert!(view.read(cx).error.is_none());
            window.click((ElementId::from("doc"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "a: 1\n");
            let content = window
                .try_find((ElementId::from("doc-output"), "content"))
                .expect("output content is rendered");
            assert_eq!(content.role(), Some(Role::Status));
            assert_eq!(content.label(), Some(view.read(cx).result.as_ref()));

            // Switching to XML keeps YAML (still a valid target) and rebuilds
            // the picker around the other two formats.
            confirm_source(&view, 2, window, cx);
            assert_eq!(view.read(cx).target_formats, vec![DocFormat::Json, DocFormat::Yaml]);
            assert_eq!(view.read(cx).selected_target(cx), Some(DocFormat::Yaml));

            select_row(&view, |view| view.target_select.clone(), 0, window, cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("<root><a>1</a></root>", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("doc"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            // Pretty JSON is the GUI default.
            assert_eq!(view.read(cx).result.as_ref(), "{\n  \"root\": {\n    \"a\": \"1\"\n  }\n}");
        });
    }

    #[gpui_kit::test]
    fn pretty_print_toggles_json_output_and_clears_the_stale_result(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(DocView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            confirm_source(&view, 2, window, cx);
            // XML source: the picker now offers JSON and YAML; pick JSON.
            select_row(&view, |view| view.target_select.clone(), 0, window, cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("<root><a>1</a></root>", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("doc"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), "{\n  \"root\": {\n    \"a\": \"1\"\n  }\n}");
            assert_eq!(
                window
                    .try_find("doc-pretty-checkbox")
                    .expect("the pretty checkbox renders")
                    .checked(),
                Some(true)
            );

            // The toggle belongs to the next run, so the old result is cleared.
            window.click("doc-pretty-checkbox", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).pretty);
            assert_eq!(view.read(cx).result.as_ref(), "");
            assert_eq!(
                window
                    .try_find("doc-pretty-checkbox")
                    .expect("the pretty checkbox renders")
                    .checked(),
                Some(false)
            );
            window.click((ElementId::from("doc"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).result.as_ref(), r#"{"root":{"a":"1"}}"#);
        });
    }

    #[gpui_kit::test]
    fn invalid_documents_and_root_names_land_on_their_fields(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(DocView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("{broken", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("doc"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let error = view.read(cx).error.clone().expect("the run records an error");
            assert_eq!(error.0, ErrorField::Input);
            assert!(error.1.to_lowercase().contains("invalid json"), "detail kept: {}", error.1);
            let alert = window
                .try_find((ElementId::from("doc-input"), "alert-icon"))
                .expect("the input validation renders");
            assert_eq!(alert.role(), Some(Role::Alert));
            assert_eq!(alert.label(), Some(error.1.as_ref()));
            assert!(window.try_find((ElementId::from("doc-output"), "content")).is_none());

            // Editing the document clears an error about the previous text.
            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input_change(input, &InputEvent::Change, cx));
            assert!(view.read(cx).error.is_none());

            // An invalid root element belongs to the root-name field.
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value(r#"{"a":1}"#, window, cx));
            let root_name = view.read(cx).root_name.clone();
            root_name.update(cx, |state, cx| state.set_value("1 root", window, cx));
            select_row(&view, |view| view.target_select.clone(), 1, window, cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("doc"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let error = view.read(cx).error.clone().expect("the run records an error");
            assert_eq!(error.0, ErrorField::RootName);
            assert!(error.1.contains("not a valid XML element name"), "detail kept: {}", error.1);
            let alert = window
                .try_find((ElementId::from("doc-root-name"), "alert-icon"))
                .expect("the root-name validation renders");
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
                |window, cx| cx.new(|cx| DocView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        // One unbreakable token far wider than the pane: the shared panel
        // clips it and keeps its own bounds inside the window.
        let long = "x".repeat(4000);
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.result = long.into();
                cx.notify();
            });
        });

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let panel = window.try_find("doc-output").expect("output panel renders").bounds();
            let content = window
                .try_find((ElementId::from("doc-output"), "content"))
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
