// Adapted from UI SDK's popup-account example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{
    App, BoxShadow, Context, Div, FocusHandle, FontWeight, IntoElement, PathBuilder, Render, Role,
    Window, canvas, div, hsla, point, prelude::*, px, rgb,
};
use gpui_ui_sdk::{
    label::Label,
    platform::{Align, Side},
    popups::{
        POPOVER_PRESET, PopupContentProps, PopupController, PopupOptions, PopupTriggerProps,
        create_popup, popup_arrow, popup_close, popup_content, popup_description, popup_title,
        popup_trigger,
    },
    switch::{Switch, SwitchThumb},
};
use std::rc::Rc;

const PROJECTS: [(&str, &str, u32); 4] = [
    ("Spring launch", "Edited today", 0x7cc4f8),
    ("Team handbook", "Edited yesterday", 0xf5c542),
    ("Recipe app", "Edited 3 days ago", 0x8fd694),
    ("Garden plans", "Edited last week", 0xf59bb5),
];
const PAGES: [(&str, &str); 3] = [
    ("Profile", "account-profile"),
    ("Settings", "account-settings"),
    ("Keyboard Shortcuts", "account-shortcuts"),
];

struct Account {
    popup: PopupController,
    trigger: FocusHandle,
    content: FocusHandle,
    paused: bool,
}

fn raised() -> Vec<BoxShadow> {
    let colors = styles::colors();
    vec![
        BoxShadow::new(px(0.), px(0.), colors.line_faint.into()).spread_radius(px(1.)),
        BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0.09, 0.05)).blur_radius(px(1.)),
    ]
}

fn avatar() -> Div {
    let colors = styles::colors();
    div()
        .size(px(34.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(colors.line_faint)
        .bg(rgb(if colors.paper.r < 0.5 {
            0x1e3a5f
        } else {
            0xdbeafe
        }))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .child("M")
}

fn arrow() -> impl IntoElement {
    let colors = styles::colors();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let middle = bounds.center();
            let points = [
                point(middle.x, bounds.top()),
                point(bounds.right(), middle.y),
                point(middle.x, bounds.bottom()),
                point(bounds.left(), middle.y),
            ];
            let mut fill = PathBuilder::fill();
            fill.add_polygon(&points, true);
            if let Ok(path) = fill.build() {
                window.paint_path(path, colors.surface_2);
            }
            let mut stroke = PathBuilder::stroke(px(1.));
            stroke.add_polygon(&points, true);
            if let Ok(path) = stroke.build() {
                window.paint_path(path, colors.line);
            }
        },
    )
    .size(px(14.))
}

fn action(
    popup: &PopupController,
    label: &'static str,
    selector: &'static str,
    message: String,
) -> impl IntoElement {
    let colors = styles::colors();
    popup_close(
        popup,
        selector,
        None,
        div()
            .id(selector)
            .aria_label(label)
            .debug_selector(move || selector.to_owned())
            .w_full()
            .h(px(32.))
            .px_2()
            .flex()
            .items_center()
            .rounded_md()
            .bg(colors.surface_2)
            .hover(move |part| part.bg(colors.tint))
            .focus_visible(styles::search_focus)
            .on_click(move |_, _, _| log(&message))
            .child(label),
    )
}

