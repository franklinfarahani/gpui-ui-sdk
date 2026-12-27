// Adapted from UI SDK's transfer packing example (Apache-2.0).
use super::transfer_examples::Transfers;
use crate::shared::styles;
use gpui::{App, Context, Window, div, prelude::*, px};
use gpui_ui_sdk::drag_and_drop::TransferLists;

fn view(host: &Transfers, lists: &TransferLists, cx: &Context<Transfers>) -> gpui::Div {
    let colors = styles::colors();
    let mut lanes = styles::row().w_full().items_start().gap_3();
    for (key, items) in lists {
        let label = if key == "closet" { "Closet" } else { "Bag" };
        let body = styles::stack()
            .gap_2()
            .min_h(px(160.))
            .p_2()
            .rounded_lg()
            .bg(colors.tint)
            .children(items.iter().map(|item| {
                let row = div()
                    .flex_none()
                    .min_w_0()
                    .rounded_md()
                    .cursor_grab()
                    .text_sm()
                    .bg(colors.surface_1)
                    .border_1()
                    .border_color(colors.line)
                    .py_2()
                    .px_3()
                    .when(host.moving(item), |row| {
                        row.bg(colors.surface_2).border_color(colors.ink)
                    })
                    .when(host.dragging(item), |row| row.opacity(0.45))
                    .child(item.clone());
                host.item(item, item, item, row, cx)
            }));
        lanes = lanes.child(
            styles::stack()
                .flex_1()
                .gap_2()
                .min_w_0()
                .child(styles::hint().px_1().child(label))
                .child(host.list(key, label, body, cx)),
        );
    }
    lanes
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let initial = vec![
            (
                "closet".into(),
                vec!["Jacket".into(), "Boots".into(), "Scarf".into()],
            ),
            ("bag".into(), vec!["Passport".into(), "Charger".into()]),
        ];
        Transfers::new(initial, Default::default(), false, view)
    })
}
