use crate::shared::{log, styles};
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    input::Input,
    kernel::{ChangeReason, ChangeSource},
    popups::{
        DIALOG_PRESET, HOVER_CARD_PRESET, Modal, POPOVER_PRESET, PopupChangeOptions,
        PopupContentProps, PopupController, PopupOpenOptions, PopupOptions, PopupPreset,
        PopupTriggerProps, TOOLTIP_PRESET, create_popup, popup_content, popup_trigger,
    },
};
use std::{cell::Cell, rc::Rc, time::Duration};

pub(super) struct Panel {
    title: &'static str,
    names: &'static [&'static str],
    close: &'static str,
    popup: PopupController<&'static str, &'static str>,
    trigger: Vec<FocusHandle>,
    content: FocusHandle,
    modal: bool,
    hover: bool,
    dismissible: bool,
    auto_close: bool,
    draft: Rc<Cell<bool>>,
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.title;
        let colors = styles::colors();
        let draft = self.draft.clone();
        self.popup.configure(
            PopupOptions {
                modal: (title == "Cart").then_some(if self.modal {
                    Modal::Full
                } else {
                    Modal::None
                }),
                open_on_hover: self.hover,
                dismissible: Some(self.dismissible),
                on_open_change: Some(Rc::new(move |open, details| {
                    if !open {
                        if title == "Share"
                            && draft.get()
                            && details.reason == ChangeReason::EscapeKey
                        {
                            details.cancel();
                            log("Finish the invite before closing");
                        } else {
                            if title == "React"
                                && let Some(reaction) = details.return_value
                            {
                                log(format!("Reacted {reaction}"));
                            }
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
                    .when(title == "React", |panel| {
                        panel.children(
                            ["👍", "🎉", "❤️"]
                                .map(|reaction| close_button(popup.clone(), reaction)),
                        )
                    })
                    .when(!close.is_empty(), |panel| {
                        panel.child(close_button(popup.clone(), close))
                    })
            },
        );
        let config = match title {
            "Cart" => &["Modal", "Open on hover", "Dismissible"][..],
            "Note" => &["Close by itself"][..],
            _ => &[],
        };
        let buttons = config
            .iter()
            .map(|&label| {
                let on = match label {
                    "Modal" => self.modal,
                    "Open on hover" => self.hover,
                    "Close by itself" => self.auto_close,
                    _ => self.dismissible,
                };
                let view = cx.weak_entity();
                styles::button(Button::new(), on)
                    .child(label)
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| {
                            match label {
                                "Modal" => view.modal = !view.modal,
                                "Open on hover" => view.hover = !view.hover,
                                "Close by itself" => view.auto_close = !view.auto_close,
                                _ => view.dismissible = !view.dismissible,
                            }
                            cx.notify();
                        });
                    })
            })
            .collect::<Vec<_>>();
        let open = self.popup.clone();
        let auto_close = self.auto_close;
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().gap_2().children(buttons))
            .child(div().flex().gap_2().children(triggers))
            .when(title == "Note", |row| {
                row.child(
                    styles::button(Button::new(), false)
                        .child("Open a note")
                        .on_click(move |event, window, cx| {
                            let answer = open.open(
                                PopupOpenOptions {
                                    anchor: (event.source == ChangeSource::Mouse)
                                        .then(|| window.mouse_position().into()),
                                    ..Default::default()
                                },
                                window,
                                cx,
                            );
                            window
                                .spawn(cx, async move |_| {
                                    let result = answer.await;
                                    log(format!(
                                        "Note: {:?} {:?}",
                                        result.reason, result.return_value
                                    ));
                                })
                                .detach();
                            if auto_close {
                                let timer = cx.background_executor().timer(Duration::from_secs(2));
                                let open = open.clone();
                                window
                                    .spawn(cx, async move |cx| {
                                        timer.await;
                                        let _ = cx.update(|window, cx| {
                                            open.close(
                                                PopupChangeOptions::default(),
                                                Some("Timed out"),
                                                window,
                                                cx,
                                            );
                                        });
                                    })
                                    .detach();
                            }
                        }),
                )
            })
            .children(content)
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
        modal: false,
        hover: false,
        dismissible: true,
        auto_close: false,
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
