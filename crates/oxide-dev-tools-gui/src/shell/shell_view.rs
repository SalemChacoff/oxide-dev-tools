//! `shell_view` — the window shell (README Phase 7.4): title bar, resizable
//! sidebar, detail area with the global search header, and the command
//! palette.
//!
//! One gpui-kit `Root` wraps this view at bootstrap (it coordinates
//! overlays, notifications, and modal focus restoration). State ownership:
//! the destination, the shared settings state, the palette and search input
//! states, the resizable-sidebar state, and the recent-runs history all live
//! here — nothing else owns them.
//!
//! Shell commands (`TogglePalette`, the theme actions) register as
//! app-global action listeners, so they reach the shell from any overlay
//! regardless of where focus sits; every entry point dispatches the same
//! command instead of copying mutations.

use std::collections::HashSet;

use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::base::{ResizableState, TestSupportExt as _, h_resizable, resizable_panel};
use gpui_kit::component::command::{Command, CommandState};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, prelude::FluentBuilder as _, px,
};

use crate::codecs::{Base64View, HexView, UrlCodecView};
use crate::comparators::{DirView, JsonDiffView, SemverView, TextDiffView};
use crate::converters::{DocView, TimestampView, UnitView};
use crate::generators::{FakeView, IdView, KeyView, LoremView, RunReporter, SampleView};
use crate::shared::recent_runs::{RecentRuns, RecentRunsState};
use crate::shared::registry::{Category, registry};
use crate::shared::settings_panel::{SettingsPanel, SettingsState};
use crate::shell::actions::{SetDarkTheme, SetLightTheme, SetSystemTheme, TogglePalette, palette_key_binding};
use crate::shell::navigation::Destination;
use crate::shell::palette;
use crate::shell::search_header::SearchHeader;
use crate::text::{CaseView, CodecView, CountView, ScanView, TruncateView};
use crate::theme::{self, ThemePreference};
use crate::validators::{CardView, EmailView, FileView, IpView, PasswordView, SyntaxView, UrlView, UuidView};

/// The window's app content.
pub struct ShellView {
    pub(crate) destination: Destination,
    pub(crate) settings: Entity<SettingsState>,
    pub(crate) settings_panel: Entity<SettingsPanel>,
    pub(crate) command: Entity<CommandState>,
    pub(crate) search: Entity<InputState>,
    pub(crate) recent: Entity<RecentRunsState>,
    pub(crate) recent_runs: Entity<RecentRuns>,
    pub(crate) resizable: Entity<ResizableState>,
    pub(crate) palette_open: bool,
    expanded_categories: HashSet<Category>,
    id_page: Entity<IdView>,
    key_page: Entity<KeyView>,
    lorem_page: Entity<LoremView>,
    fake_page: Entity<FakeView>,
    sample_page: Entity<SampleView>,
    base64_page: Entity<Base64View>,
    hex_page: Entity<HexView>,
    url_codec_page: Entity<UrlCodecView>,
    case_page: Entity<CaseView>,
    codec_page: Entity<CodecView>,
    count_page: Entity<CountView>,
    scan_page: Entity<ScanView>,
    truncate_page: Entity<TruncateView>,
    timestamp_page: Entity<TimestampView>,
    unit_page: Entity<UnitView>,
    doc_page: Entity<DocView>,
    email_page: Entity<EmailView>,
    file_page: Entity<FileView>,
    url_validator_page: Entity<UrlView>,
    ip_page: Entity<IpView>,
    uuid_page: Entity<UuidView>,
    card_page: Entity<CardView>,
    password_page: Entity<PasswordView>,
    json_validator_page: Entity<SyntaxView>,
    yaml_page: Entity<SyntaxView>,
    xml_page: Entity<SyntaxView>,
    text_diff_page: Entity<TextDiffView>,
    json_diff_page: Entity<JsonDiffView>,
    semver_page: Entity<SemverView>,
    dir_page: Entity<DirView>,
    _subscriptions: Vec<Subscription>,
}

