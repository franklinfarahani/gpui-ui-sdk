use super::variant::{FRUITS, fruit_parts};
use crate::shared::{search_popup::SearchPopup, styles};
use gpui::{App, Bounds, Window, canvas, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{
        Autocomplete, AutocompleteContent, AutocompleteContentProps, AutocompleteOptions,
    },
    combobox::ComboboxModal,
    lists::ListItem,
    platform::{Align, Anchor, Side, VirtualAnchor},
};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let (bounds, popup) = window
        .use_state(cx, |_, _| {
            (
                Rc::new(Cell::new(Bounds::default())),
                SearchPopup::default(),
            )
        })
        .read(cx)
        .clone();
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                label: Some("Fruit".into()),
                items: FRUITS
                    .into_iter()
                    .take(6)
                    .map(|fruit| ListItem::new(fruit, fruit).into())
                    .collect(),
                modal: Some(ComboboxModal::Pointer),
                ..Default::default()
            },
            cx,
        );
        let mut parts = fruit_parts("Fruit");
        let card = bounds.clone();
        parts.content_props = AutocompleteContent(AutocompleteContentProps {
            side: Some(Side::Top),
            align: Some(Align::End),
            side_offset: Some(px(10.)),
            align_offset: Some(px(-4.)),
            collision_padding: Some(px(8.)),
            anchor: Some(Anchor::Virtual(VirtualAnchor::Rect(Rc::new(move || {
                card.get()
            })))),
            keep_mounted: true,
            ..Default::default()
        })
        .into();
        let popup = popup.clone();
        AutocompleteContent::wrap(&mut parts, move || {
            popup.content().debug_selector(|| "fruit-popup".into())
        });
        field.set_parts(parts, cx);
        field
    });

    div()
        .pt((window.viewport_size().height - px(144.)).clamp(px(0.), px(268.)))
        .child(
            div()
                .relative()
                .w_full()
                .p_3()
                .rounded_lg()
                .shadow_sm()
                .bg(styles::colors().surface_1)
                .debug_selector(|| "fruit-card".into())
                .child(field)
                .child(
                    canvas(
                        move |card, window, _| {
                            bounds.set(card);
                            popup.measure_with_clearance(&card, window, px(18.));
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0()
                    .size_full(),
                ),
        )
}
