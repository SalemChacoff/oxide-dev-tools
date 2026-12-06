//! `scan_view` — the `scan` tool page (README Phase 7.7): find whitespace,
//! hidden, and non-ASCII characters in plain text. Pattern A: the input and
//! group filters on the left, the findings report on the right.
//!
//! The page calls the core `scan_characters` entry point directly. The three
//! checkboxes mirror the core selection flags, but default to the effective
//! core default (whitespace and hidden) instead of `TextScanOptions::default()`
//! (all false), whose meaning is "use the default groups" rather than "select
//! nothing". With every box unchecked the page shows inline validation and
//! disables the run action, so the controls always describe what is scanned.
//!
//! Findings are position-specific, so editing the input or a filter clears the
//! previous report. Group totals in the summary always cover the whole input;
//! the filters only choose which findings are listed. Whitespace-only input
//! is scannable — the run gate checks for an empty string, not trimmed
//! content.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window,
};
use oxide_dev_tools_core::{
    CharClass, CharacterFinding, TextScanOptions, TextScanReport, character_label, scan_characters,
};

use crate::shared::registry::registry;
use crate::shared::run_seam::{RunReporter, report_run};
use crate::shared::{OutputPanel, ToolField, ToolPage};

/// The `scan` tool page.
pub struct ScanView {
    input: Entity<TextareaState>,
    include_whitespace: bool,
    include_hidden: bool,
    include_non_ascii: bool,
    report: Option<TextScanReport>,
    result: SharedString,
    on_run: Option<RunReporter>,
    _subscriptions: Vec<Subscription>,
}

impl ScanView {
    /// Creates the page with the effective core default: whitespace and hidden
    /// groups selected, non-ASCII off.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx));

        let subscriptions = vec![
            cx.subscribe(&input, Self::on_input_change),
            // Resizes re-run the render so the panes switch between the
            // side-by-side and stacked layouts.
            cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
        ];

        Self {
            input,
            include_whitespace: true,
            include_hidden: true,
            include_non_ascii: false,
            report: None,
            result: SharedString::default(),
            on_run: None,
            _subscriptions: subscriptions,
        }
    }

    /// Registers the run reporter the shell's recent-runs history consumes.
    pub fn on_run(mut self, reporter: RunReporter) -> Self {
        self.on_run = Some(reporter);
        self
    }

    /// Findings describe the text that produced them, so a text edit
    /// invalidates the previous report. Focus and blur events are not edits.
    fn on_input_change(&mut self, _: Entity<TextareaState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.clear_result(cx);
        }
    }

    /// Drops the report and its painted text; the run button's disabled state
    /// is derived from the form, so the owner must repaint.
    fn clear_result(&mut self, cx: &mut Context<Self>) {
        self.report = None;
        self.result = SharedString::default();
        cx.notify();
    }

    /// Whether at least one character group is selected.
    fn any_group(&self) -> bool {
        self.include_whitespace || self.include_hidden || self.include_non_ascii
    }

    /// Runs the scanner with the current form state.
    fn run(&mut self, _event: &gpui_kit::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).value().to_string();
        if input.is_empty() || !self.any_group() {
            return;
        }

        let report = scan_characters(TextScanOptions {
            input,
            include_whitespace: self.include_whitespace,
            include_hidden: self.include_hidden,
            include_non_ascii: self.include_non_ascii,
        });
        let result = report_text(&report);
        let summary =
            rust_i18n::t!("app.text.scan.run_summary", findings = report.findings.len().to_string()).into_owned();
        report_run(&self.on_run, "scan", &summary, cx);
        self.result = result.into();
        self.report = Some(report);
        cx.notify();
    }

    /// The decision area: the primary action for the page.
    fn render_actions(&self, invalid: bool, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new((ElementId::from("scan"), "run"))
            .primary()
            .label(rust_i18n::t!("app.text.scan.scan"))
            .disabled(invalid)
            .w_full()
            .on_click(cx.listener(Self::run))
    }

    /// The filter group, one checkbox per core selection flag.
    fn render_filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_2()
            .child(
                Checkbox::new("scan-include-whitespace")
                    .checked(self.include_whitespace)
                    .label(rust_i18n::t!("app.text.scan.include_whitespace").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.include_whitespace = *checked;
                        this.clear_result(cx);
                    })),
            )
            .child(
                Checkbox::new("scan-include-hidden")
                    .checked(self.include_hidden)
                    .label(rust_i18n::t!("app.text.scan.include_hidden").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.include_hidden = *checked;
                        this.clear_result(cx);
                    })),
            )
            .child(
                Checkbox::new("scan-include-non-ascii")
                    .checked(self.include_non_ascii)
                    .label(rust_i18n::t!("app.text.scan.include_non_ascii").into_owned())
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.include_non_ascii = *checked;
                        this.clear_result(cx);
                    })),
            )
    }
}

