//! `compare_page` — Pattern C (Compare) chrome for the comparator pages.
//!
//! Comparator pages retain their concrete core reports and render them through
//! [`CompareOutput`](crate::comparators::CompareOutput). This module only owns
//! the centered page layout: the page heading above one scrolling column
//! capped at the Pattern C width.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// The Pattern C content cap from the design specification.
pub(crate) const CONTENT_MAX_W: gpui_kit::Pixels = px(560.);
/// Keeps control focus rings visible inside the vertically scrolling page.
const FOCUS_RING_CLEARANCE: gpui_kit::Pixels = px(4.);

/// A top-centered comparator page with one scrolling content column.
#[derive(IntoElement)]
pub struct ComparePage {
    title: SharedString,
    form: AnyElement,
    report: AnyElement,
}

impl ComparePage {
    /// Creates the shared Pattern C chrome for one comparator.
    pub fn new(title: impl Into<SharedString>, form: impl IntoElement, report: impl IntoElement) -> Self {
        Self {
            title: title.into(),
            form: form.into_any_element(),
            report: report.into_any_element(),
        }
    }
}

impl RenderOnce for ComparePage {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let heading = self.title;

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
                        .id((ElementId::from("tool-page"), "title"))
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
                v_flex()
                    .id((ElementId::from("tool-page"), "column"))
                    .test_support()
                    .w_full()
                    .min_w_0()
                    .max_w(CONTENT_MAX_W)
                    .mx_auto()
                    .pt_4()
                    .p(FOCUS_RING_CLEARANCE)
                    .gap_4()
                    .child(self.form)
                    .child(self.report),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Context, Render, TestAppContext, VisualTestContext};

    struct PageTestView;

    impl Render for PageTestView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            ComparePage::new("Text diff", v_flex().child("form"), v_flex().child("report"))
        }
    }

    fn install(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            crate::theme::apply(cx, crate::theme::ThemePreference::System, gpui_kit::WindowAppearance::Light)
        });
    }

    #[gpui_kit::test]
    fn page_title_is_a_named_heading_inside_the_bounded_column(cx: &mut TestAppContext) {
        install(cx);
        let (_, cx) = cx.add_window_view(|_, _| PageTestView);
        let cx: &mut VisualTestContext = cx;

        cx.update(|window, cx| {
            _ = window.draw(cx);
            let heading = window
                .try_find((ElementId::from("tool-page"), "title"))
                .expect("the page heading renders");
            assert_eq!(heading.role(), Some(Role::Heading));
            assert_eq!(heading.label(), Some("Text diff"));

            let viewport = window.viewport_size().width;
            let column = window
                .try_find((ElementId::from("tool-page"), "column"))
                .expect("the content column renders")
                .bounds();
            assert!(column.size.width <= viewport, "column {column:?}, viewport {viewport:?}");
            assert!(column.size.width <= CONTENT_MAX_W);
        });
    }
}