impl ShellView {
    /// Creates the shell and its retained state.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = cx.new(|_| SettingsState::new());
        let settings_panel = cx.new(|cx| SettingsPanel::with_state(settings.clone(), window, cx));
        let command = cx.new(|cx| CommandState::new(window, cx));
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(rust_i18n::t!("app.common.search").into_owned()));
        let recent = cx.new(|_| RecentRunsState::new());
        let resizable = cx.new(|_| ResizableState::default());

        // The history view reuses the shell's history and reopens runs
        // through the shell; the weak handle exists before the shell does.
        let weak_shell = cx.weak_entity();

        // Tool pages report finished runs through the reporter so the shell
        // history records them (Phase 7.5).
        let run_reporter: RunReporter = {
            let weak_shell = weak_shell.clone();
            std::rc::Rc::new(move |tool_id, summary, cx| {
                if let Some(shell) = weak_shell.upgrade() {
                    shell.update(cx, |shell, cx| shell.record_run(tool_id, summary, cx));
                }
            })
        };
        let id_page = cx.new(|cx| IdView::new(window, cx).on_run(run_reporter.clone()));
        let key_page = cx.new(|cx| KeyView::new(window, cx).on_run(run_reporter.clone()));
        let lorem_page = cx.new(|cx| LoremView::new(window, cx).on_run(run_reporter.clone()));
        let fake_page = cx.new(|cx| FakeView::new(window, cx).on_run(run_reporter.clone()));
        let base64_page = cx.new(|cx| Base64View::new(window, cx).on_run(run_reporter.clone()));
        let hex_page = cx.new(|cx| HexView::new(window, cx).on_run(run_reporter.clone()));
        let url_codec_page = cx.new(|cx| UrlCodecView::new(window, cx).on_run(run_reporter.clone()));
        let case_page = cx.new(|cx| CaseView::new(window, cx).on_run(run_reporter.clone()));
        let codec_page = cx.new(|cx| CodecView::new(window, cx).on_run(run_reporter.clone()));
        let count_page = cx.new(|cx| CountView::new(window, cx).on_run(run_reporter.clone()));
        let scan_page = cx.new(|cx| ScanView::new(window, cx).on_run(run_reporter.clone()));
        let truncate_page = cx.new(|cx| TruncateView::new(window, cx).on_run(run_reporter.clone()));
        let timestamp_page = cx.new(|cx| TimestampView::new(window, cx).on_run(run_reporter.clone()));
        let unit_page = cx.new(|cx| UnitView::new(window, cx).on_run(run_reporter.clone()));
        let doc_page = cx.new(|cx| DocView::new(window, cx).on_run(run_reporter.clone()));
        let email_page = cx.new(|cx| EmailView::new(window, cx).on_run(run_reporter.clone()));
        let file_page = cx.new(|cx| FileView::new(window, cx).on_run(run_reporter.clone()));
        let url_validator_page = cx.new(|cx| UrlView::new(window, cx).on_run(run_reporter.clone()));
        let ip_page = cx.new(|cx| IpView::new(window, cx).on_run(run_reporter.clone()));
        let uuid_page = cx.new(|cx| UuidView::new(window, cx).on_run(run_reporter.clone()));
        let card_page = cx.new(|cx| CardView::new(window, cx).on_run(run_reporter.clone()));
        let password_page = cx.new(|cx| PasswordView::new(window, cx).on_run(run_reporter.clone()));
        let json_validator_page = cx.new(|cx| SyntaxView::json(window, cx).on_run(run_reporter.clone()));
        let yaml_page = cx.new(|cx| SyntaxView::yaml(window, cx).on_run(run_reporter.clone()));
        let xml_page = cx.new(|cx| SyntaxView::xml(window, cx).on_run(run_reporter.clone()));
        let text_diff_page = cx.new(|cx| TextDiffView::new(window, cx).on_run(run_reporter.clone()));
        let json_diff_page = cx.new(|cx| JsonDiffView::new(window, cx).on_run(run_reporter.clone()));
        let semver_page = cx.new(|cx| SemverView::new(window, cx).on_run(run_reporter.clone()));
        let dir_page = cx.new(|cx| DirView::new(window, cx).on_run(run_reporter.clone()));
        let sample_page = cx.new(|cx| SampleView::new(window, cx).on_run(run_reporter));

        let recent_runs = cx.new(|cx| {
            let weak_shell = weak_shell.clone();
            RecentRuns::with_history(recent.clone(), window, cx).on_open_tool(move |id, window, cx| {
                if let Some(shell) = weak_shell.upgrade() {
                    shell.update(cx, |shell, cx| shell.open_tool(id.clone(), window, cx));
                }
            })
        });

        let subscriptions = vec![
            cx.subscribe_in(&search, window, Self::on_search_input),
            cx.observe(&settings, |_this, _, cx| cx.notify()),
            cx.observe_window_appearance(window, Self::on_window_appearance),
        ];

        cx.bind_keys([palette_key_binding()]);

        let shell = cx.weak_entity();
        let window_handle = window.window_handle();
        register_global_action::<TogglePalette, _>(shell.clone(), window_handle, cx, |shell, window, cx| {
            shell.toggle_palette(window, cx);
        });
        let window_handle = window.window_handle();
        register_global_action::<SetSystemTheme, _>(shell.clone(), window_handle, cx, |shell, window, cx| {
            shell.set_theme_preference(ThemePreference::System, window, cx);
        });
        let window_handle = window.window_handle();
        register_global_action::<SetLightTheme, _>(shell.clone(), window_handle, cx, |shell, window, cx| {
            shell.set_theme_preference(ThemePreference::Light, window, cx);
        });
        let window_handle = window.window_handle();
        register_global_action::<SetDarkTheme, _>(shell, window_handle, cx, |shell, window, cx| {
            shell.set_theme_preference(ThemePreference::Dark, window, cx);
        });

        // First-frame focus lands in the global search: the palette trigger
        // and the filter are reachable without a mouse.
        cx.on_next_frame(window, |this, window, cx| {
            this.focus_search(window, cx);
        });

        Self {
            destination: Destination::Home,
            settings,
            settings_panel,
            command,
            search,
            recent,
            recent_runs,
            resizable,
            palette_open: false,
            expanded_categories: Category::ALL.into_iter().collect(),
            id_page,
            key_page,
            lorem_page,
            fake_page,
            sample_page,
            base64_page,
            hex_page,
            url_codec_page,
            case_page,
            codec_page,
            count_page,
            scan_page,
            truncate_page,
            timestamp_page,
            unit_page,
            doc_page,
            email_page,
            file_page,
            url_validator_page,
            ip_page,
            uuid_page,
            card_page,
            password_page,
            json_validator_page,
            yaml_page,
            xml_page,
            text_diff_page,
            json_diff_page,
            semver_page,
            dir_page,
            _subscriptions: subscriptions,
        }
    }

    /// The shared settings model (theme preference, tool defaults later).
    pub fn settings(&self) -> Entity<SettingsState> {
        self.settings.clone()
    }

    /// The search input state the header and the filter share.
    pub fn search(&self) -> Entity<InputState> {
        self.search.clone()
    }

    /// Navigates to a tool page by its registry id.
    pub fn open_tool(&mut self, id: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        self.destination = Destination::Tool(id.into());
        if self.palette_open {
            self.close_palette(window, cx);
        }
        cx.notify();
    }

    /// Whether a sidebar category currently discloses its tool rows.
    pub(crate) fn is_category_expanded(&self, category: Category) -> bool {
        self.expanded_categories.contains(&category)
    }

    /// Toggles one sidebar category and repaints the disclosure state.
    pub(crate) fn toggle_category(&mut self, category: Category, cx: &mut Context<Self>) {
        if !self.expanded_categories.remove(&category) {
            self.expanded_categories.insert(category);
        }
        cx.notify();
    }

    /// Records a finished tool run in the shared recent-runs history.
    fn record_run(&mut self, tool_id: &str, summary: &str, cx: &mut Context<Self>) {
        self.recent.update(cx, |state, cx| state.record(tool_id, summary, cx));
        cx.notify();
    }

    /// Navigates back to the home view.
    pub fn go_home(&mut self, cx: &mut Context<Self>) {
        self.destination = Destination::Home;
        cx.notify();
    }

    /// Navigates to the settings page.
    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.destination = Destination::Settings;
        cx.notify();
    }

    /// Applies a theme preference through the only allowed mutation path.
    pub fn set_theme_preference(&mut self, preference: ThemePreference, window: &mut Window, cx: &mut Context<Self>) {
        self.settings
            .update(cx, |state, cx| state.set_preference(preference, cx));
        theme::apply(cx, preference, window.appearance());
    }

    /// Opens or closes the command palette.
    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_open {
            self.close_palette(window, cx);
        } else {
            self.open_palette(window, cx);
        }
    }

    /// Closes the palette and returns focus to the search trigger.
    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = false;
        cx.notify();

        let search = self.search.clone();
        window.defer(cx, move |window, cx| {
            search.read(cx).focus_handle(cx).focus(window, cx);
        });
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = true;
        cx.notify();

        let command = self.command.clone();
        window.defer(cx, move |window, cx| {
            command.update(cx, |state, cx| state.focus(window, cx));
        });
    }

    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.read(cx).focus_handle(cx).focus(window, cx);
    }

    /// The search input's semantic events: live filtering and Enter.
    fn on_search_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                let query = self.search.read(cx).value();
                let first = registry(cx).search(&query).into_iter().next().cloned();
                if let Some(tool) = first {
                    self.open_tool(tool.id().clone(), window, cx);
                }
            }
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    /// System appearance changes re-apply the theme when System is preferred.
    fn on_window_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let preference = self.settings.read(cx).preference();
        if preference == ThemePreference::System {
            theme::apply(cx, preference, window.appearance());
        }
    }

    /// The accessible name of the current detail page.
    fn destination_label(&self, cx: &App) -> String {
        match &self.destination {
            Destination::Home => rust_i18n::t!("app.shell.home").into_owned(),
            Destination::Settings => rust_i18n::t!("app.settings.title").into_owned(),
            Destination::Tool(id) => registry(cx)
                .find(id)
                .map_or_else(|| id.to_string(), |meta| meta.title()),
        }
    }

    /// The detail area: the global search above the current page.
    fn render_detail(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.entity();
        let label = self.destination_label(cx);

        v_flex()
            .id("detail")
            .role(Role::Main)
            .aria_label(label)
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(h_flex().px_6().pt_5().pb_2().justify_center().child(SearchHeader::new(
                &self.search,
                move |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.toggle_palette(window, cx));
                },
            )))
            .child(self.render_page(cx))
    }

    /// The page for the current destination.
    fn render_page(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.destination {
            Destination::Home => self.render_home(cx).into_any_element(),
            Destination::Settings => self.render_settings_page().into_any_element(),
            Destination::Tool(id) => self.render_tool_page(id.clone(), cx).into_any_element(),
        }
    }

    /// Tool pages from Phase 7.5 on replace the placeholder for shipped
    /// tools — an honest "not available yet" state stays for the rest.
    fn render_tool_page(&self, id: SharedString, cx: &mut Context<Self>) -> AnyElement {
        match id.as_ref() {
            "id" => self.id_page.clone().into_any_element(),
            "key" => self.key_page.clone().into_any_element(),
            "lorem" => self.lorem_page.clone().into_any_element(),
            "fake" => self.fake_page.clone().into_any_element(),
            "sample" => self.sample_page.clone().into_any_element(),
            "base64" => self.base64_page.clone().into_any_element(),
            "hex" => self.hex_page.clone().into_any_element(),
            "url-codec" => self.url_codec_page.clone().into_any_element(),
            "case" => self.case_page.clone().into_any_element(),
            "codec" => self.codec_page.clone().into_any_element(),
            "count" => self.count_page.clone().into_any_element(),
            "scan" => self.scan_page.clone().into_any_element(),
            "truncate" => self.truncate_page.clone().into_any_element(),
            "timestamp" => self.timestamp_page.clone().into_any_element(),
            "unit" => self.unit_page.clone().into_any_element(),
            "doc" => self.doc_page.clone().into_any_element(),
            "email" => self.email_page.clone().into_any_element(),
            "file" => self.file_page.clone().into_any_element(),
            "url-validator" => self.url_validator_page.clone().into_any_element(),
            "ip" => self.ip_page.clone().into_any_element(),
            "uuid" => self.uuid_page.clone().into_any_element(),
            "card" => self.card_page.clone().into_any_element(),
            "password" => self.password_page.clone().into_any_element(),
            "json-validator" => self.json_validator_page.clone().into_any_element(),
            "yaml" => self.yaml_page.clone().into_any_element(),
            "xml" => self.xml_page.clone().into_any_element(),
            "text" => self.text_diff_page.clone().into_any_element(),
            "json-diff" => self.json_diff_page.clone().into_any_element(),
            "semver" => self.semver_page.clone().into_any_element(),
            "dir" => self.dir_page.clone().into_any_element(),
            _ => {
                let title = registry(cx)
                    .find(&id)
                    .map_or_else(|| id.to_string(), |meta| meta.title());

                let heading = title;

                v_flex()
                    .id("tool-page")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .px_6()
                    .pb_6()
                    .child(
                        h_flex().justify_center().child(
                            div()
                                .id("tool-page-title")
                                .role(Role::Heading)
                                .aria_label(heading.clone())
                                .aria_level(1)
                                .text_lg()
                                .font_semibold()
                                .child(heading)
                                .test_support(),
                        ),
                    )
                    .child(
                        div()
                            .id("tool-placeholder")
                            .role(Role::Region)
                            .aria_label(rust_i18n::t!("app.shell.placeholder_title"))
                            .aria_description(rust_i18n::t!("app.shell.placeholder_description"))
                            .test_support()
                            .mx_auto()
                            .w_128()
                            .pt_10()
                            .child(
                                Empty::new().header(
                                    EmptyHeader::new()
                                        .title(
                                            EmptyTitle::new()
                                                .child(rust_i18n::t!("app.shell.placeholder_title").into_owned()),
                                        )
                                        .description(
                                            EmptyDescription::new()
                                                .child(rust_i18n::t!("app.shell.placeholder_description").into_owned()),
                                        ),
                                ),
                            ),
                    )
                    .into_any_element()
            }
        }
    }

    /// The settings page: the Phase 7.3 panel over the shared state.
    fn render_settings_page(&self) -> impl IntoElement {
        let title = rust_i18n::t!("app.settings.title").into_owned();

        v_flex()
            .id("settings-page")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .px_6()
            .pb_6()
            .child(
                h_flex().justify_center().child(
                    div()
                        .id("settings-page-title")
                        .role(Role::Heading)
                        .aria_label(title.clone())
                        .aria_level(1)
                        .text_lg()
                        .font_semibold()
                        .child(title)
                        .test_support(),
                ),
            )
            .child(div().mx_auto().w_128().pt_4().child(self.settings_panel.clone()))
    }

    /// The command palette overlay: top-centered, focus-trapped, Escape
    /// dismisses and returns focus to the search trigger (the library's
    /// palette owns the Escape binding).
    fn render_palette(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus_handle = self.command.read(cx).focus_handle(cx);
        let groups = palette::build_groups(registry(cx));

        let command = groups
            .into_iter()
            .fold(Command::new(&self.command), |command, group| command.group(group))
            .placeholder(rust_i18n::t!("app.shell.palette_placeholder").into_owned())
            .empty(|state, _, cx| {
                let query = state.query(cx);
                let message = rust_i18n::t!("app.state.no_matches", query = query.as_ref()).into_owned();
                div()
                    .id("palette-empty")
                    .role(Role::Status)
                    .aria_label(message.clone())
                    .test_support()
                    .py_6()
                    .w_full()
                    .text_center()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(message)
            })
            .on_confirm({
                let shell = cx.weak_entity();
                move |path, window, cx| {
                    let Some(shell) = shell.upgrade() else {
                        return;
                    };
                    shell.update(cx, |shell, cx| {
                        let tool = palette::resolve_tool(registry(cx), &path).cloned();
                        if let Some(tool) = tool {
                            shell.open_tool(tool.id().clone(), window, cx);
                        }
                    });
                }
            })
            .on_cancel({
                let shell = cx.weak_entity();
                move |window, cx| {
                    let Some(shell) = shell.upgrade() else {
                        return;
                    };
                    shell.update(cx, |shell, cx| shell.close_palette(window, cx));
                }
            });

        // The palette is the shell's last child, so tree order paints it
        // above the title bar and the body without an explicit z-index. The
        // centered frame carries the dialog role and name; the focus trap
        // stays inside it so focus cycles within the palette.
        div().absolute().top_6().inset_0().child(
            h_flex().justify_center().child(
                div()
                    .id("shell-palette-dialog")
                    .role(Role::Dialog)
                    .aria_label(rust_i18n::t!("app.shell.palette_title"))
                    .test_support()
                    .w_112()
                    .child(div().child(command).focus_trap("shell-palette", &focus_handle)),
            ),
        )
    }
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .relative()
            .child(self.render_title_bar(cx))
            .child(
                h_flex().flex_1().min_h_0().items_stretch().child(
                    h_resizable("shell-resizable").with_state(&self.resizable).children([
                        resizable_panel()
                            // Physical pane minima: the resizable API's
                            // contract, not rem-scale content spacing.
                            .size(px(240.))
                            .size_range(px(180.)..px(400.))
                            .child(self.render_sidebar(window, cx)),
                        resizable_panel().child(self.render_detail(window, cx)),
                    ]),
                ),
            )
            .when(self.palette_open, |this| this.child(self.render_palette(window, cx)))
    }
}