/// Formats the report as the summary block and findings lines the output
/// panel paints.
fn report_text(report: &TextScanReport) -> String {
    let characters = rust_i18n::t!(
        "app.text.scan.characters_value",
        total = report.total_characters.to_string(),
        visible = report.visible_count.to_string()
    );
    let mut lines = vec![
        format!("{}: {}", rust_i18n::t!("app.text.scan.metric_findings"), report.findings.len()),
        format!("{}: {}", rust_i18n::t!("app.text.scan.metric_whitespace"), report.whitespace_count),
        format!("{}: {}", rust_i18n::t!("app.text.scan.metric_hidden"), report.hidden_count),
        format!("{}: {}", rust_i18n::t!("app.text.scan.metric_non_ascii"), report.non_ascii_count),
        format!("{}: {characters}", rust_i18n::t!("app.text.scan.metric_characters")),
        String::new(),
    ];
    if report.findings.is_empty() {
        lines.push(rust_i18n::t!("app.text.scan.no_findings").into_owned());
    } else {
        lines.extend(report.findings.iter().map(finding_text));
    }
    lines.join("\n")
}

/// One finding line: position, code point, character description, and class.
fn finding_text(finding: &CharacterFinding) -> String {
    rust_i18n::t!(
        "app.text.scan.finding",
        line = finding.line.to_string(),
        column = finding.column.to_string(),
        codepoint = format!("{:04X}", finding.character as u32),
        name = finding_name(finding),
        class = class_label(finding.class)
    )
    .into_owned()
}

/// The Unicode name when known, otherwise the visible character or its escape
/// sequence.
fn finding_name(finding: &CharacterFinding) -> String {
    let label = character_label(finding.character);
    if !label.is_empty() {
        return label.to_owned();
    }
    if finding.class == CharClass::Visible {
        return finding.character.to_string();
    }
    finding.character.escape_unicode().to_string()
}

/// The localized name of a character class. Exhaustive so a new core variant
/// breaks compilation instead of rendering an untranslated fallback.
fn class_label(class: CharClass) -> String {
    let key = match class {
        CharClass::Space => "app.text.scan.class_space",
        CharClass::Tab => "app.text.scan.class_tab",
        CharClass::Newline => "app.text.scan.class_newline",
        CharClass::AsciiWhitespace => "app.text.scan.class_ascii_whitespace",
        CharClass::UnicodeWhitespace => "app.text.scan.class_unicode_whitespace",
        CharClass::Control => "app.text.scan.class_control",
        CharClass::ZeroWidth => "app.text.scan.class_zero_width",
        CharClass::BidiControl => "app.text.scan.class_bidi_control",
        CharClass::Format => "app.text.scan.class_format",
        CharClass::PrivateUse => "app.text.scan.class_private_use",
        CharClass::Noncharacter => "app.text.scan.class_noncharacter",
        CharClass::CombiningMark => "app.text.scan.class_combining_mark",
        CharClass::Visible => "app.text.scan.class_visible",
    };
    rust_i18n::t!(key).into_owned()
}

