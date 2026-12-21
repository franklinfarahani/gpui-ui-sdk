use crate::shared::{log, styles};
use gpui::{App, ScrollHandle, Window, prelude::*, px};
use gpui_ui_sdk::listbox::{
    Listbox, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
};

fn zone(offset: i32) -> String {
    format!(
        "UTC{}{:02}:00",
        if offset < 0 { "−" } else { "+" },
        offset.abs()
    )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let scroll = window
        .use_state(cx, |_, _| ScrollHandle::new())
        .read(cx)
        .clone();
    let mut options = ListboxOptions::default();
    options.default_value = Some(ListboxValue::Single(Some("utc9".into())));
    Listbox::with_options(options)
        .aria_label("Time zone")
        .scroll_handle(&scroll)
        .on_highlight(|value, details| {
            if value.is_some()
                && let Some(index) = details.index
            {
                log(format!(
                    "Focused {} ({} of 27)",
                    zone(index as i32 - 12),
                    index + 1
                ));
            }
        })
        .h(px(200.))
        .overflow_y_scroll()
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .p_1()
        .children((-12_i32..=14).enumerate().map(|(index, offset)| {
            ListboxItem::new(format!("utc{offset}"))
                .index(index)
                .px_3()
                .py_2()
                .flex()
                .justify_between()
                .with_state(move |item, state| {
                    item.when(state.highlighted, |item| item.bg(colors.surface_2))
                })
                .child(zone(offset))
                .child(ListboxItemIndicator::new(false).child("✓"))
        }))
}
