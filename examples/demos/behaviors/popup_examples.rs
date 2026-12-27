use crate::shared::{log, styles};
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    input::Input,
    kernel::ChangeReason,
    popups::{
        DIALOG_PRESET, HOVER_CARD_PRESET, POPOVER_PRESET, PopupChangeOptions, PopupContentProps,
        PopupController, PopupOptions, PopupPreset, PopupTriggerProps, TOOLTIP_PRESET,
        create_popup, popup_content, popup_trigger,
    },
};
use std::{cell::Cell, rc::Rc};

pub(super) struct Panel {
    title: &'static str,
    names: &'static [&'static str],
    close: &'static str,
    popup: PopupController<&'static str, &'static str>,
    trigger: Vec<FocusHandle>,
    content: FocusHandle,
    draft: Rc<Cell<bool>>,
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.title;
        let colors = styles::colors();
        let draft = self.draft.clone();
        self.popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    if !open {
                        if title == "Share"
                            && draft.get()
                            && details.reason == ChangeReason::EscapeKey
                        {
                            details.cancel();
                            log("Finish the invite before closing");
                        } else {
                            log(format!("{} closed by {:?}", title, details.reason));
                        }
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let triggers = self
            .names
            .iter()
            .zip(self.trigger.iter())
            .map(|(&name, focus)| {
                popup_trigger(
                    &self.popup,
                    name.into(),
                    focus.clone(),
                    None,
                    PopupTriggerProps {
                        label: Some(name.into()),
                        payload: Some(name),
                        ..Default::default()
                    },
                    window,
                    cx,
                    |_| {
                        div()
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .child(name)
                    },
                )
            })
            .collect::<Vec<_>>();
        let popup = self.popup.clone();
        let close = self.close;
        let draft = self.draft.clone();
        let content = popup_content(
            &self.popup,
            self.content.clone(),
            PopupContentProps {
                label: Some(title.into()),
                side_offset: Some(px(6.)),
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                let who = state.payload.unwrap_or(title);
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(240.))
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .child(who)
                    .when(title == "Link preview", |panel| {
                        let summary = match who {
                            "popup layer" => "Keep transient panels above the rest of the app.",
                            "focus" => "Move focus to the part that owns the interaction.",
                            _ => "Respect reduced-motion preferences during transitions.",
                        };
                        panel
                            .when(who != "motion", |panel| {
                                panel.child(
                                    div()
                                        .id("topic-illustration")
                                        .role(gpui::Role::Image)
                                        .aria_label(if who == "focus" {
                                            "A focus indicator around a control"
                                        } else {
                                            "A popup layered above its trigger"
                                        })
                                        .bg(colors.surface_2)
                                        .p_2()
                                        .child(if who == "focus" { "▣" } else { "▤" }),
                                )
                            })
                            .child(summary)
                    })
                    .when(title == "Profile" || title == "Person", |panel| {
                        panel.child(match who {
                            "Ada" => "Design systems",
                            "Jules" => "Product engineering",
                            _ => "Developer education",
                        })
                    })
                    .when(matches!(title, "Share" | "Rename"), |panel| {
                        let draft = draft.clone();
                        panel.child(
                            Input::new()
                                .aria_label(if title == "Share" { "Email" } else { "Name" })
                                .placeholder(if title == "Share" {
                                    "Email address"
                                } else {
                                    "New name"
                                })
                                .border_1()
                                .border_color(colors.line)
                                .p_2()
                                .on_value_change(move |value, _, _, _| {
                                    draft.set(!value.is_empty())
                                }),
                        )
                    })
                    .when(!close.is_empty(), |panel| {
                        panel.child(close_button(popup.clone(), close))
                    })
            },
        );
        div().flex().gap_2().children(triggers).children(content)
    }
}

fn close_button(
    popup: PopupController<&'static str, &'static str>,
    value: &'static str,
) -> impl IntoElement {
    styles::button(Button::new().aria_label(value), false)
        .child(value)
        .on_click(move |_, window, cx| {
            popup.close(
                PopupChangeOptions {
                    reason: Some(ChangeReason::ClosePress),
                    event: None,
                },
                Some(value),
                window,
                cx,
            );
        })
}

pub(super) fn panel(
    window: &mut Window,
    cx: &mut App,
    title: &'static str,
    names: &'static [&'static str],
    close: &'static str,
    preset: PopupPreset,
) -> gpui::Entity<Panel> {
    window.use_keyed_state(title, cx, |_, cx| Panel {
        title,
        names,
        close,
        popup: create_popup(preset, None, None),
        trigger: names
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect(),
        content: cx.focus_handle(),
        draft: Rc::new(Cell::new(false)),
    })
}

pub(super) fn presets(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let filters = panel(window, cx, "Filters", &["Filters"], "Apply", POPOVER_PRESET);
    let rename = panel(window, cx, "Rename", &["Rename"], "Save", DIALOG_PRESET);
    let help = panel(window, cx, "Keyboard help", &["Help"], "", TOOLTIP_PRESET);
    div()
        .flex()
        .gap_2()
        .child(filters)
        .child(rename)
        .child(help)
}

pub(super) fn profile(window: &mut Window, cx: &mut App) -> gpui::Entity<Panel> {
    panel(
        window,
        cx,
        "Profile",
        &["Ada", "Jules", "Mira"],
        "Send Message",
        HOVER_CARD_PRESET,
    )
}