/// Registers one app-global action listener that forwards to the shell
/// window: overlays (menus, palette) dispatch actions outside the shell's
/// element ancestry, so focus-stack listeners would miss them. The window
/// handle is captured at construction — dispatch never depends on platform
/// focus, which keeps the path deterministic in headless tests too.
fn register_global_action<A, F>(
    shell: gpui_kit::WeakEntity<ShellView>,
    window_handle: gpui_kit::AnyWindowHandle,
    cx: &mut App,
    handle: F,
) where
    A: gpui_kit::Action,
    F: Fn(&mut ShellView, &mut Window, &mut Context<ShellView>) + Clone + 'static,
{
    App::on_action(cx, move |_: &A, cx| {
        // The dispatch may run inside this window's own update — its slot is
        // taken out of the app's window map for the duration — so defer once
        // more: by then the window is back and the nested update succeeds.
        let shell = shell.clone();
        let window_handle = window_handle;
        let handle = handle.clone();
        cx.defer(move |cx| {
            let _ = window_handle.update(cx, |_, window, cx| {
                if let Some(shell) = shell.upgrade() {
                    shell.update(cx, |shell, cx| handle(shell, window, cx));
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::IndexPath;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{ElementId, Keystroke, Role, TestAppContext, VisualTestContext};

    use crate::shell::actions::palette_shortcut_label;
    use crate::shell::bootstrap;

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| bootstrap::install_registry(cx).expect("seed registers"));
        cx.update(|cx| theme::apply(cx, ThemePreference::System, gpui_kit::WindowAppearance::Light));
    }

    #[gpui_kit::test]
    fn shell_starts_home_and_opens_a_tool_from_the_sidebar(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            _ = window.draw(cx);
            assert!(window.try_find("home-page").is_some());
            assert!(window.try_find("tool-card-id").is_some());
            assert!(window.try_find("tool-page").is_none());

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.role(), Some(Role::Main));
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.shell.home").as_ref()));

            let navigation = window
                .try_find("shell-navigation")
                .expect("the navigation landmark renders");
            assert_eq!(navigation.role(), Some(Role::Navigation));
            assert_eq!(navigation.label(), Some(rust_i18n::t!("app.shell.navigation").as_ref()));
            // The landmark wrapper must not change the resizable pane's width.
            assert_eq!(navigation.bounds().size.width, px(240.));

            let heading = window
                .try_find((ElementId::from("home-category"), "generators"))
                .expect("the generators heading renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.categories.generators").as_ref()));

            let card = window.try_find("tool-card-id").expect("the id card renders");
            assert_eq!(card.role(), Some(Role::Button));
            assert_eq!(card.label(), Some(rust_i18n::t!("app.tools.generators.id.title").as_ref()));

            let group = window
                .try_find((ElementId::from("sidebar-group"), "generators"))
                .expect("the generators group renders");
            assert_eq!(group.role(), Some(Role::Button));
            assert_eq!(group.label(), Some(rust_i18n::t!("app.categories.generators").as_ref()));
            assert_eq!(group.expanded(), Some(true));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "id"))
                .expect("the id tool row renders");
            assert_eq!(tool.role(), Some(Role::Button));
            assert_eq!(tool.selected(), Some(false));

            let search = window
                .try_find("global-search-input")
                .expect("the global search input renders");
            assert_eq!(search.role(), Some(Role::TextInput));
            assert_eq!(search.label(), Some(rust_i18n::t!("app.shell.search_label").as_ref()));

            let palette_trigger = window.try_find("palette-trigger").expect("the palette trigger renders");
            assert_eq!(palette_trigger.role(), Some(Role::Button));
            assert_eq!(
                palette_trigger.label(),
                Some(rust_i18n::t!("app.shell.open_palette_shortcut", shortcut = palette_shortcut_label()).as_ref())
            );

            // Generators' first tool row is the id tool.
            window.click((ElementId::from("sidebar-tool"), "id"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The id tool shipped in Phase 7.5 — the placeholder is gone.
            assert!(window.try_find("id-mode").is_some());
            assert!(window.try_find("tool-placeholder").is_none());
            assert!(window.try_find("home-page").is_none());

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.generators.id.title").as_ref()));

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.generators.id.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "id"))
                .expect("the id tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn sidebar_group_disclosure_is_model_backed(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).is_category_expanded(Category::Generators));
            let group = window
                .try_find((ElementId::from("sidebar-group"), "generators"))
                .expect("the generators group renders");
            assert_eq!(group.expanded(), Some(true));
            assert!(window.try_find((ElementId::from("sidebar-tool"), "id")).is_some());

            window.click((ElementId::from("sidebar-group"), "generators"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(!view.read(cx).is_category_expanded(Category::Generators));
            let group = window
                .try_find((ElementId::from("sidebar-group"), "generators"))
                .expect("the generators group renders");
            assert_eq!(group.expanded(), Some(false));
            assert!(window.try_find((ElementId::from("sidebar-tool"), "id")).is_none());

            window.click((ElementId::from("sidebar-group"), "generators"), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(view.read(cx).is_category_expanded(Category::Generators));
            assert!(window.try_find((ElementId::from("sidebar-tool"), "id")).is_some());
        });
    }

    #[gpui_kit::test]
    fn unregistered_tool_page_states_its_title_and_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            // Every seeded tool ships from Phase 7.10 on; drive the placeholder
            // branch directly with an unregistered id.
            view.update(cx, |view, cx| view.open_tool("pem", window, cx));
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());

            let title = window
                .try_find("tool-page-title")
                .expect("the placeholder title renders");
            assert_eq!(title.role(), Some(Role::Heading));
            assert_eq!(title.label(), Some("pem"));

            let placeholder = window
                .try_find("tool-placeholder")
                .expect("the placeholder state renders");
            assert_eq!(placeholder.role(), Some(Role::Region));
            assert_eq!(placeholder.label(), Some(rust_i18n::t!("app.shell.placeholder_title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some("pem"));
        });
    }

    #[gpui_kit::test]
    fn shipped_text_diff_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-text", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("text-left").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.comparators.text.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.comparators.text.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "text"))
                .expect("the text diff tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_json_diff_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-json-diff", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("json-diff-left").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.comparators.json-diff.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.comparators.json-diff.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "json-diff"))
                .expect("the JSON diff tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_semver_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-semver", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("semver-left").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.comparators.semver.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.comparators.semver.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "semver"))
                .expect("the SemVer tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_dir_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-dir", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("dir-left").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.comparators.dir.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.comparators.dir.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "dir"))
                .expect("the Directory tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_uuid_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-uuid", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("uuid-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.uuid.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.uuid.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "uuid"))
                .expect("the UUID tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_password_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-password", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("password-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.password.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.password.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "password"))
                .expect("the password tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_card_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-card", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("card-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.card.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.card.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "card"))
                .expect("the credit card tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_email_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-email", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("email-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.email.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.email.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "email"))
                .expect("the email tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_file_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-file", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("file-source").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.file.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.file.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "file"))
                .expect("the file tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_url_validator_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-url-validator", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("url-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.url-validator.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.url-validator.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "url-validator"))
                .expect("the URL validator tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_ip_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-ip", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("ip-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.ip.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.ip.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "ip"))
                .expect("the IP tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_json_validator_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-json-validator", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("json-validator-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.json-validator.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.json-validator.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "json-validator"))
                .expect("the JSON validator tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_yaml_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-yaml", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("yaml-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.yaml.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.yaml.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "yaml"))
                .expect("the YAML tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_xml_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-xml", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            assert!(window.try_find("xml-input").is_some());
            assert!(window.try_find("xml-allow-dtd").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.validators.xml.title").as_ref()));
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.validators.xml.title").as_ref()));
            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "xml"))
                .expect("the XML tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_hex_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-hex", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The hex page shipped in Phase 7.6 — the placeholder is gone.
            assert!(window.try_find("hex-mode-bar").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.codecs.hex.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.codecs.hex.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "hex"))
                .expect("the hex tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_codec_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-base64", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The base64 page shipped in Phase 7.6 — the placeholder is gone.
            assert!(window.try_find("base64-mode-bar").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.codecs.base64.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.codecs.base64.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "base64"))
                .expect("the base64 tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_url_codec_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-url-codec", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The URL codec page shipped in Phase 7.6 — the placeholder is gone.
            assert!(window.try_find("url-codec-mode-bar").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.codecs.url-codec.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.codecs.url-codec.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "url-codec"))
                .expect("the url-codec tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_case_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-case", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The case page shipped in Phase 7.7 — the placeholder is gone.
            assert!(window.try_find("case-target").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.text.case.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.text.case.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "case"))
                .expect("the case tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_count_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-count", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The text statistics page shipped in Phase 7.7 — the placeholder is gone.
            assert!(window.try_find("count-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.text.count.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.text.count.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "count"))
                .expect("the count tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_truncate_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-truncate", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The truncate page shipped in Phase 7.7 — the placeholder is gone.
            assert!(window.try_find("truncate-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.text.truncate.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.text.truncate.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "truncate"))
                .expect("the truncate tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_string_codec_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-codec", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The string codec page shipped in Phase 7.7 — the placeholder is gone.
            assert!(window.try_find("codec-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.text.codec.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.text.codec.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "codec"))
                .expect("the codec tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_scan_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-scan", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The character scan page shipped in Phase 7.7 — the placeholder is gone.
            assert!(window.try_find("scan-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.text.scan.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.text.scan.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "scan"))
                .expect("the scan tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_timestamp_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-timestamp", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The timestamp page shipped in Phase 7.8 — the placeholder is gone.
            assert!(window.try_find("timestamp-input-format").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.converters.timestamp.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.converters.timestamp.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "timestamp"))
                .expect("the timestamp tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_unit_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-unit", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The unit page shipped in Phase 7.8 — the placeholder is gone.
            assert!(window.try_find("unit-value").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.converters.unit.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.converters.unit.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "unit"))
                .expect("the unit tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn shipped_doc_page_replaces_the_placeholder(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("tool-card-doc", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
            // The document page shipped in Phase 7.8 — the placeholder is gone.
            assert!(window.try_find("doc-input").is_some());
            assert!(window.try_find("tool-placeholder").is_none());

            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the tool page title renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some(rust_i18n::t!("app.tools.converters.doc.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.converters.doc.title").as_ref()));

            let tool = window
                .try_find((ElementId::from("sidebar-tool"), "doc"))
                .expect("the doc tool row renders");
            assert_eq!(tool.selected(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn brand_returns_home_and_the_footer_opens_settings(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);

            let brand = window.try_find("brand").expect("the brand renders");
            assert_eq!(brand.role(), Some(Role::Button));
            assert_eq!(brand.label(), Some(rust_i18n::t!("app.shell.brand").as_ref()));

            let theme = window.try_find("titlebar-theme").expect("the theme control renders");
            assert_eq!(theme.role(), Some(Role::Button));
            assert_eq!(
                theme.label(),
                Some(
                    rust_i18n::t!("app.shell.theme_trigger", theme = rust_i18n::t!("app.settings.system").as_ref())
                        .as_ref()
                )
            );

            let settings = window.try_find("sidebar-settings").expect("the settings row renders");
            assert_eq!(settings.role(), Some(Role::Button));
            assert_eq!(settings.label(), Some(rust_i18n::t!("app.settings.title").as_ref()));
            assert_eq!(settings.selected(), Some(false));

            window.click("sidebar-settings", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("settings-page").is_some());
            assert!(window.try_find("settings-panel").is_some());

            let title = window
                .try_find("settings-page-title")
                .expect("the settings page title renders");
            assert_eq!(title.role(), Some(Role::Heading));
            assert_eq!(title.label(), Some(rust_i18n::t!("app.settings.title").as_ref()));

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.settings.title").as_ref()));

            let settings = window.try_find("sidebar-settings").expect("the settings row renders");
            assert_eq!(settings.selected(), Some(true));

            window.click("brand", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("home-page").is_some());
            assert!(window.try_find("settings-page").is_none());

            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.shell.home").as_ref()));
            let settings = window.try_find("sidebar-settings").expect("the settings row renders");
            assert_eq!(settings.selected(), Some(false));
        });
    }

    #[gpui_kit::test]
    fn search_filters_the_home_cards_and_clear_restores_the_catalog(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-card-base64").is_some());

            let search = view.read(cx).search.clone();
            search.update(cx, |input, cx| input.set_value("base", window, cx));
            view.update(cx, |_, cx| cx.notify());
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-card-base64").is_some());
            assert!(window.try_find("tool-card-id").is_none());
            assert!(window.try_find("tool-card-timestamp").is_none());
            assert!(
                window
                    .try_find((ElementId::from("home-category"), "codecs"))
                    .is_some_and(|heading| heading.role() == Some(Role::Heading))
            );
            assert!(
                window
                    .try_find((ElementId::from("home-category"), "generators"))
                    .is_none()
            );
        });

        // A query matching nothing shows the no-match state with Clear search.
        cx.update(|window, cx| {
            let search = view.read(cx).search.clone();
            search.update(cx, |input, cx| input.set_value("zzzz", window, cx));
            view.update(cx, |_, cx| cx.notify());
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("home-empty").is_some());

            let status = window
                .try_find((ElementId::from("home-empty"), "status"))
                .expect("the no-match status renders");
            assert_eq!(status.role(), Some(Role::Status));
            assert_eq!(status.label(), Some(rust_i18n::t!("app.state.no_matches", query = "zzzz").as_ref()));

            let clear = window.try_find("clear-search").expect("the clear action renders");
            assert_eq!(clear.role(), Some(Role::Button));
            assert_eq!(clear.label(), Some(rust_i18n::t!("app.common.clear_search").as_ref()));

            window.click("clear-search", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("home-empty").is_none());
            assert!(window.try_find("tool-card-id").is_some());
            assert_eq!(view.read(cx).search.read(cx).value(), SharedString::default());
            assert!(
                view.read(cx)
                    .search
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx)
            );
        });
    }

    #[gpui_kit::test]
    fn search_enter_opens_the_first_match(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let search = view.read(cx).search.clone();
            search.update(cx, |input, cx| input.set_value("base", window, cx));
            view.update(cx, |_, cx| cx.notify());
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            view.update(cx, |shell, cx| shell.focus_search(window, cx));
            window.dispatch_keystroke(Keystroke::parse("enter").unwrap(), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("tool-page").is_some());
        });
    }

    #[gpui_kit::test]
    fn palette_opens_from_the_chip_and_enter_confirms_the_first_match(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("palette-trigger", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("command").is_some());

            let dialog = window
                .try_find("shell-palette-dialog")
                .expect("the palette dialog renders");
            assert_eq!(dialog.role(), Some(Role::Dialog));
            assert_eq!(dialog.label(), Some(rust_i18n::t!("app.shell.palette_title").as_ref()));

            // The first row is the first generator (id); its role and selected
            // state are exposed by the Command component. The library does not
            // put an explicit aria_label on the option node, so the row's
            // visible label remains a child text node (recorded upstream gap).
            let first = window
                .try_find(IndexPath::new(0).section(0))
                .expect("the first palette row renders");
            assert_eq!(first.role(), Some(Role::ListBoxOption));
            assert_eq!(first.selected(), Some(true));

            // Empty query: Enter confirms the first match.
            window.dispatch_keystroke(Keystroke::parse("enter").unwrap(), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("command").is_none());
            assert!(window.try_find("tool-page").is_some());
            let detail = window.try_find("detail").expect("the detail area renders");
            assert_eq!(detail.label(), Some(rust_i18n::t!("app.tools.generators.id.title").as_ref()));
        });
    }

    #[gpui_kit::test]
    fn palette_escape_closes_it_and_returns_focus_to_the_search(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("palette-trigger", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("command").is_some());
            assert!(
                window
                    .try_find("shell-palette-dialog")
                    .is_some_and(|dialog| dialog.role() == Some(Role::Dialog))
            );

            window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert!(window.try_find("command").is_none());
            assert!(window.try_find("shell-palette-dialog").is_none());

            let search = view.read(cx).search.clone();
            assert!(search.read(cx).focus_handle(cx).contains_focused(window, cx));
        });
    }

    #[gpui_kit::test]
    fn palette_empty_state_is_a_named_status(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.click("palette-trigger", cx);
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let command = view.read(cx).command.clone();
            command.update(cx, |state, cx| state.set_query("zzzz", window, cx));
            view.update(cx, |_, cx| cx.notify());
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            let empty = window
                .try_find("palette-empty")
                .expect("the empty palette status renders");
            assert_eq!(empty.role(), Some(Role::Status));
            assert_eq!(empty.label(), Some(rust_i18n::t!("app.state.no_matches", query = "zzzz").as_ref()));
        });
    }

    #[gpui_kit::test]
    fn theme_actions_reach_the_shell_from_a_global_dispatch(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            window.dispatch_action(Box::new(SetDarkTheme), cx);
        });
        // The dispatch defers into the effect cycle; park so the deferred
        // task runs before the assertions.
        cx.run_until_parked();
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).settings.read(cx).preference(), ThemePreference::Dark);
            assert_eq!(theme::OxideTheme::tokens(cx).background, theme::OxideTokens::dark().background);
            let theme = window.try_find("titlebar-theme").expect("the theme control renders");
            assert_eq!(
                theme.label(),
                Some(
                    rust_i18n::t!("app.shell.theme_trigger", theme = rust_i18n::t!("app.settings.dark").as_ref())
                        .as_ref()
                )
            );
        });
    }

    #[gpui_kit::test]
    fn theme_preference_flows_through_the_shell_method(cx: &mut TestAppContext) {
        install(cx);
        let (view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            view.update(cx, |shell, cx| {
                shell.set_theme_preference(ThemePreference::Light, window, cx);
            });
        });
        cx.update(|window, cx| {
            _ = window.draw(cx);
            assert_eq!(view.read(cx).settings.read(cx).preference(), ThemePreference::Light);
            assert_eq!(theme::OxideTheme::tokens(cx).background, theme::OxideTokens::light().background);
            let theme = window.try_find("titlebar-theme").expect("the theme control renders");
            assert_eq!(
                theme.label(),
                Some(
                    rust_i18n::t!("app.shell.theme_trigger", theme = rust_i18n::t!("app.settings.light").as_ref())
                        .as_ref()
                )
            );
        });
    }

    #[gpui_kit::test]
    fn home_cards_keep_the_mock_grid_width(cx: &mut TestAppContext) {
        install(cx);
        let (_view, cx) = cx.add_window_view(ShellView::new);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            // 14rem at the default 16px base font: the mock's ~236px cards
            // on the nearest rem-scale step.
            let bounds = window.try_find("tool-card-id").expect("id card is rendered").bounds();
            assert_eq!(bounds.size.width, px(224.));
        });
    }
}