fn projects() -> impl IntoElement {
    let colors = styles::colors();
    styles::stack()
        .p_4()
        .child(div().font_weight(FontWeight::SEMIBOLD).child("Projects"))
        .child(
            div()
                .id("account-projects")
                .debug_selector(|| "account-projects".into())
                .role(Role::List)
                .aria_label("Projects")
                .flex()
                .flex_col()
                .gap_2()
                .children(PROJECTS.map(|(name, detail, color)| {
                    styles::row()
                        .id(name)
                        .role(Role::ListItem)
                        .aria_label(name)
                        .aria_description(detail)
                        .gap_3()
                        .p_3()
                        .rounded_md()
                        .bg(colors.surface_1)
                        .shadow(raised())
                        .child(
                            div()
                                .size(px(10.))
                                .flex_none()
                                .rounded(px(3.))
                                .bg(rgb(color)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(name),
                        )
                        .child(styles::hint().flex_none().child(detail))
                })),
        )
}

impl Render for Account {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let paused = self.paused;
        let trigger = popup_trigger(
            &self.popup,
            "account".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some("Account".into()),
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                avatar()
                    .debug_selector(|| "account-trigger".to_owned())
                    .relative()
                    .when(state.open, |part| part.border_color(colors.ink))
                    .hover(move |part| part.border_color(colors.ink))
                    .focus_visible(styles::search_focus)
                    .child(
                        div()
                            .absolute()
                            .right(px(-1.))
                            .bottom(px(-1.))
                            .size(px(10.))
                            .rounded_full()
                            .border_2()
                            .border_color(colors.surface_1)
                            .bg(if paused {
                                colors.muted
                            } else {
                                rgb(if colors.paper.r < 0.5 {
                                    0x4ade80
                                } else {
                                    0x16a34a
                                })
                            }),
                    )
            },
        );
        let owner = cx.weak_entity();
        let popup = self.popup.clone();
        let panel = popup_content(
            &self.popup,
            self.content.clone(),
            PopupContentProps {
                side: Some(Side::Bottom),
                align: Some(Align::End),
                side_offset: Some(px(10.)),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                let toggle = owner.clone();
                let pause = Label::new()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .p_2()
                    .border_t_1()
                    .border_b_1()
                    .border_color(colors.line_faint)
                    .text_size(px(13.))
                    .child(
                        div()
                            .debug_selector(|| "account-pause".to_owned())
                            .child("Pause notifications"),
                    )
                    .child(
                        Switch::new()
                            .aria_label("Pause notifications")
                            .checked(paused)
                            .w_10()
                            .h_6()
                            .p_1()
                            .flex_none()
                            .flex()
                            .rounded_full()
                            .bg(if paused { colors.ink } else { colors.line })
                            .when(paused, |track| track.justify_end())
                            .focus_visible(styles::search_focus)
                            .child(SwitchThumb::new().size_4().rounded_full().bg(colors.paper))
                            .on_checked_change(move |checked, _, _, cx| {
                                let _ = toggle.update(cx, |this, cx| {
                                    this.paused = *checked;
                                    cx.notify();
                                });
                            }),
                    );
                div()
                    .debug_selector(|| "account-panel".to_owned())
                    .w(px(240.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .rounded(px(12.))
                    .bg(colors.surface_2)
                    .shadow(raised())
                    .child(popup_arrow(&popup, |_| arrow().into_any_element()))
                    .child(
                        styles::row().gap_3().p_2().child(avatar()).child(
                            div()
                                .min_w_0()
                                .child(popup_title(
                                    &popup,
                                    "Maya",
                                    div().font_weight(FontWeight::SEMIBOLD).child("Maya"),
                                ))
                                .child(popup_description(
                                    &popup,
                                    "maya@example.com",
                                    styles::hint().truncate().child("maya@example.com"),
                                )),
                        ),
                    )
                    .child(pause)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .pb_2()
                            .border_b_1()
                            .border_color(colors.line_faint)
                            .children(PAGES.map(|(label, selector)| {
                                action(&popup, label, selector, format!("Open {label}"))
                            })),
                    )
                    .child(action(
                        &popup,
                        "Sign Out",
                        "account-sign-out",
                        "Sign out".to_owned(),
                    ))
            },
        );
        div()
            .child(
                div()
                    .w_full()
                    .h(px(320.))
                    .overflow_hidden()
                    .rounded_lg()
                    .bg(colors.tint)
                    .shadow(raised())
                    .child(
                        styles::row()
                            .h(px(52.))
                            .pl_4()
                            .pr_3()
                            .justify_between()
                            .border_b_1()
                            .border_color(colors.line_faint)
                            .bg(colors.surface_1)
                            .child(
                                styles::row()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(styles::Icon(
                                        "M12 2 2 7l10 5 10-5-10-5ZM2 12l10 5 10-5M2 17l10 5 10-5",
                                        16.,
                                    ))
                                    .child("Workspace"),
                            )
                            .child(trigger),
                    )
                    .child(projects()),
            )
            .children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let popup = create_popup(POPOVER_PRESET, None, None);
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(|open, details| {
                    log(format!(
                        "{} by {}",
                        if open { "Opened" } else { "Closed" },
                        details.reason.as_str()
                    ));
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        Account {
            popup,
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            paused: false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        shared::LOGGED,
        tests::{click, focused, mount, nodes, press},
    };
    use gpui::TestAppContext;
    use gpui_ui_sdk::testing::settle;

    #[gpui::test]
    fn account_switch_keeps_popup_open_and_retains_its_value(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-account", cx);
        let projects = nodes("ListItem", view);
        assert_eq!(projects.len(), PROJECTS.len());
        for (name, detail, _) in PROJECTS {
            assert!(
                projects
                    .iter()
                    .any(|node| node["label"] == name && node["description"] == detail)
            );
        }
        press("tab enter", view);
        settle(view);
        assert_eq!(focused(view)["label"], "Pause notifications");
        let dialog = &nodes("Dialog", view)[0];
        assert_eq!(dialog["label"], "Maya");
        assert_eq!(dialog["description"], "maya@example.com");
        assert_eq!(LOGGED.take(), ["Opened by trigger-press"]);

        click("account-pause", view);
        settle(view);
        assert!(view.debug_bounds("account-panel").is_some());
        assert_eq!(nodes("Switch", view)[0]["toggled"], "True");
        assert!(LOGGED.take().is_empty());
        press("tab", view);
        assert_eq!(focused(view)["label"], "Profile");
        press("escape", view);
        settle(view);
        assert_eq!(focused(view)["label"], "Account");
        assert_eq!(LOGGED.take(), ["Closed by escape-key"]);
        press("enter", view);
        settle(view);
        assert_eq!(nodes("Switch", view)[0]["toggled"], "True");
        assert_eq!(LOGGED.take(), ["Opened by trigger-press"]);
        let projects = view.debug_bounds("account-projects").unwrap();
        view.simulate_click(
            projects.origin + point(px(12.), px(12.)),
            Default::default(),
        );
        settle(view);
        assert!(view.debug_bounds("account-panel").is_none());
        assert_eq!(LOGGED.take(), ["Closed by outside-press"]);
    }

    #[gpui::test]
    fn account_pages_and_sign_out_log_and_close(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-account", cx);
        for (selector, message) in [
            ("account-profile", "Open Profile"),
            ("account-settings", "Open Settings"),
            ("account-shortcuts", "Open Keyboard Shortcuts"),
            ("account-sign-out", "Sign out"),
        ] {
            click("account-trigger", view);
            settle(view);
            assert_eq!(LOGGED.take(), ["Opened by trigger-press"]);
            click(selector, view);
            settle(view);
            assert!(view.debug_bounds("account-panel").is_none());
            let messages = LOGGED.take();
            assert_eq!(messages.len(), 2);
            assert!(messages.iter().any(|entry| entry == message));
            assert!(
                messages
                    .iter()
                    .any(|entry| entry == "Closed by close-press")
            );
        }
    }
}
