// Adapted from UI SDK's create example (Apache-2.0).
use super::multi::{field, labels};
use crate::shared::styles;
use gpui::{Animation, AnimationExt, App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{ComboboxCreateProps, ComboboxSelection},
    lists::ListItem,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    field("Labels", window, cx, |options, parts, window, cx| {
        options.items = labels();
        options.placeholder = Some("Add or create a label…".into());
        options.default_value = Some(ComboboxSelection::Multiple(vec!["Bug".into()]));

        let items = Rc::new(RefCell::new(options.items.to_vec()));
        let executor = cx.background_executor().clone();
        let owner = cx.weak_entity();
        let window = window.to_async(cx);
        parts.create = Some((
            ComboboxCreateProps {
                min_length: 2,
                on_create: Rc::new(move |query| {
                    let items = items.clone();
                    let executor = executor.clone();
                    let owner = owner.clone();
                    let mut window = window.clone();
                    Box::pin(async move {
                        executor.timer(Duration::from_millis(800)).await;
                        if query.encode_utf16().count() > 20 {
                            return Err("Labels are 20 characters at most.".into());
                        }
                        let _ = window.update(|window, cx| {
                            let _ = owner.update(cx, |combo, cx| {
                                let mut items = items.borrow_mut();
                                items.push(ListItem::new(query.clone(), query.clone()).into());
                                combo.set_items(items.clone().into(), window, cx);
                            });
                        });
                        Ok(Some(query.into()))
                    })
                }),
            },
            Rc::new(|state| {
                let name = state.query;
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .bg(styles::colors().paper)
                    .map(|row| styles::search_option(row, state.highlighted))
                    .when(!state.highlighted, |row| {
                        row.border_color(styles::colors().input_edge)
                    })
                    .when_else(
                        state.pending,
                        |row| {
                            row.debug_selector(|| "create-pending".into())
                                .child(div().w(px(16.)).with_animation(
                                    "label-spinner",
                                    Animation::new(Duration::from_millis(650)).repeat(),
                                    |mark, progress| {
                                        let frames =
                                            ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
                                        let index = (progress * frames.len() as f32) as usize
                                            % frames.len();
                                        mark.child(frames[index])
                                    },
                                ))
                                .child(format!("Creating “{name}”…"))
                        },
                        |row| {
                            row.child(styles::Icon("M12 5v14M5 12h14", 14.)).child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(format!("Create “{name}”"))
                                    .when_some(state.error, |stack, error| {
                                        stack.child(
                                            styles::hint()
                                                .debug_selector(|| "create-error".into())
                                                .child(error),
                                        )
                                    }),
                            )
                        },
                    )
            }),
        ));
    })
}
