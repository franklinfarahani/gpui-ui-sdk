use crate::shared::{
    log,
    styles::{self, trigger_icon},
};
use gpui::{
    App, Bounds, Context, FocusHandle, Pixels, Render, SharedString, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    kernel::InputEvent,
    platform::{Align, Anchor, VirtualAnchor},
    popover::{
        Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription,
        PopoverOpenChangeReason, PopoverOptions, PopoverTitle, PopoverTrigger, PopoverTriggerProps,
    },
    popups::{PopupChangeOptions, PopupOpenOptions},
    select::{
        Select, SelectContent, SelectController, SelectItem, SelectLabel, SelectTrigger,
        SelectValue,
    },
};
use std::{cell::Cell, rc::Rc};

const NAMES: [&str; 4] = [
    "Hollis Grant",
    "Inès Moreau",
    "Kofi Mensah",
    "Wren Takahashi",
];
const ROLES: [&str; 3] = ["Admin", "Editor", "Viewer"];

struct Preview {
    card: Rc<Popover<usize>>,
    triggers: [FocusHandle; 4],
    newest: FocusHandle,
    newest_bounds: Rc<Cell<Bounds<Pixels>>>,
    content: FocusHandle,
    save: FocusHandle,
    role_picker: SelectController,
    roles: [SharedString; 4],
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let card = self.card.clone();
        let user_roles = self.roles.clone();
        let picker = self.role_picker.clone();
        let save = self.save.clone();
        let owner = cx.weak_entity();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps {
                align: Some(Align::End),
                side_offset: Some(px(8.)),
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                let Some(member) = state.payload else {
                    return div();
                };
                let popup = card.api().clone();
                let update = owner.clone();
                let selection = picker.clone();
                div()
                    .w(px(260.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .child(PopoverTitle::bind(
                        &card,
                        NAMES[member],
                        div().child(NAMES[member]),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Roles decide what they can change.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Roles decide what they can change."),
                    ))
                    .child(
                        Select::new()
                            .id(("member-role", member))
                            .controller(&picker)
                            .default_value(user_roles[member].clone())
                            .child(SelectLabel::new().child("Role"))
                            .child(
                                SelectTrigger::new()
                                    .map(styles::trigger)
                                    .child(SelectValue::new().map(styles::value))
                                    .child(trigger_icon()),
                            )
                            .child(
                                SelectContent::new()
                                    .map(styles::content_with_list)
                                    .children(ROLES.map(|role| {
                                        SelectItem::new(role).map(styles::item).child(role)
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(PopoverClose::bind(
                                &card,
                                "cancel-member",
                                Some("cancel".into()),
                                div()
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(colors.line)
                                    .child("Cancel"),
                            ))
                            .child(
                                div()
                                    .id("save-member")
                                    .role(gpui::Role::Button)
                                    .track_focus(&save)
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(colors.ink)
                                    .text_color(colors.paper)
                                    .child("Save")
                                    .on_click(move |event, window, cx| {
                                        if let Some(role) = selection.get_value() {
                                            let _ = update.update(cx, |preview, cx| {
                                                preview.roles[member] = role;
                                                cx.notify();
                                            });
                                        }
                                        popup.close(
                                            PopupChangeOptions {
                                                reason: Some(PopoverOpenChangeReason::ClosePress),
                                                event: Some(InputEvent::Click(event.clone())),
                                            },
                                            Some("save".into()),
                                            window,
                                            cx,
                                        );
                                    }),
                            ),
                    )
            },
        );
        let open = self.card.api().clone();
        let newest_bounds = self.newest_bounds.clone();
        let newest = div()
            .id("newest-member")
            .role(gpui::Role::Button)
            .track_focus(&self.newest)
            .px_3()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .child("Edit Newest Member")
            .on_click(move |event, window, cx| {
                let finished = open.open(
                    PopupOpenOptions {
                        payload: Some(NAMES.len() - 1),
                        anchor: Some(Anchor::Virtual(VirtualAnchor::Rect(Rc::new({
                            let bounds = newest_bounds.clone();
                            move || bounds.get()
                        })))),
                        event: Some(InputEvent::Click(event.clone())),
                        ..Default::default()
                    },
                    window,
                    cx,
                );
                window
                    .spawn(cx, async move |_| {
                        let result = finished.await;
                        log(format!(
                            "Closed ({}), returned {}",
                            gpui_ui_sdk::kernel::ChangeReason::from(result.reason).as_str(),
                            result.return_value.as_deref().unwrap_or("nothing")
                        ));
                    })
                    .detach();
            });
        let mut rows = div().flex().flex_col().gap_1();
        for (index, name) in NAMES.iter().enumerate() {
            let disabled = index == 0;
            let edit = PopoverTrigger::bind(
                None,
                format!("member-{index}").into(),
                self.triggers[index].clone(),
                None,
                PopoverTriggerProps {
                    disabled,
                    payload: Some(index),
                    controller: Some(self.card.api().clone()),
                    ..Default::default()
                },
                window,
                cx,
                |_| {
                    div()
                        .id(("edit-member", index))
                        .aria_label(format!("Edit {name}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .child("Edit")
                        .when(disabled, |button| button.opacity(0.45))
                },
            );
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(div().min_w(px(130.)).child(*name))
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child(self.roles[index].clone()),
                    )
                    .child(edit),
            );
        }
        let bounds = self.newest_bounds.clone();
        let newest = div()
            .on_children_prepainted(move |children, _, _| {
                if let Some(rect) = children.first() {
                    bounds.set(*rect);
                }
            })
            .child(newest);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .items_start()
            .child(newest)
            .child(rows)
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(
            PopoverOptions {
                on_payload_change: Some(Rc::new(|member: Option<&usize>, _| {
                    if let Some(member) = member {
                        log(format!("Editing {}", NAMES[*member]));
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )),
        triggers: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        newest: cx.focus_handle().tab_stop(true),
        newest_bounds: Rc::default(),
        save: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        role_picker: SelectController::new(),
        roles: ["Owner", "Editor", "Viewer", "Viewer"].map(SharedString::from),
    })
}