impl Render for ScanView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = registry(cx)
            .find("scan")
            .map(|meta| meta.title())
            .unwrap_or_else(|| rust_i18n::t!("app.tools.text.scan.title").into_owned());
        let empty_input = self.input.read(cx).value().is_empty();
        let invalid = empty_input || !self.any_group();

        let input_field = ToolField::new(
            "scan-input",
            rust_i18n::t!("app.text.scan.input_label"),
            Textarea::new(&self.input).aria_label(rust_i18n::t!("app.text.scan.input_label")),
        )
        .help(rust_i18n::t!("app.text.scan.input_help"));

        let groups_field =
            ToolField::new("scan-groups", rust_i18n::t!("app.text.scan.groups_label"), self.render_filters(cx))
                .help(rust_i18n::t!("app.text.scan.groups_help"));
        let groups_field = if self.any_group() {
            groups_field
        } else {
            groups_field.validation(rust_i18n::t!("app.text.scan.validation_no_groups"))
        };

        let form = v_flex()
            .gap_4()
            .child(input_field)
            .child(groups_field)
            .child(self.render_actions(invalid, cx));

        ToolPage::new(title, form, OutputPanel::new("scan-output").content(self.result.clone())).form_id("scan-form")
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

    fn scan(input: &str) -> TextScanReport {
        scan_characters(TextScanOptions {
            input: input.to_string(),
            include_whitespace: true,
            include_hidden: true,
            include_non_ascii: false,
        })
    }

    #[test]
    fn report_text_lists_counts_and_findings() {
        let report = scan("a\u{200B}b c\n");
        assert_eq!(report.findings.len(), 3);
        assert_eq!(report.whitespace_count, 2);
        assert_eq!(report.hidden_count, 1);
        assert_eq!(report.non_ascii_count, 1);
        assert_eq!(report.visible_count, 3);

        let text = report_text(&report);
        assert!(text.contains(&format!("{}: 3", rust_i18n::t!("app.text.scan.metric_findings"))));
        assert!(text.contains("U+200B"));
        assert!(text.contains("ZERO WIDTH SPACE"));
        assert!(text.contains("Line 1, column 2"));

        let empty = report_text(&scan_characters(TextScanOptions {
            input: String::new(),
            ..TextScanOptions::default()
        }));
        assert!(empty.contains(rust_i18n::t!("app.text.scan.no_findings").as_ref()));
    }

    #[gpui_kit::test]
    fn scans_default_groups_through_the_page(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ScanView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("scan-input").is_some());

            let input = view.read(cx).input.clone();
            let textarea = window
                .try_find(("input", input.entity_id()))
                .expect("the input textarea is rendered");
            assert_eq!(textarea.role(), Some(Role::MultilineTextInput));
            assert_eq!(textarea.label(), Some(rust_i18n::t!("app.text.scan.input_label").as_ref()));

            let whitespace = window
                .try_find("scan-include-whitespace")
                .expect("the whitespace checkbox is rendered");
            assert_eq!(whitespace.label(), Some(rust_i18n::t!("app.text.scan.include_whitespace").as_ref()));
            assert_eq!(whitespace.checked(), Some(true));

            let hidden = window
                .try_find("scan-include-hidden")
                .expect("the hidden checkbox is rendered");
            assert_eq!(hidden.label(), Some(rust_i18n::t!("app.text.scan.include_hidden").as_ref()));
            assert_eq!(hidden.checked(), Some(true));

            let non_ascii = window
                .try_find("scan-include-non-ascii")
                .expect("the non-ASCII checkbox is rendered");
            assert_eq!(non_ascii.label(), Some(rust_i18n::t!("app.text.scan.include_non_ascii").as_ref()));
            assert_eq!(non_ascii.checked(), Some(false));

            let run = window
                .try_find((ElementId::from("scan"), "run"))
                .expect("run button is rendered");
            assert_eq!(run.role(), Some(Role::Button));
            assert_eq!(run.label(), Some(rust_i18n::t!("app.text.scan.scan").as_ref()));

            // Empty input: activation is inert and no report appears.
            window.click((ElementId::from("scan"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none());
            assert_eq!(view.read(cx).result.as_ref(), "");

            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("a\u{200B}b c\n", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("scan"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("the report is retained");
            assert_eq!(report.total_characters, 6);
            assert_eq!(report.findings.len(), 3);
            assert_eq!(report.whitespace_count, 2);
            assert_eq!(report.hidden_count, 1);
            assert_eq!(report.non_ascii_count, 1);
            assert_eq!(report.visible_count, 3);

            let result = view.read(cx).result.clone();
            let content = window
                .try_find((ElementId::from("scan-output"), "content"))
                .expect("output content is rendered");
            assert_eq!(content.role(), Some(Role::Status));
            assert_eq!(content.label(), Some(result.as_ref()));
        });

        // Focus changes are not edits; a text change is. The listener runs
        // directly because `set_value` does not emit `InputEvent::Change`.
        cx.update(|_, cx| {
            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input_change(input, &InputEvent::Focus, cx));
            assert!(view.read(cx).report.is_some());

            let input = view.read(cx).input.clone();
            view.update(cx, |view, cx| view.on_input_change(input, &InputEvent::Change, cx));
            assert!(view.read(cx).report.is_none());
            assert_eq!(view.read(cx).result.as_ref(), "");
        });
    }

    #[gpui_kit::test]
    fn whitespace_only_input_is_scannable(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ScanView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("   ", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("scan"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("the report is retained");
            assert_eq!(report.total_characters, 3);
            assert_eq!(report.whitespace_count, 3);
            assert_eq!(report.findings.len(), 3);
        });
    }

    #[gpui_kit::test]
    fn filters_route_to_core_and_clear_stale_output(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ScanView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |state, cx| state.set_value("é x", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("scan"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("the report is retained");
            assert_eq!(report.findings.len(), 1);
            assert_eq!(report.findings[0].character, ' ');
            assert_eq!(report.non_ascii_count, 1);
        });

        // Enabling non-ASCII belongs to the next run, so the previous report
        // is cleared rather than left beside an unrelated filter state.
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("scan-include-non-ascii", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none());
            assert_eq!(view.read(cx).result.as_ref(), "");
            assert_eq!(
                window
                    .try_find("scan-include-non-ascii")
                    .expect("the non-ASCII checkbox is rendered")
                    .checked(),
                Some(true)
            );

            // Report non-ASCII only: whitespace off, hidden on, non-ASCII on.
            window.click("scan-include-whitespace", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click((ElementId::from("scan"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let report = view.read(cx).report.clone().expect("the report is retained");
            assert_eq!(report.findings.len(), 1);
            assert_eq!(report.findings[0].character, 'é');
        });

        // No groups is invalid: the reason is visible and activation is inert.
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("scan-include-hidden", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("scan-include-non-ascii", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(
                window
                    .try_find((ElementId::from("scan-groups"), "alert-icon"))
                    .is_some()
            );
            assert!(view.read(cx).report.is_none());
            window.click((ElementId::from("scan"), "run"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).report.is_none());
            assert_eq!(view.read(cx).result.as_ref(), "");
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
                |window, cx| cx.new(|cx| ScanView::new(window, cx)),
            )
            .expect("open test window")
        });
        let cx: &mut VisualTestContext = VisualTestContext::from_window(window, cx).into_mut();

        // One unbreakable token far wider than any pane: the shared panel
        // clips it and keeps its own bounds inside the window.
        let long = "word".repeat(500);
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.result = long.into();
                cx.notify();
            });
        });

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let viewport = window.viewport_size().width;
            let panel = window.try_find("scan-output").expect("output panel renders").bounds();
            let content = window
                .try_find((ElementId::from("scan-output"), "content"))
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
