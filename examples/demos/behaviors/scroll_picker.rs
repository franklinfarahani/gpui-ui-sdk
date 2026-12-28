// Adapted from UI SDK's Bind Scroll Picker example (Apache-2.0).
use std::{cell::Cell, rc::Rc};

use gpui::{App, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::lists::{ScrollPickerOption, ScrollPickerOptions, bind_scroll_picker};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let hour = window.use_keyed_state("wheel-hour", cx, |_, cx| {
        let time = Rc::new(Cell::new((9, 30)));
        let current = time.clone();
        let entity = bind_scroll_picker(
            ScrollPickerOptions {
                on_select: Some(Rc::new(move |index, _| {
                    let (_, minute) = current.get();
                    current.set((index + 1, minute));
                    crate::shared::log(format!("{}:{minute:02}", index + 1));
                })),
                ..Default::default()
            },
            (1..=12)
                .map(|hour| ScrollPickerOption {
                    label: hour.to_string().into(),
                    disabled: false,
                })
                .collect(),
            Some(8),
            32.,
            cx,
        );
        super::scroll_picker_examples::style_picker(&entity, "Hour", cx);
        (entity, time)
    });
    let (hour_picker, time) = hour.read(cx).clone();
    let minute = window.use_keyed_state("wheel-minute", cx, |_, cx| {
        let picker = bind_scroll_picker(
            ScrollPickerOptions {
                on_select: Some(Rc::new(move |index, _| {
                    let (hour, _) = time.get();
                    let minute = index * 5;
                    time.set((hour, minute));
                    crate::shared::log(format!("{hour}:{minute:02}"));
                })),
                ..Default::default()
            },
            (0..12)
                .map(|index| ScrollPickerOption {
                    label: format!("{:02}", index * 5).into(),
                    disabled: false,
                })
                .collect(),
            Some(6),
            32.,
            cx,
        );
        super::scroll_picker_examples::style_picker(&picker, "Minute", cx);
        picker
    });
    div().flex().gap_2().children(
        [("Hour", hour_picker), ("Minute", minute.read(cx).clone())]
            .into_iter()
            .map(|(label, picker)| {
                div()
                    .id(label)
                    .role(Role::Group)
                    .aria_label(label)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_sm().child(label))
                    .child(div().w(px(94.)).h(px(160.)).child(picker))
            }),
    )
}
