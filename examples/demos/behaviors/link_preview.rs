// Adapted from UI SDK's Link Preview experiment (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, Render, Role, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px, rgb,
};
use gpui_ui_sdk::popups::{
    HOVER_CARD_PRESET, PopupContentProps, PopupController, PopupTriggerProps, create_popup,
    popup_content, popup_description, popup_title, popup_trigger,
};

#[derive(Clone, Copy, PartialEq)]
struct Page {
    link: &'static str,
    guide: &'static str,
    title: &'static str,
    description: &'static str,
    cover: Option<(u32, u32)>,
}

const PAGES: [Page; 3] = [
    Page {
        link: "popup layer",
        guide: "create-popup",
        title: "Popups",
        description: "The top layer, placement, presence, dismissal and focus, behind every popup.",
        cover: Some((0x262626, 0x737373)),
    },
    Page {
        link: "focus",
        guide: "create-roving-focus",
        title: "Focus",
        description: "Roving focus, focus recovery and keeping focus where people expect it.",
        cover: Some((0x525252, 0xa3a3a3)),
    },
    Page {
        link: "motion",
        guide: "animate-in",
        title: "Motion",
        description: "Presence and gesture physics: what animates in, out and with a finger.",
        cover: None,
    },
];

impl Page {
    fn follow(self, cx: &mut App) {
        #[cfg(target_family = "wasm")]
        cx.open_url(&format!("/behaviors/{}/", self.guide));
        #[cfg(not(target_family = "wasm"))]
        cx.open_url(&format!(
            "https://ui-sdk.dev/docs/core/behaviors/{}",
            self.guide
        ));
    }
}

struct LinkPreview {
    popup: PopupController<Page>,
    links: [FocusHandle; 3],
    content: FocusHandle,
}

impl Render for LinkPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let [popup_link, focus, motion] = std::array::from_fn(|i| {
            let page = PAGES[i];
            popup_trigger(
                &self.popup,
                page.link.into(),
                self.links[i].clone(),
                None,
                PopupTriggerProps {
                    payload: Some(page),
                    label: Some(page.link.into()),
                    ..Default::default()
                },
                window,
                cx,
                |state| {
                    div()
                        .id(page.link)
                        .role(Role::Link)
                        .aria_label(page.link)
                        .debug_selector(move || page.link.into())
                        .cursor_pointer()
                        .underline()
                        .rounded_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .when(state.open, |link| link.bg(colors.tint))
                        .focus_visible(styles::search_focus)
                        .child(page.link)
                        .on_click(move |event, _, cx| {
                            if !matches!(event, gpui::ClickEvent::Keyboard(_)) {
                                page.follow(cx);
                            }
                        })
                        .on_key_down(move |event, window, cx| {
                            if event.keystroke.key == "enter"
                                && !event.is_held
                                && !window.default_prevented()
                            {
                                page.follow(cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        })
                },
            )
        });
        let popup = self.popup.clone();
        let panel = popup_content(
            &self.popup,
            self.content.clone(),
            PopupContentProps {
                side_offset: Some(px(6.)),
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                div()
                    .debug_selector(|| "link-preview".into())
                    .w(px(288.))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded_lg()
                    .bg(colors.surface_2)
                    .shadow_lg()
                    .when_some(state.payload, |panel, page| {
                        panel
                            .when_some(page.cover, |panel, (from, to)| {
                                panel.child(
                                    div()
                                        .debug_selector(|| "link-cover".into())
                                        .h(px(96.))
                                        .w_full()
                                        .bg(linear_gradient(
                                            135.,
                                            linear_color_stop(rgb(from), 0.),
                                            linear_color_stop(rgb(to), 1.),
                                        )),
                                )
                            })
                            .child(
                                styles::stack()
                                    .p_3()
                                    .gap_1()
                                    .child(popup_title(
                                        &popup,
                                        page.title,
                                        div().font_weight(gpui::FontWeight::SEMIBOLD).child(
                                            div()
                                                .id("page-title")
                                                .role(Role::Label)
                                                .aria_label(page.title)
                                                .child(page.title),
                                        ),
                                    ))
                                    .child(popup_description(
                                        &popup,
                                        page.description,
                                        div().text_color(colors.muted).child(page.description),
                                    )),
                            )
                    })
            },
        );
        div()
            .flex()
            .flex_wrap()
            .line_height(px(24.))
            .child("Every popup sits on the ")
            .child(popup_link)
            .child(", moves ")
            .child(focus)
            .child(" in and back, and animates with ")
            .child(motion)
            .child(" it shares with the rest of the page.")
            .children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| LinkPreview {
        popup: create_popup(HOVER_CARD_PRESET, None, None),
        links: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        content: cx.focus_handle(),
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, focused, mount, nodes, press};
    use gpui::{TestAppContext, VisualTestContext};
    use gpui_ui_sdk::testing::settle;
    use std::time::Duration;

    fn preview(cx: &mut VisualTestContext, title: &str, has_cover: bool) {
        cx.run_until_parked();
        assert!(
            nodes("Label", cx).iter().any(|node| node["label"] == title),
            "missing preview title {title}"
        );
        assert_eq!(cx.debug_bounds("link-cover").is_some(), has_cover);
    }

    #[gpui::test]
    fn guide_links_switch_preview_images_and_keep_their_destinations(cx: &mut TestAppContext) {
        let cx = mount("experiments/link-preview", cx);
        assert_eq!(nodes("Link", cx).len(), 3);
        assert!(cx.debug_bounds("link-preview").is_none());
        press("tab", cx);
        cx.executor().advance_clock(Duration::from_millis(650));
        preview(cx, "Popups", true);
        assert_eq!(focused(cx)["label"], "popup layer");
        press("tab", cx);
        preview(cx, "Focus", true);
        press("tab", cx);
        preview(cx, "Motion", false);
        press("enter", cx);
        assert_eq!(
            cx.cx.opened_url().as_deref(),
            Some("https://ui-sdk.dev/docs/core/behaviors/animate-in")
        );
        press("escape", cx);
        settle(cx);
        assert!(cx.debug_bounds("link-preview").is_none());
        assert_eq!(focused(cx)["label"], "motion");
    }

    #[gpui::test]
    fn pointer_preview_follows_the_hovered_link_without_activation(cx: &mut TestAppContext) {
        let cx = mount("experiments/link-preview", cx);
        let link = cx.debug_bounds("popup layer").unwrap().center();
        cx.simulate_mouse_move(link, None, Default::default());
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(650));
        preview(cx, "Popups", true);
        let motion = cx.debug_bounds("motion").unwrap();
        // The first card overlaps the lower part of the next line.
        let next = gpui::point(motion.center().x, motion.top() + gpui::px(2.));
        cx.simulate_mouse_move(next, None, Default::default());
        preview(cx, "Motion", false);
        assert!(cx.cx.opened_url().is_none());
        click("focus", cx);
        assert_eq!(
            cx.cx.opened_url().as_deref(),
            Some("https://ui-sdk.dev/docs/core/behaviors/create-roving-focus")
        );
    }
}
